use std::ops::Range;
use std::time::Duration;

use gpui_kit::{App, Global};

/// How long launch leaves the first frame before spelling starts.
const AFTER_LAUNCH: Duration = Duration::from_millis(100);

pub trait Speller {
    /// Char ranges.
    fn misspelled(&self, text: &str) -> Vec<Range<usize>>;
    /// Best first.
    fn guesses(&self, word: &str) -> Vec<String>;
    fn learn(&self, word: &str);
    fn ignore(&self, word: &str);
    /// Whether Learn Spelling put `word` in the writer's own dictionary.
    fn has_learned(&self, _word: &str) -> bool {
        false
    }
    fn unlearn(&self, _word: &str) {}
    /// ⌘Z took back `correction`, swapped in for `word` as it was typed: the Mac's checker
    /// learns from it, as when a correction is reverted in Notes.
    fn reverted(&self, _word: &str, _correction: &str, _lang: Option<&str>) {}
    /// The one fix for a misspelled `word` sure enough to swap in as it's typed (Correct typos,
    /// dsky-nke1.6), in the text's language (`lang`, a code) where the checker asks for one. By
    /// default the first guess, when it is one slip away: a letter missing, extra or wrong, or
    /// two swapped.
    fn correction(&self, word: &str, _lang: Option<&str>) -> Option<String> {
        let first = self.guesses(word).into_iter().next()?;
        one_slip(word, &first).then_some(first)
    }
}

/// Whether `b` is `a` with one letter missing, extra or changed, or two neighbours swapped;
/// case aside.
pub fn one_slip(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    if a == b || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let s = a[p..].iter().rev().zip(b[p..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ra, rb) = (a.len() - p - s, b.len() - p - s);
    match (ra, rb) {
        (1, 0) | (0, 1) | (1, 1) => true,
        (2, 2) => a[p] == b[p + 1] && a[p + 1] == b[p],
        _ => false,
    }
}

pub struct Spelling {
    speller: Box<dyn Speller>,
    /// Bumped when Learn or Ignore change what is misspelled, so cached lines are rechecked.
    generation: u64,
}

impl Global for Spelling {}

impl Spelling {
    pub fn set(cx: &mut App, speller: Box<dyn Speller>) {
        let generation = Spelling::generation(cx) + 1;
        cx.set_global(Spelling { speller, generation });
        cx.refresh_windows();
    }

    pub fn init(cx: &mut App) {
        #[cfg(target_os = "macos")]
        Spelling::set(cx, Box::new(mac::MacSpeller::new()));
        // Off the Mac, Hunspell's dictionaries are read off the main thread (a big one takes a
        // moment); with none installed nothing is underlined. On Windows, which ships no Hunspell
        // dictionaries, its own checker spells, made on the main thread (COM's objects stay on
        // their thread); a writer's own .aff and .dic in Dictionaries/ join it.
        #[cfg(not(target_os = "macos"))]
        {
            let (dirs, languages) = (crate::hunspell::dictionary_dirs(), crate::hunspell::wanted_languages());
            let learned = crate::files::support_dir().map(|d| d.join("Spelling").join("learned.txt"));
            #[cfg(windows)]
            let wanted = languages.clone();
            cx.spawn(async move |cx| {
                let speller = cx.background_executor().spawn(async move { crate::hunspell::Hunspell::load(&dirs, &languages, learned) }).await;
                #[cfg(windows)]
                cx.update(|cx| {
                    let windows = crate::win_spell::WinSpeller::new(&wanted);
                    let both: Option<Box<dyn Speller>> = match (windows, speller) {
                        (Some(w), Some(h)) => Some(Box::new(Together(Box::new(w), Box::new(h)))),
                        (Some(w), None) => Some(Box::new(w)),
                        (None, Some(h)) => Some(Box::new(h)),
                        (None, None) => None,
                    };
                    if let Some(s) = both {
                        Spelling::set(cx, s);
                    }
                });
                #[cfg(not(windows))]
                cx.update(|cx| {
                    if let Some(speller) = speller {
                        Spelling::set(cx, Box::new(speller));
                    }
                    // Which languages have none (Linux: Preferences → Writing, the foot line).
                    crate::dictionaries::refresh(cx);
                });
            })
            .detach();
        }
    }

    /// Deferred past the first frame: loading frameworks and checking every line would delay it.
    pub fn init_after_launch(cx: &mut App) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(AFTER_LAUNCH).await;
            cx.update(Spelling::init);
        })
        .detach();
    }

    pub fn misspelled(cx: &App, text: &str) -> Vec<Range<usize>> {
        cx.try_global::<Spelling>().map(|s| s.speller.misspelled(text)).unwrap_or_default()
    }

    pub fn guesses(cx: &App, word: &str) -> Vec<String> {
        cx.try_global::<Spelling>().map(|s| s.speller.guesses(word)).unwrap_or_default()
    }

    /// A sure fix for `word` if the checker finds it misspelled.
    pub fn correction(cx: &App, word: &str, lang: Option<&str>) -> Option<String> {
        let s = cx.try_global::<Spelling>()?;
        if s.speller.misspelled(word).is_empty() {
            return None;
        }
        s.speller.correction(word, lang).filter(|c| c != word && !c.trim().is_empty())
    }

    pub fn generation(cx: &App) -> u64 {
        cx.try_global::<Spelling>().map_or(0, |s| s.generation)
    }

    pub fn learn(cx: &mut App, word: &str) {
        if let Some(s) = cx.try_global::<Spelling>() {
            s.speller.learn(word);
            cx.global_mut::<Spelling>().generation += 1;
            cx.refresh_windows();
        }
    }

    pub fn ignore(cx: &mut App, word: &str) {
        crate::inkpad::ignore_correction(word);
        if let Some(s) = cx.try_global::<Spelling>() {
            s.speller.ignore(word);
            cx.global_mut::<Spelling>().generation += 1;
            cx.refresh_windows();
        }
    }

    /// The form of `word` Learn Spelling kept, if it kept one: the word as written, else with a
    /// sentence's capital taken off.
    pub fn learned_form(cx: &App, word: &str) -> Option<String> {
        let s = cx.try_global::<Spelling>()?;
        [word.to_string(), lower_first(word)].into_iter().find(|w| s.speller.has_learned(w))
    }

    pub fn unlearn(cx: &mut App, word: &str) {
        if let Some(s) = cx.try_global::<Spelling>() {
            s.speller.unlearn(word);
            cx.global_mut::<Spelling>().generation += 1;
            cx.refresh_windows();
        }
    }

    /// ⌘Z took back a typo fix (`word` typed, `correction` swapped in): the word is ignored for
    /// the session, and the second time the writer takes back a fix of it, in any document and
    /// any launch, it's learned. `word` is as written, a sentence's capital aside.
    pub fn reverted(cx: &mut App, word: &str, correction: &str, lang: Option<&str>) {
        let Some(s) = cx.try_global::<Spelling>() else { return };
        s.speller.reverted(word, correction, lang);
        if reverted_before(word) {
            Spelling::learn(cx, word);
        } else {
            Spelling::ignore(cx, word);
        }
    }
}

pub fn lower_first(word: &str) -> String {
    let mut cs = word.chars();
    cs.next().map(|f| f.to_lowercase().chain(cs).collect()).unwrap_or_default()
}

/// How many words taken back once are remembered.
const MAX_REVERTED: usize = 500;

/// Whether a fix of `word` was taken back before; if so it's forgotten (it's being learned),
/// else it's remembered, in `Spelling/reverted.txt` in the app's folder.
fn reverted_before(word: &str) -> bool {
    let Some(file) = crate::files::support_dir().map(|d| d.join("Spelling").join("reverted.txt")) else { return false };
    let mut words: Vec<String> = std::fs::read_to_string(&file).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(str::to_string).collect();
    let before = words.iter().any(|w| w == word);
    words.retain(|w| w != word);
    if !before {
        words.push(word.to_string());
        let over = words.len().saturating_sub(MAX_REVERTED);
        words.drain(..over);
    }
    let body = words.iter().map(|w| format!("{w}\n")).collect::<String>();
    let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| crate::files::write_atomic(&file, body.as_bytes()));
    if let Err(e) = written {
        eprintln!("dostoevsky: couldn't keep the reverted word: {e}");
    }
    before
}

/// Two spellers as one: a word is wrong only when both find it wrong; guesses are the first's,
/// else the second's; Learn and Ignore go to both. Windows' checker and a writer's own Hunspell
/// dictionaries.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Together(pub Box<dyn Speller>, pub Box<dyn Speller>);

impl Speller for Together {
    fn misspelled(&self, text: &str) -> Vec<Range<usize>> {
        let first = self.0.misspelled(text);
        if first.is_empty() {
            return first;
        }
        let second = self.1.misspelled(text);
        first.into_iter().filter(|r| second.iter().any(|s| s.start < r.end && r.start < s.end)).collect()
    }

    fn guesses(&self, word: &str) -> Vec<String> {
        let first = self.0.guesses(word);
        if first.is_empty() { self.1.guesses(word) } else { first }
    }

    fn learn(&self, word: &str) {
        self.0.learn(word);
        self.1.learn(word);
    }

    fn ignore(&self, word: &str) {
        self.0.ignore(word);
        self.1.ignore(word);
    }

    fn has_learned(&self, word: &str) -> bool {
        self.0.has_learned(word) || self.1.has_learned(word)
    }

    fn unlearn(&self, word: &str) {
        self.0.unlearn(word);
        self.1.unlearn(word);
    }

    fn reverted(&self, word: &str, correction: &str, lang: Option<&str>) {
        self.0.reverted(word, correction, lang);
        self.1.reverted(word, correction, lang);
    }

    fn correction(&self, word: &str, lang: Option<&str>) -> Option<String> {
        self.0.correction(word, lang).or_else(|| self.1.correction(word, lang))
    }
}

/// Char offset of each UTF-16 offset in `text` (macOS and Windows report ranges in UTF-16).
#[cfg(any(target_os = "macos", windows, test))]
pub(crate) fn utf16_to_char(text: &str) -> Vec<usize> {
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, ch) in text.chars().enumerate() {
        for _ in 0..ch.len_utf16() {
            map.push(i);
        }
    }
    map.push(text.chars().count());
    map
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ops::Range;

    use objc2::rc::Retained;
    use objc2_app_kit::{NSCorrectionResponse, NSSpellChecker};
    use objc2_foundation::{NSInteger, NSRange, NSString, NSTextCheckingType};

    pub struct MacSpeller {
        checker: Retained<NSSpellChecker>,
        /// One spell document for the app: Ignore lasts for the session.
        tag: NSInteger,
    }

    impl MacSpeller {
        pub fn new() -> MacSpeller {
            MacSpeller { checker: NSSpellChecker::sharedSpellChecker(), tag: NSSpellChecker::uniqueSpellDocumentTag() }
        }
    }

    impl super::Speller for MacSpeller {
        fn misspelled(&self, text: &str) -> Vec<Range<usize>> {
            if !text.chars().any(char::is_alphabetic) {
                return Vec::new();
            }
            let s = NSString::from_str(text);
            let map = super::utf16_to_char(text);
            let len = map.len() - 1;
            // Not `checkSpellingOfString`: with no language it checks only in the checker's one.
            // SAFETY: no options, no orthography and a null word count are all allowed.
            let results = unsafe {
                self.checker.checkString_range_types_options_inSpellDocumentWithTag_orthography_wordCount(
                    &s,
                    NSRange::new(0, len),
                    NSTextCheckingType::Spelling.0,
                    None,
                    self.tag,
                    None,
                    std::ptr::null_mut(),
                )
            };
            let mut out: Vec<Range<usize>> = results
                .iter()
                .map(|r| r.range())
                .filter(|r| r.length > 0 && r.location < len)
                .map(|r| map[r.location]..map[(r.location + r.length).min(len)])
                .collect();
            out.sort_by_key(|r| r.start);
            out
        }

        fn guesses(&self, word: &str) -> Vec<String> {
            let s = NSString::from_str(word);
            let range = NSRange::new(0, word.encode_utf16().count());
            let guesses = |language: Option<&NSString>| -> Vec<String> {
                self.checker
                    .guessesForWordRange_inString_language_inSpellDocumentWithTag(range, &s, language, self.tag)
                    .map(|a| a.iter().map(|g| g.to_string()).collect())
                    .unwrap_or_default()
            };
            // Guesses come from one language at a time: try the user's spelling languages in order.
            let first = guesses(None);
            if !first.is_empty() {
                return first;
            }
            for language in self.checker.userPreferredLanguages().iter().take(8) {
                let g = guesses(Some(&language));
                if !g.is_empty() {
                    return g;
                }
            }
            Vec::new()
        }

        fn learn(&self, word: &str) {
            self.checker.learnWord(&NSString::from_str(word));
        }

        fn ignore(&self, word: &str) {
            self.checker.ignoreWord_inSpellDocumentWithTag(&NSString::from_str(word), self.tag);
        }

        fn has_learned(&self, word: &str) -> bool {
            self.checker.hasLearnedWord(&NSString::from_str(word))
        }

        fn unlearn(&self, word: &str) {
            self.checker.unlearnWord(&NSString::from_str(word));
        }

        fn reverted(&self, word: &str, correction: &str, lang: Option<&str>) {
            let language = lang.map(NSString::from_str);
            self.checker.recordResponse_toCorrection_forWord_language_inSpellDocumentWithTag(
                NSCorrectionResponse::Reverted,
                &NSString::from_str(correction),
                &NSString::from_str(word),
                language.as_deref(),
                self.tag,
            );
        }

        /// The system's own autocorrection, as Notes and Pages make it.
        fn correction(&self, word: &str, lang: Option<&str>) -> Option<String> {
            let s = NSString::from_str(word);
            let range = NSRange::new(0, word.encode_utf16().count());
            let language = match lang {
                Some(l) => NSString::from_str(l),
                None => self.checker.language(),
            };
            self.checker.correctionForWordRange_inString_language_inSpellDocumentWithTag(range, &s, &language, self.tag).map(|c| c.to_string())
        }
    }
}

/// Test dictionary: words not in it are misspelled; guesses are its words at edit distance 1.
#[cfg(test)]
pub struct WordList {
    words: std::cell::RefCell<rustc_hash::FxHashSet<String>>,
    learned: std::cell::RefCell<rustc_hash::FxHashSet<String>>,
}

#[cfg(test)]
impl WordList {
    pub fn new(words: &str) -> WordList {
        WordList { words: std::cell::RefCell::new(words.split_whitespace().map(str::to_lowercase).collect()), learned: Default::default() }
    }
}

#[cfg(test)]
impl Speller for WordList {
    fn misspelled(&self, text: &str) -> Vec<Range<usize>> {
        let chars: Vec<char> = text.chars().collect();
        let is_word = |c: char| c.is_alphabetic() || c == '\'' || c == '’';
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            if !chars[i].is_alphabetic() {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && is_word(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect::<String>().to_lowercase();
            if !self.words.borrow().contains(&word) {
                out.push(start..i);
            }
        }
        out
    }

    fn guesses(&self, word: &str) -> Vec<String> {
        let w: Vec<char> = word.to_lowercase().chars().collect();
        let near = |c: &Vec<char>| {
            let (a, b) = if c.len() >= w.len() { (c, &w) } else { (&w, c) };
            if a.len() - b.len() > 1 {
                return false;
            }
            let (mut i, mut j, mut edits) = (0, 0, 0);
            while i < a.len() && j < b.len() {
                if a[i] == b[j] {
                    i += 1;
                    j += 1;
                } else {
                    edits += 1;
                    i += 1;
                    if a.len() == b.len() {
                        j += 1;
                    }
                }
            }
            edits + (a.len() - i) <= 1
        };
        let mut out: Vec<String> = self.words.borrow().iter().filter(|c| near(&c.chars().collect())).cloned().collect();
        out.sort();
        out
    }

    fn learn(&self, word: &str) {
        self.words.borrow_mut().insert(word.to_lowercase());
        self.learned.borrow_mut().insert(word.to_string());
    }

    fn ignore(&self, word: &str) {
        self.words.borrow_mut().insert(word.to_lowercase());
    }

    fn has_learned(&self, word: &str) -> bool {
        self.learned.borrow().contains(word)
    }

    fn unlearn(&self, word: &str) {
        if self.learned.borrow_mut().remove(word) {
            self.words.borrow_mut().remove(&word.to_lowercase());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::utf16_to_char;

    #[test]
    fn one_slip_away() {
        use super::one_slip;
        assert!(one_slip("teh", "the"));
        assert!(one_slip("recieve", "receive"));
        assert!(one_slip("frction", "friction"));
        assert!(one_slip("wrld", "world"));
        assert!(one_slip("thhe", "the"));
        assert!(one_slip("Teh", "The"));
        assert!(!one_slip("raskolnkov", "raskolnikovs"));
        assert!(!one_slip("glimmerous", "glamorous"));
        assert!(!one_slip("the", "the"));
    }

    #[test]
    fn utf16_offsets_map_to_chars() {
        // "é" is one UTF-16 unit; "😀" is two.
        assert_eq!(utf16_to_char("é😀a"), vec![0, 1, 1, 2, 3]);
    }

    #[test]
    fn together_a_word_is_wrong_only_when_both_say_so() {
        use super::{Speller, Together, WordList};
        let both = Together(Box::new(WordList::new("most of the friction")), Box::new(WordList::new("the trenie friction")));
        let text = "Most of the frction trenie";
        let chars: Vec<char> = text.chars().collect();
        let wrong = |s: &Together| s.misspelled(text).into_iter().map(|r| chars[r].iter().collect::<String>()).collect::<Vec<_>>();
        assert_eq!(wrong(&both), ["frction"], "the first knows Most, the second trenie");
        assert_eq!(both.guesses("frction"), ["friction"]);
        let second_only = Together(Box::new(WordList::new("")), Box::new(WordList::new("trenie")));
        assert_eq!(second_only.guesses("trenei"), Vec::<String>::new());
        assert_eq!(second_only.guesses("treni"), ["trenie"], "the second's when the first has none");
        both.learn("frction");
        assert!(wrong(&both).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn system_checker_finds_russian_and_english() {
        use super::Speller;
        let speller = super::mac::MacSpeller::new();
        let words = |text: &str| -> Vec<String> {
            let chars: Vec<char> = text.chars().collect();
            speller.misspelled(text).into_iter().map(|r| chars[r].iter().collect()).collect()
        };
        assert_eq!(words("Большая часть трения в писмене происходит."), ["писмене"]);
        assert_eq!(words("Most of the frction comes too erly."), ["frction", "erly"]);
        assert_eq!(words("Он сказал: frction и писмене."), ["frction", "писмене"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn system_checker_autocorrects() {
        use super::Speller;
        let speller = super::mac::MacSpeller::new();
        assert_eq!(speller.correction("teh", Some("en")).as_deref(), Some("the"));
        assert_eq!(speller.correction("recieve", Some("en")).as_deref(), Some("receive"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn system_checker_knows_what_it_has_not_learned() {
        use super::Speller;
        let speller = super::mac::MacSpeller::new();
        // Unlearning a word never learned changes nothing in the writer's dictionary.
        speller.unlearn("qzxvwdostoevsky");
        assert!(!speller.has_learned("qzxvwdostoevsky"));
    }
}
