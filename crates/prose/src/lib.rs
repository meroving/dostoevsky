//! Reading prose without a UI: the text's language, reading ease, passive sentences,
//! echoes, sentence bounds, one thing written two ways, and a word tagger for systems with none.

mod consistency;
mod ease;
mod echo;
mod lang;
mod passive;
mod punct;
mod sentence;
mod tag;
mod token;
mod tidy;
mod typing;

pub use consistency::{consistency, Finding as Inconsistency, Kind as InconsistencyKind, Tally};
pub use ease::{band, ease, stats, syllables, Band, Stats, MIN_WORDS};
pub use echo::{echoes, plain_tokens, Echo, ECHO_WINDOW};
pub use lang::{code, detect, detect_code, front_matter_lang, typing_lang, Lang, CODES};
pub use passive::{is_passive, reads_passive};
pub use punct::{comma_splice, spacing, Found as SpacingFound, Spacing};
pub use sentence::{sentences, Sentence};
pub use tag::tag;
pub use token::{Class, Token};
pub use tidy::{after_delete, after_paste, Fix as TidyFix};
pub use typing::{capitalise_i, dialogue_dash, fix_double_capitals, in_address, in_code, quotes, smart_quote, starts_sentence, Quotes};

/// `None` when the language isn't one the app knows.
pub fn reading(text: &str) -> Option<(Lang, Stats)> {
    let lang = detect(text)?;
    Some((lang, stats(text, lang)))
}
