use rustc_hash::FxHashSet;
use std::path::{Path, PathBuf};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use l10n::{tr, trn};

use crate::actions::*;
use crate::files;
use crate::prefs::{Alignment, Appearance, PageOwn, ParagraphLook, Prefs, SpellCheck};
use crate::project::{self, Kind, Rename, Settings};
use crate::sheets::{row, row_noted, PrefSection, Sheet};
use crate::theme::{self, c, ca};
use crate::view::{Mode, TextView, ViewEvent};
use crate::workspace::Workspace;

pub struct NewProjectForm {
    pub name: Entity<TextView>,
    pub place: PathBuf,
    pub kind: Kind,
    pub notes: bool,
    pub parts: bool,
    pub years: bool,
    pub error: Option<String>,
    _sub: Subscription,
}

#[derive(Clone, Debug)]
pub struct FirstOpen {
    pub kind: Kind,
    pub notes: Option<String>,
    pub move_loose: bool,
    /// The guess from the file names, and how many files back it.
    pub guess: Kind,
    pub counts: project::Counts,
    pub folders: Vec<String>,
    pub loose: Vec<PathBuf>,
}

fn describe(kind: Kind) -> &'static str {
    match kind {
        Kind::Book => tr!("Chapters in order, counted together. Subfolders are parts."),
        Kind::Journal => tr!("A page a day, newest first. Today opens blank."),
        Kind::Folder => tr!("Essays, posts, letters. Last changed first."),
    }
}

fn kind_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Book => tr!("Book"),
        Kind::Journal => tr!("Journal"),
        Kind::Folder => tr!("Folder"),
    }
}

fn open_as(kind: Kind) -> &'static str {
    match kind {
        Kind::Book => tr!("Open as Book"),
        Kind::Journal => tr!("Open as Journal"),
        Kind::Folder => tr!("Open as Folder"),
    }
}

fn label(text: impl Into<SharedString>) -> Div {
    div().mt_3().mb_1().text_size(px(10.5)).text_color(c(theme::muted())).child(text.into())
}

fn card(id: &'static str, kind: Kind, on: bool, badge: Option<&'static str>, lines: Vec<String>) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .cursor_pointer()
        .bg(c(theme::bg()))
        .border_1()
        .border_color(if on { c(theme::accent()) } else { c(theme::line()) })
        .hover(|d| d.border_color(if on { c(theme::accent()) } else { c(theme::muted()) }))
        .role(Role::RadioButton)
        .aria_label(kind_title(kind))
        .aria_selected(on)
        .children(badge.map(|b| {
            div()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .px_1()
                .rounded_sm()
                .border_1()
                .border_color(ca(theme::original(), 0.5))
                .text_size(px(9.5))
                .text_color(c(theme::original()))
                .child(b)
        }))
        .child(div().font_family(theme::hand()).text_size(theme::hand_px(23.)).text_color(if on { c(theme::accent()) } else { c(theme::text_2()) }).child(kind_title(kind)))
        .child(div().min_h(px(51.)).text_size(px(11.)).line_height(px(17.)).text_color(c(theme::muted())).child(describe(kind)))
        .child(
            div()
                .mt_1()
                .pt_2()
                .border_t_1()
                .border_color(c(theme::line()))
                .flex()
                .flex_col()
                .text_size(px(11.))
                .line_height(px(18.))
                .children(lines.into_iter().map(|l| {
                    let faint = l.ends_with('/') || l.starts_with('(');
                    div().truncate().text_color(if faint { c(theme::faint()) } else { c(theme::text_2()) }).child(l)
                })),
        )
}

fn check(id: &'static str, on: bool, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .py(px(3.))
        .cursor_pointer()
        .text_color(c(theme::text_2()))
        .role(Role::CheckBox)
        .aria_label(text.clone())
        .aria_toggled(crate::workspace::toggled(on))
        .child(
            div()
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(if on { c(theme::accent()) } else { c(theme::icon_line()) })
                .when(on, |d| d.bg(c(theme::accent())).text_size(px(10.)).text_color(c(theme::bg())).child("✓")),
        )
        .child(text)
}

fn radio(id: (&'static str, usize), on: bool, enabled: bool, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .py(px(3.))
        .when(enabled, |d| d.cursor_pointer())
        .text_color(if enabled { c(theme::text_2()) } else { c(theme::faint()) })
        .role(Role::RadioButton)
        .aria_label(text.clone())
        .aria_selected(on)
        .child(
            div()
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(if on { c(theme::accent()) } else { c(theme::icon_line()) })
                .when(on, |d| d.child(div().size(px(6.)).rounded_full().bg(c(theme::accent())))),
        )
        .child(text)
}

fn chip(id: (&'static str, usize), on: bool, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .px_2()
        .py(px(2.))
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(if on { c(theme::accent()) } else { c(theme::line()) })
        .when(on, |d| d.bg(ca(theme::accent(), 0.18)).text_color(c(theme::text())))
        .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
        .role(Role::RadioButton)
        .aria_label(text.clone())
        .aria_selected(on)
        .child(text)
}

/// How Preferences names a page or writing setting's value in `p` (dsky-w8tl): the Default chips in
/// Project show General's, the notes in Page and Writing the project's.
fn shown(field: &str, p: &Prefs) -> String {
    let on_off = |on: bool| if on { tr!("On") } else { tr!("Off") }.to_string();
    match field {
        "font_family" => crate::sheets::PAGE_FONTS.iter().find(|(f, _)| *f == p.font_family).map_or(crate::sheets::PAGE_FONTS[0].1, |(_, n)| *n).to_string(),
        "hand_headings" => if p.hand_headings { tr!("Hand font") } else { tr!("Page font") }.to_string(),
        "font_size" => format!("{}", p.font_size.round() as i32),
        "column_chars" => p.column_chars.to_string(),
        "line_spacing" => SPACINGS.iter().min_by_key(|(v, _)| (*v - (p.line_spacing * 100.).round() as i32).abs()).map_or_else(String::new, |(_, n)| n()),
        "alignment" => match p.alignment {
            Alignment::Left => l10n::trc!("alignment", "Left"),
            Alignment::Justified => tr!("Justified"),
        }
        .to_string(),
        "hyphenation" => on_off(p.hyphenation),
        "paragraphs" => match p.paragraphs {
            ParagraphLook::Spaced => tr!("Spaced"),
            ParagraphLook::Indented => tr!("Indented"),
        }
        .to_string(),
        "zen_writing" => on_off(p.zen_writing),
        "typewriter" => on_off(p.typewriter),
        "private_mode" => on_off(p.private_mode),
        "smart_punctuation" => on_off(p.smart_punctuation),
        "fix_capitals" => on_off(p.fix_capitals),
        "correct_typos" => on_off(p.correct_typos),
        "spell_check" => match p.spell_check {
            SpellCheck::Always => tr!("Always"),
            SpellCheck::Editing => tr!("Editing only"),
            SpellCheck::Off => tr!("Off"),
        }
        .to_string(),
        _ => String::new(),
    }
}

/// Line spacing's three, as Preferences → Page names them (in hundredths).
const SPACINGS: [(i32, fn() -> String); 3] = [(180, || tr!("Snug").to_string()), (235, || tr!("Airy").to_string()), (280, || tr!("Loose").to_string())];

/// Under a project's row: *this project only*, or *follows General* as a link to the app's section
/// that has the same row (dsky-xgvl, D4).
fn own_caption(id: &'static str, set: bool, app: PrefSection, cx: &mut Context<Workspace>) -> AnyElement {
    let caption = div().id(SharedString::from(format!("{id}-caption"))).text_size(px(11.)).text_color(c(theme::muted()));
    if set {
        return caption.child(tr!("this project only")).test_support().into_any_element();
    }
    caption
        .cursor_pointer()
        .hover(|d| d.underline())
        .role(Role::Link)
        .aria_label(tr!("follows General"))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.sheet = Some(Sheet::Prefs { section: app });
            cx.notify();
        }))
        .child(tr!("follows General"))
        .test_support()
        .into_any_element()
}

/// A setting's chips in Project with Default first (dsky-w8tl): `None` follows General, whose value
/// shows faintly in it (`shown`; else only its label says it); picking Default again is how a row
/// follows General again.
fn own_chips<T: std::marker::Copy + PartialEq + 'static>(
    id: &'static str,
    (general, shown): (String, bool),
    options: Vec<(T, String, crate::sheets::Face)>,
    current: Option<T>,
    set: impl Fn(&mut PageOwn, Option<T>) + 'static,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let set = std::rc::Rc::new(set);
    let chip = |i: usize, v: Option<T>, label: SharedString, face: crate::sheets::Face, faint: Option<(String, bool)>, cx: &mut Context<Workspace>| {
        let on = v == current;
        let set = set.clone();
        div()
            .id((id, i))
            .flex()
            .items_center()
            .gap_1p5()
            .px_3()
            .py_1()
            .cursor_pointer()
            .when(i > 0, |d| d.border_l_1().border_color(c(theme::line())))
            .when(on, |d| d.bg(ca(theme::accent(), 0.22)).text_color(c(theme::text())))
            .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
            .role(Role::RadioButton)
            .aria_label(match &faint {
                Some((f, _)) => SharedString::from(format!("{label} ({f})")),
                None => label.clone(),
            })
            .aria_selected(on)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_project_page(|o| set(o, v), cx);
            }))
            .child(match face {
                Some((family, size)) => div().font_family(family).text_size(size).child(label).into_any_element(),
                None => label.into_any_element(),
            })
            .children(faint.filter(|(_, shown)| *shown).map(|(f, _)| div().text_color(c(if on { theme::text_2() } else { theme::faint() })).child(f)))
            .test_support()
            .into_any_element()
    };
    let mut chips = vec![chip(0, None, tr!("Default").into(), None, Some((general, shown)), cx)];
    for (i, (v, label, face)) in options.into_iter().enumerate() {
        chips.push(chip(i + 1, Some(v), label.into(), face, None, cx));
    }
    div().flex().flex_wrap().rounded_md().border_1().border_color(c(theme::line())).overflow_hidden().children(chips).into_any_element()
}

fn button(id: &'static str, text: impl Into<SharedString>, primary: bool) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(if primary { c(theme::accent()) } else { c(theme::line()) })
        .when(primary, |d| d.bg(c(theme::accent())).text_color(c(theme::bg())))
        .when(!primary, |d| d.text_color(c(theme::text_2())).hover(|d| d.text_color(c(theme::text()))))
        .child(text.into())
}

fn buttons(children: Vec<AnyElement>) -> Div {
    div().mt_4().flex().items_center().justify_end().gap_3().children(children)
}

fn tilde(path: &Path) -> String {
    match crate::platform::home() {
        Some(home) if path.starts_with(&home) => format!("~/{}", path.strip_prefix(&home).unwrap_or(path).display()).trim_end_matches('/').to_string(),
        _ => path.display().to_string(),
    }
}

fn notes_choices(folders: &[String], current: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = folders.iter().take(8).cloned().collect();
    if !out.iter().any(|f| f.eq_ignore_ascii_case("notes")) {
        out.push("notes".into());
    }
    if let Some(cur) = current {
        if !out.iter().any(|f| f == cur) {
            out.push(cur.to_string());
        }
    }
    out
}

/// Targets for moving `paths` into `dir`, none landing on another.
fn into_notes(tree: &project::Tree, paths: &[PathBuf], dir: &Path) -> Vec<Rename> {
    let mut taken: FxHashSet<PathBuf> = FxHashSet::default();
    let mut out = Vec::new();
    for p in paths {
        let mut r = project::plan_to_notes(tree, p, dir);
        if taken.contains(&r.to) {
            let stem = r.to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = r.to.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "md".into());
            r.to = (2..).map(|i| dir.join(format!("{stem}-{i}.{ext}"))).find(|q| !taken.contains(q) && !q.exists()).unwrap_or(r.to);
        }
        taken.insert(r.to.clone());
        out.push(r);
    }
    out
}

impl FirstOpen {
    fn new(tree: &project::Tree) -> FirstOpen {
        let s = tree.settings();
        let mut f = FirstOpen {
            kind: s.kind,
            notes: s.notes,
            move_loose: false,
            guess: tree.kind,
            counts: tree.counts,
            folders: project::notes_candidates(&tree.root, tree.kind),
            loose: Vec::new(),
        };
        f.loose = tree.loose.iter().map(|e| e.path.clone()).collect();
        f
    }

    fn settings(&self) -> Settings {
        Settings { kind: self.kind, notes: self.notes.clone(), title: None, author: None, date: None, language: None, look: Default::default() }
    }

    fn reason(&self) -> String {
        let n = self.counts;
        match self.guess {
            Kind::Book => trn!("{count} of its {n} file starts with a number, so Book is picked.", "{count} of its {n} files start with a number, so Book is picked.", n.total, count = n.numbered),
            Kind::Journal => trn!("{count} of its {n} file starts with a date, so Journal is picked.", "{count} of its {n} files start with a date, so Journal is picked.", n.total, count = n.dated),
            Kind::Folder => tr!("Its files aren’t numbered or dated, so Folder is picked.").into(),
        }
    }
}

impl Workspace {
    pub(crate) fn ask_project_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.project else { return };
        let form = FirstOpen::new(&p.tree);
        self.open_sheet(Sheet::ProjectType(form), window, cx);
    }

    fn change_first_open(&mut self, f: impl FnOnce(&mut FirstOpen), cx: &mut Context<Self>) {
        let Some(root) = self.project_root().map(Path::to_path_buf) else { return };
        let Some(Sheet::ProjectType(form)) = &mut self.sheet else { return };
        let was = form.kind;
        f(form);
        if was == Kind::Folder && form.notes.is_none() {
            form.notes = project::notes_guess(&root, form.kind);
        }
        form.folders = project::notes_candidates(&root, form.kind);
        if form.notes.as_ref().is_some_and(|n| root.join(n).is_dir() && !form.folders.contains(n)) {
            form.notes = None;
        }
        let tree = project::scan_as(&root, Some(form.settings()));
        form.loose = tree.loose.iter().map(|e| e.path.clone()).collect();
        if form.notes.is_none() || form.kind == Kind::Folder {
            form.move_loose = false;
        }
        cx.notify();
    }

    pub(crate) fn confirm_first_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::ProjectType(form)) = self.sheet.take() else { return };
        self.close_sheet(window, cx);
        let s = form.settings();
        if !self.apply_settings(s, cx) {
            return;
        }
        let Some(p) = &self.project else { return };
        if form.move_loose {
            if let Some(dir) = p.tree.notes_dir.clone() {
                let renames = into_notes(&p.tree, &form.loose, &dir);
                if self.apply_renames(renames, true, window, cx) {
                    self.flash_status(tr!("Moved into the notes folder. {undo} to undo", undo = crate::os_text::key("⌘Z")), cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn render_first_open(&mut self, form: FirstOpen, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let name = self.project_name().unwrap_or_default();
        let title = div().font_family(theme::hand()).text_size(theme::hand_px(25.)).text_color(c(theme::accent())).child(tr!("Open “{name}” as", name = name)).into_any_element();
        let lines = |k: Kind| -> Vec<String> {
            let n = form.counts;
            match k {
                Kind::Book => vec![trn!("{n} numbered file", "{n} numbered files", n.numbered)],
                Kind::Journal => vec![trn!("{n} dated file", "{n} dated files", n.dated)],
                Kind::Folder => vec![trn!("{n} file", "{n} files", n.total)],
            }
        };
        let cards = div().flex().gap_3().children(Kind::ALL.into_iter().map(|k| {
            let id = match k {
                Kind::Book => "kind-book",
                Kind::Journal => "kind-journal",
                Kind::Folder => "kind-folder",
            };
            card(id, k, form.kind == k, (k == form.guess).then_some(tr!("LOOKS LIKE THIS")), lines(k))
                .on_click(cx.listener(move |this, _, _, cx| this.change_first_open(|f| f.kind = k, cx)))
                .test_support()
        }));
        let choices = notes_choices(&form.folders, form.notes.as_deref());
        let notes_row = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(choices.into_iter().enumerate().map(|(i, n)| {
                let on = form.notes.as_deref() == Some(n.as_str());
                let made = if form.folders.contains(&n) { format!("{n}/") } else { tr!("{folder}/ (new)", folder = n) };
                let pick = n.clone();
                chip(("notes-folder", i), on, made).on_click(cx.listener(move |this, _, _, cx| {
                    let pick = pick.clone();
                    this.change_first_open(|f| f.notes = Some(pick), cx)
                })).test_support()
            }))
            .child(chip(("notes-folder", 99), form.notes.is_none(), tr!("none")).on_click(cx.listener(|this, _, _, cx| this.change_first_open(|f| f.notes = None, cx))).test_support());
        let loose_names: Vec<String> = form.loose.iter().take(6).filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
        let more = form.loose.len().saturating_sub(loose_names.len());
        let (leave_it, leave_them) = match form.kind {
            Kind::Book => (tr!("Leave it where it is, listed as not in the book"), tr!("Leave them where they are, listed as not in the book")),
            Kind::Journal => (tr!("Leave it where it is, listed as not in the journal"), tr!("Leave them where they are, listed as not in the journal")),
            Kind::Folder => (tr!("Leave it where it is, listed as not in the folder"), tr!("Leave them where they are, listed as not in the folder")),
        };
        let notes_name = form.notes.clone().unwrap_or_else(|| "notes".into());
        let can_move = form.notes.is_some();
        let body = div()
            .flex()
            .flex_col()
            .text_size(px(12.5))
            .child(div().text_color(c(theme::muted())).line_height(px(19.)).child(tr!("{reason} Nothing is renamed or moved unless you say so.", reason = form.reason())))
            .child(div().mt_3().child(cards))
            // A plain folder is just its tree: nothing in it is set apart as notes.
            .when(form.kind != Kind::Folder, |d| d.child(label(tr!("NOTES"))).child(notes_row))
            .when(form.kind != Kind::Folder && !form.loose.is_empty(), |d| {
                d.child(label(trn!("THE OTHER FILE", "THE OTHER {n} FILES", form.loose.len())))
                    .child(
                        div()
                            .pb_1()
                            .text_color(c(theme::muted()))
                            .truncate()
                            .child(if more > 0 { tr!("{names}, and {more} more", names = loose_names.join(", "), more = more) } else { loose_names.join(", ") }),
                    )
                    .child(radio(("loose", 0), !form.move_loose, true, if form.loose.len() == 1 { leave_it } else { leave_them }).on_click(cx.listener(|this, _, _, cx| this.change_first_open(|f| f.move_loose = false, cx))).test_support())
                    .child(radio(("loose", 1), form.move_loose, can_move, if form.loose.len() == 1 { tr!("Move it into {folder}/", folder = notes_name) } else { tr!("Move them into {folder}/", folder = notes_name) }).when(can_move, |d| d.on_click(cx.listener(|this, _, _, cx| this.change_first_open(|f| f.move_loose = true, cx)))).test_support())
            })
            .child(buttons(vec![
                button("first-open-cancel", tr!("Not Now"), false).on_click(cx.listener(|this, _, w, cx| this.close_sheet(w, cx))).test_support().into_any_element(),
                button("first-open-confirm", open_as(form.kind), true).on_click(cx.listener(|this, _, w, cx| this.confirm_first_open(w, cx))).test_support().into_any_element(),
            ]))
            .into_any_element();
        (title, body)
    }

    pub fn show_project_settings(&mut self, _: &ProjectSettings, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.is_none() {
            return;
        }
        self.open_sheet(Sheet::Prefs { section: PrefSection::Project }, window, cx);
    }

    /// Under a Page or Writing row: what the window's project has of its own there, as
    /// "the idiot: 21" (dsky-w8tl, D4); a click opens the project's own Page or Writing (dsky-xgvl).
    pub(crate) fn own_note(&self, fields: &[&'static str], cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.project.as_ref()?;
        let general = Prefs::get(cx);
        let shows = p.page.over(general);
        let named = p.page.names();
        let values: Vec<String> = fields
            .iter()
            .filter(|f| named.contains(f))
            .map(|&f| match f {
                // Beside Alignment, a bare On would say nothing.
                "hyphenation" if shows.hyphenation => tr!("Hyphenate").to_string(),
                "hyphenation" => tr!("No hyphens").to_string(),
                f => shown(f, &shows),
            })
            .collect();
        if values.is_empty() {
            return None;
        }
        let text = tr!("{project}: {value}", project = project::spoken(&project::folder_name(&p.tree.root)), value = values.join(", "));
        let section = if PageOwn::WRITING.contains(&fields[0]) { PrefSection::ProjectWriting } else { PrefSection::ProjectPage };
        Some(
            div()
                .id(SharedString::from(format!("own-note-{}", fields[0])))
                .text_size(px(11.))
                .text_color(c(theme::mark()))
                .cursor_pointer()
                .hover(|d| d.underline())
                .role(Role::Link)
                .aria_label(SharedString::from(text.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sheet = Some(Sheet::Prefs { section });
                    cx.notify();
                }))
                .child(text)
                .test_support()
                .into_any_element(),
        )
    }

    /// The project's own Page (dsky-w8tl, dsky-xgvl): the app's Page rows, each with Default first, under
    /// the open document drawn as the project shows it.
    pub(crate) fn project_page_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(p) = &self.project else { return Vec::new() };
        let own = p.page.clone();
        let general = Prefs::get(cx).clone();
        let caption = |id: &'static str, set: bool, cx: &mut Context<Self>| Some(own_caption(id, set, PrefSection::Page, cx));
        let on_off = || vec![(true, tr!("On").to_string(), None), (false, tr!("Off").to_string(), None)];
        let fonts: Vec<(usize, String, crate::sheets::Face)> = crate::sheets::PAGE_FONTS.iter().enumerate().map(|(i, &(family, name))| (i, name.to_string(), Some((family, px(12.5))))).collect();
        let font = own.font_family.as_deref().and_then(|f| crate::sheets::PAGE_FONTS.iter().position(|(family, _)| *family == f));
        let hand = (general.hand_font.family(), px(19. * general.hand_font.scale()));
        let mut rows = vec![self.page_sample(Some(own.clone()), cx)];
        rows.extend([
            row_noted(tr!("Font"), None, caption("own-font", font.is_some(), cx), own_chips("own-font", (shown("font_family", &general), false), fonts, font, |o, v| o.font_family = v.map(|i| crate::sheets::PAGE_FONTS[i].0.to_string()), cx)).into_any_element(),
            row_noted(
                tr!("Headings"),
                None,
                caption("own-headings", own.hand_headings.is_some(), cx),
                own_chips("own-headings", (shown("hand_headings", &general), true), vec![(false, tr!("Page font").to_string(), None), (true, tr!("Hand font").to_string(), Some(hand))], own.hand_headings, |o, v| o.hand_headings = v, cx),
            )
            .into_any_element(),
            row_noted(
                tr!("Text size"),
                None,
                caption("own-size", own.font_size.is_some(), cx),
                own_chips("own-size", (shown("font_size", &general), true), Prefs::TEXT_SIZES.iter().map(|&s| (s as i32, s.to_string(), None)).collect(), own.font_size.map(|s| s.round() as i32), |o, v| o.font_size = v.map(|v| v as f32), cx),
            )
            .into_any_element(),
            row_noted(
                tr!("Column width"),
                None,
                caption("own-column", own.column_chars.is_some(), cx),
                own_chips("own-column", (shown("column_chars", &general), true), [58, 66, 74, 82, 90].map(|n| (n, n.to_string(), None)).to_vec(), own.column_chars, |o, v| o.column_chars = v, cx),
            )
            .into_any_element(),
            row_noted(
                tr!("Line spacing"),
                None,
                caption("own-spacing", own.line_spacing.is_some(), cx),
                own_chips("own-spacing", (shown("line_spacing", &general), true), SPACINGS.iter().map(|(v, n)| (*v, n(), None)).collect(), own.line_spacing.map(|s| (s * 100.).round() as i32), |o, v| o.line_spacing = v.map(|v| v as f32 / 100.), cx),
            )
            .into_any_element(),
            row_noted(
                tr!("Alignment"),
                None,
                caption("own-alignment", own.alignment.is_some(), cx),
                own_chips("own-alignment", (shown("alignment", &general), true), vec![(Alignment::Left, l10n::trc!("alignment", "Left").to_string(), None), (Alignment::Justified, tr!("Justified").to_string(), None)], own.alignment, |o, v| o.alignment = v, cx),
            )
            .into_any_element(),
            row_noted(tr!("Hyphenate"), None, caption("own-hyphenation", own.hyphenation.is_some(), cx), own_chips("own-hyphenation", (shown("hyphenation", &general), true), on_off(), own.hyphenation, |o, v| o.hyphenation = v, cx)).into_any_element(),
            row_noted(
                tr!("Paragraphs"),
                None,
                caption("own-paragraphs", own.paragraphs.is_some(), cx),
                own_chips("own-paragraphs", (shown("paragraphs", &general), true), vec![(ParagraphLook::Spaced, tr!("Spaced").to_string(), None), (ParagraphLook::Indented, tr!("Indented").to_string(), None)], own.paragraphs, |o, v| o.paragraphs = v, cx),
            )
            .into_any_element(),
        ]);
        rows.push(self.project_foot(Some(false), cx));
        rows
    }

    /// The project's own Writing (dsky-xgvl): the switches of the app's Writing a project can set.
    pub(crate) fn project_writing_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(p) = &self.project else { return Vec::new() };
        let own = p.page.clone();
        let general = Prefs::get(cx).clone();
        let caption = |id: &'static str, set: bool, cx: &mut Context<Self>| Some(own_caption(id, set, PrefSection::Writing, cx));
        let on_off = || vec![(true, tr!("On").to_string(), None), (false, tr!("Off").to_string(), None)];
        let mut rows = vec![
            crate::sheets::heading(tr!("IN WRITING MODE")),
            row_noted(tr!("Zen writing"), None, caption("own-zen", own.zen_writing.is_some(), cx), own_chips("own-zen", (shown("zen_writing", &general), true), on_off(), own.zen_writing, |o, v| o.zen_writing = v, cx)).into_any_element(),
            row_noted(tr!("Typewriter scrolling"), None, caption("own-typewriter", own.typewriter.is_some(), cx), own_chips("own-typewriter", (shown("typewriter", &general), true), on_off(), own.typewriter, |o, v| o.typewriter = v, cx)).into_any_element(),
            row_noted(tr!("Private mode"), None, caption("own-private", own.private_mode.is_some(), cx), own_chips("own-private", (shown("private_mode", &general), true), on_off(), own.private_mode, |o, v| o.private_mode = v, cx)).into_any_element(),
            crate::sheets::heading(tr!("AS YOU TYPE")),
            row_noted(tr!("Smart punctuation"), None, caption("own-smart", own.smart_punctuation.is_some(), cx), own_chips("own-smart", (shown("smart_punctuation", &general), true), on_off(), own.smart_punctuation, |o, v| o.smart_punctuation = v, cx)).into_any_element(),
            row_noted(tr!("Fix capitals"), None, caption("own-capitals", own.fix_capitals.is_some(), cx), own_chips("own-capitals", (shown("fix_capitals", &general), true), on_off(), own.fix_capitals, |o, v| o.fix_capitals = v, cx)).into_any_element(),
            row_noted(tr!("Correct typos"), None, caption("own-typos", own.correct_typos.is_some(), cx), own_chips("own-typos", (shown("correct_typos", &general), true), on_off(), own.correct_typos, |o, v| o.correct_typos = v, cx)).into_any_element(),
            row_noted(
                tr!("Check spelling"),
                None,
                caption("own-spelling", own.spell_check.is_some(), cx),
                own_chips(
                    "own-spelling",
                    (shown("spell_check", &general), true),
                    vec![(SpellCheck::Always, tr!("Always").to_string(), None), (SpellCheck::Editing, tr!("Editing only").to_string(), None), (SpellCheck::Off, tr!("Off").to_string(), None)],
                    own.spell_check,
                    |o, v| o.spell_check = v,
                    cx,
                ),
            )
            .into_any_element(),
        ];
        rows.push(self.project_foot(Some(true), cx));
        rows
    }

    pub(crate) fn project_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(p) = &self.project else { return Vec::new() };
        let s = p.tree.settings();
        let folders = project::notes_candidates(&p.tree.root, p.tree.kind);
        // A look of its own (dsky-m2x6, dsky-ade6): a theme for each mode, an appearance; a theme that is
        // gone reads as Default.
        let look = p.look.clone();
        let editing = self.theme_tab_editing;
        let follows = (if editing { &look.editing } else { &look.writing }).as_deref().is_none_or(|id| theme::find(id).is_none());
        let prefs = crate::prefs::Prefs::get(cx).clone();
        let appearances = div()
            .flex()
            .flex_wrap()
            .rounded_md()
            .border_1()
            .border_color(c(theme::line()))
            .overflow_hidden()
            .children(
                [(None, tr!("Default").to_string()), (Some(Appearance::Dark), tr!("Dark").to_string()), (Some(Appearance::Light), tr!("Light").to_string()), (Some(Appearance::System), crate::os_text::match_system().to_string())]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (a, label))| {
                        let on = look.appearance == a;
                        div()
                            .id(("project-appearance", i))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .px_3()
                            .py_1()
                            .cursor_pointer()
                            .when(i > 0, |d| d.border_l_1().border_color(c(theme::line())))
                            .when(on, |d| d.bg(ca(theme::accent(), 0.22)).text_color(c(theme::text())))
                            .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
                            .role(Role::RadioButton)
                            .aria_label(SharedString::from(label.clone()))
                            .aria_selected(on)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_project_look(|l| l.appearance = a, cx);
                            }))
                            .children(a.map(crate::sheets::swatch))
                            .child(label)
                            .test_support()
                    }),
            );
        let notes = s.notes.clone();
        let kinds = div()
            .flex()
            .rounded_md()
            .border_1()
            .border_color(c(theme::line()))
            .overflow_hidden()
            .children(Kind::ALL.into_iter().enumerate().map(|(i, k)| {
                let on = k == s.kind;
                let notes = notes.clone();
                div()
                    .id(("project-type", i))
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .when(i > 0, |d| d.border_l_1().border_color(c(theme::line())))
                    .when(on, |d| d.bg(ca(theme::accent(), 0.22)).text_color(c(theme::text())))
                    .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
                    .role(Role::RadioButton)
                    .aria_label(kind_title(k))
                    .aria_selected(on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(root) = this.project_root().map(Path::to_path_buf) else { return };
                        let notes = notes.clone().or_else(|| project::notes_guess(&root, k));
                        this.apply_settings(Settings { kind: k, notes, title: None, author: None, date: None, language: None, look: Default::default() }, cx);
                    }))
                    .child(kind_title(k))
                    .test_support()
            }));
        let kind = s.kind;
        let chips = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(notes_choices(&folders, s.notes.as_deref()).into_iter().enumerate().map(|(i, n)| {
                let on = s.notes.as_deref() == Some(n.as_str());
                let shown = if folders.contains(&n) { format!("{n}/") } else { tr!("{folder}/ (new)", folder = n) };
                let pick = n.clone();
                chip(("settings-notes", i), on, shown)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_settings(Settings { kind, notes: Some(pick.clone()), title: None, author: None, date: None, language: None, look: Default::default() }, cx);
                    }))
                    .test_support()
            }))
            .child(
                chip(("settings-notes", 99), s.notes.is_none(), tr!("none"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_settings(Settings { kind, notes: None, title: None, author: None, date: None, language: None, look: Default::default() }, cx);
                    }))
                    .test_support(),
            );
        // A journal's: today's date in each form, then none (PROJ-6).
        let dates = (kind == Kind::Journal).then(|| {
            let on = project::date_heading(&p.tree.root);
            let today = project::Day::today();
            let notes = s.notes.clone();
            div().flex().flex_wrap().gap_2().children(project::DateHeading::ALL.into_iter().enumerate().map(|(i, d)| {
                let notes = notes.clone();
                chip(("settings-date", i), d == on, today.heading(d).unwrap_or_else(|| l10n::trc!("date heading", "none").into()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_settings(Settings { kind, notes: notes.clone(), title: None, author: None, date: Some(d), language: None, look: Default::default() }, cx);
                    }))
                    .test_support()
            }))
        });
        // The project's General in the sidebar, under its name (dsky-xgvl): the page opens on what only it has.
        vec![row(tr!("Type"), None, kinds).into_any_element()]
            .into_iter()
            .chain((kind != Kind::Folder).then(|| row(tr!("Notes folder"), None, chips).into_any_element()))
            .chain(dates.map(|d| row(tr!("Date at the top"), Some(tr!("of each new day")), d).into_any_element()))
            .chain([
                // General's WINDOW heading, over the same two rows.
                crate::sheets::heading(tr!("WINDOW")),
                row_noted(tr!("Appearance"), None, Some(own_caption("project-appearance", look.appearance.is_some(), PrefSection::General, cx)), appearances).into_any_element(),
                row_noted(tr!("Theme"), None, Some(own_caption("project-theme", !follows, PrefSection::General, cx)), {
                    let tiles = crate::theme_ui::project_tiles(&look, editing, &prefs, cx);
                    crate::theme_ui::with_segment("project-theme-mode", editing, tiles, cx)
                })
                .into_any_element(),
                self.project_foot(None, cx),
            ])
            .collect()
    }

    /// The foot of a project's section: where its settings are kept, and for Page (`Some(false)`) or
    /// Writing (`Some(true)`), *Use General’s Settings* once the project sets any there. It puts back
    /// that section only; the type and the theme stay (dsky-w8tl D5, dsky-xgvl).
    fn project_foot(&self, section: Option<bool>, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = &self.project else { return div().into_any_element() };
        let in_folder = project::keeps_settings_file(&p.tree.root, &p.tree.settings());
        let reset = section.filter(|&writing| p.page.count(writing) > 0);
        div()
            .pt_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().text_size(px(11.)).text_color(c(theme::faint())).child(if in_folder { tr!("saved in the folder") } else { crate::os_text::kept_on_this_computer() }))
            .children(reset.map(|writing| {
                crate::sheets::button("project-use-general", tr!("Use General’s Settings"), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_project_page(|o| o.clear(writing), cx);
                    }))
                    .test_support()
            }))
            .into_any_element()
    }

    pub fn new_project(&mut self, _: &NewProject, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let name = cx.new(|cx| {
            let mut f = TextView::new(Mode::Field, model, cx);
            f.placeholder = tr!("untitled").into();
            f
        });
        let sub = cx.subscribe_in(&name, window, |this, _, e: &ViewEvent, window, cx| match e {
            ViewEvent::Confirm => this.create_project(window, cx),
            ViewEvent::Cancel => this.close_sheet(window, cx),
            ViewEvent::Edited => cx.notify(),
            _ => {}
        });
        let place = self
            .project_root()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(crate::bookmarks::last_place)
            .or_else(|| crate::platform::home().map(|h| h.join("Documents")))
            .unwrap_or_else(|| PathBuf::from("/"));
        let focus = name.read(cx).focus.clone();
        let form = NewProjectForm { name, place, kind: Kind::Book, notes: true, parts: false, years: true, error: None, _sub: sub };
        self.open_sheet(Sheet::NewProject(Box::new(form)), window, cx);
        window.focus(&focus, cx);
    }

    fn change_new_project(&mut self, f: impl FnOnce(&mut NewProjectForm), cx: &mut Context<Self>) {
        if let Some(Sheet::NewProject(form)) = &mut self.sheet {
            form.error = None;
            f(form);
            cx.notify();
        }
    }

    #[cfg_attr(not(feature = "shots"), allow(dead_code))]
    pub(crate) fn set_new_project_place(&mut self, place: PathBuf, cx: &mut Context<Self>) {
        self.change_new_project(|f| f.place = place, cx);
    }

    fn choose_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr!("Choose").into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(place) = paths.into_iter().next() {
                    // Chosen in a panel, so the sandbox lets it be written: for good, with this.
                    crate::bookmarks::remember_place(&place);
                    let _ = this.update(cx, |this, cx| this.change_new_project(|f| f.place = place, cx));
                }
            }
        })
        .detach();
    }

    fn new_project_plan(form: &NewProjectForm, name: &str) -> (PathBuf, Vec<(String, &'static str)>) {
        let root = form.place.join(project::slug(if name.is_empty() { "untitled" } else { name }));
        let folder = format!("{}/", root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let mut lines = vec![(folder, "")];
        let year = project::Day::today().year;
        match form.kind {
            Kind::Book if form.parts => {
                lines.push(("  part-1/".into(), ""));
                lines.push(("    01-untitled.md".into(), tr!("the first chapter, open and ready")));
            }
            Kind::Book => lines.push(("  01-untitled.md".into(), tr!("the first chapter, open and ready"))),
            Kind::Journal if form.years => {
                lines.push((format!("  {year}/"), ""));
                lines.push((format!("    {}", project::Day::today().file_name()), tr!("today, dated on creation")));
            }
            Kind::Journal => lines.push((format!("  {}", project::Day::today().file_name()), tr!("today, dated on creation"))),
            Kind::Folder => lines.push(("  untitled.md".into(), "")),
        }
        if form.notes {
            lines.push(("  notes/".into(), ""));
        }
        if form.kind != Kind::Folder {
            lines.push(("  .dostoevsky".into(), crate::os_text::file_type_hidden_in_file_manager()));
        }
        (root, lines)
    }

    /// Under the sandbox an unallowed place is asked for once in a panel; its bookmark keeps it.
    pub(crate) fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create_project_in_place(true, window, cx);
    }

    fn create_project_in_place(&mut self, may_ask: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::NewProject(form)) = &self.sheet else { return };
        let name = form.name.read(cx).field_text().trim().to_string();
        let (root, _) = Self::new_project_plan(form, &name);
        let place = form.place.clone();
        if name.is_empty() {
            return self.change_new_project(|f| f.error = Some(tr!("Give it a name").into()), cx);
        }
        match self.make_project(&root) {
            Err(e) if may_ask && e.kind() == std::io::ErrorKind::PermissionDenied && crate::bookmarks::sandboxed() => {
                self.change_new_project(|_| {}, cx);
                let rx = crate::platform::ask_for_folder(&place, tr!("Allow Dostoevsky to make projects in this folder. It asks only once."), tr!("Allow"), cx);
                cx.spawn_in(window, async move |this, cx| {
                    if let Ok(Some(place)) = rx.recv().await {
                        crate::bookmarks::remember_place(&place);
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.change_new_project(|f| f.place = place, cx);
                            this.create_project_in_place(false, window, cx);
                        });
                    }
                })
                .detach();
            }
            Err(e) => self.change_new_project(|f| f.error = Some(e.to_string()), cx),
            Ok(()) => self.project_made(root, window, cx),
        }
    }

    fn project_made(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_sheet(window, cx);
        cx.defer(move |cx| crate::open_project(root, cx));
    }

    /// A permission error keeps its kind, so Create can ask for the place.
    fn make_project(&self, root: &Path) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        let Some(Sheet::NewProject(form)) = &self.sheet else { return Ok(()) };
        let (kind, notes, parts, years) = (form.kind, form.notes, form.parts, form.years);
        if root.exists() && std::fs::read_dir(root).map(|mut d| d.next().is_some()).unwrap_or(true) {
            let n = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return Err(Error::other(tr!("There’s already a folder called “{name}” there", name = n)));
        }
        let s = Settings { kind, notes: notes.then(|| "notes".to_string()), title: None, author: None, date: None, language: None, look: Default::default() };
        let made = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(root)?;
            if notes {
                std::fs::create_dir_all(root.join("notes"))?;
            }
            match kind {
                Kind::Book => {
                    let dir = if parts { root.join("part-1") } else { root.to_path_buf() };
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(dir.join("01-untitled.md"), "")?;
                }
                Kind::Journal => {
                    if years {
                        std::fs::create_dir_all(root.join(project::Day::today().year.to_string()))?;
                    }
                }
                Kind::Folder => std::fs::write(root.join("untitled.md"), "")?,
            }
            if project::keeps_settings_file(root, &s) {
                project::write_settings(root, &s)?;
            } else {
                let memory = files::ProjectMemory { kind: Some(s.kind.key().into()), notes: s.notes.clone(), ..Default::default() };
                files::save_project_memory(root, &memory);
            }
            Ok(())
        })();
        made.map_err(|e| Error::new(if e.kind() == ErrorKind::PermissionDenied { e.kind() } else { ErrorKind::Other }, tr!("Couldn’t make the folder: {error}", error = e)))
    }

    pub(crate) fn render_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let _ = window;
        let Some(Sheet::NewProject(form)) = &self.sheet else { return (Empty.into_any_element(), Empty.into_any_element()) };
        let name_text = form.name.read(cx).field_text().trim().to_string();
        let (_, plan) = Self::new_project_plan(form, &name_text);
        let (field, place, kind, notes, parts, years, error) = (form.name.clone(), tilde(&form.place), form.kind, form.notes, form.parts, form.years, form.error.clone());
        let title = div().font_family(theme::hand()).text_size(theme::hand_px(25.)).text_color(c(theme::accent())).child(tr!("New Project")).into_any_element();
        let field_row = |label: &'static str, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .mb_2()
                .child(div().min_w(px(72.)).flex_none().whitespace_nowrap().text_right().text_color(c(theme::muted())).child(label))
                .child(control)
        };
        let name_box = div()
            .id("new-project-name")
            .flex_1()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(c(theme::bg()))
            .border_1()
            .border_color(c(theme::accent()))
            .child(field)
            .test_support()
            .into_any_element();
        let place_box = div()
            .flex_1()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().min_w_0().px_2().py_1().rounded_md().bg(c(theme::bg())).border_1().border_color(c(theme::line())).truncate().text_color(c(theme::text_2())).child(place))
            .child(
                div()
                    .id("new-project-place")
                    .cursor_pointer()
                    .text_color(c(theme::accent()))
                    .on_click(cx.listener(|this, _, w, cx| this.choose_place(w, cx)))
                    .child(tr!("Choose…"))
                    .test_support(),
            )
            .into_any_element();
        let mini = |k: Kind| -> Vec<String> {
            match k {
                // `untitled` is the file's name on disk (`01-untitled.md`), so the row says it too.
                Kind::Book => vec!["01 untitled".into(), "02 …".into(), "notes/".into()],
                Kind::Journal => vec![tr!("today…").into(), tr!("yesterday").into(), "notes/".into()],
                Kind::Folder => vec!["untitled".into(), tr!("(last changed first)").into(), String::new()],
            }
        };
        let cards = div().flex().gap_3().children(Kind::ALL.into_iter().map(|k| {
            let id = match k {
                Kind::Book => "new-book",
                Kind::Journal => "new-journal",
                Kind::Folder => "new-folder",
            };
            card(id, k, kind == k, None, mini(k))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_new_project(
                        |f| {
                            f.kind = k;
                            f.notes = k != Kind::Folder;
                        },
                        cx,
                    )
                }))
                .test_support()
        }));
        let mut options: Vec<AnyElement> = Vec::new();
        match kind {
            Kind::Book => {
                options.push(check("new-notes", notes, tr!("A notes folder, for people, places and plans")).on_click(cx.listener(|this, _, _, cx| this.change_new_project(|f| f.notes = !f.notes, cx))).test_support().into_any_element());
                options.push(check("new-parts", parts, tr!("Start with parts")).on_click(cx.listener(|this, _, _, cx| this.change_new_project(|f| f.parts = !f.parts, cx))).test_support().into_any_element());
            }
            Kind::Journal => {
                options.push(check("new-years", years, tr!("A folder for each year")).on_click(cx.listener(|this, _, _, cx| this.change_new_project(|f| f.years = !f.years, cx))).test_support().into_any_element());
                options.push(check("new-notes", notes, tr!("A notes folder")).on_click(cx.listener(|this, _, _, cx| this.change_new_project(|f| f.notes = !f.notes, cx))).test_support().into_any_element());
            }
            Kind::Folder => {
                options.push(check("new-notes", notes, tr!("A notes folder")).on_click(cx.listener(|this, _, _, cx| this.change_new_project(|f| f.notes = !f.notes, cx))).test_support().into_any_element());
            }
        }
        let tree = div()
            .p_3()
            .rounded_md()
            .bg(c(theme::bg()))
            .border_1()
            .border_color(c(theme::line()))
            .text_size(px(12.))
            .line_height(px(20.))
            .children(plan.into_iter().map(|(line, note)| {
                let hidden = line.trim_start().starts_with('.');
                div()
                    .flex()
                    .gap_4()
                    .child(div().w(px(220.)).flex_none().whitespace_nowrap().text_color(if hidden { c(theme::faint()) } else { c(theme::text_2()) }).child(line))
                    .child(div().truncate().text_color(c(theme::faint())).child(note))
            }));
        let body = div()
            .flex()
            .flex_col()
            .text_size(px(12.5))
            .child(field_row(tr!("Name"), name_box))
            .child(field_row(tr!("In"), place_box))
            .child(label(tr!("WHAT IS IT")))
            .child(cards)
            .child(div().mt_3().flex().flex_col().children(options))
            .child(label(tr!("MAKES")))
            .child(tree)
            .children(error.map(|e| div().id("new-project-error").mt_2().text_color(c(theme::danger())).child(e).test_support()))
            .child(buttons(vec![
                button("new-project-cancel", tr!("Cancel"), false).on_click(cx.listener(|this, _, w, cx| this.close_sheet(w, cx))).test_support().into_any_element(),
                button("new-project-create", tr!("Create"), true).on_click(cx.listener(|this, _, w, cx| this.create_project(w, cx))).test_support().into_any_element(),
            ]))
            .into_any_element();
        (title, body)
    }
}
