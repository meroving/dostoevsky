//! What's new (dsky-a8n.25): after an update, the first window shows a short note once, in a
//! card at the page's lower right: a few lines compiled in, in the UI language, offline, in
//! every build. Not on a first launch (that's the welcome page) and not for a version with
//! nothing to say. Help → What's New in 1.2 shows it again. `Prefs::last_seen_version`
//! remembers the newest version the writer has run.
//!
//! A version's lines are files, one per UI language: `assets/whats-new/<version>/<lang>.md`
//! (the README there has the format), written with the release (docs/RELEASE.md).

use gpui_kit::App;
use l10n::{tr, Lang};

use crate::prefs::Prefs;
use crate::updates::newer;

/// Which systems a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Only {
    All,
    #[allow(dead_code)]
    Mac,
    #[allow(dead_code)]
    Windows,
    #[allow(dead_code)]
    Linux,
    /// The App Store build only (dsky-gd55: its writers who came from the .dmg).
    #[allow(dead_code)]
    AppStore,
}

impl Only {
    fn here(self) -> bool {
        match self {
            Only::All => true,
            Only::Mac => cfg!(target_os = "macos"),
            Only::Windows => cfg!(target_os = "windows"),
            Only::Linux => cfg!(target_os = "linux"),
            Only::AppStore => cfg!(target_os = "macos") && crate::bookmarks::sandboxed(),
        }
    }
}

pub struct Note {
    pub version: &'static str,
    source: fn(Lang) -> &'static str,
}

impl std::fmt::Debug for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.version)
    }
}

impl Note {
    /// This system's lines, in the UI language.
    pub fn lines(&self) -> Vec<String> {
        self.lines_in(l10n::current()).into_iter().filter(|(only, _)| only.here()).map(|(_, l)| l).collect()
    }

    /// Every line of a language's file, with the systems it's for.
    fn lines_in(&self, lang: Lang) -> Vec<(Only, String)> {
        parse((self.source)(lang))
    }

    /// "1.2" for 1.2.0, "1.2.1" for a patch's own note.
    pub fn short_version(&self) -> &'static str {
        self.version.strip_suffix(".0").unwrap_or(self.version)
    }

    pub fn title(&self) -> String {
        tr!("What's new in {version}", version = self.short_version())
    }

    pub fn menu_label(&self) -> String {
        tr!("What's New in {version}", version = self.short_version())
    }
}

/// A version's folder in `assets/whats-new`, a file per language, compiled in.
macro_rules! note {
    ($version:literal) => {
        Note {
            version: $version,
            source: |lang| match lang {
                Lang::En => include_str!(concat!("../assets/whats-new/", $version, "/en.md")),
                Lang::De => include_str!(concat!("../assets/whats-new/", $version, "/de.md")),
                Lang::Es => include_str!(concat!("../assets/whats-new/", $version, "/es.md")),
                Lang::Fr => include_str!(concat!("../assets/whats-new/", $version, "/fr.md")),
                Lang::It => include_str!(concat!("../assets/whats-new/", $version, "/it.md")),
                Lang::PtBr => include_str!(concat!("../assets/whats-new/", $version, "/pt-BR.md")),
                Lang::Ru => include_str!(concat!("../assets/whats-new/", $version, "/ru.md")),
            },
        }
    };
}

/// Oldest first.
pub static NOTES: &[Note] = &[note!("1.2.0"), note!("1.3.0"), note!("1.3.1"), note!("1.4.0")];

/// `- ` starts a line, `[mac]`, `[windows]` or `[linux]` after it keeps the line to that system and
/// `[appstore]` to the App Store build; anything else in the file is ignored.
fn parse(src: &str) -> Vec<(Only, String)> {
    src.lines()
        .filter_map(|l| l.trim_end().strip_prefix("- "))
        .map(|l| {
            if let Some(rest) = l.strip_prefix("[mac] ") {
                (Only::Mac, rest.trim().to_string())
            } else if let Some(rest) = l.strip_prefix("[windows] ") {
                (Only::Windows, rest.trim().to_string())
            } else if let Some(rest) = l.strip_prefix("[linux] ") {
                (Only::Linux, rest.trim().to_string())
            } else if let Some(rest) = l.strip_prefix("[appstore] ") {
                (Only::AppStore, rest.trim().to_string())
            } else {
                (Only::All, l.trim().to_string())
            }
        })
        .filter(|(_, l)| !l.is_empty())
        .collect()
}

pub const OURS: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
thread_local! {
    static PRETEND: std::cell::RefCell<Option<&'static str>> = const { std::cell::RefCell::new(None) };
}

/// Tests pretend to be another version.
#[cfg(test)]
pub fn pretend_version(v: Option<&'static str>) {
    PRETEND.with(|p| *p.borrow_mut() = v);
}

/// A scripted run may pretend too (`DOSTOEVSKY_VERSION`), to show a note before its release.
pub fn ours() -> &'static str {
    #[cfg(test)]
    if let Some(v) = PRETEND.with(|p| *p.borrow()) {
        return v;
    }
    #[cfg(feature = "shots")]
    {
        static SCRIPTED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        if let Some(v) = SCRIPTED.get_or_init(|| std::env::var("DOSTOEVSKY_VERSION").ok()) {
            return v;
        }
    }
    OURS
}

fn minor(v: &str) -> Vec<&str> {
    v.split('.').take(2).collect()
}

/// Help's note: the running minor version's newest, so 1.2.1 with nothing to say still shows 1.2's.
pub fn current_in<'a>(notes: &'a [Note], ours: &str) -> Option<&'a Note> {
    notes.iter().rev().find(|n| minor(n.version) == minor(ours) && !newer(n.version, ours) && !n.lines().is_empty())
}

pub fn current() -> Option<&'static Note> {
    current_in(NOTES, ours())
}

/// The note to show at launch: the newest one past the last version the writer ran, up to this
/// one. 1.1 kept no `last_seen_version`, so none on a launch that isn't the first means 1.1 or
/// older. A first launch has the welcome page instead.
pub fn due_in<'a>(notes: &'a [Note], last_seen: Option<&str>, ours: &str, first_launch: bool) -> Option<&'a Note> {
    if first_launch {
        return None;
    }
    let seen = last_seen.unwrap_or("0");
    notes.iter().rev().find(|n| newer(n.version, seen) && !newer(n.version, ours) && !n.lines().is_empty())
}

/// Shown at this launch: the after-update line ("Updated to 1.2.0") stays away.
pub struct ShownAtLaunch;

impl gpui_kit::Global for ShownAtLaunch {}

#[cfg_attr(not(feature = "updates"), allow(dead_code))]
pub fn shown_at_launch(cx: &App) -> bool {
    cx.has_global::<ShownAtLaunch>()
}

/// A launch with no settings and no recent files is the first.
pub fn first_launch() -> bool {
    !Prefs::path().is_some_and(|p| p.exists()) && crate::files::recent().is_empty()
}

/// At launch, once the windows are open: the note if one is due, in the front window, and this
/// version remembered (never an older one, so going back and forth shows nothing twice).
pub fn launched(first_launch: bool, cx: &mut App) {
    let seen = Prefs::get(cx).last_seen_version.clone();
    let note = due_in(NOTES, seen.as_deref(), ours(), first_launch);
    if seen.as_deref().is_none_or(|s| newer(ours(), s)) {
        crate::sheets::set_prefs(cx, |p| p.last_seen_version = Some(ours().to_string()));
    }
    if let Some(note) = note {
        cx.set_global(ShownAtLaunch);
        show(note, cx);
    }
}

/// In the front window, or the first; with none open, a new blank one.
pub fn show(note: &'static Note, cx: &mut App) {
    let windows = crate::workspaces(cx);
    let front = cx.active_window();
    let target = windows.iter().find(|(h, _)| Some(*h) == front).or(windows.first()).cloned();
    let target = match target {
        Some(t) => Some(t),
        None => crate::open_model(crate::model::DocModel::new(doc_model::Document::new()), cx)
            .and_then(|h| crate::workspaces(cx).into_iter().find(|(w, _)| *w == h)),
    };
    if let Some((_, ws)) = target {
        ws.update(cx, |ws, cx| {
            ws.whats_new = Some(note);
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{current_in, due_in, parse, Note, Only, NOTES};
    use l10n::Lang;

    fn two(_: Lang) -> &'static str {
        "- One.\n- Two.\n"
    }

    fn mac_only(_: Lang) -> &'static str {
        "- [mac] Mac.\n"
    }

    static SOME: &[Note] = &[Note { version: "1.2.0", source: two }, Note { version: "1.3.0", source: two }, Note { version: "1.4.1", source: two }];

    fn due(seen: Option<&str>, ours: &str) -> Option<&'static str> {
        due_in(SOME, seen, ours, false).map(|n| n.version)
    }

    #[test]
    fn once_after_an_update_to_a_version_with_a_note() {
        assert_eq!(due(Some("1.1.0"), "1.2.0"), Some("1.2.0"));
        assert_eq!(due(Some("1.2.0"), "1.2.0"), None, "seen");
        assert_eq!(due(Some("1.2.0"), "1.2.1"), None, "a patch with nothing to say");
        assert_eq!(due(Some("1.1.0"), "1.2.1"), Some("1.2.0"), "1.2's note, never seen");
        assert_eq!(due(Some("1.1.0"), "1.4.0"), Some("1.3.0"), "skipped versions: the newest note only");
        assert_eq!(due(Some("1.1.0"), "1.4.1"), Some("1.4.1"));
        assert_eq!(due(Some("1.5.0"), "1.2.0"), None, "an older version run again");
        assert_eq!(due(Some("1.1.0"), "1.1.5"), None);
    }

    #[test]
    fn from_1_1_with_nothing_remembered_but_not_on_a_first_launch() {
        assert_eq!(due(None, "1.2.0"), Some("1.2.0"));
        assert_eq!(due_in(SOME, None, "1.2.0", true).map(|n| n.version), None);
    }

    #[test]
    fn help_shows_the_running_minor_versions_note() {
        let current = |ours| current_in(SOME, ours).map(|n| n.version);
        assert_eq!(current("1.2.0"), Some("1.2.0"));
        assert_eq!(current("1.2.3"), Some("1.2.0"));
        assert_eq!(current("1.1.0"), None);
        assert_eq!(current("1.4.0"), None, "1.4.1's note isn't out yet");
        assert_eq!(current("1.5.0"), None, "not 1.4's note in 1.5");
    }

    #[test]
    fn a_note_with_no_lines_here_is_no_note() {
        static MAC: &[Note] = &[Note { version: "1.2.0", source: mac_only }];
        assert_eq!(due_in(MAC, Some("1.1.0"), "1.2.0", false).is_some(), cfg!(target_os = "macos"));
        assert_eq!(current_in(MAC, "1.2.0").is_some(), cfg!(target_os = "macos"));
    }

    #[test]
    fn titles_name_the_minor_version() {
        assert_eq!(SOME[0].title(), "What's new in 1.2");
        assert_eq!(SOME[2].menu_label(), "What's New in 1.4.1");
    }

    #[test]
    fn the_file_format() {
        let src = "<!-- a comment -->\n- [mac] Keys.\n- [windows] Explorer.\n- Both.  \n-not a line\n- \n\nNotes.\n- [appstore] Import.\n- [linux] Files.\n";
        assert_eq!(parse(src), [(Only::Mac, "Keys.".into()), (Only::Windows, "Explorer.".into()), (Only::All, "Both.".into()), (Only::AppStore, "Import.".into()), (Only::Linux, "Files.".into())]);
    }

    /// Two to five lines on each build's card, short enough for it, the same lines for the same
    /// systems in every language, and the notes in order of version.
    #[test]
    fn the_notes_themselves() {
        for w in NOTES.windows(2) {
            assert!(super::newer(w[1].version, w[0].version), "{:?} after {:?}", w[1], w[0]);
        }
        // The lines each build shows: the .dmg, the App Store build, Windows, Linux.
        let builds: [(&str, &[Only]); 4] = [
            ("mac", &[Only::All, Only::Mac]),
            ("app store", &[Only::All, Only::Mac, Only::AppStore]),
            ("windows", &[Only::All, Only::Windows]),
            ("linux", &[Only::All, Only::Linux]),
        ];
        for n in NOTES {
            let en = n.lines_in(Lang::En);
            for (build, shown) in builds {
                let count = en.iter().filter(|(o, _)| shown.contains(o)).count();
                assert!((2..=5).contains(&count), "{n:?}: {count} lines on {build}");
            }
            let systems = |lines: &[(Only, String)]| lines.iter().map(|(o, _)| *o).collect::<Vec<_>>();
            for lang in Lang::ALL {
                let lines = n.lines_in(lang);
                assert_eq!(systems(&lines), systems(&en), "{n:?} {lang:?}: the same lines as English, with the same [mac] and [windows]");
                let most = if lang == Lang::En { 110 } else { 150 };
                for (_, l) in &lines {
                    assert!(l.chars().count() <= most, "{n:?} {lang:?}: too long for the card: {l}");
                    assert!(l.ends_with('.'), "{n:?} {lang:?}: a sentence: {l}");
                    assert!(lang == Lang::En || !en.iter().any(|(_, e)| e == l), "{n:?} {lang:?}: not translated: {l}");
                }
            }
        }
    }
}
