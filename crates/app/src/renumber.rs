//! Numbered lists keep counting: after an edit adds, removes or moves items, a list whose numbers
//! were in order is numbered again from its first number. A list numbered some other way (all
//! `1.`, or out of order) was numbered on purpose and is left alone. No UI: the view hands in its
//! lines and writes the digits back (`TextView::renumber_lists`).

use std::ops::Range;

/// One line of the page as numbering sees it.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub text: &'a str,
    /// Styled as a list item or a task (not code).
    pub listed: bool,
    /// A cut shown from end to end: not in the final text, so not counted.
    pub ghost: bool,
}

/// A numbered item's marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// Leading whitespace, a tab as four.
    pub indent: usize,
    pub number: u64,
    /// The digits' bytes in the line.
    pub digits: Range<usize>,
    pub delim: u8,
}

/// The line's numbered marker, as the page styles one: up to nine digits, `.` or `)`, a space.
pub fn marker(line: &str) -> Option<Marker> {
    let body = line.trim_start_matches([' ', '\t']);
    let lead = line.len() - body.len();
    let n = body.bytes().take_while(u8::is_ascii_digit).count();
    let b = body.as_bytes();
    if n == 0 || n > 9 || !matches!(b.get(n), Some(b'.' | b')')) || b.get(n + 1) != Some(&b' ') {
        return None;
    }
    Some(Marker {
        indent: indent(line),
        number: body[..n].parse().ok()?,
        digits: lead..lead + n,
        delim: b[n],
    })
}

fn indent(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// The line's marker if it's a numbered item on the page.
pub fn item(line: &Line) -> Option<Marker> {
    if line.ghost || !line.listed {
        None
    } else {
        marker(line.text)
    }
}

/// A numbered list at one depth: its items' lines and numbers, top first, cut lines left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub lines: Vec<usize>,
    pub numbers: Vec<u64>,
}

impl Run {
    pub fn in_order(&self) -> bool {
        self.numbers.windows(2).all(|w| w[1] == w[0] + 1)
    }
}

/// The run the item on line `l` belongs to: items at its depth with its delimiter, through blank
/// lines, deeper lines (nested lists, an item's own paragraphs) and cuts, up to any other line.
fn run_of<'a>(n: usize, line: &dyn Fn(usize) -> Line<'a>, l: usize) -> Option<Run> {
    let m = item(&line(l))?;
    // Some(true): an item of this run; Some(false): passes through; None: the run ends.
    let step = |k: usize| -> Option<bool> {
        let ln = line(k);
        if ln.ghost || ln.text.trim().is_empty() {
            return Some(false);
        }
        match item(&ln) {
            Some(o) if o.indent == m.indent => (o.delim == m.delim).then_some(true),
            _ => (indent(ln.text) > m.indent).then_some(false),
        }
    };
    let mut lines = vec![l];
    let mut k = l;
    while k > 0 {
        k -= 1;
        match step(k) {
            Some(true) => lines.push(k),
            Some(false) => {}
            None => break,
        }
    }
    lines.reverse();
    for k in l + 1..n {
        match step(k) {
            Some(true) => lines.push(k),
            Some(false) => {}
            None => break,
        }
    }
    let numbers = lines.iter().map(|&k| item(&line(k)).map_or(0, |m| m.number)).collect();
    Some(Run { lines, numbers })
}

/// The runs with an item on lines `lo..=hi` or one line either side, top first.
pub fn runs_near<'a>(n: usize, line: &dyn Fn(usize) -> Line<'a>, lo: usize, hi: usize) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    if n == 0 {
        return out;
    }
    for l in lo.saturating_sub(1)..=(hi + 1).min(n - 1) {
        if out.iter().any(|r| r.lines.contains(&l)) {
            continue;
        }
        if let Some(r) = run_of(n, line, l) {
            out.push(r);
        }
    }
    out.sort_by_key(|r| r.lines[0]);
    out
}

/// What the lists round an edit were like before it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Before {
    /// There was a run, and every one was in order.
    pub in_order: bool,
    /// The first number of the first run that began on line `from` or below: the number a list
    /// starts at when the edit took or replaced its first item.
    pub first_after: Option<u64>,
}

/// The lists round lines `lo..=hi` before an edit there; `from` is the first line wholly after the
/// edit's start.
pub fn before<'a>(n: usize, line: &dyn Fn(usize) -> Line<'a>, lo: usize, hi: usize, from: usize) -> Before {
    let runs = runs_near(n, line, lo, hi);
    Before {
        in_order: !runs.is_empty() && runs.iter().all(Run::in_order),
        first_after: runs.iter().find(|r| r.lines[0] >= from).map(|r| r.numbers[0]),
    }
}

/// The digits to write after an edit so the runs round lines `lo..=hi` count on: (line, the
/// digits' bytes in it, the new digits). A run that begins above the edit keeps its first number.
pub fn plan<'a>(n: usize, line: &dyn Fn(usize) -> Line<'a>, lo: usize, hi: usize, from: usize, was: &Before) -> Vec<(usize, Range<usize>, String)> {
    let mut out = Vec::new();
    if !was.in_order {
        return out;
    }
    for run in runs_near(n, line, lo, hi) {
        let start = match was.first_after {
            Some(first) if run.lines[0] >= from => first,
            _ => run.numbers[0],
        };
        for (i, (&l, &num)) in run.lines.iter().zip(&run.numbers).enumerate() {
            let want = start + i as u64;
            if want != num {
                if let Some(m) = marker(line(l).text) {
                    out.push((l, m.digits, want.to_string()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{before, marker, plan, runs_near, Line};

    fn lines(text: &str) -> Vec<Line<'_>> {
        text.split('\n')
            .map(|t| Line { text: t.strip_prefix('~').unwrap_or(t), listed: marker(t.trim_start_matches('~')).is_some(), ghost: t.starts_with('~') })
            .collect()
    }

    /// The text after renumbering `after` (lines `lo..=hi` edited, `from` the first line after the
    /// edit's start) given `was` before (lines `blo..=bhi`, `bfrom`). `~` starts a cut line.
    fn renumber(was: &str, (blo, bhi, bfrom): (usize, usize, usize), after: &str, (lo, hi, from): (usize, usize, usize)) -> String {
        let old = lines(was);
        let b = before(old.len(), &|l| old[l], blo, bhi, bfrom);
        let new = lines(after);
        let mut out: Vec<String> = after.split('\n').map(str::to_string).collect();
        for (l, r, digits) in plan(new.len(), &|l| new[l], lo, hi, from, &b) {
            let off = out[l].len() - new[l].text.len();
            out[l].replace_range(r.start + off..r.end + off, &digits);
        }
        out.join("\n")
    }

    #[test]
    fn markers_as_the_page_styles_them() {
        assert_eq!(marker("12. a").map(|m| (m.number, m.digits, m.delim)), Some((12, 0..2, b'.')));
        assert_eq!(marker("\t3) a").map(|m| (m.indent, m.digits)), Some((4, 1..2)));
        assert!(marker("3.").is_none() && marker("3.a").is_none() && marker("1234567890. a").is_none() && marker("- a").is_none());
    }

    #[test]
    fn return_in_the_middle_counts_on() {
        let was = "1. a\n2. b\n3. c";
        assert_eq!(renumber(was, (1, 1, 2), "1. a\n2. b\n3. \n3. c", (2, 3, 3)), "1. a\n2. b\n3. \n4. c");
    }

    #[test]
    fn a_deleted_item_closes_the_gap() {
        let was = "1. a\n2. b\n3. c\n4. d";
        assert_eq!(renumber(was, (1, 2, 1), "1. a\n3. c\n4. d", (1, 1, 1)), "1. a\n2. c\n3. d");
    }

    #[test]
    fn the_first_item_deleted_keeps_the_starting_number() {
        assert_eq!(renumber("1. a\n2. b\n3. c", (0, 1, 0), "2. b\n3. c", (0, 0, 0)), "1. b\n2. c");
        assert_eq!(renumber("5. a\n6. b", (0, 1, 0), "6. b", (0, 0, 0)), "5. b");
    }

    #[test]
    fn a_list_started_above_the_edit_keeps_its_number() {
        assert_eq!(renumber("7. a\n8. b", (1, 1, 2), "7. a\n8. b\n8. x", (1, 2, 2)), "7. a\n8. b\n9. x");
    }

    #[test]
    fn deliberate_numbering_is_left_alone() {
        assert_eq!(renumber("1. a\n1. b\n1. c", (1, 2, 1), "1. a\n1. c", (1, 1, 1)), "1. a\n1. c", "all ones");
        assert_eq!(renumber("1. a\n2. b\n5. c\n6. d", (1, 2, 1), "1. a\n5. c\n6. d", (1, 1, 1)), "1. a\n5. c\n6. d");
        assert_eq!(renumber("No list.", (0, 0, 0), "1. a\n1. b", (0, 1, 0)), "1. a\n1. b", "a pasted list");
    }

    #[test]
    fn nested_lists_count_by_themselves() {
        let was = "1. a\n   1. x\n   2. y\n2. b\n3. c";
        let after = "1. a\n   1. x\n   2. y\n   2. z\n2. b\n3. c";
        assert_eq!(renumber(was, (2, 2, 3), after, (2, 3, 3)), "1. a\n   1. x\n   2. y\n   3. z\n2. b\n3. c");
        let after = "1. a\n   1. x\n   2. y\n3. c";
        assert_eq!(renumber(was, (2, 3, 3), after, (2, 3, 3)), "1. a\n   1. x\n   2. y\n2. c", "the outer list through the inner");
    }

    #[test]
    fn a_blank_line_or_a_cut_line_does_not_end_the_list() {
        assert_eq!(renumber("1. a\n\n2. b\n\n3. c", (2, 3, 2), "1. a\n\n3. c", (2, 2, 2)), "1. a\n\n2. c");
        assert_eq!(renumber("1. a\n2. b\n3. c", (1, 1, 1), "1. a\n~2. b\n3. c", (1, 1, 1)), "1. a\n~2. b\n2. c");
        assert_eq!(renumber("1. a\n~2. b\n2. c", (1, 1, 1), "1. a\n2. b\n2. c", (1, 1, 1)), "1. a\n2. b\n3. c", "put back");
    }

    #[test]
    fn a_paragraph_or_another_marker_ends_the_list() {
        let was = "1. a\n2. b\nWords.\n1. x\n2. y";
        assert_eq!(renumber(was, (1, 1, 1), "1. a\nWords.\n1. x\n2. y", (0, 1, 1)), "1. a\nWords.\n1. x\n2. y");
        assert_eq!(renumber("1. a\n2. b\n3) c", (1, 1, 1), "1. a\n3) c", (1, 1, 1)), "1. a\n3) c");
        assert_eq!(runs_near(2, &|l| lines("1. a\n- b")[l], 0, 1).len(), 1);
    }

    #[test]
    fn joined_lists_count_as_one() {
        let was = "1. a\n2. b\nWords.\n1. x\n2. y";
        assert_eq!(renumber(was, (1, 3, 2), "1. a\n2. b\n1. x\n2. y", (1, 2, 2)), "1. a\n2. b\n3. x\n4. y");
    }

    #[test]
    fn nine_becomes_ten() {
        let was = (1..=9).map(|i| format!("{i}. w")).collect::<Vec<_>>().join("\n");
        let after = was.replacen("2. w", "2. w\n2. new", 1);
        let want = (1..=10).map(|i| format!("{i}. {}", if i == 3 { "new" } else { "w" })).collect::<Vec<_>>().join("\n");
        assert_eq!(renumber(&was, (1, 1, 2), &after, (1, 2, 2)), want);
    }
}
