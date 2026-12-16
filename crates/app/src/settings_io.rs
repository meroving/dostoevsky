//! Import Settings… and Export Settings… (dsky-gd55, mockup settings-import): the app-wide
//! settings from one build to another (the .dmg's `Application Support/Dostoevsky` and the App
//! Store build's container) and from one machine to another. No UI.
//!
//! Import takes either a settings folder or a `.dostoevsky-settings` file (a zip Export wrote,
//! the folder's files at the same paths). What comes across: `prefs.json`, `Themes/*.json`
//! (merged, the same name replaced), `keymap.json`, `steers.json`, `Export/author.txt` and
//! `Spelling/learned.txt` (added to the words the spell checker knows), and `recent.json`
//! (added after the Recent list here). Documents, backups, the Drawer, update state and AI keys
//! stay where they are.

use std::path::{Path, PathBuf};

use crate::prefs::Prefs;

pub const EXTENSION: &str = "dostoevsky-settings";

/// What a folder or file holds, read and checked before anything is changed.
#[derive(Debug, Default)]
pub struct Plan {
    pub prefs: Option<Prefs>,
    /// File names in `Themes/` and their bytes.
    pub themes: Vec<(String, Vec<u8>)>,
    pub keymap: Option<String>,
    pub steers: Option<Vec<u8>>,
    pub author: Option<String>,
    pub learned: Vec<String>,
    pub recent: Vec<PathBuf>,
}

impl Plan {
    /// A folder (one build's support folder) or an exported file; `None` if it holds nothing
    /// this version can use, or its `prefs.json` can't be read.
    pub fn read(path: &Path) -> Option<Plan> {
        let files = if path.is_dir() { folder_files(path) } else { export::zip::read(&std::fs::read(path).ok()?)? };
        Plan::of(files)
    }

    fn of(files: Vec<(String, Vec<u8>)>) -> Option<Plan> {
        let mut plan = Plan::default();
        for (name, bytes) in files {
            let text = || String::from_utf8(bytes.clone()).ok();
            match name.as_str() {
                "prefs.json" => plan.prefs = Some(serde_json::from_slice(&bytes).ok()?),
                "keymap.json" => plan.keymap = text(),
                "steers.json" => plan.steers = serde_json::from_slice::<serde_json::Value>(&bytes).is_ok().then_some(bytes),
                "Export/author.txt" => plan.author = text().filter(|t| !t.trim().is_empty()),
                "Spelling/learned.txt" => plan.learned = text().unwrap_or_default().lines().map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect(),
                "recent.json" => plan.recent = serde_json::from_slice(&bytes).unwrap_or_default(),
                _ => {
                    if let Some(file) = name.strip_prefix("Themes/").filter(|f| f.ends_with(".json") && !f.contains(['/', '\\']) && !f.starts_with('.')) {
                        if serde_json::from_slice::<serde_json::Value>(&bytes).is_ok() {
                            plan.themes.push((file.to_string(), bytes));
                        }
                    }
                }
            }
        }
        plan.themes.sort_by(|a, b| a.0.cmp(&b.0));
        (plan.prefs.is_some() || !plan.themes.is_empty() || plan.keymap.is_some()).then_some(plan)
    }

    /// Writes everything but Preferences and learned words into `support` (the app's folder)
    /// and the keymap to `keymap`; the caller sets those two in the running app.
    pub fn apply_files(&self, support: &Path, keymap: Option<&Path>) {
        if !self.themes.is_empty() {
            let dir = support.join("Themes");
            let _ = std::fs::create_dir_all(&dir);
            for (name, bytes) in &self.themes {
                let _ = std::fs::write(dir.join(name), bytes);
            }
        }
        if let (Some(text), Some(path)) = (&self.keymap, keymap) {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(path, text);
        }
        if let Some(bytes) = &self.steers {
            let _ = std::fs::write(support.join("steers.json"), bytes);
        }
        if let Some(author) = &self.author {
            let _ = std::fs::create_dir_all(support.join("Export"));
            let _ = std::fs::write(support.join("Export").join("author.txt"), author);
        }
        if !self.recent.is_empty() {
            crate::files::add_to_recent(&self.recent);
        }
    }

    /// The Preferences that come in: theirs, keeping what the app remembers about itself here
    /// (the welcome page, What's new) and its AI connections, whose keys are this build's.
    pub fn prefs_over(&self, here: &Prefs) -> Option<Prefs> {
        let mut p = self.prefs.clone()?;
        p.welcome_shown = here.welcome_shown;
        p.last_seen_version = here.last_seen_version.clone();
        p.ai.services = here.ai.services.clone();
        p.ai.allowed = here.ai.allowed.clone();
        Some(p)
    }
}

fn folder_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for name in ["prefs.json", "keymap.json", "steers.json", "recent.json", "Export/author.txt", "Spelling/learned.txt"] {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            out.push((name.to_string(), bytes));
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir.join("Themes")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Ok(bytes) = std::fs::read(e.path()) {
                out.push((format!("Themes/{name}"), bytes));
            }
        }
    }
    out
}

/// The `.dostoevsky-settings` file: the running app's Preferences, the files in `support` that
/// Import reads, and the keymap.
pub fn export(prefs: &Prefs, support: &Path, keymap: Option<&Path>) -> Vec<u8> {
    let mut zip = export::zip::Zip::new();
    if let Ok(json) = serde_json::to_vec_pretty(prefs) {
        zip.deflated("prefs.json", &json);
    }
    for (name, bytes) in folder_files(support) {
        if name != "prefs.json" && name != "keymap.json" {
            zip.deflated(&name, &bytes);
        }
    }
    if let Some(bytes) = keymap.and_then(|k| std::fs::read(k).ok()) {
        zip.deflated("keymap.json", &bytes);
    }
    zip.finish()
}

/// Where Import's panel opens: on the Mac the other build's folder, the .dmg's from the App
/// Store build and the container's copy from the .dmg (the sandbox can't look, so the App Store
/// build names it anyway); else Documents.
pub fn start_at() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(home) = crate::platform::home() {
        let other = if crate::bookmarks::sandboxed() {
            Some(home.join("Library/Application Support/Dostoevsky"))
        } else {
            Some(home.join("Library/Containers/app.dostoevsky.Dostoevsky/Data/Library/Application Support/Dostoevsky")).filter(|p| p.is_dir())
        };
        if let Some(p) = other {
            return p;
        }
    }
    documents()
}

pub fn documents() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(Path::to_path_buf))
        .or_else(|| directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{export, Plan};
    use crate::prefs::Prefs;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dostoevsky-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn a_folder_and_its_export_read_the_same() {
        let from = temp("from");
        let theirs = Prefs { font_size: 21., theme: "aurora".into(), welcome_shown: false, ..Prefs::default() };
        write(&from, "prefs.json", &serde_json::to_string(&theirs).unwrap());
        write(&from, "Themes/alpenglow.json", r#"{"name":"Alpenglow"}"#);
        write(&from, "Themes/broken.json", "{");
        write(&from, "Themes/.DS_Store", "x");
        write(&from, "steers.json", "{}");
        write(&from, "recent.json", r#"["/tmp/a.md"]"#);
        write(&from, "Export/author.txt", "F. M.");
        write(&from, "Spelling/learned.txt", "Raskolnikov\n\nSonya\n");
        write(&from, "Backups/x.md", "not settings");
        let plan = Plan::read(&from).unwrap();
        assert_eq!(plan.prefs.as_ref().map(|p| p.font_size), Some(21.));
        assert_eq!(plan.themes.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["alpenglow.json"], "only themes that read");
        assert_eq!(plan.learned, ["Raskolnikov", "Sonya"]);
        assert_eq!(plan.author.as_deref(), Some("F. M."));
        assert_eq!(plan.recent.len(), 1);

        let keymap = from.join("keymap.json");
        std::fs::write(&keymap, "[]").unwrap();
        let file = temp("file").join("Dostoevsky Settings.dostoevsky-settings");
        std::fs::write(&file, export(&theirs, &from, Some(&keymap))).unwrap();
        let again = Plan::read(&file).unwrap();
        assert_eq!(again.prefs, plan.prefs);
        assert_eq!(again.themes, plan.themes);
        assert_eq!(again.learned, plan.learned);
        assert_eq!(again.keymap.as_deref(), Some("[]"));

        let here = Prefs { welcome_shown: true, last_seen_version: Some("1.3.1".into()), ..Prefs::default() };
        let p = again.prefs_over(&here).unwrap();
        assert_eq!((p.font_size, p.theme.as_str()), (21., "aurora"));
        assert!(p.welcome_shown && p.last_seen_version.as_deref() == Some("1.3.1"), "what the app knows of itself stays");

        let to = temp("to");
        write(&to, "Themes/alpenglow.json", "old");
        write(&to, "Themes/mine.json", "{}");
        again.apply_files(&to, Some(&to.join("keys/keymap.json")));
        assert_eq!(std::fs::read_to_string(to.join("Themes/alpenglow.json")).unwrap(), r#"{"name":"Alpenglow"}"#, "the same name is replaced");
        assert!(to.join("Themes/mine.json").exists(), "the others stay");
        assert_eq!(std::fs::read_to_string(to.join("keys/keymap.json")).unwrap(), "[]");
        assert_eq!(std::fs::read_to_string(to.join("Export/author.txt")).unwrap(), "F. M.");
    }

    #[test]
    fn nothing_usable_is_nothing() {
        let d = temp("empty");
        assert!(Plan::read(&d).is_none(), "an empty folder");
        write(&d, "prefs.json", "{ not json");
        assert!(Plan::read(&d).is_none(), "a broken prefs.json");
        let f = d.join("x.dostoevsky-settings");
        std::fs::write(&f, b"PK not a zip").unwrap();
        assert!(Plan::read(&f).is_none(), "a broken file");
    }
}
