//! Numbered lists keep counting when items come and go (`renumber.rs`).

use crate::ui_tests::Ui;

#[test]
fn return_in_the_middle_of_a_list_counts_on() {
    let mut ui = Ui::open("1. Milk\n2. Eggs\n3. Bread\n");
    ui.caret_at(ui.find("Milk").end);
    ui.keys("enter");
    assert_eq!(ui.text(), "1. Milk\n2. \n3. Eggs\n4. Bread\n");
    assert_eq!(ui.selection(), ui.find("2. ").end..ui.find("2. ").end, "the caret stays on the new item");
    ui.type_text("Tea");
    assert_eq!(ui.text(), "1. Milk\n2. Tea\n3. Eggs\n4. Bread\n");
}

#[test]
fn undo_takes_back_only_the_numbering() {
    let mut ui = Ui::open("1. Milk\n2. Eggs\n");
    ui.caret_at(ui.find("Milk").end);
    ui.keys("enter");
    assert_eq!(ui.text(), "1. Milk\n2. \n3. Eggs\n");
    ui.undo();
    assert_eq!(ui.text(), "1. Milk\n2. \n2. Eggs\n");
    ui.undo();
    assert_eq!(ui.text(), "1. Milk\n2. Eggs\n");
    ui.redo();
    ui.redo();
    assert_eq!(ui.text(), "1. Milk\n2. \n3. Eggs\n");
}

#[test]
fn deleting_items_closes_the_gap() {
    let mut ui = Ui::open("1. Milk\n2. Eggs\n3. Bread\n4. Tea\n");
    let at = ui.find("2. Eggs").start;
    ui.select(at..ui.find("3. Bread").start);
    ui.keys("backspace");
    assert_eq!(ui.text(), "1. Milk\n2. Bread\n3. Tea\n");

    // ⌫ at a line's start joins it to the item above.
    let mut ui = Ui::open("1. Milk\n2. Eggs\n3. Bread\n");
    ui.caret_at(ui.find("2. Eggs").start);
    ui.keys("backspace");
    assert_eq!(ui.text(), "1. Milk2. Eggs\n2. Bread\n");

    let mut ui = Ui::open("1. Milk\n2. Eggs\n3. Bread\n");
    ui.select(0..ui.find("2. Eggs").start);
    ui.keys("backspace");
    assert_eq!(ui.text(), "1. Eggs\n2. Bread\n", "the first item gone, the list still starts at 1");
}

#[test]
fn return_on_an_empty_item_ends_the_list_and_the_rest_count_on() {
    let mut ui = Ui::open("1. Milk\n2. Eggs\n");
    ui.caret_at(ui.find("Milk").end);
    ui.keys("enter");
    ui.keys("enter");
    assert_eq!(ui.text(), "1. Milk\n\n2. Eggs\n");
}

#[test]
fn pasted_items_join_the_count() {
    let mut ui = Ui::open("1. Milk\n2. Eggs\n\nNotes\n");
    ui.select(0..ui.find("2. Eggs").start);
    ui.keys("cmd-c");
    ui.caret_at(ui.find("2. Eggs").start);
    ui.keys("cmd-v");
    assert_eq!(ui.text(), "1. Milk\n2. Milk\n3. Eggs\n\nNotes\n");
}

#[test]
fn a_cut_item_is_not_counted_until_put_back() {
    let mut ui = Ui::open_editing("1. Milk\n2. Eggs\n3. Bread\n");
    ui.select_text("2. Eggs");
    ui.keys("cmd-x");
    assert_eq!(ui.ghosts(), vec![ui.find("2. Eggs")]);
    assert_eq!(ui.text(), "1. Milk\n2. Eggs\n2. Bread\n");
    ui.caret_at(ui.find("Eggs").start);
    ui.keys("cmd-/");
    assert!(ui.ghosts().is_empty());
    assert_eq!(ui.text(), "1. Milk\n2. Eggs\n3. Bread\n");
}

#[test]
fn numbers_written_on_purpose_stay() {
    let mut ui = Ui::open("1. Milk\n1. Eggs\n1. Bread\n");
    ui.select(ui.find("1. Eggs").start..ui.find("1. Bread").start);
    ui.keys("backspace");
    assert_eq!(ui.text(), "1. Milk\n1. Bread\n", "all ones");

    let mut ui = Ui::open("1. Milk\n2. Eggs\n3. Bread\n");
    ui.select_text("3");
    ui.type_text("7");
    assert_eq!(ui.text(), "1. Milk\n2. Eggs\n7. Bread\n", "a number typed by hand");

    let mut ui = Ui::open("5. Milk\n6. Eggs\n");
    ui.caret_at(ui.find("Eggs").end);
    ui.keys("enter");
    ui.type_text("Tea");
    assert_eq!(ui.text(), "5. Milk\n6. Eggs\n7. Tea\n", "a list starting at 5");
}

#[test]
fn ten_items_and_a_nested_list() {
    let doc: String = (1..=9).map(|i| format!("{i}. w{i}\n")).collect();
    let mut ui = Ui::open(&doc);
    ui.caret_at(ui.find("w1").end);
    ui.keys("enter");
    assert!(ui.text().ends_with("9. w8\n10. w9\n"), "{}", ui.text());

    let mut ui = Ui::open("1. Milk\n   1. Whole\n   2. Skimmed\n2. Eggs\n");
    ui.caret_at(ui.find("Whole").end);
    ui.keys("enter");
    assert_eq!(ui.text(), "1. Milk\n   1. Whole\n   2. \n   3. Skimmed\n2. Eggs\n");
}
