use std::cell::RefCell;
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A language as `prose::CODES` names it (dsky-25vo).
type Code = &'static str;

type Cache = FxHashMap<(Code, String), Rc<[usize]>>;

thread_local! {
    static WORDS: RefCell<Cache> = RefCell::new(FxHashMap::default());
}

/// Char indices `word` may break before, ascending; empty without a dictionary for `lang`.
pub fn breaks(word: &str, lang: Code) -> Rc<[usize]> {
    WORDS.with(|w| {
        let mut w = w.borrow_mut();
        if let Some(b) = w.get(&(lang, word.to_string())) {
            return b.clone();
        }
        if w.len() > 20_000 {
            w.clear();
        }
        let b: Rc<[usize]> = sys::breaks(word, lang).into();
        w.insert((lang, word.to_string()), b.clone());
        b
    })
}

#[cfg(target_os = "macos")]
mod sys {
    use std::cell::RefCell;
    use rustc_hash::FxHashMap;
    use std::ffi::c_void;

    type CFIndex = isize;
    type Ref = *const c_void;

    #[repr(C)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCharacters(alloc: Ref, chars: *const u16, len: CFIndex) -> Ref;
        fn CFLocaleCreate(alloc: Ref, id: Ref) -> Ref;
        fn CFStringIsHyphenationAvailableForLocale(locale: Ref) -> u8;
        fn CFStringGetHyphenationLocationBeforeIndex(s: Ref, location: CFIndex, limit: CFRange, options: usize, locale: Ref, ch: *mut u32) -> CFIndex;
        fn CFRelease(cf: Ref);
    }

    fn cf_string(s: &str) -> Ref {
        let u: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: `u` outlives the call, which copies it.
        unsafe { CFStringCreateWithCharacters(std::ptr::null(), u.as_ptr(), u.len() as CFIndex) }
    }

    thread_local! {
        /// `None`: no dictionary.
        static LOCALES: RefCell<FxHashMap<&'static str, Option<usize>>> = RefCell::new(FxHashMap::default());
    }

    fn locale(lang: &'static str) -> Option<Ref> {
        LOCALES.with(|l| {
            *l.borrow_mut().entry(lang).or_insert_with(|| {
                let id = match lang {
                    "en" => "en_US",
                    "ru" => "ru_RU",
                    "de" => "de_DE",
                    "fr" => "fr_FR",
                    "es" => "es_ES",
                    "it" => "it_IT",
                    "pt" => "pt_BR",
                    other => other,
                };
                let s = cf_string(id);
                // SAFETY: plain CoreFoundation calls on objects made here; `s` is released once.
                unsafe {
                    let loc = CFLocaleCreate(std::ptr::null(), s);
                    CFRelease(s);
                    if loc.is_null() {
                        return None;
                    }
                    if CFStringIsHyphenationAvailableForLocale(loc) == 0 {
                        CFRelease(loc);
                        return None;
                    }
                    Some(loc as usize)
                }
            })
        })
        .map(|p| p as Ref)
    }

    pub fn breaks(word: &str, lang: &'static str) -> Vec<usize> {
        let Some(loc) = locale(lang) else { return Vec::new() };
        let mut at = Vec::new();
        let mut n = 0;
        for c in word.chars() {
            at.push(n);
            n += c.len_utf16();
        }
        let s = cf_string(word);
        let mut out = Vec::new();
        let mut before = n as CFIndex;
        // SAFETY: `s` and `loc` are live CoreFoundation objects; `s` is released once.
        unsafe {
            loop {
                let p = CFStringGetHyphenationLocationBeforeIndex(s, before, CFRange { location: 0, length: n as CFIndex }, 0, loc, std::ptr::null_mut());
                if p <= 0 || p >= before {
                    break;
                }
                if let Ok(i) = at.binary_search(&(p as usize)) {
                    out.push(i);
                }
                before = p;
            }
            CFRelease(s);
        }
        out.reverse();
        out
    }
}

#[cfg(not(target_os = "macos"))]
use patterns as sys;

/// Off the Mac (dsky-fbso.5): TeX's hyphenation patterns, through `hypher`, with each
/// language's own least letters before and after a break. On the Mac only its tests.
#[cfg(any(not(target_os = "macos"), test))]
mod patterns {
    pub fn breaks(word: &str, lang: &'static str) -> Vec<usize> {
        let iso = if lang == "nb" { "no" } else { lang };
        let Some(lang) = iso.as_bytes().try_into().ok().and_then(hypher::Lang::from_iso) else { return Vec::new() };
        let mut out = Vec::new();
        let mut at = 0;
        let mut syllables = hypher::hyphenate(word, lang).peekable();
        while let Some(s) = syllables.next() {
            at += s.chars().count();
            if syllables.peek().is_some() {
                out.push(at);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::breaks;

    fn shown(word: &str, lang: &'static str) -> String {
        let b = breaks(word, lang);
        word.chars().enumerate().flat_map(|(i, c)| if b.contains(&i) { vec!['-', c] } else { vec![c] }).collect()
    }

    #[test]
    fn the_system_dictionaries_break_words() {
        let en = shown("hesitation", "en");
        assert!(en.contains('-') && en.replace('-', "") == "hesitation", "{en}");
        let ru = shown("непременно", "ru");
        assert!(ru.contains('-') && ru.replace('-', "") == "непременно", "{ru}");
        assert!(breaks("a", "en").is_empty());
    }

    /// What every system's page and PDF break by off the Mac.
    #[test]
    fn the_patterns_break_each_language() {
        let shown = |word: &str, lang: &'static str| -> String {
            let b = super::patterns::breaks(word, lang);
            word.chars().enumerate().flat_map(|(i, c)| if b.contains(&i) { vec!['-', c] } else { vec![c] }).collect()
        };
        assert_eq!(shown("hesitation", "en"), "hes-i-ta-tion");
        assert_eq!(shown("Hypochondria", "en"), "Hypochon-dria");
        assert_eq!(shown("непременно", "ru"), "непре-мен-но");
        assert_eq!(shown("Rechtschreibung", "de"), "Recht-schrei-bung");
        for lang in ["fr", "es", "it", "pt"] {
            assert!(shown("communication", lang).contains('-'), "{lang}");
        }
        assert!(shown("незалежність", "uk").contains('-'), "Ukrainian too");
        assert!(shown("rzeczywistość", "pl").contains('-'), "and Polish");
        assert!(super::patterns::breaks("a", "en").is_empty());
        assert!(super::patterns::breaks("", "ru").is_empty());
    }

    #[test]
    fn breaks_are_ascending_char_indices() {
        let b = breaks("отворенной", "ru");
        assert!(b.windows(2).all(|w| w[0] < w[1]), "{b:?}");
        assert!(b.iter().all(|&i| i > 0 && i < "отворенной".chars().count()));
    }
}
