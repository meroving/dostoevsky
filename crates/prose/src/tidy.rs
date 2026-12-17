//! Tidying the spot an edit left (dsky-l4t.2; mockup `internal/mockups/tidy-edits.html`): after
//! deleting a selection or a word, and around pasted text. No doubled space, none before a full
//! stop or a comma, none at a line's edge; a space where several pasted words would run into a
//! word; and, when asked, a capital where the edit made a sentence start. Pure: the page passes
//! the line around the spot and applies what comes back as an undo step of its own.

use std::ops::Range;

use crate::typing::starts_sentence;
use crate::Lang;

/// One change, in the page's chars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub range: Range<usize>,
    pub text: String,
}

/// Punctuation no space goes before. French spaces before ; : ! ? and inside « », so those stay.
fn closes(c: char, lang: Lang) -> bool {
    match c {
        ';' | ':' | '!' | '?' | '»' => lang != Lang::Fr,
        '.' | ',' | ')' | ']' | '}' | '”' | '…' => true,
        _ => false,
    }
}

/// Punctuation that hangs on the word after it.
fn opens(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '“' | '„' | '«' | '‘')
}

/// A no-break space French puts before ; : ! ? and inside « ».
fn hard_space(c: char) -> bool {
    matches!(c, '\u{a0}' | '\u{202f}')
}

fn last(s: &str) -> Option<char> {
    s.chars().next_back()
}

fn first(s: &str) -> Option<char> {
    s.chars().next()
}

/// The capital for a lowercase letter, if it is one char.
fn upper(c: char) -> Option<char> {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(u), None) if c.is_lowercase() => Some(u),
        _ => None,
    }
}

/// After a deletion that left the spot `at`, with `before` the line up to it and `after` the
/// line from it. Rightmost first, so applying them in order needs no offsets moved.
pub fn after_delete(before: &str, after: &str, at: usize, lang: Lang, caps: bool) -> Vec<Fix> {
    let a: Vec<char> = after.chars().collect();
    let ls = usize::from(last(before) == Some(' '));
    let head = &before[..before.len() - ls];
    let l = last(head);
    // A list item taken out of the middle: `one, |, three` loses the second comma.
    let j = usize::from(ls == 1 && matches!(l, Some(',' | ';')) && a.first() == l.as_ref());
    let rs = usize::from(a.get(j) == Some(&' '));
    let r = a.get(j + rs).copied();
    let mut out = Vec::new();
    let bare = l.is_none() || r.is_none() || r.is_some_and(|c| hard_space(c) || closes(c, lang)) || l.is_some_and(opens);
    let space = if ls + rs == 0 || bare { "" } else { " " };
    let letter = at + j + rs;
    if caps {
        if let Some(u) = r.and_then(upper) {
            let h = format!("{head}{space}");
            if starts_sentence(&h, lang) && (h.trim().is_empty() || last(&h).is_some_and(char::is_whitespace)) {
                out.push(Fix { range: letter..letter + 1, text: u.to_string() });
            }
        }
    }
    let region = at - ls..at + j + rs;
    let unchanged = region.len() == space.len() && j == 0;
    if !unchanged {
        out.push(Fix { range: region, text: space.into() });
    }
    out
}

/// After `pasted` went in at `at`, between `before` and `after` (the rest of its first and last
/// lines). Rightmost first.
pub fn after_paste(before: &str, pasted: &str, after: &str, at: usize, lang: Lang, caps: bool) -> Vec<Fix> {
    let n = pasted.chars().count();
    if n == 0 {
        return Vec::new();
    }
    let end = at + n;
    // One word may be a word's ending, so only several words get a space.
    let words = pasted.trim().contains(char::is_whitespace);
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = Vec::new();
    let (pf, pl) = (first(pasted), last(pasted));
    if words && word(pl) && word(first(after)) {
        out.push(Fix { range: end..end, text: " ".into() });
    } else if pl == Some(' ') && n > 1 && first(after).is_none_or(|c| c == ' ' || closes(c, lang)) {
        out.push(Fix { range: end - 1..end, text: String::new() });
    }
    let lead = pasted.chars().take_while(|c| *c == ' ').count();
    if caps {
        if let Some(u) = pasted.chars().nth(lead).and_then(upper) {
            let head = format!("{before}{}", &pasted[..lead]);
            if starts_sentence(&head, lang) && (before.is_empty() || last(&head).is_some_and(char::is_whitespace)) {
                out.push(Fix { range: at + lead..at + lead + 1, text: u.to_string() });
            }
        }
    }
    if words && word(last(before)) && word(pf) {
        out.push(Fix { range: at..at, text: " ".into() });
    } else if pf == Some(' ') && n > 1 && last(before).is_none_or(|c| c == ' ' || opens(c)) {
        out.push(Fix { range: at..at + 1, text: String::new() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, fixes: &[Fix]) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        for f in fixes {
            chars.splice(f.range.clone(), f.text.chars());
        }
        chars.into_iter().collect()
    }

    /// Deletes `[…]` from `line` and tidies.
    fn deleted(line: &str, lang: Lang) -> String {
        let a = line.find('[').unwrap();
        let b = line.find(']').unwrap();
        let text = format!("{}{}", &line[..a], &line[b + 1..]);
        let at = line[..a].chars().count();
        let fixes = after_delete(&line[..a], &line[b + 1..], at, lang, true);
        apply(&text, &fixes)
    }

    /// Pastes `p` at `|` in `line` and tidies.
    fn pasted(line: &str, p: &str, lang: Lang) -> String {
        let a = line.find('|').unwrap();
        let (before, after) = (&line[..a], &line[a + 1..]);
        let text = format!("{before}{p}{after}");
        let fixes = after_paste(before, p, after, before.chars().count(), lang, true);
        apply(&text, &fixes)
    }

    #[test]
    fn spaces_after_a_deletion() {
        assert_eq!(deleted("It was a [very] nice day.", Lang::En), "It was a nice day.");
        assert_eq!(deleted("The rain stopped [at last].", Lang::En), "The rain stopped.");
        assert_eq!(deleted("one, [two], three", Lang::En), "one, three");
        assert_eq!(deleted("[First] words here", Lang::En), "Words here");
        assert_eq!(deleted("It ends [here]", Lang::En), "It ends");
        assert_eq!(deleted("a ([very] long) day", Lang::En), "a (long) day");
        assert_eq!(deleted("a word[]here", Lang::En), "a wordhere", "nothing to tidy");
    }

    #[test]
    fn french_keeps_its_spaces() {
        assert_eq!(deleted("Quoi [donc]\u{a0}?", Lang::Fr), "Quoi\u{a0}?");
        assert_eq!(deleted("Quoi [donc] ?", Lang::Fr), "Quoi ?", "a plain space before ? is French too");
        assert_eq!(deleted("What [then] ?", Lang::En), "What?");
    }

    #[test]
    fn capitals_after_a_deletion() {
        assert_eq!(deleted("[Well, ]the rain stopped.", Lang::En), "The rain stopped.");
        assert_eq!(deleted("It rained. [And so ]the end came.", Lang::En), "It rained. The end came.");
        assert_eq!(deleted("It was [very] nice.", Lang::En), "It was nice.");
        assert_eq!(deleted("Mr. [John ]smith came.", Lang::En), "Mr. smith came.", "not after an abbreviation");
        let text = "[Well, ]the end";
        let fixes = after_delete("", "the end", 0, Lang::En, false);
        assert!(fixes.is_empty(), "{text}: no capital with Fix capitals off");
    }

    #[test]
    fn pasting_words() {
        assert_eq!(pasted("She opened the |window.", "old wooden", Lang::En), "She opened the old wooden window.");
        assert_eq!(pasted("She opened the|window.", "old wooden", Lang::En), "She opened the old wooden window.");
        assert_eq!(pasted("sun|rise", "day", Lang::En), "sundayrise", "one word may be an ending");
        assert_eq!(pasted("the end |, she", "now ", Lang::En), "the end now, she");
        assert_eq!(pasted("a |day", " long ", Lang::En), "a long day");
        assert_eq!(pasted("It rained. |", "and then it stopped.", Lang::En), "It rained. And then it stopped.");
        assert_eq!(pasted("|", "hello there", Lang::En), "Hello there");
        assert_eq!(pasted("It was |", "the end", Lang::En), "It was the end");
    }

    #[test]
    fn never_lowers_a_capital() {
        assert_eq!(pasted("Then |came", "Anna Karenina", Lang::En), "Then Anna Karenina came");
        assert_eq!(deleted("It was [the] Anna.", Lang::En), "It was Anna.");
    }
}
