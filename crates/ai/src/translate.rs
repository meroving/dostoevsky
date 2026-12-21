//! Translate (a Review pass): each paragraph in scope into another language, offered as an
//! alternative of that paragraph. The text goes as numbered paragraphs, a long one in parts of
//! whole paragraphs; the reply is `{n, text}` per paragraph, checked against the numbers sent.
//! A reply that leaves paragraphs out is followed by an ask for just those.

use std::ops::Range;

use l10n::tr;
use serde_json::{json, Value};

use crate::client::{AiError, ChatRequest};
use crate::segment::Sentence;

/// A language the pass offers: its code, its own name (on chips and in the list), and its
/// English name (in the ask).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub own: &'static str,
    pub english: &'static str,
}

const fn lang(code: &'static str, own: &'static str, english: &'static str) -> Language {
    Language { code, own, english }
}

/// The app's seven languages first, then the others by their own names.
pub const LANGUAGES: [Language; 31] = [
    lang("en", "English", "English"),
    lang("de", "Deutsch", "German"),
    lang("es", "Español", "Spanish"),
    lang("fr", "Français", "French"),
    lang("it", "Italiano", "Italian"),
    lang("pt", "Português", "Portuguese"),
    lang("ru", "Русский", "Russian"),
    lang("id", "Bahasa Indonesia", "Indonesian"),
    lang("cs", "Čeština", "Czech"),
    lang("da", "Dansk", "Danish"),
    lang("hu", "Magyar", "Hungarian"),
    lang("nl", "Nederlands", "Dutch"),
    lang("nb", "Norsk", "Norwegian"),
    lang("pl", "Polski", "Polish"),
    lang("ro", "Română", "Romanian"),
    lang("fi", "Suomi", "Finnish"),
    lang("sv", "Svenska", "Swedish"),
    lang("vi", "Tiếng Việt", "Vietnamese"),
    lang("tr", "Türkçe", "Turkish"),
    lang("el", "Ελληνικά", "Greek"),
    lang("bg", "Български", "Bulgarian"),
    lang("uk", "Українська", "Ukrainian"),
    lang("he", "עברית", "Hebrew"),
    lang("ar", "العربية", "Arabic"),
    lang("hi", "हिन्दी", "Hindi"),
    lang("th", "ไทย", "Thai"),
    lang("ko", "한국어", "Korean"),
    lang("ja", "日本語", "Japanese"),
    lang("zh-Hans", "简体中文", "Simplified Chinese"),
    lang("zh-Hant", "繁體中文", "Traditional Chinese"),
    lang("ca", "Català", "Catalan"),
];

/// How many of `LANGUAGES` are the app's own.
pub const APP_LANGUAGES: usize = 7;

/// Suggestions fill the chips your languages haven't taken, after the app's language.
const SUGGESTED: [&str; 7] = ["en", "es", "fr", "de", "pt", "it", "ru"];

/// How many languages are remembered.
pub const REMEMBERED: usize = 8;

impl Language {
    pub fn by_code(code: &str) -> Option<&'static Language> {
        LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(code)).or_else(|| LANGUAGES.iter().find(|l| l.code == base(code)))
    }

    /// The name in the app's language, for sentences ("Translating into German…").
    pub fn ui_name(&self) -> &'static str {
        match self.code {
            "en" => tr!("English"),
            "de" => tr!("German"),
            "es" => tr!("Spanish"),
            "fr" => tr!("French"),
            "it" => tr!("Italian"),
            "pt" => tr!("Portuguese"),
            "ru" => tr!("Russian"),
            "id" => tr!("Indonesian"),
            "cs" => tr!("Czech"),
            "da" => tr!("Danish"),
            "hu" => tr!("Hungarian"),
            "nl" => tr!("Dutch"),
            "nb" => tr!("Norwegian"),
            "pl" => tr!("Polish"),
            "ro" => tr!("Romanian"),
            "fi" => tr!("Finnish"),
            "sv" => tr!("Swedish"),
            "vi" => tr!("Vietnamese"),
            "tr" => tr!("Turkish"),
            "el" => tr!("Greek"),
            "bg" => tr!("Bulgarian"),
            "uk" => tr!("Ukrainian"),
            "he" => tr!("Hebrew"),
            "ar" => tr!("Arabic"),
            "hi" => tr!("Hindi"),
            "th" => tr!("Thai"),
            "ko" => tr!("Korean"),
            "ja" => tr!("Japanese"),
            "zh-Hans" => tr!("Simplified Chinese"),
            "zh-Hant" => tr!("Traditional Chinese"),
            "ca" => tr!("Catalan"),
            _ => self.english,
        }
    }

    /// Typed in the list's field: the start of a word of its own, English or app-language name,
    /// or its code (`ger`, `deu`, `нем` and `de` all find Deutsch).
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let code = self.code.to_lowercase();
        code == q
            || [self.own, self.english, self.ui_name()].iter().any(|name| {
                let name = name.to_lowercase();
                name.starts_with(&q) || name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q))
            })
    }
}

/// `pt-BR` → `pt`.
fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

fn same(a: &str, b: &str) -> bool {
    base(a).eq_ignore_ascii_case(base(b))
}

/// The chips, in order: the languages you translated into lately (`recent`, most recent first),
/// then suggestions (the app's language `ui`, English, Spanish…) for the places left. The text's
/// own language (`text`) is never offered.
pub fn chips(recent: &[String], ui: &str, text: Option<&str>, n: usize) -> Vec<&'static Language> {
    let mut out: Vec<&'static Language> = Vec::new();
    let suggested = std::iter::once(ui).chain(SUGGESTED);
    for code in recent.iter().map(String::as_str).chain(suggested) {
        if out.len() >= n {
            break;
        }
        let Some(l) = Language::by_code(code) else { continue };
        if text.is_some_and(|t| same(t, l.code)) || out.iter().any(|o| o.code == l.code) {
            continue;
        }
        out.push(l);
    }
    out
}

/// `code` to the front of the remembered languages.
pub fn remember(recent: &mut Vec<String>, code: &str) {
    recent.retain(|c| c != code);
    recent.insert(0, code.to_string());
    recent.truncate(REMEMBERED);
}

/// What one group will hold: a paragraph's sentences in scope, from the first to the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Display chars in the document.
    pub range: Range<usize>,
    pub text: String,
}

/// The sentences in scope, a paragraph at a time.
pub fn units(text: &[char], sentences: &[Sentence]) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut para = None;
    for s in sentences {
        match out.last_mut() {
            Some(u) if para == Some(s.paragraph) => u.range.end = s.range.end,
            _ => out.push(Unit { range: s.range.clone(), text: String::new() }),
        }
        para = Some(s.paragraph);
    }
    for u in &mut out {
        u.text = text[u.range.clone()].iter().collect();
    }
    out
}

/// About this many words go in one request.
pub const PART_WORDS: usize = 1500;

/// Whole units per request, about `words` words each (a longer unit goes alone).
pub fn parts(units: &[Unit], words: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut count) = (0, 0);
    for (i, u) in units.iter().enumerate() {
        let n = english::word_count(&u.text);
        if i > start && count + n > words {
            out.push(start..i);
            start = i;
            count = 0;
        }
        count += n;
    }
    if start < units.len() {
        out.push(start..units.len());
    }
    out
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {"paragraphs": {"type": "array", "items": {
            "type": "object",
            "properties": {
                "n": {"type": "integer", "description": "The paragraph number, as in [n]."},
                "text": {"type": "string", "description": "The whole paragraph, translated."}
            },
            "required": ["n", "text"],
            "additionalProperties": false
        }}},
        "required": ["paragraphs"],
        "additionalProperties": false
    })
}

/// One part: `units` numbered from 1, with `before` (the paragraph ahead of the part) for context.
pub fn request(model: &str, to: &Language, title: Option<&str>, before: Option<&str>, units: &[Unit]) -> ChatRequest {
    ask(model, to, title, before, &[], units)
}

/// `so_far`: the part's paragraphs already translated, so the rest reads like them.
fn ask(model: &str, to: &Language, title: Option<&str>, before: Option<&str>, so_far: &[&str], units: &[Unit]) -> ChatRequest {
    let lang = to.english;
    let system = format!(
        "You are a literary translator. Translate a writer's draft into {lang}. The draft comes as numbered paragraphs, [n] before each. \
         Translate each paragraph as a whole, the way a good literary translator would: keep its meaning, the writer's voice, register, tense and rhythm. \
         Inside a paragraph you may join, split or reorder sentences when {lang} reads better that way; never move anything across paragraphs, \
         and never leave anything out or add anything. Keep names as they are. Use {lang}'s own punctuation and typography for quotes and dialogue. \
         Keep Markdown marks (*, _, `, links) around the words they belong to. \
         A paragraph already in {lang} comes back exactly as it is. \
         Reply with JSON only, every paragraph once, shaped like {{\"paragraphs\": [{{\"n\": 1, \"text\": \"…\"}}]}}."
    );
    let mut user = String::new();
    if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
        user.push_str(&format!("Title: {}\n\n", t.trim()));
    }
    if let Some(b) = before.filter(|b| !b.trim().is_empty()) {
        user.push_str(&format!("Just before (for context, don't translate it): {}\n\n", b.trim()));
    }
    if !so_far.is_empty() {
        user.push_str(&format!("Around these, already translated (keep their words for the same things; don't send them back):\n{}\n\n", so_far.join("\n")));
    }
    for (i, u) in units.iter().enumerate() {
        user.push_str(&format!("[{}] {}\n\n", i + 1, u.text.trim()));
    }
    let chars: usize = units.iter().map(|u| u.text.chars().count()).sum();
    // Room for the longest languages and the JSON around them.
    let room = (chars * 2 + 400).min(32000) as u32;
    ChatRequest { model: model.to_string(), system, user, schema: Some(("paragraphs".into(), schema())), max_tokens: Some(room) }
}

/// What came back for one part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translated {
    /// (index into the part's units, its translation).
    pub done: Vec<(usize, String)>,
    /// Units that came back as they were: already in the language.
    pub same: usize,
    /// Indices of the units the reply left out (or sent back empty).
    pub missing: Vec<usize>,
}

/// Numbers out of range, repeats and empty texts are dropped.
pub fn parse(reply: &str, units: &[Unit]) -> Result<Translated, AiError> {
    let v = crate::json_object(reply).ok_or_else(|| AiError::BadReply("no JSON".into()))?;
    let items = v["paragraphs"].as_array().ok_or_else(|| AiError::BadReply("no paragraphs".into()))?;
    let mut out = Translated::default();
    let mut seen = vec![false; units.len()];
    let mut back = vec![false; units.len()];
    for it in items {
        let n = it["n"].as_i64().or_else(|| it["n"].as_str().and_then(|s| s.trim_matches(|c| c == '[' || c == ']').parse().ok())).unwrap_or(0);
        let Some(i) = usize::try_from(n).ok().and_then(|n| n.checked_sub(1)).filter(|&i| i < units.len()) else { continue };
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let text = it["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        back[i] = true;
        if loose(text) == loose(&units[i].text) {
            out.same += 1;
            continue;
        }
        // One paragraph stays one line on the page.
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        out.done.push((i, text));
    }
    out.done.sort_by_key(|(i, _)| *i);
    out.missing = (0..units.len()).filter(|&i| !back[i]).collect();
    Ok(out)
}

/// Asks after a reply that left paragraphs out: models sometimes stop early (Gemini, after two of
/// seventeen), and asking again for the rest gets them.
pub const ASK_AGAIN: usize = 2;

/// One part translated: the ask, then up to `ASK_AGAIN` more for what each reply left out, with
/// the part's translations so far as context. Fails only if the first ask does; a later ask that
/// fails or brings nothing new leaves the rest missing.
pub fn part(
    model: &str,
    to: &Language,
    title: Option<&str>,
    before: Option<&str>,
    units: &[Unit],
    mut chat: impl FnMut(&ChatRequest) -> Result<String, AiError>,
) -> Result<Translated, AiError> {
    let mut out = chat(&request(model, to, title, before, units)).and_then(|r| parse(&r, units))?;
    for _ in 0..ASK_AGAIN {
        if out.missing.is_empty() {
            break;
        }
        let rest: Vec<Unit> = out.missing.iter().map(|&i| units[i].clone()).collect();
        let so_far: Vec<&str> = out.done.iter().map(|(_, t)| t.as_str()).collect();
        let Ok(again) = chat(&ask(model, to, title, before, &so_far, &rest)).and_then(|r| parse(&r, &rest)) else { break };
        if again.done.is_empty() && again.same == 0 {
            break;
        }
        let map = std::mem::take(&mut out.missing);
        out.same += again.same;
        out.done.extend(again.done.into_iter().map(|(i, t)| (map[i], t)));
        out.done.sort_by_key(|(i, _)| *i);
        out.missing = again.missing.into_iter().map(|i| map[i]).collect();
    }
    Ok(out)
}

/// Spaces and quote shapes aside.
fn loose(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{00AB}' | '\u{00BB}' => '"',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segment::sentences;

    fn doc(t: &str) -> (Vec<char>, Vec<Unit>) {
        let c: Vec<char> = t.chars().collect();
        let u = units(&c, &sentences(t, 0..c.len()));
        (c, u)
    }

    #[test]
    fn chips_follow_what_was_used() {
        let codes = |v: Vec<&Language>| v.iter().map(|l| l.code).collect::<Vec<_>>();
        assert_eq!(codes(chips(&[], "en", Some("en"), 3)), ["es", "fr", "de"], "first run: the text's language is skipped");
        assert_eq!(codes(chips(&[], "ru", Some("ru"), 3)), ["en", "es", "fr"]);
        assert_eq!(codes(chips(&[], "ru", Some("en"), 3)), ["ru", "es", "fr"], "the app's language first");
        let mut recent = Vec::new();
        remember(&mut recent, "de");
        assert_eq!(codes(chips(&recent, "en", Some("en"), 3)), ["de", "es", "fr"]);
        remember(&mut recent, "it");
        remember(&mut recent, "de");
        assert_eq!(codes(chips(&recent, "en", Some("en"), 3)), ["de", "it", "es"], "two used lately both stay");
        remember(&mut recent, "ja");
        assert_eq!(codes(chips(&recent, "en", Some("en"), 3)), ["ja", "de", "it"]);
        assert_eq!(codes(chips(&recent, "en", Some("ja"), 3)), ["de", "it", "en"], "a Japanese text skips Japanese");
        assert_eq!(codes(chips(&recent, "pt-BR", None, 2)), ["ja", "de"]);
        for c in ["a", "b", "c", "d", "e", "f", "g", "h", "i"] {
            remember(&mut recent, c);
        }
        assert_eq!(recent.len(), REMEMBERED);
    }

    #[test]
    fn the_list_finds_a_language_by_any_name() {
        let de = Language::by_code("de").unwrap();
        for q in ["ger", "deu", "De", "german", ""] {
            assert!(de.matches(q), "{q}");
        }
        assert!(!de.matches("fr"));
        assert!(Language::by_code("zh-Hans").unwrap().matches("chinese"));
        assert!(Language::by_code("id").unwrap().matches("indo"));
        assert_eq!(Language::by_code("pt-BR").unwrap().code, "pt");
        assert_eq!(LANGUAGES.iter().map(|l| l.code).collect::<rustc_hash::FxHashSet<_>>().len(), LANGUAGES.len());
    }

    #[test]
    fn units_are_paragraphs_without_their_markers() {
        let (_, u) = doc("# Title\n\nOne. Two.\n\n- Item one.\nLast line.");
        let texts: Vec<&str> = u.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(texts, ["Title", "One. Two.", "Item one.", "Last line."]);
        let t = "One. Two. Three.";
        let c: Vec<char> = t.chars().collect();
        let part = units(&c, &sentences(t, 5..c.len()));
        assert_eq!(part[0].text, "Two. Three.", "a selection takes the sentences it touches");
    }

    #[test]
    fn parts_keep_paragraphs_whole() {
        let (_, u) = doc("one two three\n\nfour five\n\nsix seven eight nine\n\nten");
        assert_eq!(parts(&u, 5), [0..2, 2..4]);
        assert_eq!(parts(&u, 3), [0..1, 1..2, 2..3, 3..4], "a longer one goes alone");
        assert_eq!(parts(&u, 100), vec![0..4]);
        assert_eq!(parts(&u[..0], 5), Vec::<Range<usize>>::new());
    }

    #[test]
    fn the_reply_is_checked_against_the_numbers_sent() {
        let (_, u) = doc("Hello there.\n\nAlready Deutsch.\n\nGood night.\n\nGone.");
        let reply = r#"```json
{"paragraphs":[{"n":3,"text":"Gute   Nacht."},{"n":1,"text":"Hallo zusammen."},{"n":1,"text":"twice"},
{"n":2,"text":"Already Deutsch."},{"n":9,"text":"out of range"},{"n":4,"text":"  "}]}
```"#;
        let t = parse(reply, &u).unwrap();
        assert_eq!(t.done, [(0, "Hallo zusammen.".to_string()), (2, "Gute Nacht.".to_string())]);
        assert_eq!(t.same, 1);
        assert_eq!(t.missing, [3], "sent back empty: still to do");
        assert!(matches!(parse("sorry", &u), Err(AiError::BadReply(_))));
    }

    fn reply(items: &[(usize, &str)]) -> String {
        json!({"paragraphs": items.iter().map(|(n, t)| json!({"n": n, "text": t})).collect::<Vec<_>>()}).to_string()
    }

    #[test]
    fn what_a_reply_leaves_out_is_asked_for_again() {
        let (_, u) = doc("Один.\n\nДва.\n\nThree.\n\nЧетыре.");
        let en = Language::by_code("en").unwrap();
        let mut asked: Vec<String> = Vec::new();
        let mut replies = vec![reply(&[(1, "One.")]), reply(&[(1, "Two."), (2, "Three.")]), reply(&[(1, "Four.")])].into_iter();
        let t = part("m", en, None, None, &u, |r| {
            asked.push(r.user.clone());
            Ok(replies.next().unwrap())
        })
        .unwrap();
        assert_eq!(t.done, [(0, "One.".to_string()), (1, "Two.".to_string()), (3, "Four.".to_string())]);
        assert_eq!((t.same, t.missing.clone()), (1, vec![]));
        assert_eq!(asked.len(), 3);
        assert!(asked[1].contains("already translated") && asked[1].contains("\nOne.\n"), "{}", asked[1]);
        assert!(asked[1].contains("[1] Два.\n\n[2] Three.\n\n[3] Четыре.") && !asked[1].contains("Один"), "only the rest, numbered anew: {}", asked[1]);
        assert!(asked[2].contains("[1] Четыре.") && !asked[2].contains("[2]"), "{}", asked[2]);
    }

    #[test]
    fn asking_again_stops_when_it_brings_nothing_or_fails() {
        let (_, u) = doc("Один.\n\nДва.\n\nТри.");
        let en = Language::by_code("en").unwrap();
        let mut n = 0;
        let t = part("m", en, None, None, &u, |_| {
            n += 1;
            Ok(if n == 1 { reply(&[(1, "One.")]) } else { reply(&[]) })
        })
        .unwrap();
        assert_eq!((n, t.done.len(), t.missing.clone()), (2, 1, vec![1, 2]), "nothing new: no third ask");
        let mut n = 0;
        let t = part("m", en, None, None, &u, |_| {
            n += 1;
            if n == 1 { Ok(reply(&[(2, "Two.")])) } else { Err(AiError::RateLimited) }
        })
        .unwrap();
        assert_eq!((t.done, t.missing), (vec![(1, "Two.".to_string())], vec![0, 2]), "a failed second ask keeps what came");
        assert_eq!(part("m", en, None, None, &u, |_| Err(AiError::RateLimited)), Err(AiError::RateLimited));
        let mut n = 0;
        part("m", en, None, None, &u, |_| {
            n += 1;
            Ok(reply(&[(1, "One."), (2, "Два."), (3, "Three.")]))
        })
        .unwrap();
        assert_eq!(n, 1, "all back, one in Russian as it was: no second ask");
    }

    #[test]
    fn the_request_numbers_paragraphs_and_names_the_language() {
        let (_, u) = doc("Один. Два.\n\nТри.");
        let r = request("m", Language::by_code("en").unwrap(), Some("Глава"), Some("Before."), &u);
        assert!(r.system.contains("into English") && r.system.contains("never move anything across paragraphs"));
        assert!(r.user.starts_with("Title: Глава\n\nJust before (for context, don't translate it): Before.\n\n[1] Один. Два.\n\n[2] Три."));
        assert!(r.schema.unwrap().1.to_string().contains("\"paragraphs\""));
    }
}
