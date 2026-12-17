//! The document's language (dsky-25vo; mockup `internal/mockups/document-language.html`): guessed
//! beyond the seven, chosen in Statistics for a file (its `doc` record) or a book (`.dostoevsky`),
//! read from front matter, and followed by typing and export.

use super::{TempDir, Ui};
use crate::count::lang_choices;
use crate::project::Kind;

const UKRAINIAN: &str = "Вона вийшла на ґанок і довго дивилася на дорогу, що їй здавалася безкінечною. Їй хотілося йти далі.\n";

/// Picks a language in the open list, scrolling it into view first; `None` is the list's first row.
fn pick(ui: &mut Ui, list: &str, code: Option<&str>) {
    let i = code.map_or(0, |c| lang_choices().iter().position(|k| *k == c).unwrap() + 1);
    for _ in 0..60 {
        let rows = ui.element(list.to_string()).bounds();
        let b = ui.element(("lang-pick", i)).bounds();
        if b.top() >= rows.top() && b.bottom() <= rows.bottom() {
            ui.click_id(("lang-pick", i));
            return;
        }
        ui.wheel_notch(rows.center(), if b.top() < rows.top() { -1. } else { 1. });
    }
    panic!("{code:?} never scrolled into view");
}

fn saved(ui: &Ui) -> String {
    ui.read(|ws, cx| {
        let m = ws.model.read(cx);
        doc_format::serialize(&m.doc, m.layer, &m.kept)
    })
}

fn end(ui: &mut Ui) {
    let n = ui.read(|ws, cx| ws.page.read(cx).index().len());
    ui.caret_at(n);
}

#[test]
fn a_file_chooses_its_language_in_statistics() {
    let mut ui = Ui::open(UKRAINIAN);
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).lang_code(0, cx)), Some("uk"), "guessed from its letters");
    ui.click_id("counter");
    ui.click_id("count-lang");
    assert!(ui.has_element("lang-list"));
    pick(&mut ui, "lang-list", Some("pl"));
    assert!(!ui.has_element("lang-list"), "the list closes");
    assert_eq!(ui.read(|ws, cx| ws.model.read(cx).lang()), Some("pl"));
    let text = saved(&ui);
    assert!(text.contains(r#""lang":"pl""#), "kept in the doc record: {text}");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).lang_code(0, cx)), Some("pl"));
    assert_eq!(ui.read(|ws, cx| ws.export_page_book_for_test(cx).language), Some("pl".to_string()), "export says so");

    // Typing follows it: Polish quotes are „…”-style, like German's.
    ui.keys("escape");
    end(&mut ui);
    ui.type_text(" \"");
    let typed = ui.read(|ws, cx| { let i = ws.page.read(cx).index(); i.slice(0..i.len()).to_string() });
    assert!(typed.ends_with('„'), "{typed:?}");

    // Back to automatic: the record forgets it.
    ui.click_id("counter");
    ui.click_id("count-lang");
    pick(&mut ui, "lang-list", None);
    assert_eq!(ui.read(|ws, cx| ws.model.read(cx).lang()), None);
    assert!(!saved(&ui).contains(r#""lang""#));
}

#[test]
fn front_matter_says_the_language() {
    let ui = Ui::open("---\ntitle: Ніч\nlang: uk\n---\n\nThe night was short.\n");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).chosen_lang(cx)), Some("uk"));
}

#[test]
fn a_book_has_a_language_and_a_chapter_its_own() {
    let d = TempDir::new("book-lang");
    d.file("01-one.md", &format!("# Один\n\n{UKRAINIAN}"));
    d.file("02-two.md", "# Два\n\nShe went out.\n");
    crate::project::write_settings(&d.0, &crate::project::Settings { kind: Kind::Book, notes: None, title: None, author: None, date: None, language: None, look: Default::default() }).unwrap();
    let mut ui = Ui::open_folder(&d.0);
    ui.click_id("counter");
    ui.click_id("count-lang-book");
    assert!(ui.has_element("lang-list-book"));
    pick(&mut ui, "lang-list-book", Some("uk"));
    let settings = std::fs::read_to_string(d.0.join(".dostoevsky")).unwrap();
    assert!(settings.contains("language = \"uk\""), "{settings}");
    assert_eq!(crate::project::language(&d.0), Some("uk"));
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).book_lang), Some("uk"));
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).chosen_lang(cx)), Some("uk"), "the chapter follows its book");

    ui.click_id("count-lang");
    pick(&mut ui, "lang-list", Some("pl"));
    assert_eq!(ui.read(|ws, cx| ws.model.read(cx).lang()), Some("pl"), "a chapter of its own");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).chosen_lang(cx)), Some("pl"));

    ui.click_id("count-lang-book");
    pick(&mut ui, "lang-list-book", None);
    assert!(!std::fs::read_to_string(d.0.join(".dostoevsky")).unwrap().contains("language"), "automatic again");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).book_lang), None);
}

/// A short page emptied and written again in another language is read again at once.
#[test]
fn a_rewritten_page_changes_its_language() {
    let mut ui = Ui::open("Он долго смотрел на дорогу и думал о том, что будет завтра.\n");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).guessed_lang()), Some("ru"));
    ui.keys("cmd-a backspace");
    ui.type_text("She went out to the road and thought about what would be there tomorrow.");
    assert_eq!(ui.read(|ws, cx| ws.page.read(cx).guessed_lang()), Some("en"));
}

/// The language rows fit in Statistics, however long a language's name and the whole's label.
#[test]
fn the_language_rows_fit_the_card() {
    let d = TempDir::new("journal-lang");
    d.file("2026-12-16.md", "Он долго смотрел на дорогу и думал о том, что будет завтра.\n");
    crate::project::write_settings(&d.0, &crate::project::Settings { kind: Kind::Journal, notes: None, title: None, author: None, date: None, language: None, look: Default::default() }).unwrap();
    let mut ui = Ui::open_folder(&d.0);
    ui.type_text("Он долго смотрел на дорогу и думал о том, что будет завтра. ");
    ui.click_id("counter");
    let card = ui.element("count").bounds();
    for id in ["count-lang-book", "count-lang"] {
        let b = ui.element(id).bounds();
        assert!(b.right() <= card.right() && b.left() >= card.left(), "{id} {b:?} outside {card:?}");
    }
    assert!(ui.read(|ws, cx| ws.page.read(cx).guessed_lang()) == Some("ru"));
}
