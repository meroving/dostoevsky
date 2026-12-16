//! Spelling dictionaries on Linux (dsky-67pw.4, mockup linux-desktop S1 + S2). The Mac and Windows
//! check spelling with the system's checker, which knows every language; Linux reads Hunspell
//! dictionaries (hunspell.rs), and a language with none is simply not checked. The AppImage brings
//! English; for the rest Preferences → Writing has a *Dictionaries* row (each language the app
//! checks or a document has needed, *none* where it has no dictionary, and *Add…* for a `.dic` and
//! its `.aff`), and the first time a document's language has none the foot line says so, once per
//! language ever (`Prefs::dictionaries_told`).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use l10n::tr;

use crate::prefs::{Prefs, SpellCheck};
use crate::theme::{self, c};
use crate::workspace::Workspace;

/// The languages a document can be detected in (`prose::Lang`).
const DETECTED: [&str; 7] = ["en", "ru", "de", "fr", "es", "it", "pt"];

struct Dictionaries {
    /// Languages with a dictionary, as codes.
    have: Vec<String>,
    /// Not Now this session (they're also told, for good).
    dismissed: Vec<String>,
}

impl Global for Dictionaries {}

#[cfg(test)]
thread_local! {
    pub static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Spelling goes by Hunspell's dictionaries here.
fn here() -> bool {
    #[cfg(test)]
    return PRETEND.get();
    #[allow(unreachable_code)]
    {
        cfg!(target_os = "linux")
    }
}

fn primary(tag: &str) -> String {
    tag.split(['_', '-']).next().unwrap_or("").to_lowercase()
}

/// Which languages have a dictionary: when spelling starts and after Add….
pub fn refresh(cx: &mut App) {
    if !here() {
        return;
    }
    let mut langs = crate::hunspell::wanted_languages();
    langs.extend(DETECTED.iter().map(|s| s.to_string()));
    // Tests see only their own folder, not the machine's dictionaries.
    let dirs = if cfg!(test) { crate::hunspell::own_dir().into_iter().collect() } else { crate::hunspell::dictionary_dirs() };
    let have = crate::hunspell::present(&dirs, &langs);
    let dismissed = cx.try_global::<Dictionaries>().map(|d| d.dismissed.clone()).unwrap_or_default();
    cx.set_global(Dictionaries { have, dismissed });
    cx.refresh_windows();
}

/// The languages the row shows: the ones the app checks, then those a document needed.
fn row_languages(d: &Dictionaries, p: &Prefs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in crate::hunspell::wanted_languages().iter().map(|t| primary(t)).chain(d.have.iter().cloned()).chain(p.dictionaries_told.iter().cloned()) {
        if !l.is_empty() && !out.contains(&l) && ai::translate::Language::by_code(&l).is_some() {
            out.push(l);
        }
    }
    out
}

fn own_name(code: &str) -> &'static str {
    ai::translate::Language::by_code(code).map_or("", |l| l.own)
}

/// Add…: a `.dic` (its `.aff` beside it) is copied into the app's Dictionaries folder and spelling
/// starts again with it.
pub fn add(window: &mut Window, cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(tr!("Add").into()) });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dic) = paths.into_iter().next() else { return };
            let _ = cx.update(|_, cx| added(&dic, cx));
        })
        .detach();
}

pub(crate) fn added(dic: &std::path::Path, cx: &mut App) {
    let Some(to) = crate::hunspell::own_dir() else { return };
    let msg = match crate::hunspell::add_dictionary(dic, &to) {
        Ok(_) => {
            crate::spell::Spelling::init(cx);
            refresh(cx);
            tr!("Dictionary added")
        }
        Err(e) => {
            eprintln!("dostoevsky: adding a dictionary: {e}");
            tr!("Couldn't add that dictionary")
        }
    };
    status(msg, cx);
}

fn status(msg: &str, cx: &mut App) {
    let all = crate::workspaces(cx);
    let active = cx.active_window();
    if let Some((_, ws)) = all.iter().find(|(h, _)| Some(*h) == active).or(all.first()).cloned() {
        let msg = msg.to_string();
        ws.update(cx, |ws, cx| ws.flash_status(msg, cx));
    }
}

/// Preferences → Writing's row, on Linux once spelling has started.
pub fn row(cx: &App) -> Option<AnyElement> {
    let d = cx.try_global::<Dictionaries>()?;
    let p = Prefs::get(cx);
    let chips = row_languages(d, p).into_iter().map(|code| {
        let none = !d.have.contains(&code);
        div()
            .id(SharedString::from(format!("dict-{code}")))
            .flex()
            .gap_1()
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(c(theme::line()))
            .child(own_name(&code))
            .when(none, |el| el.child(div().text_color(c(theme::danger())).child(tr!("none"))))
            .test_support()
            .into_any_element()
    });
    Some(
        crate::sheets::row(
            tr!("Dictionaries"),
            None,
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(chips)
                .child(crate::sheets::button("dict-add", tr!("Add…"), false).on_click(|_, w, cx| add(w, cx)).test_support()),
        )
        .into_any_element(),
    )
}

/// The language that's missing a dictionary and hasn't been told about, for the foot line.
fn untold(lang: Option<prose::Lang>, cx: &App) -> Option<&'static str> {
    let d = cx.try_global::<Dictionaries>()?;
    let p = Prefs::get(cx);
    let code = lang?.code();
    let missing = !d.have.iter().any(|h| h == code);
    let told = p.dictionaries_told.iter().any(|t| t == code) || d.dismissed.iter().any(|t| t == code);
    (missing && !told && p.spell_check != SpellCheck::Off).then_some(code)
}

fn tell(code: &'static str, cx: &mut App) {
    if let Some(d) = cx.try_global::<Dictionaries>() {
        let mut d = Dictionaries { have: d.have.clone(), dismissed: d.dismissed.clone() };
        d.dismissed.push(code.to_string());
        cx.set_global(d);
    }
    crate::sheets::set_prefs(cx, |p| {
        if !p.dictionaries_told.iter().any(|t| t == code) {
            p.dictionaries_told.push(code.to_string());
        }
    });
}

fn link(id: &'static str, label: &'static str, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(label)
        .cursor_pointer()
        .text_color(c(theme::accent()))
        .hover(|d| d.underline())
        .child(label)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, w, cx| on_click(w, cx))
        .test_support()
        .into_any_element()
}

/// The foot line, the first time the page's language (`lang`) has no dictionary: *No dictionary
/// for Russian · Add… · Not Now*. Add… opens Preferences → Writing, at the row.
pub fn line(lang: Option<prose::Lang>, ws: WeakEntity<Workspace>, cx: &App) -> Option<AnyElement> {
    let code = untold(lang, cx)?;
    let name = ai::translate::Language::by_code(code)?.ui_name();
    Some(
        div()
            .flex()
            .gap(px(12.))
            .child(tr!("No dictionary for {language}", language = name))
            .child(link("dict-line-add", tr!("Add…"), move |w, cx| {
                tell(code, cx);
                let _ = ws.update(cx, |ws, cx| ws.open_sheet(crate::sheets::Sheet::Prefs { section: crate::sheets::PrefSection::Writing }, w, cx));
            }))
            .child(link("dict-line-not-now", tr!("Not Now"), move |_, cx| tell(code, cx)))
            .into_any_element(),
    )
}
