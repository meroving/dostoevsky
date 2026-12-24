//! Inkpad's noisy-channel autocorrect, ported from `internal/spell`: a weighted
//! Damerau–Levenshtein distance with keyboard neighbours and sound-alike rules, ranked by word
//! frequency and by how well the word follows the one before it. Pure: the page asks about the
//! word a key just ended; `inkpad.rs` holds the dictionary.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::predict::Model;

struct Entry {
    word: String,
    lower: String,
    chars: Vec<char>,
    logf: f64,
    mask: u32,
}

/// The dictionary: `word<TAB>frequency` lines, plus a few words that must never be "corrected".
pub struct Checker {
    list: Vec<Entry>,
    by_lower: HashMap<String, usize>,
}

/// Fixes that edit distance cannot get right (contractions, "I", days of the week).
const FIXED: &[(&str, &str)] = &[
    ("i", "I"),
    ("im", "I'm"),
    ("ive", "I've"),
    ("dont", "don't"),
    ("doesnt", "doesn't"),
    ("didnt", "didn't"),
    ("isnt", "isn't"),
    ("arent", "aren't"),
    ("wasnt", "wasn't"),
    ("werent", "weren't"),
    ("couldnt", "couldn't"),
    ("shouldnt", "shouldn't"),
    ("wouldnt", "wouldn't"),
    ("havent", "haven't"),
    ("hasnt", "hasn't"),
    ("youre", "you're"),
    ("theyre", "they're"),
    ("thats", "that's"),
    ("whats", "what's"),
    ("teh", "the"),
    ("adn", "and"),
    ("recieve", "receive"),
    ("alot", "a lot"),
    ("thier", "their"),
    ("monday", "Monday"),
    ("tuesday", "Tuesday"),
    ("wednesday", "Wednesday"),
    ("thursday", "Thursday"),
    ("friday", "Friday"),
    ("saturday", "Saturday"),
    ("sunday", "Sunday"),
];

/// Words that are never corrected (names of tools, Nigerian English, abbreviations).
const EXTRA: &str = "ok www golang wifi api apis app apps ai url ui ux seo cli sdk json html css http https \
    github repo repos frontend backend signup login logout onboarding async config dev devs \
    abeg wahala una dey wetin sef oga omo naija";

/// Sound-alike rewrites: what was typed, what was meant, and what the rewrite costs.
const PHONETIC: &[(&str, &str, f64)] =
    &[("f", "ph", 0.5), ("fh", "ph", 0.5), ("ph", "f", 0.6), ("k", "ck", 0.6), ("k", "c", 0.7), ("shun", "tion", 0.8), ("ite", "ight", 0.7)];

impl Checker {
    pub fn new(words: &str) -> Checker {
        let mut c = Checker { list: Vec::new(), by_lower: HashMap::new() };
        for line in words.lines() {
            let Some((w, n)) = line.split_once('\t') else { continue };
            let f: f64 = n.parse().unwrap_or(0.0);
            c.add(w, (f + 1.0).log10());
        }
        for w in EXTRA.split_whitespace() {
            if !c.by_lower.contains_key(w) {
                c.add(w, 5.0);
            }
        }
        c
    }

    fn add(&mut self, w: &str, logf: f64) {
        let lower = w.to_lowercase();
        let chars: Vec<char> = lower.chars().collect();
        let mask = letter_mask(&chars);
        self.by_lower.insert(lower.clone(), self.list.len());
        self.list.push(Entry { word: w.to_string(), lower, chars, logf, mask });
    }

    /// Whether the word, as typed, is acceptably spelled.
    pub fn known(&self, w: &str) -> bool {
        let l = w.to_lowercase();
        let Some(&i) = self.by_lower.get(&l) else { return false };
        let e = &self.list[i];
        if e.word == l || w != l {
            return true; // an ordinary word, or the writer capitalised it
        }
        // The lower-case spelling of a proper noun: only the well-known ones (google, nigeria).
        e.chars.len() >= 4 && e.logf >= 6.5
    }

    /// The replacement for a word that has just ended, if it needs one. `prev` is the word before
    /// it and `sentence_start` tells whether it opens a sentence.
    pub fn correct(&self, word: &str, prev: &str, sentence_start: bool, model: &Model) -> Option<String> {
        let r: Vec<char> = word.chars().collect();
        if r.is_empty() {
            return None;
        }
        let mut upper = 0;
        for &x in &r {
            if x.is_uppercase() {
                upper += 1;
            } else if (!x.is_alphabetic() && x != '\'') || (x != '\'' && (x as u32) > 0xFF) {
                return None;
            }
        }
        let lower = word.to_lowercase();
        // ALLCAPS and camelCase are deliberate.
        if upper > 1 || (upper == 1 && !r[0].is_uppercase()) {
            return None;
        }
        if let Some((_, f)) = FIXED.iter().find(|(k, _)| *k == lower) {
            let out = match_case(word, f);
            return (out != word).then_some(out);
        }
        if r.len() < 2 || self.known(word) {
            return None;
        }
        if upper == 1 && !sentence_start {
            return None; // most likely a name
        }
        if r.iter().any(|&x| x as u32 > 127) {
            return None; // accented words are left alone
        }
        if lower.ends_with("'s") && self.known(&word[..word.len() - 2]) {
            return None;
        }
        let best = self.rank(word, prev, model).into_iter().next()?;
        Some(match_case(word, &best.word))
    }

    fn rank(&self, word: &str, prev: &str, model: &Model) -> Vec<Scored> {
        let typed: Vec<char> = word.to_lowercase().chars().collect();
        if typed.len() < 2 || typed.len() > 30 {
            return Vec::new();
        }
        let tm = letter_mask(&typed);
        let lim = limit(typed.len());
        let prev_l = prev.to_lowercase();
        let mut out = Vec::new();
        for e in &self.list {
            let d = e.chars.len() as isize - typed.len() as isize;
            if !(-2..=2).contains(&d) || (tm ^ e.mask).count_ones() > 5 || e.chars == typed {
                continue;
            }
            if e.word.ends_with("'s") || e.chars.len() == 1 {
                continue;
            }
            let k = cost(&typed, &e.chars);
            if k > lim {
                continue;
            }
            let mut s = e.logf - 3.0 * k;
            if e.word != e.lower {
                s -= 1.2; // proper nouns are a less likely target
            }
            if !prev.is_empty() {
                s += 2.0 * model.context_score(&prev_l, &e.lower);
            }
            out.push(Scored { word: e.word.clone(), score: s });
        }
        out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.word.cmp(&b.word)));
        out
    }
}

struct Scored {
    word: String,
    score: f64,
}

/// The keyboard's neighbouring letter pairs (rows staggered as on a QWERTY board).
fn adjacent() -> &'static HashSet<(char, char)> {
    static ADJ: OnceLock<HashSet<(char, char)>> = OnceLock::new();
    ADJ.get_or_init(|| {
        let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        let stagger = [0.0, 0.25, 0.75];
        let mut pos: Vec<(char, f64, f64)> = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, r) in row.chars().enumerate() {
                pos.push((r, x as f64 + stagger[y], y as f64));
            }
        }
        let mut m = HashSet::new();
        for &(a, px, py) in &pos {
            for &(b, qx, qy) in &pos {
                if a != b && (px - qx).abs() <= 1.05 && (py - qy).abs() <= 1.0 {
                    m.insert((a, b));
                }
            }
        }
        m
    })
}

fn is_vowel(r: char) -> bool {
    "aeiouy".contains(r)
}

fn letter_mask(r: &[char]) -> u32 {
    r.iter().filter(|x| x.is_ascii_lowercase()).fold(0, |m, &x| m | (1 << (x as u8 - b'a')))
}

fn eq_str(a: &[char], s: &str) -> bool {
    a.len() == s.chars().count() && a.iter().copied().eq(s.chars())
}

/// How far a typed word may be from a dictionary word and still be corrected, by its length.
fn limit(n: usize) -> f64 {
    match n {
        0..=2 => 0.8,
        3 => 1.4,
        4..=5 => 1.7,
        _ => 2.2,
    }
}

/// A weighted Damerau–Levenshtein distance from `typed` to `meant`.
fn cost(typed: &[char], meant: &[char]) -> f64 {
    let (n, m) = (typed.len(), meant.len());
    let w = m + 1;
    let at = |i: usize, j: usize| i * w + j;
    let mut d = vec![99.0_f64; (n + 1) * w];
    d[0] = 0.0;
    // A letter of `meant` was left out (j is 1-based).
    let ins = |j: usize| -> f64 {
        if j > 1 && meant[j - 1] == meant[j - 2] {
            0.25
        } else if j == 1 {
            1.35
        } else if j == m && meant[j - 1] == 'e' {
            0.6
        } else if meant[j - 1] == '\'' {
            0.3
        } else if is_vowel(meant[j - 1]) {
            0.85
        } else {
            1.0
        }
    };
    // An extra letter was typed (i is 1-based).
    let del = |i: usize| -> f64 {
        if i > 1 && typed[i - 1] == typed[i - 2] {
            0.6
        } else if i == 1 {
            1.35
        } else {
            1.0
        }
    };
    let adj = adjacent();
    for i in 0..=n {
        for j in 0..=m {
            let mut cur = d[at(i, j)];
            if i > 0 {
                cur = cur.min(d[at(i - 1, j)] + del(i));
            }
            if j > 0 {
                cur = cur.min(d[at(i, j - 1)] + ins(j));
            }
            if i > 0 && j > 0 {
                let (a, b) = (typed[i - 1], meant[j - 1]);
                let mut s = 1.0;
                if a == b {
                    s = 0.0;
                } else if adj.contains(&(a, b)) || (is_vowel(a) && is_vowel(b)) {
                    s = 0.75;
                }
                if i == 1 && j == 1 && s > 0.0 {
                    s += 0.35; // first letters are rarely wrong
                }
                cur = cur.min(d[at(i - 1, j - 1)] + s);
            }
            if i > 1 && j > 1 && typed[i - 1] == meant[j - 2] && typed[i - 2] == meant[j - 1] && typed[i - 1] != typed[i - 2] {
                cur = cur.min(d[at(i - 2, j - 2)] + 0.6);
            }
            for &(pt, pm, pc) in PHONETIC {
                let (a, b) = (pt.len(), pm.len());
                if i >= a && j >= b && eq_str(&typed[i - a..i], pt) && eq_str(&meant[j - b..j], pm) {
                    cur = cur.min(d[at(i - a, j - b)] + pc);
                }
            }
            d[at(i, j)] = cur;
        }
    }
    d[at(n, m)]
}

/// Gives `fix` the capitals of `typed`: all capitals for an ALLCAPS word, a capital first letter
/// for a capitalised one.
fn match_case(typed: &str, fix: &str) -> String {
    if typed.chars().count() > 1 && typed.to_uppercase() == typed {
        return fix.to_uppercase();
    }
    if typed.chars().next().is_some_and(char::is_uppercase) {
        let mut f = fix.chars();
        return match f.next() {
            Some(c) => c.to_uppercase().chain(f).collect(),
            None => String::new(),
        };
    }
    fix.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::predict::Model;

    fn checker() -> (Checker, Model) {
        let words = "phone\t30000\nhello\t60000\nbusiness\t20000\nbecause\t90000\nfriend\t50000\nword\t40000\nthe\t9000000\nmessage\t30000\nreceive\t20000\nfan\t8000\nman\t70000\nhand\t60000\nhas\t90000\nhad\t90000\nthan\t30000\ncan\t80000\nhappy\t20000\nGoogle\t5000\ngoogle\t5000\nNigeria\t3000\nnigeria\t3000\ncolour\t3000\ncolor\t9000\nNASA\t100\n";
        let model = Model::new(words, "", "");
        (Checker::new(words), model)
    }

    #[test]
    fn corrects_typos_with_context() {
        let (c, m) = checker();
        assert_eq!(c.correct("fhon", "my", false, &m).as_deref(), Some("phone"));
        assert_eq!(c.correct("fone", "my", false, &m).as_deref(), Some("phone"));
        assert_eq!(c.correct("becuase", "", false, &m).as_deref(), Some("because"));
        assert_eq!(c.correct("helo", "", true, &m).as_deref(), Some("hello"));
        assert_eq!(c.correct("Helo", "", true, &m).as_deref(), Some("Hello"));
        assert_eq!(c.correct("recieve", "", false, &m).as_deref(), Some("receive"));
        assert_eq!(c.correct("teh", "", false, &m).as_deref(), Some("the"));
        assert_eq!(c.correct("dont", "", false, &m).as_deref(), Some("don't"));
        assert_eq!(c.correct("i", "", false, &m).as_deref(), Some("I"));
    }

    #[test]
    fn leaves_real_words_and_deliberate_forms_alone() {
        let (c, m) = checker();
        for w in ["hello", "phone", "fan", "NASA", "iPhone", "Kehinde", "google", "Nigeria", "colour", "color", "golang", "abeg", "a", "don't", "John's"] {
            assert!(c.correct(w, "the", false, &m).is_none(), "{w} was changed");
        }
    }

    #[test]
    fn ambiguous_typo_offers_the_right_choice_among_alternatives() {
        let (c, m) = checker();
        let got = c.correct("han", "the", false, &m);
        let alts: Vec<String> = c.rank("han", "the", &m).into_iter().map(|s| s.word).collect();
        assert!(got.is_some());
        assert!(alts.iter().any(|a| a == "fan"), "{alts:?}");
    }

    #[test]
    fn known_words_are_known() {
        let (c, _) = checker();
        assert!(c.known("phone"));
        assert!(!c.known("fhon"));
    }
}
