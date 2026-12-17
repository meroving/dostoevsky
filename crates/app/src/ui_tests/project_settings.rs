//! A project's own page and writing settings (dsky-w8tl): its own Page and Writing under its name in
//! Preferences' sidebar (dsky-xgvl), the window that wears them, and what the menus and keys change in
//! a project window.

use super::prefs::scroll_to;
use super::{TempDir, Ui};

/// Clicks a row in Preferences once it's scrolled into view.
fn click(ui: &mut Ui, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    scroll_to(ui, id.clone());
    ui.click_id(id);
}
use crate::actions::*;
use crate::prefs::{PageOwn, Prefs};
use crate::project::Kind;

fn book() -> TempDir {
    let d = TempDir::new("own-page");
    d.file("01-the-train.md", "# The Train\n\nTowards the end of November, during a thaw, at nine o’clock one morning.\n");
    d.file("02-at-the-general's.md", "# At the General’s\n\nThe prince rang the bell.\n");
    crate::project::write_settings(&d.0, &crate::project::Settings { kind: Kind::Book, notes: None, title: None, author: None, date: None, language: None, look: Default::default() }).unwrap();
    d
}

fn settings_text(d: &TempDir) -> String {
    std::fs::read_to_string(d.0.join(".dostoevsky")).unwrap_or_default()
}

fn line_height(ui: &Ui) -> f32 {
    f32::from(ui.line_height())
}

#[test]
fn a_project_sets_its_own_page_in_project_settings() {
    let d = book();
    let mut ui = Ui::open_folder(&d.0);
    let general = ui.read(|_, cx| Prefs::get(cx).clone());
    assert_eq!(general.font_size, 19.);
    ui.click_id("project-title");
    assert_eq!(ui.element("nav-project-general").selected(), Some(true), "the project's own page");
    assert!(!ui.has_element(("own-size", 0usize)), "Page's rows are Page's");
    ui.click_id("nav-project-page");
    assert_eq!(ui.element(("own-size", 0usize)).selected(), Some(true), "Default until chosen");
    assert!(!ui.has_element("project-use-general"), "nothing to put back yet");

    click(&mut ui, ("own-size", 4usize));
    click(&mut ui, ("own-paragraphs", 2usize));
    assert!(ui.has_element("own-size-caption") && ui.has_element("own-column-caption"));
    ui.click_id("nav-project-writing");
    click(&mut ui, ("own-private", 1usize));
    assert_eq!(ui.read(|ws, _| (ws.project_page().count(false), ws.project_page().count(true))), (2, 1), "Page 2, Writing 1 in the sidebar");
    let text = settings_text(&d);
    assert!(text.contains("font_size = \"21.0\"") && text.contains("paragraphs = \"indented\"") && text.contains("private_mode = \"true\""), "{text}");
    assert_eq!(crate::project::page(&d.0), PageOwn { font_size: Some(21.), paragraphs: Some(crate::prefs::ParagraphLook::Indented), private_mode: Some(true), ..PageOwn::default() });
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).clone()), general, "General is untouched");

    // The window wears them: the page's size, and Private mode hiding the text in writing.
    ui.keys("escape");
    assert!((line_height(&ui) - 21. * general.line_spacing).abs() < 1.5, "line height {}", line_height(&ui));
    assert!(ui.read(|ws, cx| ws.page.read(cx).private_mask(cx).is_some()));
    assert_eq!(ui.read(|ws, cx| ws.page_prefs(cx).font_size), 21.);

    // Page says what the project has of its own; the note opens the project's own Page, or Writing.
    ui.keys("cmd-,");
    ui.click_id("nav-page");
    assert!(ui.has_element("own-note-font_size") && ui.has_element("own-note-paragraphs"));
    assert!(!ui.has_element("own-note-column_chars"), "a row the project follows looks as before");
    ui.click_id("own-note-font_size");
    assert_eq!(ui.element("nav-project-page").selected(), Some(true));
    assert_eq!(ui.element(("own-size", 4usize)).selected(), Some(true));
    // …and a row it follows links back to the app's Page.
    click(&mut ui, "own-column-caption");
    assert_eq!(ui.element("nav-page").selected(), Some(true));
    ui.click_id("nav-writing");
    click(&mut ui, "own-note-private_mode");
    assert_eq!(ui.element("nav-project-writing").selected(), Some(true));

    // Default puts one row back; Use General's Settings puts back its section only, and keeps the theme.
    click(&mut ui, ("own-private", 0usize));
    assert!(!settings_text(&d).contains("private_mode"));
    assert!(!ui.has_element("project-use-general"), "nothing left in Writing");
    click(&mut ui, ("own-smart", 2usize));
    ui.update_window(|ws, _, cx| ws.set_project_look(|l| l.writing = Some("manuscript".into()), cx));
    ui.click_id("nav-project-page");
    click(&mut ui, "project-use-general");
    assert_eq!(crate::project::page(&d.0), PageOwn { smart_punctuation: Some(false), ..PageOwn::default() }, "Writing's stays");
    let text = settings_text(&d);
    assert!(!text.contains("font_size") && text.contains("theme = \"manuscript\""), "{text}");
    ui.click_id("nav-project-writing");
    click(&mut ui, "project-use-general");
    assert!(crate::project::page(&d.0).is_empty());
    ui.keys("escape");
    assert!((line_height(&ui) - 19. * general.line_spacing).abs() < 1.5);
}

#[test]
fn a_window_on_another_document_keeps_general() {
    let d = book();
    let mut ui = Ui::open_folder(&d.0);
    ui.update_window(|ws, _, cx| ws.set_project_page(|o| o.font_size = Some(21.), cx));
    let options = gpui_kit::WindowOptions {
        window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds::new(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)), gpui_kit::size(gpui_kit::px(800.), gpui_kit::px(600.))))),
        ..Default::default()
    };
    let mut other = ui.app.open_window_with_options(options, |window, cx| {
        crate::workspace::Workspace::new(crate::model::DocModel::new(doc_model::Document::from_text("A letter to Anna.\n")), window, cx)
    });
    other.draw();
    ui.draw();
    let spacing = ui.read(|_, cx| Prefs::get(cx).line_spacing);
    let other_lh = other.read(|ws, cx| f32::from(ws.page.read(cx).layout.as_ref().expect("laid out").line_height()));
    assert!((other_lh - 19. * spacing).abs() < 1.5, "the loose page is General's: {other_lh}");
    assert!((line_height(&ui) - 21. * spacing).abs() < 1.5, "the book is its own: {}", line_height(&ui));
}

/// D3: a menu or key changes what the window shows, the project's own value when it has one,
/// else General's; nothing becomes the project's from a menu.
#[test]
fn menus_and_keys_change_what_the_window_shows() {
    let d = book();
    let mut ui = Ui::open_folder(&d.0);
    ui.update_window(|ws, _, cx| ws.set_project_page(|o| o.font_size = Some(21.), cx));

    ui.action(TextSmaller);
    assert_eq!(crate::project::page(&d.0).font_size, Some(19.), "its own size steps");
    ui.action(TextSmaller);
    assert_eq!(crate::project::page(&d.0).font_size, Some(17.));
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).font_size), 19., "General's stays");
    ui.action(TextDefaultSize);
    assert_eq!(crate::project::page(&d.0).font_size, Some(19.), "still its own");

    let typewriter = ui.read(|_, cx| Prefs::get(cx).typewriter);
    ui.action(ToggleTypewriter);
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).typewriter), !typewriter, "a setting it follows changes in General");
    assert_eq!(crate::project::page(&d.0).typewriter, None);
    ui.action(AlignJustified);
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).alignment), crate::prefs::Alignment::Justified);
    assert_eq!(crate::project::page(&d.0).alignment, None);

    // View → Theme follows the same rule: General's while the project follows it, else the project's.
    ui.action(SelectTheme { id: "aurora".into() });
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).theme.clone()), "aurora");
    assert_eq!(ui.read(|ws, _| ws.project_look().writing), None);
    ui.update_window(|ws, _, cx| ws.set_project_look(|l| l.writing = Some("manuscript".into()), cx));
    ui.action(SelectTheme { id: "petersburg".into() });
    assert_eq!(ui.read(|ws, _| ws.project_look().writing).as_deref(), Some("petersburg"));
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).theme.clone()), "aurora");
    ui.action(SelectTheme { id: String::new() });
    assert_eq!(ui.read(|ws, _| ws.project_look().writing), None, "Default follows General again");
}

/// A window with no project: the keys change General's, as before.
#[test]
fn keys_outside_a_project_change_general() {
    let mut ui = Ui::open("A page.\n");
    ui.action(TextBigger);
    assert_eq!(ui.read(|_, cx| Prefs::get(cx).font_size), 21.);
    ui.action(TogglePrivate);
    assert!(ui.read(|_, cx| Prefs::get(cx).private_mode));
}
