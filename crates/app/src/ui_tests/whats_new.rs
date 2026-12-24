//! dsky-a8n.25: What's new, a card once after an update.

use gpui_kit::{Bounds, Pixels};

use crate::actions::ShowWhatsNew;
use crate::prefs::Prefs;
use crate::ui_tests::Ui;
use crate::whats_new::{self, pretend_version};

/// A window on 1.2.0, the last run having been `seen`.
fn launched(seen: Option<&str>, first_launch: bool) -> Ui {
    pretend_version(Some("1.2.0"));
    let mut ui = Ui::open("Nothing is lost. You just decide later.\n");
    ui.set_prefs(|p| p.last_seen_version = seen.map(str::to_string));
    ui.app.update(|cx| whats_new::launched(first_launch, cx));
    ui.draw();
    ui
}

fn card(ui: &mut Ui) -> Option<Bounds<Pixels>> {
    ui.has_element("whats-new").then(|| ui.element("whats-new").bounds())
}

fn seen(ui: &Ui) -> Option<String> {
    ui.read(|_, cx| Prefs::get(cx).last_seen_version.clone())
}

#[test]
fn after_an_update_the_card_shows_once() {
    let mut ui = launched(Some("1.1.0"), false);
    let b = card(&mut ui).expect("the card");
    assert_eq!(seen(&ui).as_deref(), Some("1.2.0"), "remembered as soon as it shows");
    assert!(ui.app.update(|cx| whats_new::shown_at_launch(cx)), "the Updated to line stays away");
    // Lower right, inside the window.
    assert!(f32::from(b.left()) > 1180. / 2. && f32::from(b.right()) <= 1180. && f32::from(b.bottom()) <= 860.);
    ui.click_id("whats-new-close");
    assert!(card(&mut ui).is_none());
    // The next launch: nothing.
    ui.app.update(|cx| whats_new::launched(false, cx));
    ui.draw();
    assert!(card(&mut ui).is_none());
}

#[test]
fn from_1_1_which_kept_no_version() {
    let mut ui = launched(None, false);
    assert!(card(&mut ui).is_some());
}

#[test]
fn not_on_a_first_launch() {
    let mut ui = launched(None, true);
    assert!(card(&mut ui).is_none());
    assert_eq!(seen(&ui).as_deref(), Some("1.2.0"));
}

#[test]
fn not_for_a_patch_with_nothing_to_say() {
    pretend_version(Some("1.2.1"));
    let mut ui = Ui::open("Text.\n");
    ui.set_prefs(|p| p.last_seen_version = Some("1.2.0".into()));
    ui.app.update(|cx| whats_new::launched(false, cx));
    ui.draw();
    assert!(card(&mut ui).is_none());
    assert_eq!(seen(&ui).as_deref(), Some("1.2.1"));
}

#[test]
fn an_older_version_run_again_leaves_the_newer_one_remembered() {
    let mut ui = launched(Some("1.3.0"), false);
    assert!(card(&mut ui).is_none());
    assert_eq!(seen(&ui).as_deref(), Some("1.3.0"));
}

#[test]
fn escape_closes_it_and_typing_goes_to_the_page() {
    let mut ui = launched(Some("1.1.0"), false);
    ui.caret_at(0);
    ui.type_text("So ");
    assert!(ui.text().starts_with("So Nothing"), "the card never takes the keyboard");
    assert!(card(&mut ui).is_some(), "typing doesn't close it");
    ui.keys("escape");
    assert!(card(&mut ui).is_none());
}

#[test]
fn help_shows_it_again() {
    let mut ui = launched(Some("1.2.0"), false);
    assert!(card(&mut ui).is_none());
    let p = Prefs::default();
    let help = crate::actions::menus(&[], &p, None, &crate::theme::Look::default(), false).into_iter().find(|m| m.name.as_ref() == "Help").unwrap();
    let names: Vec<String> = help
        .items
        .into_iter()
        .filter_map(|it| match it {
            gpui_kit::MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(names[..2], ["Welcome to Memo", "What's New in 1.2"]);
    ui.action(ShowWhatsNew);
    assert!(card(&mut ui).is_some());
}

#[test]
fn in_the_ui_language() {
    l10n::set_for_thread(Some(l10n::Lang::Ru));
    let ui = launched(Some("1.1.0"), false);
    let note = ui.read(|ws, _| ws.whats_new).unwrap();
    assert_eq!(note.title(), "Что нового в 1.2");
    assert!(note.lines().iter().all(|l| l.chars().any(|c| ('а'..='я').contains(&c))), "{:?}", note.lines());
    l10n::set_for_thread(None);
}

#[test]
fn a_narrow_window_puts_it_across_the_bottom() {
    pretend_version(Some("1.2.0"));
    let mut ui = Ui::open_sized("Text.\n", 360., 600.);
    ui.set_prefs(|p| p.last_seen_version = Some("1.1.0".into()));
    ui.app.update(|cx| whats_new::launched(false, cx));
    ui.draw();
    let b = card(&mut ui).unwrap();
    assert!(f32::from(b.left()) >= 0. && f32::from(b.right()) <= 360., "{b:?}");
    assert!(f32::from(b.size.width) > 300.);
}
