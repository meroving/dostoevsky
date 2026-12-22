//! Spacing and punctuation Review finds without a model (dsky-55uo.3; mockup
//! `internal/mockups/tidy-edits.html`): a space before , . ; : ! ?, no space after a comma, two
//! spaces between words, each with its fix; and in English the comma splice, two sentences joined
//! by a comma, marked with no fix. Tintero's exceptions are the spec for what isn't flagged: two
//! spaces after a full stop, a hand indent, French spacing, digits (3,5 and 1,000), a dot that
//! starts a token (.deb), code and addresses.

use std::ops::Range;

use crate::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    /// A space before this mark.
    Before(char),
    AfterComma,
    Double,
}

/// One finding, in chars of the text given: the words round the spot and what they become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: Range<usize>,
    pub fix: String,
    pub kind: Spacing,
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '’' | '-')
}

/// Code spans and addresses on a line, as char ranges in it.
pub(crate) fn skipped(line: &[char]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    for (i, &c) in line.iter().enumerate() {
        if c == '`' {
            match open.take() {
                Some(s) => out.push(s..i + 1),
                None => open = Some(i),
            }
        }
    }
    if let Some(s) = open {
        out.push(s..line.len());
    }
    // Tokens with :// or @ or starting www.
    let mut i = 0;
    while i < line.len() {
        if line[i].is_whitespace() {
            i += 1;
            continue;
        }
        let s = i;
        while i < line.len() && !line[i].is_whitespace() {
            i += 1;
        }
        let t: String = line[s..i].iter().collect();
        if t.contains("://") || t.starts_with("www.") || t.contains('@') {
            out.push(s..i);
        }
    }
    out
}

/// The word that ends at `end` (exclusive), back to its start.
fn word_back(line: &[char], end: usize) -> usize {
    let mut s = end;
    while s > 0 && word_char(line[s - 1]) {
        s -= 1;
    }
    s
}

fn word_fwd(line: &[char], start: usize) -> usize {
    let mut e = start;
    while e < line.len() && word_char(line[e]) {
        e += 1;
    }
    e
}

/// The spacing findings in `text` (fenced blocks left out), in order.
pub fn spacing(text: &str, lang: Lang) -> Vec<Found> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut fenced = false;
    for raw in text.split('\n') {
        let line: Vec<char> = raw.chars().collect();
        let n = line.len();
        let t = raw.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            at += n + 1;
            continue;
        }
        if !fenced && !t.starts_with("    ") && !raw.starts_with('\t') {
            line_spacing(&line, at, lang, &mut out);
        }
        at += n + 1;
    }
    out
}

fn line_spacing(line: &[char], at: usize, lang: Lang, out: &mut Vec<Found>) {
    let skip = skipped(line);
    let off = |i: usize| skip.iter().any(|r| r.contains(&i));
    // The hand indent: spaces at a line's start are left alone.
    let mut i = line.iter().take_while(|c| c.is_whitespace()).count();
    let mut last_end = 0usize;
    while i < line.len() {
        let c = line[i];
        if c == ' ' && !off(i) {
            let s = i;
            let mut e = i;
            while e < line.len() && line[e] == ' ' {
                e += 1;
            }
            let (l, r) = (line[s - 1], line.get(e).copied());
            let before_mark = r.filter(|&p| {
                let next = line.get(e + 1).copied();
                let ends = next.is_none_or(|n| n.is_whitespace() || "\"'”’»)]".contains(n));
                match p {
                    ',' | '.' => ends && !(p == '.' && next == Some('.')),
                    ';' | ':' | '!' | '?' => ends && lang != Lang::Fr,
                    _ => false,
                }
            });
            if let Some(p) = before_mark.filter(|_| word_char(l)) {
                let ws = word_back(line, s);
                if ws >= last_end {
                    let word: String = line[ws..s].iter().collect();
                    out.push(Found { range: at + ws..at + e + 1, fix: format!("{word}{p}"), kind: Spacing::Before(p) });
                    last_end = e + 1;
                }
            } else if e - s >= 2 && word_char(l) && r.is_some_and(word_char) && !off(e) {
                // Two spaces after a full stop are a habit, not a mistake: only between words.
                let (ws, we) = (word_back(line, s), word_fwd(line, e));
                if ws >= last_end {
                    let (a, b): (String, String) = (line[ws..s].iter().collect(), line[e..we].iter().collect());
                    out.push(Found { range: at + ws..at + we, fix: format!("{a} {b}"), kind: Spacing::Double });
                    last_end = we;
                }
            }
            i = e;
            continue;
        }
        if c == ',' && !off(i) && i > 0 && i + 1 < line.len() {
            let (l, r) = (line[i - 1], line[i + 1]);
            if l.is_alphabetic() && r.is_alphabetic() {
                let (ws, we) = (word_back(line, i), word_fwd(line, i + 1));
                if ws >= last_end {
                    let (a, b): (String, String) = (line[ws..i].iter().collect(), line[i + 1..we].iter().collect());
                    out.push(Found { range: at + ws..at + we, fix: format!("{a}, {b}"), kind: Spacing::AfterComma });
                    last_end = we;
                }
            }
        }
        i += 1;
    }
}

const SUBJECTS: &[&str] = &["i", "you", "he", "she", "it", "we", "they", "there", "this", "that"];
/// Contractions that are a subject and its verb at once.
const SUBJECT_VERBS: &[&str] = &["i'm", "i've", "i'll", "i'd", "you're", "you've", "you'll", "he's", "he'd", "he'll", "she's", "she'd", "she'll", "it's", "we're", "we've", "we'll", "we'd", "they're", "they've", "they'll", "they'd", "there's", "that's"];
const VERBS: &[&str] = &[
    "am", "is", "are", "was", "were", "be", "been", "has", "have", "had", "do", "does", "did", "will", "would", "can", "could", "shall", "should", "may", "might", "must",
    "went", "said", "came", "saw", "knew", "thought", "felt", "took", "made", "got", "gave", "told", "left", "found", "kept", "ran", "sat", "stood", "heard", "began",
    "go", "say", "come", "see", "know", "think", "feel", "take", "make", "get", "give", "tell", "want", "need", "like", "love", "seem", "seems", "looks", "wants", "needs",
];
/// Verbs that make `, she said.` a speech tag rather than a second sentence.
const SAYING: &[&str] = &["said", "says", "asked", "asks", "replied", "answered", "whispered", "shouted", "cried", "added", "thought", "thinks", "wrote", "told", "muttered", "called", "laughed", "sighed", "explained", "insisted", "admitted", "agreed"];

/// Words that open a clause leaning on another one, or a phrase with no verb of its own.
const LEANING: &[&str] = &[
    "if", "when", "whenever", "while", "although", "though", "because", "since", "after", "before", "unless", "until", "as", "once", "whether", "where",
    "in", "on", "at", "by", "for", "with", "without", "during", "from", "to", "of", "into", "over", "under", "between", "through", "yes", "no", "oh", "well", "however", "still",
];

fn words_of(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).filter(|w| !w.is_empty()).map(|w| w.to_lowercase().replace('’', "'")).collect()
}

fn has_verb(words: &[String]) -> bool {
    words.iter().any(|w| VERBS.contains(&w.as_str()) || SUBJECT_VERBS.contains(&w.as_str()) || (w.len() > 4 && w.ends_with("ed")))
}

/// Whether an English `sentence` joins two whole sentences with a comma: a clause of three words
/// or more with a verb that doesn't lean on another, then a comma, then a subject and its verb
/// (It was late, we went home). Dialogue (“Yes,” he said), and clauses after and, but, so, are not.
pub fn comma_splice(sentence: &str, lang: Lang) -> bool {
    if lang != Lang::En || sentence.contains(['"', '“', '”', '«', '»']) {
        return false;
    }
    let parts: Vec<&str> = sentence.split(", ").collect();
    for k in 1..parts.len() {
        let left = words_of(parts[k - 1]);
        let right = words_of(parts[k]);
        let (Some(l0), Some(r0)) = (left.first(), right.first()) else { continue };
        if left.len() < 3 || LEANING.contains(&l0.as_str()) || l0.ends_with("ing") || !has_verb(&left) {
            continue;
        }
        if k > 1 {
            // Only the first comma: a list's later ones are no evidence.
            break;
        }
        let r1 = right.get(1).map(String::as_str).unwrap_or("");
        let subject_verb = SUBJECT_VERBS.contains(&r0.as_str()) || (SUBJECTS.contains(&r0.as_str()) && (VERBS.contains(&r1) || (r1.len() > 4 && r1.ends_with("ed"))));
        let tag = SAYING.contains(&r1);
        if subject_verb && right.len() >= 2 && !tag {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(text: &str, lang: Lang) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        for f in spacing(text, lang).into_iter().rev() {
            chars.splice(f.range, f.fix.chars());
        }
        chars.into_iter().collect()
    }

    #[test]
    fn spacing_fixes() {
        assert_eq!(fixed("It was the end , she said.", Lang::En), "It was the end, she said.");
        assert_eq!(fixed("Rain,wind and dark came at  last, then night .", Lang::En), "Rain, wind and dark came at last, then night.");
        assert_eq!(fixed("Why ? Because !", Lang::En), "Why? Because!");
        let kinds: Vec<Spacing> = spacing("the end , rain,wind at  last", Lang::En).into_iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [Spacing::Before(','), Spacing::AfterComma, Spacing::Double]);
    }

    #[test]
    fn not_flagged() {
        for text in [
            "The end.  Then more.",
            "    indented by hand",
            "  A hand indent.",
            "Install the .deb file.",
            "It costs 3,5 or 1,000 euros.",
            "Wait ... what?",
            "Run `a  b , c` here.",
            "See https://example.com/a,b or me@x.com now.",
            "```\ncode  here ,\n```",
            "¿Qué? ¡Hola!",
        ] {
            assert_eq!(spacing(text, Lang::En), Vec::new(), "{text}");
        }
        assert_eq!(spacing("Quoi ? Mais oui !", Lang::Fr), Vec::new(), "French spaces before ? and !");
        assert_eq!(fixed("Quoi , donc", Lang::Fr), "Quoi, donc", "but not before a comma");
    }

    #[test]
    fn comma_splices() {
        assert!(comma_splice("It was late, we went home.", Lang::En));
        assert!(comma_splice("The house was empty, it had been for years.", Lang::En));
        for s in [
            "“Yes,” he said, and left.",
            "When it was late, we went home.",
            "After dinner at home, we went out.",
            "It was late, and we went home.",
            "Walking home at night, she saw it.",
            "Apples, pears, plums.",
            "Yesterday, we went home.",
            "It was late, so we went home.",
            "It was the end, she said.",
            "It was late, he said quietly to her.",
        ] {
            assert!(!comma_splice(s, Lang::En), "{s}");
        }
        assert!(!comma_splice("Было поздно, мы пошли домой.", Lang::Ru), "English only");
    }
}
