//! What the page changes after a keystroke (ED-7, dsky-kabo, dsky-55uo.4, dsky-9yxn; mockup
//! `internal/mockups/as-you-type.html`). *Smart punctuation* swaps in symbols: quotes in the
//! text's language, dashes, the dialogue dash, … and arrows. *Fix capitals* changes letters: two
//! capitals, a lone English *i*, and a sentence's first letter. The key is typed first and each
//! fix is applied after it as an undo step of its own, so ⌘Z takes back only the fix. No UI: the
//! page asks with the text around the caret and applies what comes back (`view.rs`).

use std::ops::Range;

use prose::Lang;

/// One change, in the page's display chars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub range: Range<usize>,
    pub text: String,
}

pub struct Input<'a> {
    /// The paragraph up to the caret, the typed character included.
    pub line: &'a str,
    /// The text before the caret, as far back as fences need to be counted.
    pub window: &'a str,
    pub line_start: usize,
    pub caret: usize,
    pub lang: Lang,
    /// A lone i is English's I: the page is in English, not only typed by its rules.
    pub lone_i: bool,
    pub smart: bool,
    pub caps: bool,
}

/// The fixes for the character just typed, rightmost first: applying them in this order needs no
/// offsets moved, and ⌘Z takes back the leftmost (the dialogue dash) first.
pub fn fixes(i: &Input, typed: char) -> Vec<Fix> {
    let Some(prior) = i.line.strip_suffix(typed) else { return Vec::new() };
    if prose::in_code(i.window) || prose::in_address(prior) || prose::in_address(i.line) {
        return Vec::new();
    }
    let caret = i.caret;
    let back = |n: usize| caret.saturating_sub(n)..caret;
    let fix = |range: Range<usize>, text: &str| Fix { range, text: text.into() };
    let mut out = Vec::new();
    if i.smart {
        match typed {
            '"' | '\'' => {
                let q = prose::smart_quote(prior, typed, i.lang);
                if q != typed.to_string() {
                    out.push(fix(back(1), &q));
                }
            }
            '.' if prior.ends_with("..") && !prior.ends_with("...") => out.push(fix(back(3), "…")),
            '>' if prior.ends_with('-') && !prior.ends_with("--") && !prior.ends_with("<-") => out.push(fix(back(2), "→")),
            '-' if prior.ends_with('<') => out.push(fix(back(2), "←")),
            '-' if prior.ends_with('-') => {
                // At a paragraph's start too, where a dialogue dash is typed as --.
                let b2 = prior.chars().rev().nth(1);
                if b2.is_none_or(|b| b.is_alphanumeric() || b == ' ') {
                    out.push(fix(back(2), "—"));
                }
            }
            ' ' if prior == "—" && prose::dialogue_dash(i.lang).is_some_and(|d| d.ends_with('\u{a0}')) => out.push(fix(back(1), "\u{a0}")),
            // A dash and a space opening a paragraph are the dialogue dash: Spanish's touches the
            // word. A typed `- ` is left alone, since it starts a Markdown list.
            c if c.is_alphabetic() && matches!(prior, "— " | "—\u{a0}") => {
                if let Some(dash) = prose::dialogue_dash(i.lang).filter(|d| *d != prior) {
                    out.push(fix(i.line_start..i.line_start + 2, dash));
                }
            }
            _ => {}
        }
    }
    if i.caps {
        if typed.is_lowercase() && prose::starts_sentence(prior, i.lang) {
            let mut up = typed.to_uppercase();
            if let (Some(u), None) = (up.next(), up.next()) {
                out.push(fix(back(1), &u.to_string()));
            }
        } else if ends_word(typed) {
            let word = last_word(prior);
            let n = word.chars().count();
            if let Some(fixed) = prose::fix_double_capitals(word).or_else(|| prose::capitalise_i(word, i.lang).filter(|_| i.lone_i)) {
                out.push(fix(caret - 1 - n..caret - 1, &fixed));
            }
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.range.start));
    out
}

/// The word the typed character just ended, for Correct typos (dsky-nke1.6): its range, the word,
/// and whether it starts with a capital. Not a name (a capital inside a sentence), not one with
/// capitals inside it, nothing with digits, nothing under three letters, never in code or an
/// address.
pub fn ended_word(i: &Input, typed: char) -> Option<(Range<usize>, String, bool)> {
    if !ends_word(typed) {
        return None;
    }
    let prior = i.line.strip_suffix(typed)?;
    if prose::in_code(i.window) || prose::in_address(prior) {
        return None;
    }
    let word = last_word(prior);
    let n = word.chars().count();
    if n < 3 || !word.chars().all(|c| c.is_alphabetic() || matches!(c, '\'' | '’')) {
        return None;
    }
    let head = &prior[..prior.len() - word.len()];
    let mut cs = word.chars();
    let first = cs.next()?;
    if cs.any(char::is_uppercase) || (first.is_uppercase() && !prose::starts_sentence(head, i.lang)) {
        return None;
    }
    Some((i.caret - 1 - n..i.caret - 1, word.to_string(), first.is_uppercase()))
}

/// A character that finishes the word before it.
fn ends_word(c: char) -> bool {
    !c.is_alphanumeric() && !matches!(c, '\'' | '’' | '-' | '_')
}

/// The word that ends `s`, apostrophes inside it included (`i’m`).
fn last_word(s: &str) -> &str {
    let start = s
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || matches!(c, '\'' | '’'))
        .last()
        .map_or(s.len(), |(b, _)| b);
    s[start..].trim_start_matches(['\'', '’'])
}

/// The page's language for quotes and the rest: the text's when there's enough of it, else the
/// UI's.
pub fn ui_lang() -> Lang {
    match l10n::current() {
        l10n::Lang::En => Lang::En,
        l10n::Lang::De => Lang::De,
        l10n::Lang::Es => Lang::Es,
        l10n::Lang::Fr => Lang::Fr,
        l10n::Lang::It => Lang::It,
        l10n::Lang::PtBr => Lang::Pt,
        l10n::Lang::Ru => Lang::Ru,
    }
}

#[cfg(test)]
mod tests {
    use super::{fixes, Fix, Input};
    use prose::Lang;

    /// Types `keys` into an empty paragraph, applying every fix the way the page
    /// does, and returns the paragraph.
    fn typed(lang: Lang, keys: &str) -> String {
        let mut line = String::new();
        for c in keys.chars() {
            line.push(c);
            let caret = line.chars().count();
            let input = Input { line: &line, window: &line, line_start: 0, caret, lang, lone_i: true, smart: true, caps: true };
            for Fix { range, text } in fixes(&input, c) {
                let chars: Vec<char> = line.chars().collect();
                line = chars[..range.start].iter().chain(text.chars().collect::<Vec<_>>().iter()).chain(chars[range.end..].iter()).collect();
            }
        }
        line
    }

    #[test]
    fn symbols() {
        assert_eq!(typed(Lang::En, "And then... the road -> back <- "), "And then… the road → back ← ");
        assert_eq!(typed(Lang::En, "Wait---no"), "Wait—-no");
        assert_eq!(typed(Lang::En, "A--b"), "A—b");
        assert_eq!(typed(Lang::En, "Acme (tm)"), "Acme (tm)", "no © ® ™");
        assert_eq!(typed(Lang::De, "Sie rief \"Halt\""), "Sie rief „Halt“");
    }

    #[test]
    fn the_dialogue_dash() {
        assert_eq!(typed(Lang::Ru, "-- да, - сказал он."), "—\u{a0}Да, - сказал он.");
        assert_eq!(typed(Lang::Es, "-- sí"), "—Sí", "the raya touches the word");
        assert_eq!(typed(Lang::Ru, "— да"), "—\u{a0}Да", "a dash typed as one");
        assert_eq!(typed(Lang::Ru, "- груши"), "- груши", "- starts a list, its item keeps its case");
        assert_eq!(typed(Lang::Ru, "- груши. потом"), "- груши. Потом", "a sentence inside an item");
        assert_eq!(typed(Lang::En, "-- apples"), "— Apples", "no dialogue dash in English");
    }

    #[test]
    fn capitals() {
        assert_eq!(typed(Lang::En, "it rained. then i'm sure THe end"), "It rained. Then I’m sure The end");
        assert_eq!(typed(Lang::Ru, "ПРивет, мир"), "Привет, мир");
        assert_eq!(typed(Lang::En, "e.g. this and Mr. smith"), "E.g. this and Mr. smith");
        assert_eq!(typed(Lang::En, "OK, CDs and TVs."), "OK, CDs and TVs.");
        assert_eq!(typed(Lang::It, "i libri"), "I libri", "a sentence's start, not the lone i");
        assert_eq!(typed(Lang::It, "Ecco i libri"), "Ecco i libri");
    }

    #[test]
    fn code_and_addresses_are_left_alone() {
        let lang = Lang::En;
        let line = "see `x -";
        let input = Input { line: &format!("{line}>"), window: &format!("{line}>"), line_start: 0, caret: 9, lang, lone_i: true, smart: true, caps: true };
        assert!(fixes(&input, '>').is_empty());
        assert_eq!(typed(lang, "Go to www.example.com... now"), "Go to www.example.com... now");
    }

    #[test]
    fn the_word_a_key_ends() {
        use super::ended_word;
        let at = |line: &str| {
            let input = Input { line, window: line, line_start: 0, caret: line.chars().count(), lang: Lang::En, lone_i: true, smart: true, caps: true };
            ended_word(&input, line.chars().next_back().unwrap())
        };
        assert_eq!(at("walked to teh "), Some((10..13, "teh".into(), false)));
        assert_eq!(at("It rained. Teh,"), Some((11..14, "Teh".into(), true)));
        assert_eq!(at("Then Raskolnkov "), None, "a name");
        assert_eq!(at("the iPhone "), None);
        assert_eq!(at("at R2D2 "), None);
        assert_eq!(at("an ox "), None, "too short to be sure");
        assert_eq!(at("see `teh "), None, "code");
        assert_eq!(at("walked to teh"), None, "the word hasn't ended");
    }

    #[test]
    fn switched_off() {
        let input = |smart, caps| Input { line: "So i\"", window: "So i\"", line_start: 0, caret: 5, lang: Lang::En, lone_i: true, smart, caps };
        assert_eq!(fixes(&input(false, false), '"'), vec![]);
        assert_eq!(fixes(&input(true, false), '"').len(), 1, "the quote only");
        assert_eq!(fixes(&input(false, true), '"').len(), 1, "the I only");
        assert_eq!(fixes(&input(true, true), '"').len(), 2);
    }
}
