//! What the page does to a keystroke (ED-7, dsky-kabo, dsky-55uo.4, dsky-9yxn): quotes in the
//! text's language, the dialogue dash, and the fixes that change a letter. Pure: the page asks,
//! with the paragraph's text before the caret, and applies the answer as an undo step of its own.

use crate::Lang;

/// A language's quotation marks. French pads its guillemets with a no-break space (U+00A0: the
/// bundled fonts have no narrow one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quotes {
    pub open: &'static str,
    pub close: &'static str,
    /// What `"` gives inside an open quote, where the language nests with another pair.
    pub inner_open: &'static str,
    pub inner_close: &'static str,
    /// What `'` gives at a word's start; after a letter it's the apostrophe ’.
    pub single_open: &'static str,
    pub single_close: &'static str,
}

pub fn quotes(lang: Lang) -> Quotes {
    let q = |open, close, inner_open, inner_close, single_open, single_close| Quotes { open, close, inner_open, inner_close, single_open, single_close };
    match lang {
        Lang::En | Lang::Pt => q("“", "”", "“", "”", "‘", "’"),
        Lang::De => q("„", "“", "„", "“", "‚", "‘"),
        Lang::Fr => q("«\u{a0}", "\u{a0}»", "“", "”", "‘", "’"),
        Lang::Ru => q("«", "»", "„", "“", "‘", "’"),
        Lang::Es | Lang::It => q("«", "»", "“", "”", "‘", "’"),
    }
}

/// Where a typed quote opens one: at a paragraph's start, after a space, a bracket, a dash or
/// another of the language's opening quotes (Russian's “ closes, English's opens).
fn opens(before: &str, q: &Quotes) -> bool {
    before.chars().next_back().is_none_or(|b| {
        let s = b.to_string();
        b.is_whitespace() || "([{—–-/".contains(b) || [q.open.trim_matches('\u{a0}'), q.inner_open, q.single_open].contains(&s.as_str())
    })
}

/// What a typed `"` or `'` becomes, given the paragraph's text before it.
pub fn smart_quote(before: &str, typed: char, lang: Lang) -> String {
    let q = quotes(lang);
    if typed == '\'' {
        if opens(before, &q) {
            return q.single_open.into();
        }
        // German closes ‚…‘ with ‘; an apostrophe is ’ everywhere.
        if lang == Lang::De && before.rfind('‚').is_some_and(|i| !before[i..].contains('‘')) {
            return q.single_close.into();
        }
        return "’".into();
    }
    let outer_open = q.open.trim_matches('\u{a0}');
    let outer_close = q.close.trim_matches('\u{a0}');
    let nests = q.inner_open != outer_open;
    // Which pairs are open: outer (true) or inner (false), innermost last.
    let mut stack: Vec<bool> = Vec::new();
    for ch in before.chars() {
        let s = ch.to_string();
        if nests && s == q.inner_open && stack.last() == Some(&true) {
            stack.push(false);
        } else if nests && s == q.inner_close && stack.last() == Some(&false) {
            stack.pop();
        } else if s == outer_open {
            stack.push(true);
        } else if s == outer_close && stack.last() == Some(&true) {
            stack.pop();
        }
    }
    if opens(before, &q) {
        if nests && stack.last() == Some(&true) { q.inner_open.into() } else { q.open.into() }
    } else if stack.last() == Some(&false) {
        q.inner_close.into()
    } else {
        q.close.into()
    }
}

/// What opens a line of speech in a language that writes dialogue with a dash: an em dash and a
/// no-break space, or in Spanish the raya touching the word. `None` where speech takes quotes.
pub fn dialogue_dash(lang: Lang) -> Option<&'static str> {
    match lang {
        Lang::Ru | Lang::Fr | Lang::It | Lang::Pt => Some("—\u{a0}"),
        Lang::Es => Some("—"),
        Lang::En | Lang::De => None,
    }
}

/// A paragraph that's a Markdown list item.
pub fn is_list_item(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// `THe` → `The`, `ПРивет` → `Привет`: two capitals and then lower case letters, but not a lone
/// `s` (`CDs`, `TVs`) and not all capitals (`OK`).
pub fn fix_double_capitals(word: &str) -> Option<String> {
    let mut cs = word.chars();
    let (a, b) = (cs.next()?, cs.next()?);
    let rest: String = cs.collect();
    let fixable = a.is_uppercase()
        && b.is_uppercase()
        && !rest.is_empty()
        && rest != "s"
        && rest.chars().all(char::is_lowercase);
    fixable.then(|| format!("{a}{}{rest}", b.to_lowercase()))
}

/// English's lone `i` and its contractions (`i'm`, `i’ll`) → `I`.
pub fn capitalise_i(word: &str, lang: Lang) -> Option<String> {
    if lang != Lang::En {
        return None;
    }
    let rest = word.strip_prefix('i')?;
    let lone = rest.is_empty()
        || ["'m", "’m", "'ll", "’ll", "'d", "’d", "'ve", "’ve"].contains(&rest);
    lone.then(|| format!("I{rest}"))
}

/// Words ending in a full stop that don't end a sentence, lower case, without the stop. Single
/// letters (e.g., J., т. е.) never do; words that often end a sentence too (etc., usw., и т. д.)
/// aren't here.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "prof", "sr", "jr", "mt", "vs", "cf", "approx", "fig", "vol", "pp", // en
    "bzw", "ca", "vgl", "nr", "hr", // de
    "mme", "mlle", // fr
    "sra", "srta", "pág", "ej", "ud", "uds", // es
    "sig", "dott", "avv", // it
    "см", "гг", "ул", "им", "стр", "тов", "гр", "напр", // ru
];

/// Whether a letter typed after `before` (the paragraph's text before it) starts a sentence: at
/// the paragraph's start (after a heading's or a quote's marker or a dialogue dash, not a list's),
/// or after a space that follows a full stop, ? or ! — not after an abbreviation, a number's stop,
/// an ellipsis, or a ? or ! inside a closing quote (“Is it you?” she asked).
pub fn starts_sentence(before: &str, _lang: Lang) -> bool {
    let body = strip_markers(before);
    if body.trim().is_empty() {
        // A list item holds a word as often as a sentence.
        return !is_list_item(before.trim_start_matches(['>', ' ']));
    }
    if !before.chars().next_back().is_some_and(char::is_whitespace) {
        return false;
    }
    let t = body.trim_end();
    let closers = |c: char| "”’»“\"')]".contains(c);
    let quoted = t.chars().next_back().is_some_and(closers);
    let t = t.trim_end_matches(closers);
    match t.chars().next_back() {
        Some('?' | '!') => !quoted,
        Some('.') => {
            let head = &t[..t.len() - 1];
            if head.ends_with('.') {
                return false; // ... typed before it was swapped, or an abbreviation's middle
            }
            if head.chars().next_back().is_some_and(|c| c.is_ascii_digit()) {
                return false; // 3. Mai, 1. a list's number mid-line
            }
            let word: String = head.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
            if word.is_empty() {
                return true;
            }
            let lower = word.to_lowercase();
            word.chars().count() > 1 && !ABBREVIATIONS.contains(&lower.as_str())
        }
        _ => false,
    }
}

/// The paragraph without its leading Markdown markers (`# `, `> `, `- `, `1. `) and a leading
/// dialogue dash.
fn strip_markers(line: &str) -> &str {
    let mut t = line.trim_start();
    loop {
        let before = t;
        for m in ["#", ">", "- ", "* ", "+ ", "— ", "—\u{a0}", "– ", "—"] {
            if let Some(r) = t.strip_prefix(m) {
                t = r.trim_start();
            }
        }
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
            t = t[digits + 2..].trim_start();
        }
        if t == before {
            return t;
        }
    }
}

/// Whether the caret is in code: inside a fenced block (an odd number of fence lines before it in
/// `before`) or inside `inline code` on its line.
pub fn in_code(before: &str) -> bool {
    let fences = before.lines().filter(|l| {
        let t = l.trim_start();
        t.starts_with("```") || t.starts_with("~~~")
    });
    if fences.count() % 2 == 1 {
        return true;
    }
    let line = before.rsplit('\n').next().unwrap_or(before);
    line.matches('`').count() % 2 == 1
}

/// Whether the text right before the caret is a web address or an e-mail address.
pub fn in_address(before: &str) -> bool {
    let token = before.rsplit(char::is_whitespace).next().unwrap_or(before);
    token.contains("://") || token.starts_with("www.") || token.contains('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(lang: Lang, keys: &str) -> String {
        let mut out = String::new();
        for c in keys.chars() {
            if c == '"' || c == '\'' {
                let q = smart_quote(&out, c, lang);
                out.push_str(&q);
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn quotes_in_each_language() {
        assert_eq!(typed(Lang::En, "He said, \"It's 'nearly' done.\""), "He said, “It’s ‘nearly’ done.”");
        assert_eq!(typed(Lang::De, "Er sagte: \"Das geht's 'fast'.\""), "Er sagte: „Das geht’s ‚fast‘.“");
        assert_eq!(typed(Lang::Fr, "Il dit : \"C'est \"presque\" fini.\""), "Il dit : «\u{a0}C’est “presque” fini.\u{a0}»");
        assert_eq!(typed(Lang::Ru, "Он сказал: \"Это \"почти\" готово\"."), "Он сказал: «Это „почти“ готово».");
        assert_eq!(typed(Lang::Ru, "\"это \"так\"\""), "«это „так“»", "Russian's “ closes");
        assert_eq!(typed(Lang::It, "\"Sì \"forse\" no\""), "«Sì “forse” no»");
        assert_eq!(typed(Lang::Es, "\"Sí\""), "«Sí»");
        assert_eq!(typed(Lang::Pt, "Ele disse: \"Está 'quase' pronto.\""), "Ele disse: “Está ‘quase’ pronto.”");
    }

    #[test]
    fn a_quote_opens_after_brackets_and_dashes() {
        assert_eq!(typed(Lang::En, "(\"a\")"), "(“a”)");
        assert_eq!(typed(Lang::Ru, "—\"а\""), "—«а»");
        assert_eq!(typed(Lang::En, "rock 'n' roll"), "rock ‘n’ roll");
    }

    #[test]
    fn dialogue_dashes() {
        assert_eq!(dialogue_dash(Lang::Ru), Some("—\u{a0}"));
        assert_eq!(dialogue_dash(Lang::Es), Some("—"));
        assert_eq!(dialogue_dash(Lang::En), None);
        assert_eq!(dialogue_dash(Lang::De), None);
        assert!(is_list_item("- яблоки"));
        assert!(is_list_item("  * a"));
        assert!(is_list_item("12. a"));
        assert!(!is_list_item("— Да"));
        assert!(!is_list_item("-not"));
    }

    #[test]
    fn double_capitals() {
        assert_eq!(fix_double_capitals("THe").as_deref(), Some("The"));
        assert_eq!(fix_double_capitals("ПРивет").as_deref(), Some("Привет"));
        assert_eq!(fix_double_capitals("HEllo").as_deref(), Some("Hello"));
        for w in ["OK", "CDs", "TVs", "ISBNs", "iPhone", "McDonald", "The", "T", "TH3"] {
            assert_eq!(fix_double_capitals(w), None, "{w}");
        }
    }

    #[test]
    fn lone_i() {
        assert_eq!(capitalise_i("i", Lang::En).as_deref(), Some("I"));
        assert_eq!(capitalise_i("i’m", Lang::En).as_deref(), Some("I’m"));
        assert_eq!(capitalise_i("i'll", Lang::En).as_deref(), Some("I'll"));
        assert_eq!(capitalise_i("i", Lang::It), None, "Italian's i is an article");
        assert_eq!(capitalise_i("in", Lang::En), None);
        assert_eq!(capitalise_i("it’s", Lang::En), None);
    }

    #[test]
    fn sentence_starts() {
        let s = |b| starts_sentence(b, Lang::En);
        assert!(s(""));
        assert!(s("  "));
        assert!(s("# "));
        assert!(s("> "));
        assert!(!s("- "), "a list item");
        assert!(!s("  1. "));
        assert!(!s("> * "));
        assert!(s("- Milk. "));
        assert!(s("—\u{a0}"));
        assert!(s("It rained. "));
        assert!(s("Really? "));
        assert!(s("“Yes.” "));
        assert!(!s("It rained."), "no space yet");
        assert!(!s("“Is it you?” "), "she asked");
        assert!(!s("and then… "));
        assert!(!s("and then... "));
        assert!(!s("e.g. "));
        assert!(!s("Mr. "));
        assert!(!s("J. "));
        assert!(!s("am 3. "));
        assert!(!s("т. е. "));
        assert!(!s("see p. "));
        assert!(!s("so "));
        assert!(!s("— да, — "));
    }

    #[test]
    fn code_and_addresses() {
        assert!(in_code("use `x"));
        assert!(!in_code("use `x` and "));
        assert!(in_code("text\n```\nlet a = 1"));
        assert!(!in_code("```\ncode\n```\nprose "));
        assert!(in_address("see https://example.com/a"));
        assert!(in_address("www.example"));
        assert!(in_address("me@example"));
        assert!(!in_address("a sentence"));
    }
}
