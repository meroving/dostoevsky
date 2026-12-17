//! Tasks: ⌘↩, the mark, and a journal's open count (dsky-g89g).

use gpui_kit::{MouseButton, Pixels, Point};

use crate::actions::ToggleTask;
use crate::find::Scope;
use crate::project::{DateHeading, Kind, Settings};
use crate::ui_tests::{TempDir, Ui};

fn words_of(ui: &Ui, needle: &str) -> usize {
    ui.find(needle).start
}

fn mark_at(ui: &Ui, needle: &str) -> Point<Pixels> {
    let at = words_of(ui, needle);
    ui.read(|ws, cx| {
        let page = ws.page.read(cx);
        let line = page.index().line_of(at);
        page.layout.as_ref().expect("laid out").mark(line).unwrap_or_else(|| panic!("{needle:?} has no mark")).bounds.center()
    })
}

#[test]
fn cmd_enter_makes_ticks_and_opens_a_task() {
    let mut ui = Ui::open("Buy ink\n");
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "- [ ] Buy ink\n");
    assert_eq!(ui.selection(), words_of(&ui, "Buy")..words_of(&ui, "Buy"), "the caret stays with the words");
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "- [x] Buy ink\n");
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "- [ ] Buy ink\n", "done opens again, the mark stays");

    let mut ui = Ui::open("2. Buy ink\n");
    ui.caret_at(words_of(&ui, "Buy"));
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "2. [ ] Buy ink\n");

    let mut ui = Ui::open("\n");
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "- [ ] \n");
    assert_eq!(ui.selection().start, "- [ ] ".chars().count(), "the caret sits after the marker");
}

#[test]
fn cmd_enter_skips_headings_quotes_code_and_rules() {
    let samples = ["# Title\n", "> A quote\n", "```\ncode\n```\n", "---\n"];
    for sample in samples {
        let mut ui = Ui::open(sample);
        ui.caret_at(0);
        assert!(!ui.read_window(|_, window, cx| window.is_action_available(&ToggleTask, cx)), "{sample:?}");
        ui.keys("cmd-enter");
        assert_eq!(ui.text(), sample, "{sample:?}");
    }
}

#[test]
fn cmd_enter_on_a_selection_is_one_undo_step() {
    let doc = "Buy milk\n- eggs\n- [x] bread\n# Title\n\n> quoted\n";
    let mut ui = Ui::open(doc);
    ui.select(0..ui.text().len());
    ui.keys("cmd-enter");
    assert_eq!(ui.text(), "- [ ] Buy milk\n- [ ] eggs\n- [ ] bread\n# Title\n\n> quoted\n");
    ui.undo();
    assert_eq!(ui.text(), doc, "the whole run is one undo step");
}

#[test]
fn a_group_inside_a_task_survives_the_tick() {
    let mut ui = Ui::open("- [ ] Buy ink\n");
    let g = ui.make_group("ink", &["pigment"]);
    ui.caret_at(words_of(&ui, "Buy"));
    ui.keys("cmd-enter");
    assert!(ui.text().contains("[x]"), "{}", ui.text());
    assert!(ui.text().contains("ink") || ui.text().contains("pigment"));
    assert!(!ui.variants(g).is_empty());
}

#[test]
fn return_and_backspace_around_a_task() {
    let mut ui = Ui::open("- [x] Call\n");
    ui.caret_at(ui.find("Call").end);
    ui.keys("enter");
    assert_eq!(ui.text(), "- [x] Call\n- [ ] \n", "the next task is open");
    ui.keys("enter");
    assert_eq!(ui.text(), "- [x] Call\n\n", "return on an empty task ends the list");

    let mut ui = Ui::open("2. [x] Call\n");
    ui.caret_at(ui.find("Call").end);
    ui.keys("enter");
    assert_eq!(ui.text(), "2. [x] Call\n3. [ ] \n");

    let mut ui = Ui::open("- [ ] Call\n");
    ui.caret_at(words_of(&ui, "Call"));
    ui.keys("backspace");
    assert_eq!(ui.text(), "- Call\n", "backspace drops the brackets and leaves the note");
    ui.keys("backspace");
    assert_eq!(ui.text(), "-Call\n");
}

#[test]
fn the_caret_stays_at_the_words() {
    let mut ui = Ui::open("Before\n- [ ] Call home\n");
    ui.caret_at(0);
    let words = words_of(&ui, "Call");
    ui.caret_at(ui.find("- [ ]").start + 1);
    assert_eq!(ui.selection().start, words, "a caret in the marker goes to the words");
    ui.caret_at(ui.find("home").start);
    ui.keys("cmd-left");
    assert_eq!(ui.selection().start, words, "home goes to the words");
    ui.keys("left");
    assert!(ui.selection().start < ui.find("- [ ]").start, "left from the words leaves the line");
    ui.caret_at(words);
    ui.keys("shift-left");
    let sel = ui.selection();
    let slice: String = ui.text().chars().skip(sel.start).take(sel.end - sel.start).collect();
    assert!(slice.contains("[ ]"), "a selection onto the previous line includes the marker: {slice:?}");

    let mut ui = Ui::open("2. [ ] Call\n");
    let words = words_of(&ui, "Call");
    let on_number = ui.point_for(0);
    ui.click(on_number, MouseButton::Left);
    assert_eq!(ui.text(), "2. [ ] Call\n", "the number is not the mark");
    assert_eq!(ui.selection().start, words);

    let held = ui.selection();
    ui.click(mark_at(&ui, "Call"), MouseButton::Left);
    assert_eq!(ui.text(), "2. [x] Call\n");
    assert_eq!(ui.selection(), held, "clicking the mark leaves the caret");
}

#[test]
fn task_words_line_up_with_list_words() {
    let mut ui = Ui::open("- note\n- [ ] task\n2. second\n2. [ ] third\n");
    let x = |ui: &Ui, word: &str| f32::from(ui.point_for(words_of(ui, word)).x);
    assert!((x(&ui, "note") - x(&ui, "task")).abs() < 1.0, "a bullet task shares the note's edge");
    let (note, task) = (x(&ui, "second"), x(&ui, "third"));
    assert!(task - note > 4.0, "an ordered task leaves room after its number: {note} {task}");
    let mark = f32::from(mark_at(&ui, "third").x);
    assert!(note + 1.0 < mark && mark < task, "the mark sits between the number and the words: {note} {mark} {task}");
    let before = x(&ui, "task");
    ui.caret_at(words_of(&ui, "task"));
    assert!((before - x(&ui, "task")).abs() < 0.5, "the caret does not show the marker");
    ui.right_click_text("task");
    assert_eq!(ui.menu_labels().iter().find(|l| l.starts_with("Mark")).map(String::as_str), Some("Mark Done"));
    ui.keys("escape");
    ui.caret_at(words_of(&ui, "note"));
    ui.right_click_text("note");
    assert!(ui.menu_labels().iter().any(|l| l == "Make Task"));
}

#[test]
fn typing_the_marker_becomes_a_task_and_a_dash_stays_a_note() {
    let mut ui = Ui::open("Buy\n");
    ui.caret_at(0);
    ui.type_text("- [ ] ");
    assert_eq!(ui.text(), "- [ ] Buy\n");
    assert!(ui.read(|ws, cx| ws.page.read(cx).layout.as_ref().unwrap().mark(0).is_some()));
    let mut ui = Ui::open("Buy\n");
    ui.caret_at(0);
    ui.type_text("- ");
    assert_eq!(ui.text(), "- Buy\n");
    assert!(ui.read(|ws, cx| ws.page.read(cx).layout.as_ref().unwrap().mark(0).is_none()));
}

#[test]
fn cmd_enter_in_a_drawer_note_uses_the_cut() {
    let mut ui = Ui::open("Page.\n");
    ui.select_text("Page.");
    ui.keys("cmd-shift-x");
    ui.double_click_note(0);
    ui.keys("cmd-enter");
    assert!(ui.text().contains("Page."), "{}", ui.text());
    assert!(!ui.text().contains("[ ]"), "{}", ui.text());
    assert!(ui.notes().is_empty(), "{:?}", ui.notes());
}

#[test]
fn a_journal_counts_open_tasks_and_the_total_finds_them() {
    let d = TempDir::new("task-journal");
    let today = crate::project::Day::today();
    d.file(&today.file_name(), "- note\n- [ ] Call\n- [x] Done\n");
    d.file("2020-01-02.md", "- [ ] Landlord\n");
    d.file("2020-01-01.md", "- [ ] One\n- [ ] Two\n- [x] Old\n");
    crate::project::write_settings(
        &d.0,
        &Settings { kind: Kind::Journal, notes: None, title: None, author: None, date: Some(DateHeading::Off), language: None, look: Default::default() },
    )
    .unwrap();
    let mut ui = Ui::open_folder(&d.0);
    ui.draw();
    assert_eq!(ui.element(format!("open-{}", today.file_name())).label(), Some("1"));
    assert_eq!(ui.element("open-2020-01-02.md").label(), Some("1"));
    assert_eq!(ui.element("open-2020-01-01.md").label(), Some("2"));
    assert!(!ui.has_element("open-none.md"));
    assert_eq!(ui.element("row-2020-01-02.md").label(), Some("Landlord"), "the row skips the brackets");
    assert_eq!(ui.element("project-open").label(), Some("4 tasks"));

    ui.caret_at(words_of(&ui, "Call"));
    ui.keys("cmd-enter");
    assert!(ui.text().contains("[x] Call"));
    assert!(!ui.has_element(format!("open-{}", today.file_name())), "a day with nothing open shows nothing");
    assert_eq!(ui.element("project-open").label(), Some("3 tasks"));

    ui.click_id("project-open");
    let (query, scope, tasks) = ui.read(|ws, cx| {
        let b = ws.find.as_ref().expect("find").read(cx);
        (b.query_text(cx), b.scope, b.opts.open_tasks)
    });
    assert_eq!((query.as_str(), scope, tasks), ("open tasks", Scope::Project, true));
    ui.draw();
    ui.keys("cmd-g");
    assert!(ui.text().contains("[ ]"), "find walks to an open task: {}", ui.text());
    ui.type_text("z");
    assert!(!ui.read(|ws, cx| ws.find.as_ref().unwrap().read(cx).opts.open_tasks), "typing is an ordinary search");
}

#[test]
fn a_line_that_ends_on_the_bracket_is_a_task() {
    let mut ui = Ui::open("- [ ]\n1. [ ]\n- [ ]word\n");
    let marks = ui.read(|ws, cx| {
        let layout = ws.page.read(cx).layout.as_ref().unwrap();
        (0..3).map(|l| layout.mark(l).is_some()).collect::<Vec<_>>()
    });
    assert_eq!(marks, vec![true, true, false]);
    ui.caret_at(0);
    ui.keys("cmd-enter");
    assert_eq!(ui.text().lines().next(), Some("- [x]"), "{}", ui.text());
}

#[test]
fn a_cut_task_leaves_the_open_count() {
    let d = TempDir::new("task-cut");
    let today = crate::project::Day::today();
    d.file(&today.file_name(), "- [ ] Call\n- [ ] Stay\n");
    d.file("2020-01-01.md", "- [ ] Old\n");
    crate::project::write_settings(
        &d.0,
        &Settings { kind: Kind::Journal, notes: None, title: None, author: None, date: Some(DateHeading::Off), language: None, look: Default::default() },
    )
    .unwrap();
    let mut ui = Ui::open_folder(&d.0);
    ui.draw();
    assert_eq!(ui.element(format!("open-{}", today.file_name())).label(), Some("2"));
    assert_eq!(ui.element("project-open").label(), Some("3 tasks"));
    ui.select_text("- [ ] Call");
    ui.keys("cmd-/");
    assert_eq!(ui.element(format!("open-{}", today.file_name())).label(), Some("1"), "a cut task is not open");
    assert_eq!(ui.element("project-open").label(), Some("2 tasks"));
}

#[test]
fn private_mode_keeps_the_task_mark() {
    let mut ui = Ui::open("- note\n- [ ] Call\n");
    ui.set_prefs(|p| p.private_mode = true);
    ui.draw();
    let (note, task) = ui.read(|ws, cx| {
        let layout = ws.page.read(cx).layout.as_ref().unwrap();
        (layout.mark(0).is_none(), layout.mark(1).is_some())
    });
    assert!(note && task, "the mark is laid out while the words are hidden");
}

#[test]
fn index_for_in_a_marker_lands_on_the_words() {
    let ui = Ui::open("- [ ] Call\n");
    let words = words_of(&ui, "Call");
    let p = ui.point_for(0);
    let at = ui.read(|ws, cx| ws.page.read(cx).layout.as_ref().unwrap().index_for(p));
    assert_eq!(at, words);
}
