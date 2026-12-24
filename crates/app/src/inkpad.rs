//! Inkpad's offline writing help for English pages: the grey next-word suggestion and completion
//! (Tab takes it) and autocorrect of finished words. The word lists and bigram counts are
//! Inkpad's, embedded gzipped; they load on a background thread at launch and are used once
//! ready. What the writer types is learned into `inkpad-learned.json` in the support folder.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::autocorrect::Checker;
use crate::predict::Model;

const WORDS: &[u8] = include_bytes!("../assets/inkpad/words.txt.gz");
const BIGRAMS: &[u8] = include_bytes!("../assets/inkpad/bigrams.txt.gz");
const CORPUS: &str = include_str!("../assets/inkpad/corpus.txt");

pub struct Engines {
    pub checker: Checker,
    pub model: Model,
}
static ENGINES: OnceLock<Engines> = OnceLock::new();
/// Words the writer undid a correction of in this session: not corrected again.
static IGNORED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Starts building the engines on a background thread, so the first page is never held up.
pub fn load_in_background() {
    std::thread::spawn(|| {
        engines();
    });
}

/// The engines, once built (`None` while still loading).
pub fn ready() -> Option<&'static Engines> {
    ENGINES.get()
}

fn engines() -> &'static Engines {
    ENGINES.get_or_init(build)
}

fn build() -> Engines {
    let words = gunzip(WORDS);
    let bigrams = gunzip(BIGRAMS);
    let engines = Engines { checker: Checker::new(&words), model: Model::new(&words, &bigrams, CORPUS) };
    if let Some(json) = learned_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        let _ = engines.model.import(&json);
    }
    engines
}

fn gunzip(bytes: &[u8]) -> String {
    let mut out = String::new();
    flate2::read::GzDecoder::new(bytes).read_to_string(&mut out).expect("embedded word list is valid gzip");
    out
}

fn learned_path() -> Option<PathBuf> {
    crate::files::support_dir().map(|d| d.join("inkpad-learned.json"))
}

/// Writes what the writer has taught the suggestions, on quit.
pub fn save_learned() {
    let (Some(e), Some(path)) = (ready(), learned_path()) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, e.model.export());
}

/// A correction the writer undid: the word is left as typed for the rest of the session.
pub fn ignore_correction(word: &str) {
    IGNORED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(word.to_lowercase());
}

pub fn is_ignored(word: &str) -> bool {
    IGNORED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::engines;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    // The same expectations as Inkpad's predict_test.go and spell_test.go, on the embedded tables.
    #[test]
    fn next_words_match_inkpad() {
        let m = &engines().model;
        for (before, want) in [("thank", "you"), ("i am looking", "forward"), ("please let me", "know"), ("how are", "you")] {
            assert_eq!(m.next(&words(before)), want, "after {before:?}");
        }
    }

    #[test]
    fn corrections_match_inkpad() {
        let e = engines();
        for (typed, prev, start, want) in [
            ("fhon", "my", false, "phone"),
            ("fone", "my", false, "phone"),
            ("helo", "", true, "hello"),
            ("Helo", "", true, "Hello"),
            ("teh", "", false, "the"),
            ("wrod", "the", false, "word"),
            ("helllo", "", false, "hello"),
            ("becuase", "", false, "because"),
            ("freind", "my", false, "friend"),
            ("tommorow", "", false, "tomorrow"),
            ("wirld", "the", false, "world"),
            ("busines", "my", false, "business"),
            ("i", "", false, "I"),
            ("dont", "", false, "don't"),
            ("definately", "", false, "definitely"),
            ("mesage", "your", false, "message"),
            ("thnaks", "", false, "thanks"),
        ] {
            assert_eq!(e.checker.correct(typed, prev, start, &e.model).as_deref(), Some(want), "{typed:?} after {prev:?}");
        }
    }

    #[test]
    fn real_words_are_left_alone() {
        let e = engines();
        for w in [
            "hello", "phone", "fan", "NASA", "iPhone", "Kehinde", "google", "Nigeria", "colour", "color", "golang", "abeg", "a", "don't", "John's", "abc123",
            "organise", "organize",
        ] {
            assert!(e.checker.correct(w, "the", false, &e.model).is_none(), "{w} was changed");
        }
    }
}
