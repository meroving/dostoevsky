use crate::prefs::Autosave;
use crate::ui_tests::{TempDir, Ui};

const DOC: &str = "Dear M., the flat is cold.\n";

fn book() -> TempDir {
    let d = TempDir::new("foot-book");
    d.file("01-the-garret.md", "# The Garret\n\nOn an exceptionally hot evening.\n");
    d.file("02-marmeladov.md", "# Marmeladov\n\nRaskolnikov was not used to crowds.\n");
    crate::project::write_settings(&d.0, &crate::project::Settings { kind: crate::project::Kind::Book, notes: None, title: None, author: None, date: None, language: None, look: Default::default() }).unwrap();
    d
}

#[test]
fn foot_in_a_project() {
    let d = book();
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    for id in ["panel-foot", "foot-open", "foot-save", "foot-finder", "foot-export", "foot-settings"] {
        assert!(ui.has_element(id), "{id}");
    }
    ui.click_id("switch-alternatives");
    assert!(ui.sidebar_open());
    assert!(ui.has_element("foot-settings") && ui.has_element("foot-export"), "the same floor under Alternatives");
    ui.click_id("foot-settings");
    assert_eq!(ui.sheet(), Some("prefs"));
    assert!(ui.has_element("nav-project-general"));
    ui.click_id("nav-project-name");
    assert_eq!(ui.element("nav-general").selected(), Some(true), "the project's name is a caption");
    ui.click_id("nav-project-general");
    assert!(ui.element("nav-project-general").selected() == Some(true) && ui.has_element(("project-type", 0usize)));
}

#[test]
fn open_menu_lists_recent() {
    let d = book();
    let other = TempDir::new("foot-recent");
    let letter = other.file("letter-to-m.md", DOC);
    crate::files::add_recent(&d.0);
    crate::files::add_recent(&letter);
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    ui.click_id("foot-open");
    let labels = ui.menu_labels();
    assert_eq!(labels.first().map(String::as_str), Some("Open…"));
    assert!(labels.contains(&"letter-to-m.md".to_string()), "{labels:?}");
    assert!(!labels.iter().any(|l| d.0.ends_with(l)), "not the project this window is on: {labels:?}");
    assert!(labels.contains(&"New Project…".to_string()));
    assert!(!labels.contains(&"Open Enclosing Folder".to_string()), "a project has its folder");
    assert!(ui.read(|ws, _| ws.context_menu.as_ref().is_some_and(|m| m.up)));
    let kind = ui.read(|ws, _| {
        ws.context_menu.as_ref().and_then(|m| m.items.iter().flatten().find(|it| it.label.as_ref() == "letter-to-m.md").and_then(|it| it.keys))
    });
    assert_eq!(kind, Some("file"));
}

/// The menu runs inside this window's update, while opening walks every window, this one too.
#[test]
fn open_menu_opens_a_recent_project_and_file() {
    let d = book();
    let stories = TempDir::new("foot-stories");
    stories.file("01-intro.md", "# Intro\n\nA story.\n");
    let other = TempDir::new("foot-recent-file");
    let letter = other.file("letter-to-m.md", DOC);
    crate::files::add_recent(&letter);
    crate::files::add_recent(&stories.0);
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    let windows = |ui: &Ui| ui.read(|_, cx| crate::workspaces(cx).len());
    let before = windows(&ui);
    let name = stories.0.file_name().unwrap().to_string_lossy().into_owned();
    ui.click_id("foot-open");
    ui.menu(&name);
    assert_eq!(windows(&ui), before + 1, "the project opens in a window of its own");
    ui.click_id("foot-open");
    ui.menu("letter-to-m.md");
    assert_eq!(windows(&ui), before + 2);
}

#[test]
fn open_menu_removes_a_recent_folder_from_the_list_only() {
    let d = book();
    let stories = TempDir::new("foot-forget-folder");
    stories.file("01-intro.md", "# Intro\n\nA story.\n");
    crate::files::add_recent(&stories.0);
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    ui.click_id("foot-open");
    let name = stories.0.file_name().unwrap().to_string_lossy().into_owned();
    let i = ui.read(|ws, _| {
        ws.context_menu.as_ref().unwrap().items.iter().position(|it| it.as_ref().is_some_and(|it| it.label.as_ref() == name)).unwrap()
    });
    let b = ui.element(("menu", i)).bounds();
    ui.click(b.center(), gpui_kit::MouseButton::Right);
    assert!(ui.menu_labels().contains(&"Remove from Recent List".to_string()));
    let b = ui.element(("menu", 4usize)).bounds();
    ui.click(b.center(), gpui_kit::MouseButton::Left);
    assert!(stories.0.exists());
    assert!(stories.0.join("01-intro.md").exists());
    assert!(!crate::files::recent().contains(&stories.0));
    // Back to the Open menu, without the row.
    assert!(ui.menu_labels().contains(&"Open…".to_string()));
    assert!(!ui.menu_labels().contains(&name));
    ui.keys("escape");
    assert!(!ui.menu_open());
}

#[test]
fn a_recent_items_menu_opens_over_the_open_menu() {
    let d = book();
    let stories = TempDir::new("foot-over-folder");
    stories.file("01-intro.md", "# Intro\n\nA story.\n");
    crate::files::add_recent(&stories.0);
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    ui.click_id("foot-open");
    let open = ui.menu_labels();
    let name = stories.0.file_name().unwrap().to_string_lossy().into_owned();
    let i = open.iter().position(|l| *l == name).unwrap() + 1; // the separator before the recents
    let row = ui.element(("menu", i)).bounds().center();
    let item_menu = |ui: &mut Ui| {
        ui.click(row, gpui_kit::MouseButton::Right);
        assert!(ui.menu_labels().contains(&"Remove from Recent List".to_string()));
        assert!(ui.has_element("context-menu-under"), "the Open menu stays drawn under it");
    };

    // Escape, then a press on the Open menu, close only the item's menu.
    item_menu(&mut ui);
    ui.keys("escape");
    assert_eq!(ui.menu_labels(), open);
    item_menu(&mut ui);
    let under = ui.element("context-menu-under").bounds();
    ui.click(gpui_kit::point(under.center().x, under.top() + gpui_kit::px(12.)), gpui_kit::MouseButton::Left);
    assert_eq!(ui.menu_labels(), open);
    assert!(crate::files::recent().contains(&stories.0));

    // A press outside both closes both.
    item_menu(&mut ui);
    ui.click(gpui_kit::point(gpui_kit::px(1100.), gpui_kit::px(300.)), gpui_kit::MouseButton::Left);
    assert!(!ui.menu_open());
}

#[test]
fn file_panel_removes_a_recent_file_from_the_list_only() {
    let dir = TempDir::new("foot-forget-current");
    let current = dir.file("current.md", DOC);
    let other = TempDir::new("foot-forget-file");
    let letter = other.file("letter-to-m.md", DOC);
    crate::files::add_recent(&letter);
    let mut ui = Ui::open_file(&current);
    ui.click_id("panel");
    let b = ui.element("recent-0").bounds();
    ui.click(b.center(), gpui_kit::MouseButton::Right);
    assert!(ui.menu_labels().contains(&"Remove from Recent List".to_string()));
    ui.menu("Remove from Recent List");
    assert_eq!(std::fs::read_to_string(&letter).unwrap(), DOC);
    assert!(!crate::files::recent().contains(&letter));
    assert!(ui.read(|ws, _| ws.file_panel.as_ref().is_some_and(|f| f.recent.is_empty())));
    assert!(ui.has_element("recent-empty"));
}

#[test]
fn save_button_and_its_dot() {
    let dir = TempDir::new("foot-save");
    let path = dir.file("letter.md", DOC);
    let mut ui = Ui::open_file(&path);
    ui.click_id("panel");
    assert!(!ui.has_element("foot-unsaved"));
    ui.caret_at(0);
    ui.type_text("X");
    ui.draw();
    assert!(!ui.has_element("foot-unsaved"), "autosave on: “— Edited” says it");
    ui.set_prefs(|p| p.autosave = Autosave::Off);
    ui.draw();
    assert!(ui.has_element("foot-unsaved"));
    ui.click_id("foot-save");
    assert!(!ui.dirty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("X{DOC}"));
    assert!(!ui.has_element("foot-unsaved"));
}

#[test]
fn project_tab_with_no_project() {
    let dir = TempDir::new("foot-single");
    let path = dir.file("letter-to-m.md", DOC);
    let d = book();
    crate::files::add_recent(&d.0);
    let mut ui = Ui::open_file(&path);
    ui.click_id("panel");
    assert!(ui.has_element("file-panel"));
    let recent: Vec<String> = ui.read(|ws, _| ws.file_panel.as_ref().map(|f| f.recent.iter().map(|r| r.1.clone()).collect()).unwrap_or_default());
    assert!(ui.has_element(gpui_kit::SharedString::from("recent-0")));
    let name = d.0.file_name().unwrap().to_string_lossy().into_owned();
    assert!(recent.contains(&name), "{recent:?}");
    assert!(!recent.contains(&"letter-to-m.md".to_string()), "not the file on the page");
    assert!(ui.has_element("new-project"));
    assert!(ui.has_element("foot-open") && ui.has_element("foot-finder") && ui.has_element("foot-settings"));
    ui.click_id("foot-settings");
    assert_eq!(ui.sheet(), Some("prefs"));
    assert!(!ui.has_element("nav-project-general"), "no project, no Project section");
    ui.keys("escape");

    ui.click_id("folder-as-project");
    assert!(ui.read(|ws, _| ws.project.is_some()), "the folder became the window's project");
    assert!(!ui.has_element("file-panel") && ui.has_element("project"));
}

#[test]
fn project_tab_on_a_blank_page() {
    let mut ui = Ui::open("");
    ui.click_id("panel");
    assert!(ui.has_element("file-panel"));
    assert!(!ui.has_element("folder-as-project"));
    ui.click_id("foot-finder");
    assert!(ui.has_element("file-panel"), "nothing happens");
}

#[test]
fn export_button_in_a_book() {
    use crate::export_ui::{export_tip, Format};
    let d = book();
    let mut ui = Ui::open_folder(&d.0);
    if !ui.read(|ws, _| ws.panel_open()) {
        ui.click_id("panel");
    }
    let tip = |ui: &Ui| ui.read(|ws, cx| {
        let (in_book, key) = ws.export_tip_source(cx);
        export_tip(in_book, key.as_deref())
    });
    assert_eq!(tip(&ui), "Export… · whole book");
    ui.click_id("foot-export");
    assert_eq!(ui.sheet(), Some("export"));
    assert_eq!(ui.export_form(|f| f.whole_book), Some(true), "the whole book, the first time");
    ui.keys("escape");
    assert_eq!(ui.sheet(), None);

    ui.action(crate::actions::Export);
    assert_eq!(ui.export_form(|f| f.whole_book), Some(false));
    ui.click_id(("export-format", Format::Markdown as usize));
    ui.click_id("export-save");
    let out = d.0.join("the garret (final).md");
    ui.choose_save_path(&out);
    ui.settle();
    assert!(out.exists());
    assert_eq!(tip(&ui), "Export… · this chapter", "remembered: the chapter");
    ui.click_id("foot-export");
    assert_eq!(ui.export_form(|f| f.whole_book), Some(false), "what was chosen last");
}

#[test]
fn export_button_in_a_single_file() {
    let dir = TempDir::new("foot-export-single");
    let path = dir.file("letter-to-m.md", DOC);
    let mut ui = Ui::open_file(&path);
    ui.click_id("panel");
    let (in_book, key) = ui.read(|ws, cx| ws.export_tip_source(cx));
    assert_eq!(crate::export_ui::export_tip(in_book, key.as_deref()), "Export… · this page");
    ui.click_id("foot-export");
    assert_eq!(ui.sheet(), Some("export"));
    assert_eq!(ui.export_form(|f| f.whole_book), Some(false));

    let mut ui = Ui::open("Never saved.\n");
    ui.click_id("panel");
    ui.click_id("foot-export");
    assert_eq!(ui.sheet(), Some("export"));
}

