//! English-language helpers: word characters and word counts.

use std::ops::Range;

pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '’' | '-')
}

/// The whole task marker after any indentation, including its trailing space when the line has one.
/// A line that ends on the bracket (`- [ ]`, as an editor that trims the line will write) is a task too.
pub fn task_marker(line: &str) -> Option<Range<usize>> {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    let b = rest.as_bytes();
    let list = match b {
        [b'-' | b'*' | b'+', b' ', ..] => 2,
        _ => {
            let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
            if digits == 0 || digits > 9 || !matches!(b.get(digits), Some(b'.' | b')')) || b.get(digits + 1) != Some(&b' ') {
                return None;
            }
            digits + 2
        }
    };
    let tail = b.get(list..)?;
    if tail.len() < 3 || tail[0] != b'[' || !matches!(tail[1], b' ' | b'x' | b'X') || tail[2] != b']' {
        return None;
    }
    // The space belongs to the marker. Anything else after the bracket is words, so `- [ ]word` is a note.
    let end = if tail.get(3) == Some(&b' ') {
        list + 4
    } else if tail.len() == 3 {
        list + 3
    } else {
        return None;
    };
    Some(indent..indent + end)
}

pub fn task_done(line: &str) -> Option<bool> {
    let marker = task_marker(line)?;
    let brackets = marker.start + line[marker.clone()].find('[')?;
    Some(line.as_bytes().get(brackets + 1).is_some_and(|c| matches!(c, b'x' | b'X')))
}

/// Lines that are still to do. A done task and a note are not.
pub fn open_task_count(s: &str) -> usize {
    s.lines().filter(|line| task_done(line) == Some(false)).count()
}

pub fn word_count(s: &str) -> usize {
    s.lines().map(|line| {
        let text = task_marker(line).map_or(line, |m| &line[m.end..]);
        count_text(text)
    }).sum()
}

fn count_text(s: &str) -> usize {
    let mut count = 0;
    let mut in_word = false;
    let mut has_alnum = false;
    for c in s.chars() {
        if is_word_char(c) {
            in_word = true;
            has_alnum |= c.is_alphanumeric();
        } else {
            if in_word && has_alnum {
                count += 1;
            }
            in_word = false;
            has_alnum = false;
        }
    }
    if in_word && has_alnum {
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{open_task_count, task_done, task_marker, word_count};

    #[test]
    fn counting() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("Most of the friction"), 4);
        assert_eq!(word_count("can’t stop — won't stop"), 4);
        assert_eq!(word_count("well-known  - fact\n\nnext"), 3);
    }

    #[test]
    fn task_markers_are_not_words() {
        assert_eq!(word_count("- [ ] Buy ink\n- [x] Answer M.\n2. [X] Call home\n  * [ ] Water\n+ [ ] Write"), 8);
        assert_eq!(word_count("[x] not a task"), 4);
        assert_eq!(task_done("- [ ] Buy"), Some(false));
        assert_eq!(task_done("2. [X] Buy"), Some(true));
        assert_eq!(task_marker("plain [ ] text"), None);
        assert_eq!(task_marker("- [ ]"), Some(0..5));
        assert_eq!(task_marker("- [x]"), Some(0..5));
        assert_eq!(task_marker("1. [ ]"), Some(0..6));
        assert_eq!(task_marker("- [ ]word"), None);
        assert_eq!(word_count("- [ ]\n- [x]\n"), 0);
        assert_eq!(open_task_count("- [ ]\n- [x]\n- note\n"), 1);
        assert_eq!(open_task_count("- [ ] Buy\n- [x] Answer\n- note\n2. [ ] Call"), 2);
    }
}
