//! One thing written two ways (dsky-down.2), found without lists and without a model: a word
//! written both with ё and with е, quotation marks of two styles at the same level, two dash
//! styles, ... beside …, French's space before ; : ! ? there in one place and missing in
//! another, and a name misspelt once (Raskolnikv among forty Raskolnikovs).
//!
//! A [`Tally`] counts the forms in one text; tallies add up, so a book's chapters make one.
//! [`consistency`] then lists the spots in a range whose form isn't the book's commonest, each
//! with the text it becomes. Code, addresses, fenced blocks and front matter are left out.

use std::ops::Range;

use rustc_hash::FxHashMap;

use crate::punct::skipped;
use crate::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// ещё and еще.
    Yo,
    Quotes,
    Dash,
    Ellipsis,
    /// French's space before ; : ! ?
    FrenchSpace,
    /// A name spelt once a letter off its usual spelling.
    Name,
}

/// One spot whose form isn't the book's commonest, in chars of the text given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub range: Range<usize>,
    /// What the range becomes in the commonest form.
    pub fix: String,
    pub kind: Kind,
    /// This spot's form and the commonest: the words themselves for a word, the marks for marks
    /// (“” and «»), the space for French spacing; for a name, the stems the forms share.
    pub written: String,
    pub usual: String,
    /// How often each is used in the book.
    pub count: usize,
    pub majority: usize,
}

/// How often each form is used, by what it is a form of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    forms: FxHashMap<String, FxHashMap<String, usize>>,
    /// Words five letters or longer by `name_stem`: every use, capitalised, capitalised inside a sentence.
    words: FxHashMap<String, Uses>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Uses {
    all: usize,
    capital: usize,
    capital_inside: usize,
}

impl Tally {
    pub fn of(text: &str, lang: Lang) -> Tally {
        let mut t = Tally::default();
        for spot in scan(text, lang) {
            *t.forms.entry(spot.key).or_default().entry(spot.form).or_default() += 1;
        }
        for w in words(text) {
            let Some(stem) = name_stem(&w.text, lang) else { continue };
            let u = t.words.entry(stem).or_default();
            u.all += 1;
            u.capital += w.capital as usize;
            u.capital_inside += (w.capital && w.inside) as usize;
        }
        t
    }

    pub fn add(&mut self, other: &Tally) {
        for (key, forms) in &other.forms {
            let mine = self.forms.entry(key.clone()).or_default();
            for (form, n) in forms {
                *mine.entry(form.clone()).or_default() += n;
            }
        }
        for (stem, u) in &other.words {
            let mine = self.words.entry(stem.clone()).or_default();
            mine.all += u.all;
            mine.capital += u.capital;
            mine.capital_inside += u.capital_inside;
        }
    }
}

/// The spots in `range` (chars of `text`) whose form isn't the commonest in `book`, which must
/// count `text` itself (`Tally::of(text)` added to the other chapters'), in order.
pub fn consistency(text: &str, lang: Lang, range: Range<usize>, book: &Tally) -> Vec<Finding> {
    let mut out = Vec::new();
    for spot in scan(text, lang) {
        if !range.contains(&spot.range.start) {
            continue;
        }
        let Some(forms) = book.forms.get(&spot.key) else { continue };
        let Some((target, majority)) = commonest(forms, spot.kind, lang) else { continue };
        if target == spot.form {
            continue;
        }
        let count = forms.get(&spot.form).copied().unwrap_or(0);
        // A hyphen for a dash or straight quotes all through is the writer's way, not a slip.
        if !settles_on(spot.kind, &spot.form) && count >= majority {
            continue;
        }
        out.push(Finding { range: spot.range.clone(), fix: spot.shape.render(&target, lang), kind: spot.kind, written: spot.form.clone(), usual: target, count, majority });
    }
    out.extend(names(text, lang, &range, book));
    out.sort_by_key(|f| f.range.start);
    out
}

/// The form spots should take: the commonest of the forms one may settle on, ties going to the
/// language's own. `None` when there is none to settle on.
fn commonest(forms: &FxHashMap<String, usize>, kind: Kind, lang: Lang) -> Option<(String, usize)> {
    let rank = |f: &str| preferred(kind, lang).iter().position(|p| *p == f).map_or(0, |i| 100 - i);
    forms
        .iter()
        .filter(|(f, _)| settles_on(kind, f))
        .max_by_key(|(f, n)| (**n, if kind == Kind::Yo { f.contains('ё') as usize } else { rank(f) }))
        .map(|(f, n)| (f.clone(), *n))
        .filter(|_| forms.len() > 1)
}

/// Straight quotes, a hyphen for a dash and a French mark with no space are never what the
/// others become.
fn settles_on(kind: Kind, form: &str) -> bool {
    match kind {
        Kind::Quotes => form != STRAIGHT,
        Kind::Dash => !matches!(form, " - " | " -- "),
        Kind::FrenchSpace => matches!(form, "\u{a0}" | "\u{202f}"),
        _ => true,
    }
}

/// Tie-breaks, best first.
fn preferred(kind: Kind, lang: Lang) -> &'static [&'static str] {
    match kind {
        Kind::Ellipsis => &["…", "..."],
        Kind::Dash => match lang {
            Lang::En => &["—", " — ", " – "],
            Lang::De => &[" – ", " — ", "—"],
            _ => &[" — ", " – ", "—"],
        },
        Kind::Quotes => match lang {
            Lang::En | Lang::Pt => &[CURLY, GUILLEMETS, LOW],
            Lang::De => &[LOW, REVERSED, CURLY, GUILLEMETS],
            _ => &[GUILLEMETS, LOW, CURLY],
        },
        Kind::FrenchSpace => &["\u{a0}", "\u{202f}"],
        Kind::Yo | Kind::Name => &[],
    }
}

const GUILLEMETS: &str = "«»";
/// German's and Danish's »…«.
const REVERSED: &str = "»«";
const LOW: &str = "„“";
const CURLY: &str = "“”";
const STRAIGHT: &str = "\"\"";

/// One place a form is used.
struct Spot {
    range: Range<usize>,
    kind: Kind,
    /// What it is a form of: the same key across a book is meant to be written one way.
    key: String,
    form: String,
    shape: Shape,
}

/// How a spot is written in another form.
enum Shape {
    /// `before`, the form, `after`.
    Around { before: String, after: String },
    /// A spaced dash's own spaces, kept if it stays spaced.
    Dash(char, char),
    /// A word, with its case kept.
    Word(String),
    /// A quotation's text between its marks.
    Quote(String),
}

impl Shape {
    fn render(&self, form: &str, lang: Lang) -> String {
        match self {
            Shape::Around { before, after } => format!("{before}{form}{after}"),
            Shape::Dash(l, r) if form.starts_with(' ') => format!("{l}{}{r}", form.trim()),
            Shape::Dash(..) => form.to_string(),
            Shape::Word(original) => recase(original, form),
            Shape::Quote(inner) => {
                let mut marks = form.chars();
                let (open, close) = (marks.next().unwrap_or('"'), marks.next().unwrap_or('"'));
                if open == '«' && lang == Lang::Fr {
                    format!("«\u{a0}{inner}\u{a0}»")
                } else {
                    format!("{open}{inner}{close}")
                }
            }
        }
    }
}

/// `form` with the case of `original` letter by letter (they're the same length), or whole.
fn recase(original: &str, form: &str) -> String {
    let o: Vec<char> = original.chars().collect();
    let f: Vec<char> = form.chars().collect();
    if o.len() == f.len() {
        return o.iter().zip(&f).map(|(a, b)| if a.is_uppercase() { b.to_uppercase().next().unwrap_or(*b) } else { *b }).collect();
    }
    if o.iter().all(|c| !c.is_lowercase()) {
        return form.to_uppercase();
    }
    let mut cs = form.chars();
    match cs.next() {
        Some(c) if o.first().is_some_and(|c| c.is_uppercase()) => c.to_uppercase().chain(cs).collect(),
        _ => form.to_string(),
    }
}

/// Words written with е that are other words with ё (все, всё): never one word's two forms.
const YO_HOMOGRAPHS: &[&str] = &[
    "все", "всем", "чем", "небо", "осел", "берет", "мел", "лен", "падеж", "узнаем", "признаем", "передохнем", "совершенный", "совершенная", "совершенное",
    "совершенные", "слезы", "звезды", "сестры", "жены", "села", "весла", "ведра", "озера", "гнезда", "колеса", "щеки", "тема", "елей", "нес", "отек",
];

/// The lines that hold prose, each with where it starts: no fenced blocks, indented code or
/// front matter.
fn prose_lines(text: &str) -> Vec<(usize, Vec<char>)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut fenced = false;
    let mut front = text.starts_with("---\n");
    for (i, raw) in text.split('\n').enumerate() {
        let line: Vec<char> = raw.chars().collect();
        let n = line.len();
        let t = raw.trim_start();
        if front {
            if i > 0 && raw.trim_end() == "---" {
                front = false;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && !raw.starts_with("    ") && !raw.starts_with('\t') {
            out.push((at, line));
        }
        at += n + 1;
    }
    out
}

fn word_char(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '\'' | '’' | '-')
}

/// Every form in `text`, in order.
fn scan(text: &str, lang: Lang) -> Vec<Spot> {
    let mut out = Vec::new();
    let mut carried = Carried::default();
    for (at, line) in prose_lines(text) {
        let skip = skipped(&line);
        let off = |i: usize| skip.iter().any(|r| r.contains(&i));
        yo(&line, at, &off, &mut out);
        marks(&line, at, lang, &off, &mut out);
        quotations(&line, at, &off, &mut carried, &mut out);
    }
    out.sort_by_key(|s| s.range.start);
    out
}

fn yo(line: &[char], at: usize, off: &dyn Fn(usize) -> bool, out: &mut Vec<Spot>) {
    let mut i = 0;
    while i < line.len() {
        if !line[i].is_alphabetic() {
            i += 1;
            continue;
        }
        let s = i;
        while i < line.len() && (line[i].is_alphabetic() || (line[i] == '-' && line.get(i + 1).is_some_and(|c| c.is_alphabetic()))) {
            i += 1;
        }
        if off(s) {
            continue;
        }
        let word: String = line[s..i].iter().collect();
        let lower = word.to_lowercase();
        if !lower.contains(['е', 'ё']) {
            continue;
        }
        let key = lower.replace('ё', "е");
        // все-то is все or всё as much as все is.
        if YO_HOMOGRAPHS.contains(&key.split('-').next().unwrap_or(&key)) {
            continue;
        }
        out.push(Spot { range: at + s..at + i, kind: Kind::Yo, key: format!("yo:{key}"), form: lower, shape: Shape::Word(word) });
    }
}

/// Dashes, ellipses and French spacing.
fn marks(line: &[char], at: usize, lang: Lang, off: &dyn Fn(usize) -> bool, out: &mut Vec<Spot>) {
    let space = |c: char| matches!(c, ' ' | '\u{a0}' | '\u{202f}');
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if off(i) {
            i += 1;
            continue;
        }
        // An ellipsis: … or exactly three dots.
        if c == '…' {
            out.push(around(at + i..at + i + 1, Kind::Ellipsis, "ellipsis", "…", "", ""));
        } else if c == '.' && line.get(i + 1) == Some(&'.') && line.get(i + 2) == Some(&'.') && line.get(i + 3) != Some(&'.') && (i == 0 || line[i - 1] != '.') {
            out.push(around(at + i..at + i + 3, Kind::Ellipsis, "ellipsis", "...", "", ""));
            i += 3;
            continue;
        }
        // A dash between words: spaced, or closed up between letters. Not a line's first (a
        // dialogue dash, a list's marker), not a range of numbers.
        let dash = match c {
            '—' => Some("—"),
            '–' => Some("–"),
            '-' if line.get(i + 1) == Some(&'-') => Some("--"),
            '-' => Some("-"),
            _ => None,
        };
        if let Some(d) = dash {
            let end = i + d.chars().count();
            let (l, r) = (i.checked_sub(1).map(|j| line[j]), line.get(end).copied());
            let lead = line[..i].iter().any(|c| !c.is_whitespace());
            if lead && l.is_some_and(space) && r.is_some_and(space) && i >= 2 && !space(line[i - 2]) {
                // Spaced, it keeps its own spaces (a no-break one before it, say).
                let (l, r) = (l.unwrap_or(' '), r.unwrap_or(' '));
                out.push(Spot { range: at + i - 1..at + end + 1, kind: Kind::Dash, key: "dash".into(), form: format!(" {d} "), shape: Shape::Dash(l, r) });
            } else if d == "—" && l.is_some_and(char::is_alphabetic) && r.is_some_and(char::is_alphabetic) && !(l.is_some_and(char::is_uppercase) && (i < 2 || !line[i - 2].is_alphabetic())) {
                out.push(around(at + i..at + end, Kind::Dash, "dash", "—", "", ""));
            }
            i = end;
            continue;
        }
        // French: a space before ; : ! ? after a word or a closing mark. Not a time (10:30), not
        // a run's later marks (?!), not Markdown's image (![…]).
        if lang == Lang::Fr && matches!(c, ';' | ':' | '!' | '?') && (i == 0 || !matches!(line[i - 1], ';' | ':' | '!' | '?')) {
            let image = c == '!' && line.get(i + 1) == Some(&'[');
            let time = c == ':' && i > 0 && line[i - 1].is_ascii_digit() && line.get(i + 1).is_some_and(|c| c.is_ascii_digit());
            let mut s = i;
            while s > 0 && space(line[s - 1]) {
                s -= 1;
            }
            let gap: String = line[s..i].iter().collect();
            let before = s.checked_sub(1).map(|j| line[j]);
            let after_word = before.is_some_and(|b| b.is_alphanumeric() || "»”)".contains(b));
            if !image && !time && after_word && gap.chars().count() <= 1 {
                let mut ws = s;
                while ws > 0 && word_char(line[ws - 1]) {
                    ws -= 1;
                }
                let word: String = line[ws..s].iter().collect();
                out.push(around(at + ws..at + i + 1, Kind::FrenchSpace, "french", &gap, &word, &c.to_string()));
            }
        }
        i += 1;
    }
}

fn around(range: Range<usize>, kind: Kind, key: &str, form: &str, before: &str, after: &str) -> Spot {
    Spot { range, kind, key: key.into(), form: form.into(), shape: Shape::Around { before: before.into(), after: after.into() } }
}

/// A quotation still open at a paragraph's end (a letter quoted over several), carried into
/// the next ones for a while: its style and how many paragraphs it has been carried.
#[derive(Default)]
struct Carried(Option<(&'static str, usize)>);

/// How many paragraphs a quotation may stay open before it's taken for a stray mark.
const CARRY: usize = 30;

/// Double quotation marks, paired; the outer pair is level 0. One still open at a line's end
/// keeps the quotations after it a level in, unless the next paragraph opens with the same mark
/// (each paragraph of a long quotation opening again). Single marks are left alone: ’ is the
/// apostrophe too.
fn quotations(line: &[char], at: usize, off: &dyn Fn(usize) -> bool, carried: &mut Carried, out: &mut Vec<Spot>) {
    if line.iter().all(|c| c.is_whitespace()) {
        return;
    }
    let first = line.iter().position(|c| !c.is_whitespace()).unwrap_or(0);
    // (style, where it opened; `None` before this line)
    let mut open: Vec<(&'static str, Option<usize>)> = Vec::new();
    let mut held = 0;
    if let Some((style, n)) = carried.0.take() {
        let reopens = style.starts_with(line[first]);
        if n < CARRY && !reopens && line[first] != '#' {
            open.push((style, None));
            held = n + 1;
        }
    }
    let opens_here = |i: usize| i == 0 || line[i - 1].is_whitespace() || "([{—–-/«»„“\"".contains(line[i - 1]);
    for (i, &c) in line.iter().enumerate() {
        if off(i) {
            continue;
        }
        let top = open.last().map(|&(s, _)| s);
        let mut push = |style| {
            open.push((style, Some(i)));
            None
        };
        let closes = match c {
            '«' if top == Some(REVERSED) => open.pop(),
            '«' => push(GUILLEMETS),
            '»' if top == Some(GUILLEMETS) => open.pop(),
            '»' if opens_here(i) => push(REVERSED),
            '„' => push(LOW),
            '“' if top == Some(LOW) => open.pop(),
            '“' if opens_here(i) => push(CURLY),
            '”' if top == Some(CURLY) || top == Some(LOW) => open.pop(),
            '"' if top == Some(STRAIGHT) && !opens_here(i) => open.pop(),
            '"' if opens_here(i) => push(STRAIGHT),
            _ => None,
        };
        if let Some((style, Some(s))) = closes {
            let mut inner: String = line[s + 1..i].iter().collect();
            if style == GUILLEMETS {
                inner = inner.trim_matches(['\u{a0}', '\u{202f}']).to_string();
            }
            out.push(Spot { range: at + s..at + i + 1, kind: Kind::Quotes, key: format!("quotes:{}", open.len()), form: style.into(), shape: Shape::Quote(inner) });
        }
    }
    carried.0 = open.first().map(|&(style, s)| (style, if s.is_none() { held } else { 0 }));
}

struct Word {
    range: Range<usize>,
    text: String,
    capital: bool,
    /// After a word or a comma, not at a sentence's or a line's start.
    inside: bool,
}

fn words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    for (at, line) in prose_lines(text) {
        let skip = skipped(&line);
        let mut i = 0;
        let mut last: Option<char> = None;
        while i < line.len() {
            let c = line[i];
            if !c.is_alphabetic() || skip.iter().any(|r| r.contains(&i)) {
                if !c.is_whitespace() && !"\"'«»„“”‘’()".contains(c) {
                    last = Some(c);
                }
                i += 1;
                continue;
            }
            let s = i;
            while i < line.len() && (word_char(line[i]) && !(matches!(line[i], '\'' | '’' | '-') && !line.get(i + 1).is_some_and(|c| c.is_alphabetic()))) {
                i += 1;
            }
            let text: String = line[s..i].iter().collect();
            let inside = last.is_some_and(|l| l.is_alphanumeric() || l == ',' || l == ';');
            out.push(Word { range: at + s..at + i, capital: c.is_uppercase(), inside, text });
            last = line.get(i - 1).copied();
        }
    }
    out
}

/// Russian case endings a name takes, longest first. Not -ов or -ин: they're the name's own
/// (Раскольников, Раскольникова).
const RU_ENDINGS: &[&str] = &[
    "ого", "его", "ому", "ему", "ыми", "ими", "ами", "ями", "ым", "им", "ом", "ем", "ой", "ей", "ою", "ею", "ий", "ый", "ая", "яя", "ую", "юю", "ое", "ее", "ые",
    "ие", "ых", "их", "ах", "ях", "а", "я", "у", "ю", "е", "ы", "и", "о",
];

/// What a name's forms share: the word in lower case without its possessive (’s), case ending
/// (Russian) or genitive s (German), when that leaves four letters or more. `None` for a word
/// too short to be told from another by one letter, or an acronym.
fn name_stem(word: &str, lang: Lang) -> Option<String> {
    if word.chars().count() < 5 || word.chars().skip(1).any(char::is_uppercase) {
        return None;
    }
    let lower = word.to_lowercase();
    let mut w = lower.trim_end_matches("’s").trim_end_matches("'s");
    let keep = |rest: &str| rest.chars().count() >= 4;
    match lang {
        Lang::Ru => {
            if let Some(rest) = RU_ENDINGS.iter().find_map(|e| w.strip_suffix(e)).filter(|r| keep(r)) {
                w = rest;
            }
        }
        Lang::De => {
            if let Some(rest) = w.strip_suffix('s').filter(|r| keep(r)) {
                w = rest;
            }
        }
        _ => {}
    }
    Some(w.to_string())
}

/// Shorter names are too often other names a letter apart (Maria, Marfa; Marta, María).
const NAME_LETTERS: usize = 6;

/// Names a letter off one the book uses often (`slip`), both six letters or longer: the rare form always capitalised, used once or
/// twice; the usual one capitalised wherever it's used, inside sentences too, five times or more
/// and five times as often.
fn names(text: &str, lang: Lang, range: &Range<usize>, book: &Tally) -> Vec<Finding> {
    // German capitalises every noun: Butter isn't a misspelt Mutter.
    if lang == Lang::De {
        return Vec::new();
    }
    let usual: Vec<(&String, &Uses)> = book
        .words
        .iter()
        .filter(|(s, u)| u.all >= 5 && u.capital_inside >= 2 && u.capital * 10 >= u.all * 9 && s.chars().count() >= NAME_LETTERS)
        .collect();
    let mut out = Vec::new();
    for w in words(text) {
        if !range.contains(&w.range.start) || !w.capital {
            continue;
        }
        let Some(stem) = name_stem(&w.text, lang) else { continue };
        let Some(rare) = book.words.get(&stem) else { continue };
        if rare.all > 2 || rare.capital < rare.all || lang.is_common(&w.text.to_lowercase()) {
            continue;
        }
        let s: Vec<char> = stem.chars().collect();
        if s.len() < NAME_LETTERS {
            continue;
        }
        let Some((name, uses)) = usual.iter().filter(|(n, u)| u.all >= rare.all * 5 && slip(&s, &n.chars().collect::<Vec<_>>())).max_by_key(|(_, u)| u.all) else {
            continue;
        };
        let lower = w.text.to_lowercase();
        let Some(ending) = lower.strip_prefix(stem.as_str()) else { continue };
        out.push(Finding {
            range: w.range.clone(),
            fix: recase(&w.text, &format!("{name}{ending}")),
            kind: Kind::Name,
            written: stem.clone(),
            usual: name.to_string(),
            count: rare.all,
            majority: uses.all,
        });
    }
    out
}

/// One letter missing, extra, changed, or two side by side swapped, inside the word: a
/// different first letter is another name (Polya, Kolya), a different last one an ending
/// (Marmeladovs, Петровна).
fn slip(a: &[char], b: &[char]) -> bool {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > 1 || a == b {
        return false;
    }
    let p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if p == 0 || p == n.min(m) {
        return false;
    }
    let (ra, rb) = (&a[p..], &b[p..]);
    match n.cmp(&m) {
        std::cmp::Ordering::Equal => (ra.len() > 1 && ra[1..] == rb[1..]) || (ra.len() >= 2 && ra[0] == rb[1] && ra[1] == rb[0] && ra[2..] == rb[2..]),
        std::cmp::Ordering::Less => ra == &rb[1..],
        std::cmp::Ordering::Greater => &ra[1..] == rb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, lang: Lang) -> Vec<(String, String)> {
        let book = Tally::of(text, lang);
        let chars: Vec<char> = text.chars().collect();
        consistency(text, lang, 0..chars.len(), &book).into_iter().map(|f| (chars[f.range].iter().collect(), f.fix)).collect()
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn a_word_written_with_e_takes_the_books_yo() {
        assert_eq!(found("Он ещё не пришёл. Ещё рано. Еще бы.", Lang::Ru), vec![pair("Еще", "Ещё")]);
        assert_eq!(found("Пётр сказал. Петр ушёл. Пётр вернулся.", Lang::Ru), vec![pair("Петр", "Пётр")]);
    }

    #[test]
    fn a_tie_goes_to_yo() {
        assert_eq!(found("Он ещё здесь. Он еще здесь.", Lang::Ru), vec![pair("еще", "ещё")]);
    }

    #[test]
    fn words_that_are_other_words_with_yo_are_left_alone() {
        assert!(found("Всё прошло. Все ушли. Всё хорошо. О чём ты? Чем лучше. Все-то ушли. Всё-то он знал. Во всём. Всем спасибо.", Lang::Ru).is_empty());
    }

    #[test]
    fn ellipses_follow_the_book() {
        assert_eq!(found("Well… No… Maybe... Yes…", Lang::En), vec![pair("...", "…")]);
        assert!(found("Wait.... What?", Lang::En).is_empty());
    }

    #[test]
    fn dashes_follow_the_book_and_keep_their_spaces() {
        let t = "Он ушёл\u{a0}— навсегда. Она молчала — долго. Потом – ушла.";
        assert_eq!(found(t, Lang::Ru), vec![pair(" – ", " — ")]);
        assert_eq!(found("Он ушёл — навсегда. Она - молчала. Потом — ушла.", Lang::Ru), vec![pair(" - ", " — ")]);
        assert_eq!(found("She left—for good. He stayed — alone. It rained—hard.", Lang::En), vec![pair(" — ", "—")]);
    }

    #[test]
    fn hyphens_alone_and_dialogue_dashes_are_not_dashes_to_settle() {
        assert!(found("He left - for good. She - stayed.", Lang::En).is_empty());
        assert!(found("— Куда? — спросил он.\n– Домой.", Lang::Ru).is_empty());
        assert!(found("- a list\n- of things — with a dash", Lang::En).is_empty());
        assert!(found("Pages 10–12 — and more — here.", Lang::En).is_empty());
    }

    #[test]
    fn quotations_follow_the_book_at_their_level() {
        let t = "Он сказал «да». Она ответила «нет». Потом “может быть”.";
        assert_eq!(found(t, Lang::Ru), vec![pair("“может быть”", "«может быть»")]);
        assert!(found("Он сказал: «Это „Идиот“, роман». И «ещё».", Lang::Ru).is_empty());
        assert_eq!(found("He said “yes”. She said “no”. Then \"maybe\".", Lang::En), vec![pair("\"maybe\"", "“maybe”")]);
        assert!(found("He said \"yes\". She said \"no\".", Lang::En).is_empty());
        assert!(found("Er sagte „ja“. Sie sagte „nein“.", Lang::De).is_empty());
    }

    #[test]
    fn french_guillemets_get_their_spaces() {
        let t = "Il dit «\u{a0}oui\u{a0}». Elle dit «\u{a0}non\u{a0}». Puis “peut-être”.";
        assert_eq!(found(t, Lang::Fr), vec![pair("“peut-être”", "«\u{a0}peut-être\u{a0}»")]);
    }

    #[test]
    fn french_marks_take_the_books_space() {
        let t = "Quoi\u{a0}? Oui\u{a0}! Non ? Viens!";
        assert_eq!(found(t, Lang::Fr), vec![pair("Non ?", "Non\u{a0}?"), pair("Viens!", "Viens\u{a0}!")]);
        assert!(found("À 10:30\u{a0}? Oui\u{a0}! ![image](a.png)", Lang::Fr).is_empty());
        assert!(found("Quoi ? Non ?", Lang::Fr).is_empty());
        assert!(found("What? No! Yes; fine: ok.", Lang::En).is_empty());
    }

    #[test]
    fn a_name_misspelt_once_takes_its_usual_spelling() {
        let t = "Raskolnikov went out. Then Raskolnikov stopped. We saw Raskolnikov. And Raskolnikov ran. So Raskolnikov hid. Raskolnikv laughed.";
        assert_eq!(found(t, Lang::En), vec![pair("Raskolnikv", "Raskolnikov")]);
    }

    #[test]
    fn a_misspelt_name_keeps_its_ending() {
        let t = "Он увидел Раскольникова. Потом Раскольников ушёл. Мы ждали Раскольникова. С Раскольниковым шла Соня. Это был Раскольников. Письмо Раскольнинову.";
        assert_eq!(found(t, Lang::Ru), vec![pair("Раскольнинову", "Раскольникову")]);
    }

    #[test]
    fn names_that_differ_by_more_or_are_both_common_are_left_alone() {
        let t = "Иванов пришёл. С ним Иванова. Потом Иванов ушёл, а Иванова осталась. Иванов вернулся, и Иванова тоже. Маша и Миша.";
        assert!(found(t, Lang::Ru).is_empty());
        let t = "Then Sonya came, and Sonya left. Then Sonya sang, and Sonya wept. Then Sonya slept. Then Sofya came, and Sofya left.";
        assert!(found(t, Lang::En).is_empty());
        let t = "Then Marfa came, and Marfa left. Then Marfa sang, and Marfa wept. Then Marfa slept. An Ave Maria.";
        assert!(found(t, Lang::En).is_empty());
    }

    #[test]
    fn the_majority_is_the_books() {
        let a = "Он ещё здесь. Ещё рано. Ещё бы.";
        let b = "Он еще не ушёл.";
        let mut book = Tally::of(a, Lang::Ru);
        book.add(&Tally::of(b, Lang::Ru));
        let f = consistency(b, Lang::Ru, 0..b.chars().count(), &book);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].fix.as_str(), f[0].count, f[0].majority), ("ещё", 1, 3));
    }

    #[test]
    fn only_the_range_is_read_but_the_whole_text_counts() {
        let t = "Еще бы. Он ещё здесь. Ещё рано. Еще раз.";
        let book = Tally::of(t, Lang::Ru);
        let start = t.chars().count() - "Еще раз.".chars().count();
        let f = consistency(t, Lang::Ru, start..t.chars().count(), &book);
        assert_eq!(f.iter().map(|f| f.fix.as_str()).collect::<Vec<_>>(), vec!["Ещё"]);
    }

    #[test]
    fn code_addresses_fences_and_front_matter_are_left_out() {
        let t = "---\ntitle: \"x\"...\n---\nWell… `a...b` and http://x.y/a...b\n```\nprint(\"...\")\n```\n    indented...\nYes…";
        assert!(found(t, Lang::En).is_empty());
    }

    #[test]
    fn a_slip_is_one_letter_inside_the_word() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(slip(&c("raskolnikov"), &c("raskolnikv")));
        assert!(slip(&c("raskolnikov"), &c("raksolnikov")));
        assert!(slip(&c("camila"), &c("camilia")));
        assert!(slip(&c("dostoevsky"), &c("dostoyevsky")));
        assert!(!slip(&c("raskolnikov"), &c("raskolnikof")));
        assert!(!slip(&c("marmeladov"), &c("marmeladovs")));
        assert!(!slip(&c("polya"), &c("kolya")));
        assert!(!slip(&c("sonya"), &c("sofia")));
        assert!(!slip(&c("sonya"), &c("sonya")));
    }

    #[test]
    fn german_nouns_are_not_names() {
        let t = "Die Mutter kam. Dann kam die Mutter. Und die Mutter ging. Die Mutter sah, wie die Mutter lachte. Brot mit Butter.";
        assert!(found(t, Lang::De).is_empty());
    }

    #[test]
    fn quotations_carried_over_paragraphs_keep_their_level() {
        let t = "«Дорогой Родя,\n\nпишу тебе „по секрету“, как и обещала.\n\nТвоя мать». Он прочёл «письмо».";
        assert!(found(t, Lang::Ru).is_empty());
        // Each paragraph of a long quotation opening again.
        let t = "“First part.\n\n“Second part,” he wrote. Then “more”.";
        assert!(found(t, Lang::En).is_empty());
    }

    #[test]
    fn german_reversed_guillemets_pair_up() {
        let t = "»Gregor«, rief es. »Ja«, sagte er. »Komm«, und dann „nein“.";
        assert_eq!(found(t, Lang::De), vec![pair("„nein“", "»nein«")]);
    }

    #[test]
    fn a_hyphen_for_a_dash_all_through_is_left_alone() {
        let t = "He left -- for good. She stayed -- alone. It rained -- hard. Then—nothing.";
        assert!(found(t, Lang::En).is_empty());
    }

    #[test]
    fn a_name_left_out_with_a_dash_is_not_a_dash() {
        assert!(found("Он вышел с В—го проспекта — на площадь. Потом — домой.", Lang::Ru).is_empty());
    }
}
