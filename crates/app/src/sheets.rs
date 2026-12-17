use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use doc_model::Scope;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use l10n::{tr, trc, trn};

use crate::actions::*;
use crate::context_menu::shortcut_label;
use crate::format;
use crate::markdown::{BlockKind, LineStyle, Span};
use crate::prefs::{Alignment, Appearance, Autosave, CaretShape, CommentLook, CutLook, Effects, HandFont, HiddenLook, ParagraphLook, Prefs, SpellCheck, StaysVisible, WheelSwitch, ZenFade, ZenFocus};
use crate::theme::{self, c, ca};
use crate::workspace::Workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefSection {
    General,
    Page,
    Writing,
    Editing,
    Ai,
    /// Only in a project window: the project's own page (its type, notes, look), then its own Page
    /// and Writing, which mirror the app's sections of those names (dsky-xgvl).
    Project,
    ProjectPage,
    ProjectWriting,
}

impl PrefSection {
    pub fn is_project(self) -> bool {
        matches!(self, PrefSection::Project | PrefSection::ProjectPage | PrefSection::ProjectWriting)
    }
}

pub enum Sheet {
    Source,
    Export(Box<crate::export_ui::ExportForm>),
    Shortcuts,
    Prefs { section: PrefSection },
    ThemeEditor(Box<crate::theme_ui::ThemeEditor>),
    Detached,
    NewProject(Box<crate::project_sheets::NewProjectForm>),
    ProjectType(crate::project_sheets::FirstOpen),
}

impl Sheet {
    fn compact(&self) -> bool {
        matches!(self, Sheet::NewProject(_) | Sheet::ProjectType(_))
    }
}

/// Every source line is an element; what's cut off here still copies.
const SOURCE_LINES: usize = 2000;

type Setter = Rc<dyn Fn(&mut Prefs, f32)>;

pub(crate) fn set_prefs(cx: &mut App, f: impl FnOnce(&mut Prefs)) {
    let mut p = Prefs::get(cx).clone();
    f(&mut p);
    p.save();
    let old = Prefs::get(cx);
    let menus_changed = (old.appearance, old.zen_writing, old.typewriter, old.private_mode, old.alignment, old.hyphenation, old.paragraphs, old.font_size, old.ai.enabled, &old.language, &old.panel_tabs)
        != (p.appearance, p.zen_writing, p.typewriter, p.private_mode, p.alignment, p.hyphenation, p.paragraphs, p.font_size, p.ai.enabled, &p.language, &p.panel_tabs)
        || (&old.theme, &old.editing_theme) != (&p.theme, &p.editing_theme);
    if old.language != p.language {
        // Tests switch only their own thread, so tests running beside them stay in English.
        if cfg!(test) {
            l10n::set_for_thread(Some(p.ui_language()));
        } else {
            l10n::set(p.ui_language());
        }
    }
    let cuts_changed = crate::prefs::publish(&p);
    cx.set_global(p);
    crate::theme::apply(cx);
    if cuts_changed {
        crate::represent_cuts(cx);
    }
    if menus_changed {
        crate::refresh_menus(cx);
    }
    cx.refresh_windows();
}

pub(crate) fn segmented<T: std::marker::Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(T, String)>,
    current: T,
    set: impl Fn(&mut Prefs, T) + 'static,
) -> impl IntoElement {
    segmented_with(id, options.into_iter().map(|(v, l)| (v, l, None, None)).collect(), current, set)
}

/// An unknown family shows as JetBrains Mono.
pub(crate) const PAGE_FONTS: [(&str, &str); 4] =
    [(theme::MONO, "JetBrains Mono"), (theme::PLEX, "IBM Plex Mono"), (theme::QUATTRO, "iA Writer Quattro"), (theme::LITERATA, "Literata")];

pub(crate) type Face = Option<(&'static str, Pixels)>;

fn segmented_with<T: std::marker::Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(T, String, Option<AnyElement>, Face)>,
    current: T,
    set: impl Fn(&mut Prefs, T) + 'static,
) -> impl IntoElement {
    chips(id, options, current, set, false)
}

/// Chips that show only their pictures; the names are their tooltips.
fn swatch_chips<T: std::marker::Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(T, String, AnyElement)>,
    current: T,
    set: impl Fn(&mut Prefs, T) + 'static,
) -> impl IntoElement {
    chips(id, options.into_iter().map(|(v, l, p)| (v, l, Some(p), None)).collect(), current, set, true)
}

fn chips<T: std::marker::Copy + PartialEq + 'static>(
    id: &'static str,
    options: Vec<(T, String, Option<AnyElement>, Face)>,
    current: T,
    set: impl Fn(&mut Prefs, T) + 'static,
    pictures_only: bool,
) -> impl IntoElement {
    let set = Rc::new(set);
    div()
        .flex()
        // Too narrow a sheet for every option (the Font row at 520 px): the last ones wrap.
        .flex_wrap()
        .rounded_md()
        .border_1()
        .border_color(c(theme::line()))
        .overflow_hidden()
        .children(options.into_iter().enumerate().map(move |(i, (v, label, picture, face))| {
            let set = set.clone();
            let on = v == current;
            div()
                .id((id, i))
                .px_3()
                .py_1()
                .cursor_pointer()
                .when(i > 0, |d| d.border_l_1().border_color(c(theme::line())))
                .when(on, |d| d.bg(ca(theme::accent(), 0.22)).text_color(c(theme::text())))
                .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
                .role(Role::RadioButton)
                .aria_label(label.clone())
                .aria_selected(on)
                .on_click(move |_, _, cx| set_prefs(cx, |p| set(p, v)))
                .flex()
                .items_center()
                .gap_2()
                .children(picture)
                .when(pictures_only, |d| d.min_h(px(22.)).tooltip(crate::about::tip(label.clone())))
                .when(!pictures_only, |d| {
                    d.child(match face {
                        Some((family, size)) => div().font_family(family).text_size(size).child(label).into_any_element(),
                        None => label.into_any_element(),
                    })
                })
                .test_support()
        }))
}

/// Choice 0 follows macOS; the others are `l10n::Lang::ALL`.
fn language_picker(p: &Prefs, open: bool) -> impl IntoElement {
    const BOX_HEIGHT: f32 = 30.;
    let mut options = vec![crate::os_text::match_system().to_string()];
    options.extend(l10n::Lang::ALL.iter().map(|l| l.native_name().to_string()));
    let current = p.language.as_deref().and_then(l10n::Lang::from_code).and_then(|l| l10n::Lang::ALL.iter().position(|x| *x == l)).map_or(0, |i| i + 1);
    let toggle = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        let a = cx.default_global::<crate::assist::Assist>();
        a.menu = if open { None } else { Some(crate::assist::PrefsMenu::Language) };
        cx.refresh_windows();
    };
    let picker = div()
        .id("language")
        .role(Role::ComboBox)
        .aria_label(options[current].clone())
        .aria_expanded(open)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .w(px(240.))
        .h(px(BOX_HEIGHT))
        .px_3()
        .rounded_md()
        .border_1()
        .border_color(if open { c(theme::accent()) } else { c(theme::line()) })
        .cursor_pointer()
        .on_click(toggle)
        .child(div().text_color(c(theme::text())).child(options[current].clone()))
        .child(div().text_color(c(theme::muted())).child("▾"))
        .test_support();
    // Below the box when the list fits, else just above it (switching sides drops the offset).
    let list = open.then(|| {
        deferred(
            anchored().offset(point(px(0.), px(BOX_HEIGHT))).child(
                div().py_1().child(
                div()
                    .id("language-menu")
                    .occlude()
                    .w(px(240.))
                    .p_1()
                    .rounded_lg()
                    .border_1()
                    .border_color(c(theme::line()))
                    .bg(c(theme::bg_raised()))
                    .shadow_lg()
                    .children(options.into_iter().enumerate().map(move |(i, label)| {
                        let on = i == current;
                        div()
                            .id(("language", i))
                            .role(Role::RadioButton)
                            .aria_label(label.clone())
                            .aria_selected(on)
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(c(theme::text()))
                            .when(on, |d| d.bg(ca(theme::accent(), 0.22)))
                            .hover(|d| d.bg(ca(theme::accent(), 0.16)))
                            .on_click(move |_, _, cx| {
                                cx.default_global::<crate::assist::Assist>().menu = None;
                                set_prefs(cx, |p| p.language = i.checked_sub(1).map(|i| l10n::Lang::ALL[i].code().to_string()));
                            })
                            .child(label)
                            .test_support()
                    }))
                    .test_support(),
                ),
            ),
        )
        .with_priority(2)
    });
    div().relative().child(picker).children(list.map(|l| div().absolute().top_0().left_0().child(l)))
}

pub(crate) fn swatch(a: Appearance) -> AnyElement {
    let (light, dark) = theme::resolved();
    let (bg, ink) = match a {
        Appearance::Dark => (dark.bg, dark.text),
        Appearance::Light | Appearance::System => (light.bg, light.text),
    };
    let ink = if a == Appearance::System { dark.accent } else { ink };
    let line = move |w: f32, top: f32| div().absolute().left(px(3.)).top(px(top)).w(px(w)).h(px(1.5)).rounded(px(1.)).bg(c(ink));
    div()
        .relative()
        .w(px(18.))
        .h(px(12.))
        .rounded(px(2.5))
        .overflow_hidden()
        .border_1()
        .border_color(ca(theme::muted(), 0.5))
        .bg(c(bg))
        .when(a == Appearance::System, |d| d.child(div().absolute().right_0().top_0().w(px(9.)).h_full().bg(c(dark.bg))))
        .child(line(10., 2.5))
        .child(line(7., 6.))
        .into_any_element()
}

/// Each caret shape after an `a`, as on the page.
fn caret_swatch(shape: CaretShape) -> AnyElement {
    let mark = |left: f32, top: f32, w: f32, h: f32| div().absolute().left(px(left)).top(px(top)).w(px(w)).h(px(h)).bg(c(theme::accent()));
    div()
        .relative()
        .w(px(16.))
        .h(px(14.))
        .font_family(theme::PLEX)
        .text_size(px(12.))
        .line_height(px(14.))
        .text_color(c(theme::text()))
        .child("a")
        .when(shape == CaretShape::Bar, |d| d.child(mark(8., 1., 1.5, 12.)))
        .when(shape == CaretShape::Underline, |d| d.child(mark(8., 12.5, 7., 1.5)))
        .into_any_element()
}

/// Private mode's looks, drawn as on the page: a few words' worth of each.
fn hidden_swatch(look: HiddenLook) -> AnyElement {
    let ink = theme::text();
    let shape = |w: f32, h: f32, r: f32| div().w(px(w)).h(px(h)).rounded(px(r)).bg(c(ink));
    let row = div().flex().items_center().justify_center().gap(px(3.)).min_w(px(30.)).h(px(14.));
    match look {
        HiddenLook::Dots => row.children((0..3).map(|_| shape(4., 4., 2.))),
        HiddenLook::Bars => row.children((0..3).map(|_| shape(8., 4., 1.))),
        HiddenLook::Solid => row.child(shape(26., 6., 1.)),
        // No blur in a div: soft shadows stand in for blurred letters.
        HiddenLook::Blur => row.children((0..3).map(|_| {
            div().w(px(8.)).h(px(5.)).rounded(px(2.5)).bg(ca(ink, 0.45)).shadow(vec![BoxShadow {
                color: ca(ink, 0.6),
                offset: point(px(0.), px(0.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            }])
        })),
    }
    .into_any_element()
}

fn toggle(id: &'static str, on: bool, set: impl Fn(&mut Prefs, bool) + 'static) -> impl IntoElement {
    toggle_with(id, on, move |cx, v| set_prefs(cx, |p| set(p, v)))
}

pub(crate) fn toggle_with(id: &'static str, on: bool, set: impl Fn(&mut App, bool) + 'static) -> impl IntoElement {
    div()
        .id(id)
        .w(px(38.))
        .h(px(22.))
        .rounded_full()
        .p(px(3.))
        .cursor_pointer()
        .bg(if on { c(theme::accent()) } else { c(theme::line()) })
        .flex()
        .when(on, |d| d.justify_end())
        .role(Role::Switch)
        .aria_toggled(crate::workspace::toggled(on))
        .on_click(move |_, _, cx| set(cx, !on))
        .child(div().size(px(16.)).rounded_full().bg(if on { c(theme::bg()) } else { c(theme::muted()) }))
        .test_support()
}

fn slider(id: &'static str, value: f32, min: f32, max: f32, w: Pixels, set: impl Fn(&mut Prefs, f32) + 'static) -> impl IntoElement {
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let set: Setter = Rc::new(set);
    let k = ((value - min) / (max - min)).clamp(0., 1.);
    let apply = {
        let bounds = bounds.clone();
        move |x: Pixels, cx: &mut App, set: &Setter| {
            let b = bounds.get();
            if b.size.width <= px(0.) {
                return;
            }
            let t = ((x - b.left()) / b.size.width).clamp(0., 1.);
            let v = min + (max - min) * t;
            set_prefs(cx, |p| set(p, v));
        }
    };
    let apply2 = apply.clone();
    let (set1, set2) = (set.clone(), set);
    div()
        .on_children_prepainted({
            let bounds = bounds.clone();
            move |b, _, _| {
                if let Some(b) = b.first() {
                    bounds.set(*b);
                }
            }
        })
        .id(id)
        .role(Role::Slider)
        .aria_numeric_value(value as f64)
        .aria_min_numeric_value(min as f64)
        .aria_max_numeric_value(max as f64)
        .w(w)
        .h(px(18.))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |e, _, cx| apply(e.position.x, cx, &set1))
        .on_mouse_move(move |e, _, cx| {
            if e.pressed_button == Some(MouseButton::Left) {
                apply2(e.position.x, cx, &set2)
            }
        })
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(c(theme::line()))
                .child(div().absolute().left_0().top_0().h_full().w(relative(k)).rounded_full().bg(c(theme::accent())))
                .child(div().absolute().top(px(-5.)).left(relative(k)).ml(px(-7.)).size(px(14.)).rounded_full().bg(c(theme::text()))),
        )
        .test_support()
}

pub(crate) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, primary: bool) -> Stateful<Div> {
    button_look(id, label, primary).cursor_pointer().hover(|d| d.bg(ca(theme::accent(), 0.28)))
}

/// A button that does nothing now: greyed, no hover.
pub(crate) fn greyed_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button_look(id, label, false).opacity(0.4)
}

fn button_look(id: impl Into<ElementId>, label: impl Into<SharedString>, primary: bool) -> Stateful<Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(if primary { c(theme::accent()) } else { c(theme::line()) })
        .when(primary, |d| d.bg(ca(theme::accent(), 0.2)).text_color(c(theme::text())))
        .when(!primary, |d| d.text_color(c(theme::text_2())))
        .child(label.into())
}

pub(crate) fn heading(t: &'static str) -> AnyElement {
    div().pt_4().pb_1().text_size(px(10.5)).text_color(c(theme::faint())).child(t).into_any_element()
}

pub(crate) fn row(label: impl Into<SharedString>, hint: Option<&'static str>, control: impl IntoElement) -> impl IntoElement {
    row_noted(label, hint, None, control)
}

/// A row with a note under its label and hint: Page and Writing say what the window's project has of
/// its own there (dsky-w8tl).
pub(crate) fn row_noted(label: impl Into<SharedString>, hint: Option<&'static str>, note: Option<AnyElement>, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_4()
        .gap_y_2()
        .py(px(10.))
        .border_b_1()
        .border_color(c(theme::line()))
        .child(
            div()
                .w(px(240.))
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_color(c(theme::text())).child(label.into()))
                .children(hint.map(|h| div().text_size(px(11.)).text_color(c(theme::muted())).child(h)))
                .children(note),
        )
        .child(control)
}

impl Workspace {
    pub fn open_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        // Preferences' Theme rows open on Writing, whatever mode the window is in (dsky-ade6).
        if matches!(sheet, Sheet::Prefs { .. }) && !matches!(self.sheet, Some(Sheet::Prefs { .. })) {
            self.theme_tab_editing = false;
        }
        self.sheet = Some(sheet);
        window.focus(&self.sheet_focus, cx);
        cx.notify();
    }

    pub fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = None;
        crate::assist::close_menu(cx);
        self.model_search = None;
        let f = self.page.read(cx).focus.clone();
        window.focus(&f, cx);
        cx.notify();
    }

    pub fn view_source(&mut self, _: &ViewSource, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.sheet, Some(Sheet::Source)) {
            self.close_sheet(window, cx);
        } else {
            self.open_sheet(Sheet::Source, window, cx);
        }
    }

    pub fn show_shortcuts(&mut self, _: &ShowShortcuts, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.sheet, Some(Sheet::Shortcuts)) {
            self.close_sheet(window, cx);
        } else {
            self.open_sheet(Sheet::Shortcuts, window, cx);
        }
    }

    pub fn show_preferences(&mut self, _: &ShowPreferences, window: &mut Window, cx: &mut Context<Self>) {
        self.open_sheet(Sheet::Prefs { section: PrefSection::General }, window, cx);
    }

    fn attach_detached(&mut self, i: usize, cx: &mut Context<Self>) {
        let sel = self.page.read(cx).selection();
        if sel.is_empty() {
            self.flash_status(tr!("Select the text this group belongs to, then Attach"), cx);
            return;
        }
        self.reattach_detached_at(i, sel, cx);
    }

    pub(crate) fn reattach_detached_at(&mut self, i: usize, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let Some(g) = self.model.read(cx).kept.detached.get(i).cloned() else { return };
        let selected = self.page.read(cx).index().slice(range.clone()).to_string();
        let r = self.model.update(cx, |m, cx| {
            let id = m.create_group(cx, range, g.scope)?;
            for v in &g.variants {
                if v.text != selected {
                    let _ = m.edit(cx, |d| d.add_variant(id, &v.text, v.by));
                }
            }
            m.kept.detached.remove(i);
            Ok::<_, doc_model::EditError>(())
        });
        match r {
            Ok(()) => self.flash_status(tr!("Attached"), cx),
            Err(e) => self.flash_status(e.to_string(), cx),
        }
        cx.notify();
    }

    fn discard_detached(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.model.update(cx, |m, cx| m.discard_detached(cx, i)) {
            self.flash_status(tr!("Discarded. {undo} to undo", undo = crate::os_text::key("⌘Z")), cx);
        }
    }

    pub fn render_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.tidy_model_search(window, cx);
        let sheet = self.sheet.as_ref()?;
        let (title_bar, body): (AnyElement, AnyElement) = match sheet {
            Sheet::Source => self.render_source(cx),
            Sheet::Export(_) => self.render_export(window, cx),
            Sheet::Shortcuts => self.render_shortcuts(window, cx),
            Sheet::Prefs { section } => self.render_prefs(*section, window, cx),
            Sheet::ThemeEditor(_) => self.render_theme_editor(window, cx),
            Sheet::Detached => self.render_detached(cx),
            Sheet::NewProject(_) => self.render_new_project(window, cx),
            Sheet::ProjectType(form) => {
                let form = form.clone();
                self.render_first_open(form, cx)
            }
        };
        let compact = self.sheet.as_ref().is_some_and(Sheet::compact);
        let width = window.viewport_size().width;
        let inset = if compact { ((width - px(720.)) / 2.).max(px(24.)) } else { sheet_inset(width) };
        let mut ctx = KeyContext::new_with_defaults();
        ctx.add("Sheet");
        // An open Preferences menu: a click anywhere else only closes it, and nothing under it hovers.
        let menu_catcher = crate::assist::menu_open(cx).then(|| {
            let size = window.viewport_size();
            let close = |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                crate::assist::close_menu(cx);
                cx.stop_propagation();
            };
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .id("ai-menu-backdrop")
                        .w(size.width)
                        .h(size.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, close)
                        .on_mouse_down(MouseButton::Right, close)
                        .test_support(),
                ),
            )
            .with_priority(1)
        });
        Some(
            div()
                .id("sheet-backdrop")
                .absolute()
                .inset_0()
                .bg(ca(theme::bg(), 0.72))
                .occlude()
                .key_context(ctx)
                .track_focus(&self.sheet_focus)
                .on_action(cx.listener(|this, _: &Cancel, w, cx| {
                    if !crate::assist::close_menu(cx) {
                        this.close_sheet(w, cx);
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_sheet(w, cx)))
                .child(
                    div()
                        .id("sheet")
                        .absolute()
                        .top(px(if compact { 58. } else { 54. }))
                        .when(!compact, |d| d.bottom(px(46.)))
                        .left(inset)
                        .right(inset)
                        .flex()
                        .flex_col()
                        .rounded_xl()
                        .bg(c(theme::bg_panel()))
                        .border_1()
                        .border_color(c(theme::line()))
                        .shadow_lg()
                        .p(px(26.))
                        .gap_4()
                        .text_size(px(13.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(title_bar)
                        .child(div().when(!compact, |d| d.flex_1()).min_h_0().child(body))
                        .test_support(),
                )
                .children(menu_catcher)
                .into_any_element(),
        )
    }

    fn hand_tab(id: &'static str, label: &'static str, on: bool) -> Stateful<Div> {
        div()
            .id(id)
            .font_family(theme::hand())
            .text_size(theme::hand_px(25.))
            .cursor_pointer()
            .text_color(if on { c(theme::accent()) } else { c(theme::muted()) })
            .hover(|d| d.text_color(c(theme::text_2())))
            .child(label)
    }

    pub(crate) fn source_text(&self, cx: &App) -> String {
        format::serialize(self.model.read(cx))
    }

    fn render_source(&mut self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let text = self.source_text(cx);
        let meta = trn!("{count} byte", "{count} bytes", text.len(), count = l10n::thousands(text.len()));
        let copy_text = text.clone();
        let title = div()
            .flex()
            .items_center()
            .gap_5()
            .child(Self::hand_tab("as-saved", tr!("Markdown source"), true).test_support())
            .child(div().flex_1())
            .child(div().text_color(c(theme::muted())).text_size(px(12.)).child(meta))
            .child(
                Self::hand_tab("copy", tr!("Copy"), false)
                    .text_color(c(theme::text_2()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                        this.flash_status(tr!("Copied"), cx);
                    }))
                    .test_support(),
            )
            .into_any_element();
        let body = div()
            .id("source-text")
            .size_full()
            .overflow_y_scroll()
            .font_family(theme::UI)
            .text_size(px(12.5))
            .line_height(px(21.))
            .text_color(c(theme::text_2()))
            .children(text.split('\n').take(SOURCE_LINES).map(|l| div().min_h(px(21.)).child(l.to_string())).collect::<Vec<_>>())
            .when(text.lines().count() > SOURCE_LINES, |d| {
                let more = text.lines().count() - SOURCE_LINES;
                d.child(div().text_color(c(theme::muted())).child(trn!(
                    "… {count} more line. Copy takes it too.",
                    "… {count} more lines. Copy takes them all.",
                    more,
                    count = l10n::thousands(more)
                )))
            })
            .into_any_element();
        (title, body)
    }

    fn render_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let title = div()
            .flex()
            .items_center()
            .gap_4()
            .child(Self::hand_tab("shortcuts", tr!("Shortcuts"), true).flex_none())
            .child(div().flex_1())
            .child(div().min_w_0().truncate().text_color(c(theme::faint())).text_size(px(11.)).child(tr!("from your keymap · {path}", path = "~/.config/dostoevsky/keymap.json")))
            .into_any_element();
        let mut groups = shortcut_groups();
        if !crate::assist::on(cx) {
            // By action: the titles are in the UI's language.
            groups.retain(|(_, items)| !items.iter().any(|(_, a)| a.partial_eq(&ToggleLab)));
            for (_, items) in &mut groups {
                items.retain(|(_, a)| !a.partial_eq(&crate::actions::AiAlternatives));
            }
        }
        let wheel = Prefs::get(cx).wheel;
        let groups: Vec<(&'static str, Vec<(&'static str, String)>)> = groups
            .into_iter()
            .map(|(name, items)| {
                let rows = items
                    .into_iter()
                    .map(|(label, action)| {
                        let keys = shortcut_label(action.as_ref(), cx).unwrap_or_else(|| "—".into());
                        let keys = match (action.partial_eq(&CycleNext), wheel) {
                            (false, _) => keys,
                            (true, WheelSwitch::Always) => tr!("↑ ↓ or scroll (hover)").to_string(),
                            (true, WheelSwitch::WithOption) => tr!("↑ ↓ or {alt} scroll (hover)", alt = crate::os_text::key("⌥")).to_string(),
                            (true, WheelSwitch::Off) => tr!("↑ ↓ (hover)").to_string(),
                        };
                        (label, keys)
                    })
                    .collect();
                (name, rows)
            })
            .collect();
        // dsky-9ks: columns of whole groups, in order, as even as they go, so the whole keymap
        // shows at once in a usual window; a narrow or short one scrolls.
        let room = window.viewport_size().width - sheet_inset(window.viewport_size().width) * 2. - px(2. * 26. + 2.);
        let n = shortcut_column_count(room.into());
        let col_w = (f32::from(room) - SHORTCUT_GAP * (n - 1) as f32) / n as f32;
        let heights: Vec<f32> = groups.iter().map(|(_, rows)| shortcut_group_height(rows, col_w)).collect();
        let mut groups = groups.into_iter().enumerate();
        let cols: Vec<AnyElement> = shortcut_columns(&heights, n)
            .into_iter()
            .map(|run| {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_5()
                    .children(groups.by_ref().take(run.len()).map(|(i, (name, rows))| {
                        div()
                            .id(("shortcut-group", i))
                            .flex()
                            .flex_col()
                            .child(div().text_color(c(theme::accent())).text_size(px(11.5)).mb_1p5().child(name.to_uppercase()))
                            .children(rows.into_iter().map(|(label, keys)| {
                                // Words for keys ("↑ ↓ or scroll (hover)") go under the label rather than squeeze it.
                                let wordy = keys.chars().count() > SHORTCUT_KEYS_WORDY;
                                div()
                                    .flex()
                                    .when(wordy, |d| d.flex_wrap())
                                    .justify_between()
                                    .gap_x_3()
                                    .py(px(SHORTCUT_ROW_PAD))
                                    .child(div().min_w_0().text_color(c(theme::text_2())).child(label))
                                    .child(div().when(wordy, |d| d.flex_grow(1.).text_right()).when(!wordy, |d| d.flex_none()).text_color(c(theme::muted())).child(keys))
                            }))
                            .test_support()
                    }))
                    .into_any_element()
            })
            .collect();
        let body = div().id("shortcut-list").size_full().overflow_y_scroll().child(div().flex().gap(px(SHORTCUT_GAP)).children(cols)).test_support().into_any_element();
        (title, body)
    }

    fn render_prefs(&mut self, section: PrefSection, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let p = Prefs::get(cx).clone();
        let in_project = self.project.is_some();
        let section = if section.is_project() && !in_project { PrefSection::General } else { section };
        let stacked = window.viewport_size().width < PREFS_STACKED_BELOW;
        let title = div()
            .flex()
            .items_center()
            .child(Self::hand_tab("prefs", tr!("Preferences"), true))
            .child(div().flex_1())
            .children(shortcut_label(&ShowPreferences, cx).map(|k| div().text_color(c(theme::faint())).child(k)))
            .into_any_element();
        // A section's entry; the project's own are indented under its name and count the rows it sets
        // there, in the margin colour its notes on Page and Writing use (dsky-xgvl).
        let nav_item = |id: &'static str, label: SharedString, s: PrefSection, indent: bool, count: usize| {
            let on = s == section;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .when(indent && !stacked, |d| d.ml_3())
                .rounded_md()
                .cursor_pointer()
                .when(on, |d| d.bg(c(theme::line())).text_color(c(theme::text())))
                .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
                .aria_selected(on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sheet = Some(Sheet::Prefs { section: s });
                    if s == PrefSection::Ai {
                        crate::assist::on_prefs_open(cx);
                    }
                    cx.notify();
                }))
                .child(label)
                .when(count > 0, |d| d.child(div().ml_auto().text_size(px(10.5)).text_color(c(theme::mark())).child(count.to_string())))
        };
        let project = self.project.as_ref().map(|p| (crate::project::spoken(&crate::project::folder_name(&p.tree.root)), p.page.count(false), p.page.count(true)));
        let nav = div()
            .flex()
            .gap_1()
            .border_color(c(theme::line()))
            .when(stacked, |d| d.flex_wrap().items_center().pb_3().border_b_1())
            .when(!stacked, |d| d.w(px(200.)).flex_none().flex_col().pr_4().border_r_1())
            .child(nav_item("nav-general", tr!("General").into(), PrefSection::General, false, 0).test_support())
            .child(nav_item("nav-page", tr!("Page").into(), PrefSection::Page, false, 0).test_support())
            .child(nav_item("nav-writing", tr!("Writing").into(), PrefSection::Writing, false, 0).test_support())
            .child(nav_item("nav-editing", tr!("Editing").into(), PrefSection::Editing, false, 0).test_support())
            .child(nav_item("nav-ai", tr!("AI").into(), PrefSection::Ai, false, 0).test_support())
            .children(project.map(|(name, page, writing)| {
                // One group, so a wrapping strip keeps the project's entries together.
                div()
                    .flex()
                    .gap_1()
                    .when(stacked, |d| d.items_center())
                    .when(!stacked, |d| d.flex_col())
                    .child(div().when(stacked, |d| d.w(px(1.)).h(px(16.)).mx_2()).when(!stacked, |d| d.h(px(1.)).my_2()).bg(c(theme::line())))
                    // The project's name heads its group in the hand font and the accent, as the page
                    // names it: a caption, not an entry; its own settings are its General.
                    .child(
                        div()
                            .id("nav-project-name")
                            .px_3()
                            .py_0p5()
                            .font_family(theme::hand())
                            .text_size(theme::hand_px(20.))
                            .text_color(c(theme::accent()))
                            .child(name)
                            .test_support(),
                    )
                    .child(nav_item("nav-project-general", tr!("General").into(), PrefSection::Project, true, 0).test_support())
                    .child(nav_item("nav-project-page", tr!("Page").into(), PrefSection::ProjectPage, true, page).test_support())
                    .child(nav_item("nav-project-writing", tr!("Writing").into(), PrefSection::ProjectWriting, true, writing).test_support())
            }));
        let rows: Vec<AnyElement> = match section {
            PrefSection::General => self.general_rows(&p, crate::assist::get(cx).is_some_and(|a| a.menu == Some(crate::assist::PrefsMenu::Language)), cx),
            PrefSection::Page => self.page_rows(&p, cx),
            PrefSection::Writing => vec![
                heading(tr!("IN WRITING MODE")),
                row_noted(tr!("Zen writing"), Some(tr!("dim everything else")), self.own_note(&["zen_writing"], cx), toggle("zen", p.zen_writing, |p, v| p.zen_writing = v)).into_any_element(),
                // Like Private mode's rows, these stay set with zen off.
                row(
                    tr!("Stays bright"),
                    None,
                    segmented(
                        "zen-focus",
                        [(ZenFocus::Sentence, tr!("Sentence")), (ZenFocus::Line, trc!("a row of text", "Line")), (ZenFocus::Paragraph, tr!("Paragraph"))]
                            .into_iter()
                            .map(|(v, l)| (v, l.to_string()))
                            .collect(),
                        p.zen_focus,
                        |p, v| p.zen_focus = v,
                    ),
                )
                .into_any_element(),
                row(
                    tr!("Distance fade"),
                    None,
                    segmented(
                        "zen-fade",
                        [(ZenFade::Off, tr!("Off")), (ZenFade::Near, trc!("distance fade", "Near")), (ZenFade::WholePage, tr!("Whole page"))]
                            .into_iter()
                            .map(|(v, l)| (v, l.to_string()))
                            .collect(),
                        p.zen_fade,
                        |p, v| p.zen_fade = v,
                    ),
                )
                .into_any_element(),
                row_noted(tr!("Typewriter scrolling"), Some(tr!("keep the line centred")), self.own_note(&["typewriter"], cx), toggle("typewriter", p.typewriter, |p, v| p.typewriter = v)).into_any_element(),
                row_noted(tr!("Private mode"), Some(tr!("hide the page’s text")), self.own_note(&["private_mode"], cx), toggle("private", p.private_mode, |p, v| p.private_mode = v)).into_any_element(),
                // Both choices stay set with the mode off: they say what it does when it goes on.
                row(
                    tr!("Hidden text looks"),
                    None,
                    swatch_chips("hidden-look", HiddenLook::ALL.iter().map(|&l| (l, l.name().to_string(), hidden_swatch(l))).collect(), p.hidden_look, |p, v| {
                        p.hidden_look = v
                    }),
                )
                .into_any_element(),
                row(
                    tr!("Stays visible"),
                    None,
                    segmented(
                        "stays-visible",
                        [(StaysVisible::Word, tr!("Live word")), (StaysVisible::Sentence, tr!("Live sentence")), (StaysVisible::Nothing, tr!("Nothing"))]
                            .into_iter()
                            .map(|(v, l)| (v, l.to_string()))
                            .collect(),
                        p.stays_visible,
                        |p, v| p.stays_visible = v,
                    ),
                )
                .into_any_element(),
                heading(tr!("AS YOU TYPE")),
                row_noted(tr!("Smart punctuation"), Some(tr!("“ ” — … →")), self.own_note(&["smart_punctuation"], cx), toggle("smart", p.smart_punctuation, |p, v| p.smart_punctuation = v)).into_any_element(),
                row_noted(tr!("Fix capitals"), None, self.own_note(&["fix_capitals"], cx), toggle("capitals", p.fix_capitals, |p, v| p.fix_capitals = v)).into_any_element(),
                row_noted(tr!("Correct typos"), Some(tr!("teh → the")), self.own_note(&["correct_typos"], cx), toggle("typos", p.correct_typos, |p, v| p.correct_typos = v)).into_any_element(),
                row_noted(
                    tr!("Check spelling"),
                    None,
                    self.own_note(&["spell_check"], cx),
                    segmented(
                        "spelling",
                        [(SpellCheck::Always, tr!("Always")), (SpellCheck::Editing, tr!("Editing only")), (SpellCheck::Off, tr!("Off"))]
                            .into_iter()
                            .map(|(v, l)| (v, l.to_string()))
                            .collect(),
                        p.spell_check,
                        |p, v| p.spell_check = v,
                    ),
                )
                .into_any_element(),
                // Linux: the Hunspell dictionaries, and Add… (dsky-67pw.4).
                crate::dictionaries::row(cx).unwrap_or_else(|| div().into_any_element()),
                // The caret looks the same in writing and editing.
                heading(tr!("CARET")),
                row(
                    trc!("caret", "Shape"),
                    None,
                    segmented_with(
                        "caret-shape",
                        [(CaretShape::Bar, trc!("caret shape", "Bar")), (CaretShape::Underline, trc!("caret shape", "Underline")), (CaretShape::Hidden, trc!("caret shape", "Hidden"))]
                            .into_iter()
                            .map(|(v, l)| (v, l.to_string(), Some(caret_swatch(v)), None))
                            .collect(),
                        p.caret,
                        |p, v| p.caret = v,
                    ),
                )
                .into_any_element(),
                // Hidden keeps it set: fields still draw a bar, and it blinks or not.
                div()
                    .when(p.caret == CaretShape::Hidden, |d| d.opacity(0.4))
                    .child(row(tr!("Blinking"), None, toggle("caret-blink", p.caret_blink, |p, v| p.caret_blink = v)))
                    .into_any_element(),
            ],
            PrefSection::Editing => self.editing_rows(&p, cx),
            PrefSection::Ai => self.render_ai_prefs(cx),
            PrefSection::Project => self.project_rows(cx),
            PrefSection::ProjectPage => self.project_page_rows(cx),
            PrefSection::ProjectWriting => self.project_writing_rows(cx),
        };
        let body = div()
            .flex()
            .when(stacked, |d| d.flex_col().gap_3())
            .when(!stacked, |d| d.gap_6())
            .size_full()
            .child(nav)
            .child(div().id("pref-rows").flex_1().min_w_0().min_h_0().overflow_y_scroll().flex().flex_col().children(rows).test_support())
            .into_any_element();
        (title, body)
    }

    /// General: everything that applies to the whole app — language, the window's look, files, keys.
    fn general_rows(&mut self, p: &Prefs, language_open: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let reduce_motion = crate::platform::reduce_motion();
        vec![
            row(tr!("Language"), None, language_picker(p, language_open)).into_any_element(),
            heading(tr!("WINDOW")),
            row(
                tr!("Appearance"),
                None,
                segmented_with(
                    "appearance",
                    [(Appearance::Dark, tr!("Dark")), (Appearance::Light, tr!("Light")), (Appearance::System, crate::os_text::match_system())]
                        .into_iter()
                        .map(|(a, l)| (a, l.to_string(), Some(swatch(a)), None))
                        .collect(),
                    p.appearance,
                    |p, v| p.appearance = v,
                ),
            )
            .into_any_element(),
            row(tr!("Theme"), Some(tr!("light and dark together")), {
                let note = crate::theme_ui::own_theme_note(self, cx);
                let editing = self.theme_tab_editing;
                let tiles = crate::theme_ui::tiles(p, editing, note, cx);
                crate::theme_ui::with_segment("theme-mode", editing, tiles, cx)
            })
            .into_any_element(),
            row(
                tr!("Background opacity"),
                None,
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(slider("opacity", p.background_opacity, theme::MIN_OPACITY, 1., px(180.), |p, v| p.background_opacity = (v * 100.).round() / 100.))
                    .child(format!("{}%", (p.background_opacity * 100.).round())),
            )
            .into_any_element(),
            row(
                tr!("Hand font"),
                Some(tr!("panel titles and tabs")),
                segmented_with(
                    "hand-font",
                    HandFont::ALL.iter().map(|&h| (h, h.name().to_string(), None, Some((h.family(), px(19. * h.scale()))))).collect(),
                    p.hand_font,
                    |p, v| p.hand_font = v,
                ),
            )
            .into_any_element(),
            row(
                tr!("Playful effects"),
                Some(tr!("bursts and flights")),
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(div().when(reduce_motion, |d| d.opacity(0.45)).child(segmented(
                        "effects",
                        vec![(Effects::On, tr!("On").into()), (Effects::Subtle, tr!("Subtle").into()), (Effects::Off, tr!("Off").into())],
                        p.effects,
                        |p, v| p.effects = v,
                    )))
                    .when(reduce_motion, |d| d.child(div().text_color(c(theme::muted())).text_size(px(11.)).child(crate::os_text::reduce_motion_is_on()))),
            )
            .into_any_element(),
            heading(tr!("FILES")),
            row(
                tr!("Autosave"),
                None,
                segmented(
                    "autosave",
                    vec![(Autosave::Idle, tr!("When I pause").into()), (Autosave::Blur, tr!("When I leave").into()), (Autosave::Off, tr!("Off").into())],
                    p.autosave,
                    |p, v| p.autosave = v,
                ),
            )
            .into_any_element(),
            row(
                tr!("Keep backups"),
                Some(tr!("last 20 per document")),
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(toggle("backups", p.backups, |p, v| p.backups = v))
                    .child(
                        div()
                            .id("reveal-backups")
                            .cursor_pointer()
                            .text_size(px(12.))
                            .text_color(c(theme::muted()))
                            .hover(|d| d.text_color(c(theme::text())))
                            .on_click(|_, _, cx| {
                                if let Some(d) = crate::files::support_dir() {
                                    let b = d.join("Backups");
                                    let _ = std::fs::create_dir_all(&b);
                                    cx.reveal_path(&b);
                                }
                            })
                            .child(crate::os_text::show_in_file_manager())
                            .test_support(),
                    ),
            )
            .into_any_element(),
            row(
                tr!("Default folder"),
                Some(tr!("for new documents")),
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(div().text_color(c(theme::text_2())).child(p.default_folder.as_deref().map(tilde).unwrap_or_else(|| "~/Documents".into())))
                    .child(
                        button("choose-folder", tr!("Choose…"), false)
                            .on_click(cx.listener(|_, _, w, cx| {
                                let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
                                cx.spawn_in(w, async move |_, cx| {
                                    if let Ok(Ok(Some(mut paths))) = rx.await {
                                        let dir = paths.pop();
                                        let _ = cx.update(|_, cx| set_prefs(cx, |p| p.default_folder = dir));
                                    }
                                })
                                .detach();
                            }))
                            .test_support(),
                    ),
            )
            .into_any_element(),
            // Linux, from an AppImage only (dsky-fbso.27).
            match crate::desktop_entry::offer::in_menu(cx) {
                Some(on) => row(tr!("In the app menu"), None, toggle_with("in-app-menu", on, crate::desktop_entry::offer::set_in_menu)).into_any_element(),
                None => div().into_any_element(),
            },
            #[cfg(feature = "updates")]
            row(
                tr!("Update automatically"),
                Some(tr!("downloads in the background, installs when you restart")),
                toggle_with("auto-update", p.updates_on(), crate::updates::set_enabled),
            )
            .into_any_element(),
            #[cfg(feature = "updates")]
            row(tr!("Version {version}", version = env!("CARGO_PKG_VERSION")), None, crate::updates::status_control(cx)).into_any_element(),
            heading(tr!("KEYBOARD")),
            row(tr!("Tap {shift} to select", shift = crate::os_text::key("⇧")), Some(tr!("word, sentence, paragraph")), toggle("tap-shift", p.tap_shift, |p, v| p.tap_shift = v)).into_any_element(),
            row(
                tr!("Shortcuts"),
                None,
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        button("show-shortcuts", tr!("Show all shortcuts"), false)
                            .flex()
                            .gap_2()
                            .children(shortcut_label(&ShowShortcuts, cx).map(|k| div().text_color(c(theme::muted())).child(k)))
                            .on_click(|_, w, cx| w.dispatch_action(Box::new(ShowShortcuts), cx))
                            .test_support(),
                    )
                    .child(
                        button("open-keymap", tr!("Open keymap.json"), false)
                            .on_click(|_, w, cx| w.dispatch_action(Box::new(OpenKeymapFile), cx))
                            .test_support(),
                    ),
            )
            .into_any_element(),
            {
                // Greyed when a reset would change nothing.
                let nothing = crate::assist::reset_prefs(p, cx) == *p;
                div()
                    .pt_5()
                    .pb_2()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button("import-settings", tr!("Import Settings…"), false)
                            .on_click(cx.listener(|this, _, w, cx| this.import_settings(w, cx)))
                            .test_support(),
                    )
                    .child(
                        button("export-settings", tr!("Export Settings…"), false)
                            .on_click(cx.listener(|this, _, w, cx| this.export_settings(w, cx)))
                            .test_support(),
                    )
                    .child(if nothing {
                        greyed_button("reset-settings", tr!("Reset All Settings…")).test_support()
                    } else {
                        button("reset-settings", tr!("Reset All Settings…"), false)
                            .on_click(cx.listener(|this, _, w, cx| this.confirm_reset(w, cx)))
                            .test_support()
                    })
                    .into_any_element()
            },
        ]
    }

    /// Reset All Settings: asks, keeps a copy of the old settings for support, then every window
    /// takes the defaults at once (`Prefs::reset` says what stays).
    fn confirm_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = window.prompt(
            PromptLevel::Warning,
            tr!("Reset all settings?"),
            Some(tr!(
                "Preferences go back to how they were on a first launch. Your writing, themes, keyboard shortcuts, Recent list, AI keys and projects’ settings stay as they are."
            )),
            &[tr!("Reset"), tr!("Cancel")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if rx.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    let old = Prefs::get(cx).clone();
                    old.save_before_reset();
                    let new = crate::assist::reset_prefs(&old, cx);
                    set_prefs(cx, |p| *p = new);
                    // AI may have been off: its model lists load and fill the picks.
                    crate::assist::on_prefs_open(cx);
                    this.flash_status(tr!("Settings reset"), cx);
                });
            }
        })
        .detach();
    }

    /// Import Settings… (dsky-gd55): a settings file or another build's settings folder, the
    /// panel opening on the other Mac build's folder.
    fn import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = crate::platform::ask_for_item(&crate::settings_io::start_at(), tr!("Choose a settings file or a settings folder"), tr!("Import"), cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Some(path)) = rx.recv().await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.confirm_import(path, window, cx));
        })
        .detach();
    }

    /// Asks, naming what the folder or file holds; the settings replaced are kept beside
    /// `prefs.json`, as Reset keeps them.
    fn confirm_import(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = crate::settings_io::Plan::read(&path) else {
            self.flash_status(tr!("Couldn’t import these settings"), cx);
            return;
        };
        let keymap = crate::keymap::path();
        let mut said: Vec<String> = Vec::new();
        if plan.prefs.is_some() {
            said.push(tr!("Preferences replace the ones here.").into());
        }
        if !plan.themes.is_empty() {
            said.push(trn!("{n} theme is added, replacing one of the same name.", "{n} themes are added, replacing ones of the same name.", plan.themes.len()));
        }
        if plan.keymap.is_some() && keymap.is_some() {
            said.push(tr!("Keyboard shortcuts replace the ones here.").into());
        }
        if !plan.recent.is_empty() {
            said.push(tr!("Recent files are added to your list.").into());
        }
        said.push(tr!("AI keys aren’t copied.").into());
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let rx = window.prompt(PromptLevel::Info, &tr!("Import settings from “{name}”?", name = name), Some(&said.join(" ")), &[tr!("Import"), tr!("Cancel")], cx);
        cx.spawn_in(window, async move |this, cx| {
            if rx.await != Ok(0) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                let here = Prefs::get(cx).clone();
                here.save_before_reset();
                if let Some(support) = crate::files::support_dir() {
                    plan.apply_files(&support, keymap.as_deref());
                }
                crate::theme::reload();
                if plan.steers.is_some() {
                    crate::memory::Memory::load(cx);
                }
                for word in &plan.learned {
                    crate::spell::Spelling::learn(cx, word);
                }
                match plan.prefs_over(&here) {
                    Some(p) => {
                        set_prefs(cx, |x| *x = p);
                        crate::assist::on_prefs_open(cx);
                    }
                    None => {
                        crate::theme::apply(cx);
                        cx.refresh_windows();
                    }
                }
                if plan.keymap.is_some() && keymap.is_some() {
                    crate::keymap::apply(cx);
                    crate::refresh_menus(cx);
                }
                this.flash_status(tr!("Settings imported"), cx);
            });
        })
        .detach();
    }

    /// Export Settings…: one `.dostoevsky-settings` file Import takes on any machine.
    fn export_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(support) = crate::files::support_dir() else { return };
        let bytes = crate::settings_io::export(Prefs::get(cx), &support, crate::keymap::path().as_deref());
        let name = format!("{}.{}", tr!("Dostoevsky Settings"), crate::settings_io::EXTENSION);
        let rx = cx.prompt_for_new_path(&crate::settings_io::documents(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let r = crate::files::write_atomic(&path, &bytes);
            let _ = this.update(cx, |this, cx| match r {
                Ok(()) => {
                    let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    this.flash_status_reveal(tr!("Exported {name}", name = shown), path, cx);
                }
                Err(e) => this.flash_status(tr!("Couldn't export: {error}", error = e), cx),
            });
        })
        .detach();
    }

    /// The open document drawn as the page shows it, above Page's rows; with `own`, as a project's
    /// own settings over General's show it (dsky-xgvl).
    pub(crate) fn page_sample(&self, own: Option<crate::prefs::PageOwn>, cx: &mut Context<Self>) -> AnyElement {
        // A document too new or too short to show anything is stood in for by Dostoevsky.
        let doc = PageSample::of(&self.model.read(cx).doc.text()).filter(|s| s.para.text.chars().count() >= 80);
        let (mut sample, caption) = match doc {
            Some(s) => (s, tr!("THE OPEN DOCUMENT")),
            None => (PageSample::excerpt(l10n::current()), tr!("A PASSAGE FROM DOSTOEVSKY")),
        };
        sample.own = own;
        div()
            .id("page-sample")
            .relative()
            .mb(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(c(theme::line()))
            .bg(c(theme::bg()))
            .pt(px(14.))
            .px(px(22.))
            .pb(px(16.))
            .child(
                div()
                    .id("page-sample-caption")
                    .absolute()
                    .top(px(7.))
                    .right(px(10.))
                    .text_size(px(10.5))
                    .text_color(c(theme::faint()))
                    .aria_label(caption)
                    .child(caption)
                    .test_support(),
            )
            .child(sample)
            .test_support()
            .into_any_element()
    }

    /// Page: typography only, with the open document drawn above the rows so each change shows at once.
    fn page_rows(&mut self, p: &Prefs, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![self.page_sample(None, cx)];
        rows.extend([
            row_noted(
                tr!("Font"),
                None,
                self.own_note(&["font_family"], cx),
                segmented_with(
                    "font",
                    PAGE_FONTS.iter().enumerate().map(|(i, &(family, name))| (i, name.to_string(), None, Some((family, px(12.5))))).collect(),
                    PAGE_FONTS.iter().position(|&(family, _)| family == p.font_family).unwrap_or(0),
                    |p, v| p.font_family = PAGE_FONTS[v].0.into(),
                ),
            )
            .into_any_element(),
            row_noted(
                tr!("Headings"),
                None,
                self.own_note(&["hand_headings"], cx),
                segmented_with(
                    "hand-headings",
                    vec![(false, tr!("Page font").to_string(), None, None), (true, tr!("Hand font").to_string(), None, Some((p.hand_font.family(), px(19. * p.hand_font.scale()))))],
                    p.hand_headings,
                    |p, v| p.hand_headings = v,
                ),
            )
            .into_any_element(),
            row_noted(tr!("Text size"), None, self.own_note(&["font_size"], cx), segmented("size", Prefs::TEXT_SIZES.iter().map(|&s| (s as i32, s.to_string())).collect(), p.font_size.round() as i32, |p, v| p.font_size = v as f32))
                .into_any_element(),
            row_noted(
                tr!("Column width"),
                Some(tr!("characters per line")),
                self.own_note(&["column_chars"], cx),
                segmented("column", [58, 66, 74, 82, 90].map(|s| (s, s.to_string())).to_vec(), p.column_chars, |p, v| p.column_chars = v),
            )
            .into_any_element(),
            row_noted(
                tr!("Line spacing"),
                None,
                self.own_note(&["line_spacing"], cx),
                segmented(
                    "spacing",
                    vec![(180, tr!("Snug").into()), (235, tr!("Airy").into()), (280, tr!("Loose").into())],
                    (p.line_spacing * 100.).round() as i32,
                    |p, v| p.line_spacing = v as f32 / 100.,
                ),
            )
            .into_any_element(),
            row_noted(
                tr!("Alignment"),
                None,
                self.own_note(&["alignment", "hyphenation"], cx),
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(segmented(
                        "alignment",
                        vec![(Alignment::Left, trc!("alignment", "Left").into()), (Alignment::Justified, tr!("Justified").into())],
                        p.alignment,
                        |p, v| p.alignment = v,
                    ))
                    // Hyphenation changes the same edge as alignment, and also smooths a ragged one.
                    .child(toggle("hyphenation", p.hyphenation, |p, v| p.hyphenation = v))
                    .child(div().text_size(px(12.5)).text_color(c(theme::text_2())).child(tr!("Hyphenate"))),
            )
            .into_any_element(),
            row_noted(
                tr!("Paragraphs"),
                None,
                self.own_note(&["paragraphs"], cx),
                segmented(
                    "paragraphs",
                    vec![(ParagraphLook::Spaced, tr!("Spaced").into()), (ParagraphLook::Indented, tr!("Indented").into())],
                    p.paragraphs,
                    |p, v| p.paragraphs = v,
                ),
            )
            .into_any_element(),
        ]);
        rows
    }

    fn editing_rows(&mut self, p: &Prefs, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let remembered = crate::memory::Memory::count(cx);
        let faded = p.cut_look == CutLook::Text;
        let cut_option = |i: usize, on: bool, label: &'static str| {
            div()
                .id(("cut-look", i))
                .px_3()
                .py_1()
                .cursor_pointer()
                .when(i > 0, |d| d.border_l_1().border_color(c(theme::line())))
                .when(on, |d| d.bg(ca(theme::accent(), 0.22)).text_color(c(theme::text())))
                .when(!on, |d| d.text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::text_2()))))
                .role(Role::RadioButton)
                .aria_label(label)
                .aria_selected(on)
                .on_click(move |_, _, cx| set_prefs(cx, |p| p.cut_look = if i == 0 { CutLook::Text } else { CutLook::Mark }))
                .flex()
                .items_center()
                .gap_2()
                .child(label)
                // The opacity is the faded text's, so it lives in the choice; a mark has none.
                .when(on && i == 0, |d| {
                    d.child(slider("ghost", p.ghost_opacity, 0.05, 0.30, px(90.), |p, v| p.ghost_opacity = (v * 100.).round() / 100.))
                        .child(div().text_size(px(11.5)).text_color(c(theme::text_2())).child(format!("{}%", (p.ghost_opacity * 100.).round())))
                })
                .test_support()
        };
        vec![
            row(
                tr!("Buttons on a selection"),
                Some(tr!("Alternatives, Comment, Cut")),
                toggle("selection-buttons", p.selection_buttons, |p, v| p.selection_buttons = v),
            )
            .into_any_element(),
            heading(tr!("ALTERNATIVES")),
            row(tr!("Show “version 3 of 5” on hover"), None, toggle("hover-label", p.hover_label, |p, v| p.hover_label = v)).into_any_element(),
            row(
                tr!("Scroll to switch versions"),
                None,
                segmented(
                    "wheel",
                    [
                        (WheelSwitch::Always, tr!("Always").to_string()),
                        (WheelSwitch::WithOption, tr!("With {alt} held", alt = crate::os_text::key("⌥"))),
                        (WheelSwitch::Off, tr!("Off").to_string()),
                    ]
                    .into_iter()
                    .collect(),
                    p.wheel,
                    |p, v| p.wheel = v,
                ),
            )
            .into_any_element(),
            row(
                tr!("Suggest earlier words"),
                Some(tr!("for the same word")),
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(toggle("memory", p.remember_pairings, |p, v| p.remember_pairings = v))
                    .when(remembered > 0, |d| {
                        d.child(div().text_size(px(11.5)).text_color(c(theme::muted())).child(trn!("{count} remembered", "{count} remembered", remembered, count = l10n::thousands(remembered))))
                            .child(button("forget-memory", tr!("Forget…"), false).on_click(cx.listener(|this, _, w, cx| this.forget_memory(w, cx))).test_support())
                    }),
            )
            .into_any_element(),
            row(
                tr!("Sounds"),
                Some(tr!("a tone per switch")),
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(toggle("sounds", p.sounds, |p, v| p.sounds = v))
                    .child(div().when(!p.sounds, |d| d.opacity(0.4)).child(slider("volume", p.volume, 0., 1., px(180.), |p, v| p.volume = v)))
                    .child(div().text_size(px(11.5)).text_color(c(theme::muted())).child(tr!("volume"))),
            )
            .into_any_element(),
            heading(tr!("CUTS AND COMMENTS")),
            row(
                tr!("Show cuts as"),
                None,
                div().flex().rounded_md().border_1().border_color(c(theme::line())).overflow_hidden().child(cut_option(0, faded, tr!("Faded text"))).child(cut_option(1, !faded, tr!("A mark"))),
            )
            .into_any_element(),
            row(
                tr!("Show comments as"),
                None,
                segmented(
                    "comment-look",
                    [(CommentLook::Notes, trc!("comments", "Notes")), (CommentLook::Ticks, tr!("Ticks"))].into_iter().map(|(v, l)| (v, l.to_string())).collect(),
                    p.comment_look,
                    |p, v| p.comment_look = v,
                ),
            )
            .into_any_element(),
        ]
    }

    fn forget_memory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = crate::memory::Memory::count(cx);
        let words = trn!("Forget the one remembered word?", "Forget {count} remembered words?", n, count = l10n::thousands(n));
        let steers = crate::memory::Memory::steer_count(cx);
        let title = if steers == 0 { words } else { trn!("{words} And the one steer.", "{words} And {n} steers.", steers, words = words) };
        let rx = window.prompt(
            PromptLevel::Warning,
            &title,
            Some(tr!("Alternatives you wrote stay in your documents. Only the suggestions go.")),
            &[tr!("Forget"), tr!("Cancel")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if rx.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    crate::memory::Memory::clear(cx);
                    this.flash_status(tr!("Remembered words forgotten"), cx);
                });
            }
        })
        .detach();
    }

    fn render_detached(&mut self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let title = div().child(Self::hand_tab("detached", tr!("Detached"), true)).into_any_element();
        let groups = self.model.read(cx).kept.detached.clone();
        let workspace = cx.entity();
        let rows: Vec<AnyElement> = groups
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let n = g.variants.len();
                let scope = match g.scope {
                    Scope::Word => trn!("word · {n} variant", "word · {n} variants", n),
                    Scope::Sentence => trn!("sentence · {n} variant", "sentence · {n} variants", n),
                    Scope::Paragraph => trn!("paragraph · {n} variant", "paragraph · {n} variants", n),
                };
                let all = g.variants.iter().map(|v| v.text.clone()).collect::<Vec<_>>().join("\n");
                let link = |id: (&'static str, usize), label: &'static str| {
                    div().id(id).cursor_pointer().text_color(c(theme::muted())).hover(|d| d.text_color(c(theme::accent()))).child(label)
                };
                let preview = g.variants.get(g.active).or_else(|| g.variants.first()).map(|v| crate::drag::preview(&v.text)).unwrap_or_default();
                let drag = crate::drag::DetachedDrag { index: i, scope: g.scope, preview, variants: n };
                let workspace = workspace.clone();
                div()
                    .id(("detached", i))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(c(theme::line()))
                    .on_drag(drag, move |d, _, w, cx| {
                        workspace.update(cx, |this, cx| this.begin_detached_drag(w, cx));
                        cx.new(|_| d.clone())
                    })
                    .test_support()
                    .child(div().text_size(px(11.)).text_color(c(theme::para_bar())).child(scope))
                    .children(g.variants.iter().enumerate().map(|(j, v)| {
                        div()
                            .text_color(if j == g.active { c(theme::text()) } else { c(theme::muted()) })
                            .child(v.text.chars().take(160).collect::<String>())
                    }))
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .mt_1()
                            .child(link(("attach", i), tr!("Attach to selection")).on_click(cx.listener(move |this, _, _, cx| this.attach_detached(i, cx))).test_support())
                            .child(link(("copy-detached", i), tr!("Copy")).on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(all.clone()))).test_support())
                            .child(link(("discard", i), tr!("Discard")).on_click(cx.listener(move |this, _, _, cx| this.discard_detached(i, cx))).test_support()),
                    )
                    .into_any_element()
            })
            .collect();
        let body = div()
            .id("detached-list")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_color(c(theme::text_2())).child(tr!(
                "These alternatives couldn't find their text after the file changed outside Dostoevsky. Select the text they belong to and press Attach, or copy or discard them. They are kept in the file until you do."
            )))
            .when(rows.is_empty(), |d| d.child(div().text_color(c(theme::muted())).child(tr!("Nothing is detached."))))
            .children(rows)
            .into_any_element();
        (title, body)
    }
}

/// Preferences → Page's live sample: the open document's first heading and paragraph,
/// shaped by the page's own wrapping, so every row below shows at once without closing
/// the sheet (mockup preferences-2, B).
struct PageSample {
    heading: Option<SampleBlock>,
    para: SampleBlock,
    /// A project's own settings, drawn over General's.
    own: Option<crate::prefs::PageOwn>,
    out: Rc<RefCell<Option<Rc<SampleLayout>>>>,
}

#[derive(Clone)]
struct SampleBlock {
    text: String,
    /// 1–3 for a heading; the hand font or the page font follows the pref.
    level: Option<u8>,
}

struct SampleLine {
    wrapped: WrappedLine,
    rows: usize,
    /// (row, x within it, the shaped `-`).
    hyphens: Vec<(usize, Pixels, gpui_kit::ShapedLine)>,
    y: Pixels,
    line_height: Pixels,
    /// The paragraph's first-row indent.
    indent: Pixels,
}

struct SampleLayout {
    lines: Vec<SampleLine>,
}

/// The text as the page shows it: markers (`# `, `**`, `> `) never paint.
fn show_line(line: &str, style: Option<&LineStyle>) -> String {
    let mut out = String::new();
    let mut at = 0;
    if let Some(style) = style {
        for (r, span) in &style.spans {
            if *span == Span::Marker && r.start >= at {
                out.push_str(&line[at..r.start]);
                at = r.end;
            }
        }
    }
    out.push_str(&line[at..]);
    out.trim().to_string()
}

impl PageSample {
    /// The first heading (when the text opens with one) and the first paragraph.
    fn of(text: &str) -> Option<PageSample> {
        let lines: Vec<&str> = text.lines().take(8).collect();
        let styled = crate::markdown::style_lines_cached(lines.iter().copied(), &mut HashMap::new());
        let kind = |i: usize| styled.get(i).map_or(BlockKind::Paragraph, |s| s.kind);
        let shown = |i: usize| show_line(lines[i], styled.get(i));
        let first = (0..lines.len()).find(|&i| !lines[i].trim().is_empty());
        let (heading, from) = match first.map(|i| (i, kind(i))) {
            Some((i, BlockKind::Heading(n))) => (Some(SampleBlock { text: shown(i), level: Some(n.min(3)) }), i + 1),
            _ => (None, 0),
        };
        let para = (from..lines.len())
            .find(|&i| kind(i) == BlockKind::Paragraph && !shown(i).is_empty())
            .map(|i| SampleBlock { text: shown(i), level: None })?;
        Some(PageSample { heading, para, own: None, out: Rc::new(RefCell::new(None)) })
    }

    /// The opening of Crime and Punishment — the passage the welcome page tours with —
    /// in the UI's language, for a document with too little text to show.
    fn excerpt(lang: l10n::Lang) -> PageSample {
        let text = match lang {
            l10n::Lang::En => include_str!("../assets/excerpt/en.md"),
            l10n::Lang::De => include_str!("../assets/excerpt/de.md"),
            l10n::Lang::Ru => include_str!("../assets/excerpt/ru.md"),
            l10n::Lang::Fr => include_str!("../assets/excerpt/fr.md"),
            l10n::Lang::Es => include_str!("../assets/excerpt/es.md"),
            l10n::Lang::It => include_str!("../assets/excerpt/it.md"),
            l10n::Lang::PtBr => include_str!("../assets/excerpt/pt-BR.md"),
        };
        PageSample::of(text).expect("each excerpt is a heading and a long paragraph")
    }

    fn shape(block: &SampleBlock, ts: &WindowTextSystem, p: &Prefs, wrap: Pixels, body: bool, lang: Option<prose::Lang>, indent: Pixels) -> SampleLine {
        let lh = px((p.font_size * p.line_spacing).round());
        let (line_size, f) = match block.level {
            Some(level) if p.hand_headings => (crate::view::heading_size(px(p.font_size), lh, level), font(theme::hand())),
            _ => (px(p.font_size), Font { features: FontFeatures::disable_ligatures(), ..font(p.font_family.clone()) }),
        };
        let run = TextRun { len: block.text.len(), font: f.clone(), color: c(theme::text()), background_color: None, underline: None, strikethrough: None };
        let hyphen_w = ts.advance(ts.resolve_font(&f), line_size, '-').map(|s| s.width).unwrap_or(px(p.font_size * 0.3));
        let mut wrapped = ts
            .shape_text(block.text.clone().into(), line_size, std::slice::from_ref(&run), Some(wrap), None)
            .ok()
            .and_then(|mut v| v.pop())
            .unwrap_or_default();
        let breaks = move |w: &str| lang.map_or_else(|| Rc::from(Vec::<usize>::new()), |l| crate::hyphen::breaks(w, l.code()));
        let hyphens = body.then_some(crate::wrap::Hyphens { breaks: &breaks, width: hyphen_w, keep: None });
        let hyphenated = crate::wrap::rewrap(&mut wrapped, wrap, hyphens.as_ref(), indent);
        if body && p.alignment == Alignment::Justified {
            crate::wrap::justify(&mut wrapped, wrap, &hyphenated, hyphen_w, 0, indent);
        }
        let ul = &wrapped.unwrapped_layout;
        let starts = std::iter::once(0)
            .chain(wrapped.wrap_boundaries().iter().map(|b| ul.runs[b.run_ix].glyphs[b.glyph_ix].index))
            .collect::<Vec<_>>();
        let rows = starts.len();
        let hyphens = hyphenated
            .iter()
            .enumerate()
            .filter(|(_, &h)| h)
            .map(|(r, _)| {
                let line = ts.shape_line("-".into(), line_size, std::slice::from_ref(&TextRun { len: 1, ..run.clone() }), None);
                (r, ul.x_for_index(starts.get(r + 1).copied().unwrap_or(block.text.len())) - ul.x_for_index(starts[r]), line)
            })
            .collect();
        SampleLine { wrapped, rows, hyphens, y: px(0.), line_height: lh, indent }
    }
}

impl Element for PageSample {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, ()) {
        let out = self.out.clone();
        let heading = self.heading.clone();
        let para = self.para.clone();
        let own = self.own.clone();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let id = window.request_measured_layout(style, move |known, available, window, cx| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                _ => px(300.),
            });
            let p = own.as_ref().map_or_else(|| Prefs::get(cx).clone(), |o| o.over(Prefs::get(cx)));
            let ts = window.text_system().clone();
            let regular = Font { features: FontFeatures::disable_ligatures(), ..font(p.font_family.clone()) };
            let char_w = crate::view::average_letter(|ch| ts.advance(ts.resolve_font(&regular), px(p.font_size), ch).ok().map(|s| s.width)).unwrap_or(px(p.font_size * 0.6));
            let column = (char_w * p.column_chars as f32).min(width);
            let lh = px((p.font_size * p.line_spacing).round());
            let lang = prose::detect(&para.text);
            // The page sets the first paragraph in only in a Russian text (ED-13).
            let indent = if p.paragraphs == ParagraphLook::Indented && lang == Some(prose::Lang::Ru) { (px(p.font_size) * 1.5).round() } else { px(0.) };
            let mut lines = Vec::new();
            let mut y = px(0.);
            if let Some(h) = &heading {
                let mut l = Self::shape(h, &ts, &p, column, false, None, px(0.));
                l.y = y;
                y += lh * l.rows as f32 + lh; // the blank line after the heading, as on the page
                lines.push(l);
            }
            let mut l = Self::shape(&para, &ts, &p, column, true, lang.filter(|_| p.hyphenation), indent);
            l.y = y;
            y += lh * l.rows as f32;
            lines.push(l);
            *out.borrow_mut() = Some(Rc::new(SampleLayout { lines }));
            size(width, y)
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(layout) = self.out.borrow().clone() else { return };
        for l in &layout.lines {
            let origin = point(bounds.origin.x, bounds.origin.y + l.y);
            if l.indent > px(0.) && l.rows > 1 {
                // Only the first row is set in: paint it shifted, then the rest from the column edge.
                let first = Bounds::from_corners(point(px(-1e5), px(-1e5)), point(px(1e5), origin.y + l.line_height));
                let rest = Bounds::from_corners(point(px(-1e5), origin.y + l.line_height), point(px(1e5), px(1e7)));
                window.with_content_mask(Some(ContentMask { bounds: first }), |window| {
                    let _ = l.wrapped.paint(point(origin.x + l.indent, origin.y), l.line_height, TextAlign::Left, None, window, cx);
                });
                window.with_content_mask(Some(ContentMask { bounds: rest }), |window| {
                    let _ = l.wrapped.paint(origin, l.line_height, TextAlign::Left, None, window, cx);
                });
            } else {
                let at = if l.indent > px(0.) { point(origin.x + l.indent, origin.y) } else { origin };
                let _ = l.wrapped.paint(at, l.line_height, TextAlign::Left, None, window, cx);
            }
            for (r, x, hyphen) in &l.hyphens {
                let at = point(origin.x + if *r == 0 { l.indent } else { px(0.) } + *x, origin.y + l.line_height * *r as f32);
                let _ = hyphen.paint(at, l.line_height, TextAlign::Left, None, window, cx);
            }
        }
    }
}

impl IntoElement for PageSample {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

const PREFS_STACKED_BELOW: Pixels = px(820.);

/// The Shortcuts sheet's columns: the gap between them, the narrowest one, and what a row and a
/// group take, close enough to plan the columns before layout (13 px text, the UI's mono face).
const SHORTCUT_GAP: f32 = 28.;
const SHORTCUT_COL_MIN: f32 = 240.;
const SHORTCUT_ROW_PAD: f32 = 3.;
const SHORTCUT_LINE: f32 = 21.;
const SHORTCUT_CHAR: f32 = 7.8;
const SHORTCUT_HEADING: f32 = 24.;
const SHORTCUT_GROUP_GAP: f32 = 20.;
/// Keys longer than this are words, which wrap under their label.
const SHORTCUT_KEYS_WORDY: usize = 8;

/// How many columns fit `room` px, at most four.
fn shortcut_column_count(room: f32) -> usize {
    (((room + SHORTCUT_GAP) / (SHORTCUT_COL_MIN + SHORTCUT_GAP)) as usize).clamp(1, 4)
}

/// About how tall a group is in a column `col_w` wide: a label that doesn't fit beside its keys wraps.
fn shortcut_group_height(rows: &[(&str, String)], col_w: f32) -> f32 {
    let rows: f32 = rows
        .iter()
        .map(|(label, keys)| {
            let (label, keys) = (label.chars().count() as f32 * SHORTCUT_CHAR, keys.chars().count());
            if keys > SHORTCUT_KEYS_WORDY {
                let one_line = label + 12. + keys as f32 * SHORTCUT_CHAR <= col_w;
                return if one_line { 1. } else { 2. } * SHORTCUT_LINE + 2. * SHORTCUT_ROW_PAD;
            }
            let room = (col_w - 12. - keys as f32 * SHORTCUT_CHAR).max(SHORTCUT_CHAR * 8.);
            let lines = (label / room).ceil().max(1.);
            lines * SHORTCUT_LINE + 2. * SHORTCUT_ROW_PAD
        })
        .sum();
    SHORTCUT_HEADING + rows + SHORTCUT_GROUP_GAP
}

/// Splits the groups, in order, into at most `n` runs of whole groups with the tallest run as
/// short as it can be.
fn shortcut_columns(heights: &[f32], n: usize) -> Vec<std::ops::Range<usize>> {
    let len = heights.len();
    let n = n.clamp(1, len.max(1));
    let sum = |r: std::ops::Range<usize>| heights[r].iter().sum::<f32>();
    // best[k][i]: the tallest run when the first i groups go into k runs; cut[k][i]: where the last run starts.
    let mut best = vec![vec![f32::INFINITY; len + 1]; n + 1];
    let mut cut = vec![vec![0; len + 1]; n + 1];
    best[0][0] = 0.;
    for k in 1..=n {
        for i in 1..=len {
            for s in (k - 1)..i {
                let tallest = best[k - 1][s].max(sum(s..i));
                if tallest < best[k][i] {
                    best[k][i] = tallest;
                    cut[k][i] = s;
                }
            }
        }
    }
    let mut runs = Vec::new();
    let mut i = len;
    for k in (1..=n).rev() {
        let s = cut[k][i];
        runs.push(s..i);
        i = s;
    }
    runs.reverse();
    runs
}

pub(crate) fn sheet_inset(window_width: Pixels) -> Pixels {
    ((window_width - px(900.)) / 2.).clamp(px(24.), px(140.))
}

fn tilde(path: &std::path::Path) -> String {
    match crate::platform::home() {
        Some(home) if path.starts_with(&home) => format!("~/{}", path.strip_prefix(&home).unwrap_or(path).display()).trim_end_matches('/').to_string(),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{shortcut_column_count, shortcut_columns};

    #[test]
    fn shortcut_columns_are_even_runs() {
        assert_eq!(shortcut_columns(&[1., 1., 1., 1.], 2), vec![0..2, 2..4]);
        assert_eq!(shortcut_columns(&[5., 1., 1., 1., 1., 1.], 2), vec![0..1, 1..6]);
        assert_eq!(shortcut_columns(&[3., 3.], 4), vec![0..1, 1..2], "never more columns than groups");
        assert_eq!(shortcut_columns(&[2., 2., 2.], 1), vec![0..3]);
    }

    #[test]
    fn shortcut_column_count_by_room() {
        assert_eq!(shortcut_column_count(200.), 1);
        assert_eq!(shortcut_column_count(800.), 3);
        assert_eq!(shortcut_column_count(1106.), 4);
        assert_eq!(shortcut_column_count(3000.), 4);
    }
}
