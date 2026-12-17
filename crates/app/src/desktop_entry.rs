//! Linux: the AppImage joins the desktop (dsky-fbso.27, mockup linux-desktop). A downloaded
//! AppImage runs, but nothing tells the desktop it's there: no launcher entry, no Open With for
//! Markdown, a generic icon in the dock. Add (the foot line *Add Dostoevsky to your apps*, or
//! Preferences → General → *In the app menu*) moves the file to `~/Applications` when it's in
//! Downloads, Desktop, `/tmp` or the home folder itself (never over another file, never across
//! disks), writes the desktop entry and icons under
//! `$XDG_DATA_HOME`, and makes the app Markdown's default only if nothing else is. Turning the switch
//! off removes what Add wrote, but not the AppImage. Updates replace the file at the same path, so the
//! entry stays good. The file work has no UI; [`offer`] is the foot line and the switch.

use std::path::{Path, PathBuf};

pub mod offer;

pub const ID: &str = "app.dostoevsky.Dostoevsky";
const ENTRY: &str = include_str!("../../../packaging/linux/app.dostoevsky.Dostoevsky.desktop");
const ICONS: [(&str, &[u8]); 2] = [
    ("256x256", include_bytes!("../../../packaging/linux/icon-256.png")),
    ("512x512", include_bytes!("../../../packaging/linux/icon-512.png")),
];
/// Marks the entry as the app's own, and whether it made itself Markdown's default.
const OURS: &str = "X-Dostoevsky-Added=true";
const DEFAULT_MARK: &str = "X-Dostoevsky-Markdown-Default=true";
const MARKDOWN: &str = "text/markdown";

/// Where the desktop's files are: `$XDG_DATA_HOME` (`~/.local/share`), `$XDG_CONFIG_HOME`
/// (`~/.config`) and the home folder. Tests use temporary ones.
#[derive(Clone, Debug)]
pub struct Dirs {
    pub home: PathBuf,
    pub data: PathBuf,
    pub config: PathBuf,
    /// `/usr/share`, where a distribution's package puts its entry.
    pub system: PathBuf,
}

impl Dirs {
    pub fn system() -> Option<Dirs> {
        let b = directories::BaseDirs::new()?;
        Some(Dirs { home: b.home_dir().to_path_buf(), data: b.data_dir().to_path_buf(), config: b.config_dir().to_path_buf(), system: "/usr/share".into() })
    }

    fn entry(&self) -> PathBuf {
        self.data.join("applications").join(format!("{ID}.desktop"))
    }

    fn icon(&self, size: &str) -> PathBuf {
        self.data.join("icons/hicolor").join(size).join("apps").join(format!("{ID}.png"))
    }

    fn system_entry(&self) -> PathBuf {
        self.system.join(format!("applications/{ID}.desktop"))
    }

    fn mimeapps(&self) -> PathBuf {
        self.config.join("mimeapps.list")
    }

    /// Where Add puts the AppImage: `~/Applications`, AppImageLauncher's and Gear Lever's folder.
    pub fn applications(&self) -> PathBuf {
        self.home.join("Applications")
    }
}

/// Whether the desktop already knows this AppImage: the app's own entry, one a package installed
/// (`/usr/share/applications`), or one another tool wrote for it (AppImageLauncher, Gear Lever: an
/// entry whose `Exec` names the file).
pub fn integrated(appimage: &Path, dirs: &Dirs) -> bool {
    if std::fs::read_to_string(dirs.entry()).is_ok_and(|e| e.contains(OURS)) || dirs.system_entry().exists() {
        return true;
    }
    let (path, escaped) = (appimage.to_string_lossy(), exec_escaped(appimage));
    std::fs::read_dir(dirs.data.join("applications")).into_iter().flatten().flatten().any(|e| {
        e.path().extension().is_some_and(|x| x == "desktop")
            && std::fs::read_to_string(e.path())
                .is_ok_and(|t| t.lines().any(|l| l.starts_with("Exec=") && (l.contains(path.as_ref()) || l.contains(&escaped))))
    })
}

/// A path as a quoted `Exec` argument holds it: backslashes and quotes escaped (the desktop entry
/// spec), without the quotes around it.
fn exec_escaped(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"")
}

/// Whether the app's own entry is there (Preferences' switch).
pub fn added(dirs: &Dirs) -> bool {
    std::fs::read_to_string(dirs.entry()).is_ok_and(|e| e.contains(OURS))
}

/// Folders a download lands in, from which Add moves it; anywhere else it was put on purpose.
fn passing_through(appimage: &Path, dirs: &Dirs) -> bool {
    let Some(parent) = appimage.parent() else { return false };
    [dirs.home.join("Downloads"), dirs.home.join("Desktop"), PathBuf::from("/tmp"), dirs.home.clone()].iter().any(|d| parent == d)
}

/// What Add did.
#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    /// Where the AppImage is now.
    pub appimage: PathBuf,
    pub moved: bool,
}

/// Moves a downloaded AppImage to `~/Applications` (not over another file; a move that fails, to
/// another disk say, leaves it where it is), then writes the entry and icons. `markdown` is asked
/// whether anything opens Markdown yet, and told to make the app do it if not.
pub fn add(appimage: &Path, dirs: &Dirs, markdown: &mut dyn MarkdownDefault) -> std::io::Result<Added> {
    let mut at = appimage.to_path_buf();
    let mut moved = false;
    if passing_through(appimage, dirs) {
        let to = dirs.applications().join("Dostoevsky.AppImage");
        if !to.exists() && std::fs::create_dir_all(dirs.applications()).is_ok() && std::fs::rename(appimage, &to).is_ok() {
            at = to;
            moved = true;
        }
    }
    for (size, bytes) in ICONS {
        let p = dirs.icon(size);
        std::fs::create_dir_all(p.parent().unwrap_or(&dirs.data))?;
        std::fs::write(p, bytes)?;
    }
    let made_default = markdown.current().is_none() && markdown.make_ours();
    let entry = dirs.entry();
    std::fs::create_dir_all(entry.parent().unwrap_or(&dirs.data))?;
    std::fs::write(&entry, entry_text(&at, made_default))?;
    Ok(Added { appimage: at, moved })
}

/// At a launch from `appimage`: the app's own entry pointing at a file that's gone (the writer
/// moved it) is pointed here instead. True if it was.
pub fn follow(appimage: &Path, dirs: &Dirs) -> bool {
    let Ok(entry) = std::fs::read_to_string(dirs.entry()) else { return false };
    let Some(was) = entry.lines().find_map(|l| l.strip_prefix("TryExec=")) else { return false };
    if !entry.contains(OURS) || Path::new(was) == appimage || Path::new(was).exists() {
        return false;
    }
    std::fs::write(dirs.entry(), entry_text(appimage, entry.contains(DEFAULT_MARK))).is_ok()
}

/// The packaged entry, starting this AppImage.
fn entry_text(appimage: &Path, made_default: bool) -> String {
    let exec = format!("\"{}\"", exec_escaped(appimage));
    let mut out = String::new();
    for line in ENTRY.lines() {
        match line {
            l if l.starts_with("Exec=") => out.push_str(&format!("Exec={exec} %F\nTryExec={}", appimage.to_string_lossy())),
            l => out.push_str(l),
        }
        out.push('\n');
    }
    out.push_str(OURS);
    out.push('\n');
    if made_default {
        out.push_str(DEFAULT_MARK);
        out.push('\n');
    }
    out
}

/// Removes what [`add`] wrote: the entry, the icons and Markdown's default if the app made itself
/// that and still is. The AppImage stays.
pub fn remove(dirs: &Dirs) {
    let entry = std::fs::read_to_string(dirs.entry()).unwrap_or_default();
    if !entry.contains(OURS) {
        return;
    }
    if entry.contains(DEFAULT_MARK) {
        unset_default(&dirs.mimeapps());
    }
    let _ = std::fs::remove_file(dirs.entry());
    for (size, _) in ICONS {
        let _ = std::fs::remove_file(dirs.icon(size));
    }
}

/// `mimeapps.list` without the app as Markdown's default.
fn unset_default(list: &Path) {
    let Ok(text) = std::fs::read_to_string(list) else { return };
    let ours = format!("{MARKDOWN}={ID}.desktop");
    let kept: Vec<&str> = text.lines().filter(|l| l.trim() != ours && l.trim() != format!("{ours};")).collect();
    if kept.len() != text.lines().count() {
        let _ = std::fs::write(list, kept.join("\n") + "\n");
    }
}

/// Markdown's default app, through `xdg-mime` (tests answer for it).
pub trait MarkdownDefault {
    /// The desktop entry that opens Markdown now, if any.
    fn current(&mut self) -> Option<String>;
    /// Makes the app's entry the default; true if it took.
    fn make_ours(&mut self) -> bool;
}

pub struct XdgMime;

impl MarkdownDefault for XdgMime {
    fn current(&mut self) -> Option<String> {
        let out = std::process::Command::new("xdg-mime").args(["query", "default", MARKDOWN]).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
    }

    fn make_ours(&mut self) -> bool {
        std::process::Command::new("xdg-mime")
            .args(["default", &format!("{ID}.desktop"), MARKDOWN])
            .status()
            .is_ok_and(|s| s.success())
    }
}

/// The desktop reads its entries and icons again (where it caches them).
pub fn refresh(dirs: &Dirs) {
    let _ = std::process::Command::new("update-desktop-database").arg(dirs.data.join("applications")).output();
    let _ = std::process::Command::new("gtk-update-icon-cache").args(["-f", "-t"]).arg(dirs.data.join("icons/hicolor")).output();
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{add, added, exec_escaped, follow, integrated, remove, Added, Dirs, MarkdownDefault, ID};

    struct Fake {
        now: Option<String>,
        list: PathBuf,
    }

    impl MarkdownDefault for Fake {
        fn current(&mut self) -> Option<String> {
            self.now.clone()
        }
        fn make_ours(&mut self) -> bool {
            std::fs::write(&self.list, format!("[Default Applications]\ntext/markdown={ID}.desktop\n")).unwrap();
            self.now = Some(format!("{ID}.desktop"));
            true
        }
    }

    fn dirs(name: &str) -> Dirs {
        let home = std::env::temp_dir().join(format!("dostoevsky-desktop-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        Dirs { data: home.join(".local/share"), config: home.join(".config"), system: home.join("usr-share"), home }
    }

    fn appimage(d: &Dirs, at: &str) -> PathBuf {
        let p = d.home.join(at);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "ELF").unwrap();
        p
    }

    #[test]
    fn add_moves_it_writes_the_entry_and_takes_markdown_only_if_free() {
        let d = dirs("add");
        let img = appimage(&d, "Downloads/Dostoevsky-1.3.1-x86_64.AppImage");
        assert!(!integrated(&img, &d));
        let mut md = Fake { now: None, list: d.home.join("mimeapps.list") };
        let a = add(&img, &d, &mut md).unwrap();
        let to = d.home.join("Applications").join("Dostoevsky.AppImage");
        assert_eq!(a, Added { appimage: to.clone(), moved: true });
        assert!(to.exists() && !img.exists(), "moved out of Downloads");
        let entry = std::fs::read_to_string(d.data.join(format!("applications/{ID}.desktop"))).unwrap();
        assert!(entry.contains(&format!("Exec=\"{}\" %F", exec_escaped(&to))), "{entry}");
        assert!(entry.contains("StartupWMClass=app.dostoevsky.Dostoevsky") && entry.contains("X-Dostoevsky-Markdown-Default=true"));
        assert!(d.data.join(format!("icons/hicolor/256x256/apps/{ID}.png")).exists());
        assert!(integrated(&to, &d) && added(&d));

        // Off: the entry, icons and the default go; the AppImage stays.
        let list = d.config.join("mimeapps.list");
        std::fs::create_dir_all(&d.config).unwrap();
        std::fs::write(&list, format!("[Default Applications]\ntext/plain=gedit.desktop\ntext/markdown={ID}.desktop\n")).unwrap();
        remove(&d);
        assert!(!added(&d) && !d.data.join(format!("icons/hicolor/512x512/apps/{ID}.png")).exists());
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "[Default Applications]\ntext/plain=gedit.desktop\n");
        assert!(to.exists());

        // A second download isn't moved over the first.
        let again = appimage(&d, "Downloads/Dostoevsky-1.3.2-x86_64.AppImage");
        let a = add(&again, &d, &mut md).unwrap();
        assert_eq!(a, Added { appimage: again.clone(), moved: false });
    }

    #[test]
    fn a_moved_file_takes_its_entry_along() {
        let d = dirs("follow");
        let img = appimage(&d, "Applications/Dostoevsky.AppImage");
        let mut md = Fake { now: Some("x.desktop".into()), list: d.home.join("mimeapps.list") };
        add(&img, &d, &mut md).unwrap();
        assert!(!follow(&img, &d), "still where it was");
        let other = appimage(&d, "Apps/Dostoevsky.AppImage");
        assert!(!follow(&other, &d), "another copy, while the first is there");
        std::fs::remove_file(&img).unwrap();
        assert!(follow(&other, &d), "the first is gone: the entry follows");
        let entry = std::fs::read_to_string(d.data.join(format!("applications/{ID}.desktop"))).unwrap();
        assert!(entry.contains(&format!("TryExec={}", other.display())));
    }

    #[test]
    fn a_kept_file_stays_and_a_set_default_is_left_alone() {
        let d = dirs("kept");
        let img = appimage(&d, "Apps/dostoevsky.AppImage");
        let mut md = Fake { now: Some("org.gnome.TextEditor.desktop".into()), list: d.home.join("mimeapps.list") };
        let a = add(&img, &d, &mut md).unwrap();
        assert_eq!(a, Added { appimage: img.clone(), moved: false });
        assert_eq!(md.now.as_deref(), Some("org.gnome.TextEditor.desktop"));
        let entry = std::fs::read_to_string(d.data.join(format!("applications/{ID}.desktop"))).unwrap();
        assert!(!entry.contains("Markdown-Default"));
    }

    #[test]
    fn another_tools_entry_counts() {
        let d = dirs("other");
        let img = appimage(&d, "Applications/Dostoevsky-1.3.1-x86_64.AppImage");
        let apps = d.data.join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("appimagekit_0f-Dostoevsky.desktop"), format!("[Desktop Entry]\nExec={} %F\n", img.display())).unwrap();
        assert!(integrated(&img, &d), "AppImageLauncher got there first");
        assert!(!added(&d), "but it isn't the app's own entry");
        assert!(!integrated(Path::new("/elsewhere/D.AppImage"), &d));
        std::fs::create_dir_all(d.system.join("applications")).unwrap();
        std::fs::write(d.system.join(format!("applications/{ID}.desktop")), "[Desktop Entry]\n").unwrap();
        assert!(integrated(Path::new("/elsewhere/D.AppImage"), &d), "a package's entry");
    }
}
