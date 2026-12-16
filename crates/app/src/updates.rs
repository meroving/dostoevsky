//! Automatic updates (TECH-NOTES §14): the .dmg, .msi and AppImage builds check `version.json` 10 s after
//! launch and every 6 hours, download the new version in the background, check it
//! (`crates/update`), and say so in one quiet line: *Dostoevsky 1.2.0 is ready · Restart to
//! Update*. Restart, or the next quit, hands it to the helper (`dostoevsky --apply-update`), which
//! installs it once the app is gone. On by default; Preferences → General → *Update automatically*
//! turns it off, and a writer who said no to the old daily check keeps it off.
//!
//! The rules here are always built (and tested); the requests, the lines, the menu item and the
//! setting only with the `updates` feature, which the App Store build leaves out (App Review
//! 2.4.5: updates come from the store).
#![cfg_attr(not(feature = "updates"), allow(dead_code))]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// Kept in updates.json in the support folder; whether to update at all is a preference.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Seconds since 1970 of the last check, answered or not.
    pub last_check: u64,
    /// Checks or downloads that failed in a row: the next one waits longer.
    pub fails: u32,
    /// The version this app last launched as: an older one means it was just updated.
    pub last_version: Option<String>,
    /// Downloaded, checked, waiting for the app to quit.
    pub ready: Option<Staged>,
    /// Installs handed to the helper, per version: two that didn't take and it's the writer's.
    pub tries: Option<(String, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Staged {
    pub version: String,
    /// The Mac's staged app beside the installed one; Windows' verified .msi; the staged AppImage
    /// beside the running one.
    pub path: PathBuf,
    /// What's New.
    pub notes: String,
}

pub const HOUR: u64 = 60 * 60;
/// How often a running app looks.
pub const EVERY: u64 = 6 * HOUR;

/// When to look next: 6 hours after a check that worked, sooner after one that didn't (1, 2, 4 h).
pub fn next_check(last_check: u64, fails: u32) -> u64 {
    let wait = match fails {
        0 => EVERY,
        n => (HOUR << (n - 1).min(3)).min(EVERY),
    };
    last_check.saturating_add(wait)
}

/// Due now; a clock set back counts as due.
pub fn due(s: &Saved, now: u64) -> bool {
    now < s.last_check || now >= next_check(s.last_check, s.fails)
}

/// Two installs of a version that didn't take: it's left to the writer (Download).
pub fn gave_up(s: &Saved, version: &str) -> bool {
    s.tries.as_ref().is_some_and(|(v, n)| v == version && *n >= 2)
}

/// Launched as a newer version than last time: the update took.
pub fn just_updated(s: &Saved, ours: &str) -> bool {
    s.last_version.as_deref().is_some_and(|last| newer(ours, last))
}

pub fn newer(theirs: &str, ours: &str) -> bool {
    #[cfg(feature = "updates")]
    return update::newer(theirs, ours);
    #[cfg(not(feature = "updates"))]
    {
        let n = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
        n(theirs) > n(ours)
    }
}

/// The writer quit (⌘Q, Quit in a menu), as opposed to macOS quitting the app at logout or
/// shutdown, when a helper would race the session's end. Off the Mac every quit counts: a
/// session's end there takes the process without the app's quit.
static BY_CHOICE: AtomicBool = AtomicBool::new(false);

pub fn quitting_by_choice(yes: bool) {
    BY_CHOICE.store(yes, Ordering::Relaxed);
}

fn by_choice() -> bool {
    !cfg!(target_os = "macos") || BY_CHOICE.load(Ordering::Relaxed)
}

/// What Restart to Update reopens: the windows' files and projects, read at the next launch if
/// it comes within ten minutes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Reopen {
    paths: Vec<PathBuf>,
}

fn reopen_file() -> Option<PathBuf> {
    crate::files::support_dir().map(|d| d.join("restart.json"))
}

/// The paths Restart to Update left, once.
pub fn take_reopen() -> Vec<PathBuf> {
    let Some(f) = reopen_file() else { return Vec::new() };
    let fresh = std::fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 600));
    let r: Option<Reopen> = fresh.then(|| std::fs::read(&f).ok()).flatten().and_then(|b| serde_json::from_slice(&b).ok());
    let _ = std::fs::remove_file(&f);
    r.map(|r| r.paths.into_iter().filter(|p| p.exists()).collect()).unwrap_or_default()
}

#[cfg(feature = "updates")]
pub use check::*;

#[cfg(feature = "updates")]
mod check {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use gpui_kit::*;
    use l10n::tr;
    use update::{helper, net, sign, trust::Trust, Feed, Place, Platform};

    use super::{by_choice, due, gave_up, just_updated, newer, reopen_file, Reopen, Saved, Staged};
    use crate::prefs::Prefs;
    use crate::theme::{self, c};

    const OURS: &str = env!("CARGO_PKG_VERSION");
    /// The window comes up first.
    const LAUNCH_DELAY: Duration = Duration::from_secs(10);
    /// How long "Updated to 1.2.0" stays.
    const UPDATED_FOR: Duration = Duration::from_secs(12);

    #[derive(Clone, Debug)]
    enum Phase {
        Idle,
        Checking,
        Downloading { version: String, size: u64 },
        Ready(Staged),
        /// Newer, but not for this app to install: automatic updates are off and the writer asked,
        /// it can't write where it is, or the feed has no file for it.
        Available { version: String, page: String },
    }

    struct Updates {
        saved: Saved,
        phase: Phase,
        place: Place,
        /// The writer asked (Check for Updates…, Check Now): progress and answers show.
        asked: bool,
        /// Not Now: the line stays away until the next launch.
        dismissed: bool,
        /// Updated to this version, since then.
        updated: Option<(String, Instant)>,
        progress: Arc<AtomicU64>,
        stop: Arc<AtomicBool>,
        /// Restart to Update is quitting: the helper opens the app again.
        restart: bool,
    }

    impl Global for Updates {}

    fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    fn file() -> Option<PathBuf> {
        crate::files::support_dir().map(|d| d.join("updates.json"))
    }

    fn save(s: &Saved) {
        if let Some(f) = file() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if let Ok(json) = serde_json::to_vec_pretty(s) {
                let _ = crate::files::write_atomic(&f, &json);
            }
        }
    }

    /// Downloads wait here: the Mac's caches, Windows' local app data, `$XDG_CACHE_HOME`; the
    /// support folder in tests.
    fn dir() -> Option<PathBuf> {
        if let Ok(d) = std::env::var("DOSTOEVSKY_SUPPORT_DIR") {
            return Some(PathBuf::from(d).join("Updates"));
        }
        let base = directories::BaseDirs::new()?;
        Some(if cfg!(target_os = "macos") {
            base.cache_dir().join(crate::APP_ID).join("Updates")
        } else if cfg!(windows) {
            base.data_local_dir().join("Dostoevsky").join("Updates")
        } else {
            base.cache_dir().join("dostoevsky").join("Updates")
        })
    }

    /// A staged app (a folder on the Mac) or file, gone.
    fn remove_staged(p: &Path) {
        let _ = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
    }

    fn log(msg: impl AsRef<str>) {
        eprintln!("dostoevsky: update: {}", msg.as_ref());
        if let Some(d) = dir() {
            let _ = std::fs::create_dir_all(&d);
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("updates.log")) {
                use std::io::Write;
                let _ = writeln!(f, "{} {}", now(), msg.as_ref());
            }
        }
    }

    /// Clears what an install left: the download, the helper's copy, an old staged app.
    fn tidy(saved: &mut Saved) {
        if let Some(s) = saved.ready.take() {
            remove_staged(&s.path);
        }
        saved.tries = None;
        if let Some(d) = dir() {
            let keep = ["updates.log"];
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    if keep.iter().any(|k| e.file_name() == *k) {
                        continue;
                    }
                    let p = e.path();
                    let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                }
            }
        }
    }

    fn ready_version() -> &'static std::sync::Mutex<Option<String>> {
        static V: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        &V
    }

    /// The App menu's (Help's off the Mac) item: Restart to Update once there's one waiting.
    pub fn menu_item() -> MenuItem {
        match ready_version().lock().ok().and_then(|v| v.clone()) {
            Some(v) => MenuItem::action(tr!("Restart to Update to {version}", version = v), crate::actions::RestartToUpdate),
            None => MenuItem::action(tr!("Check for Updates…"), crate::actions::CheckForUpdates),
        }
    }

    fn set_phase(phase: Phase, cx: &mut App) {
        let ready = matches!(&phase, Phase::Ready(_));
        let v = match &phase {
            Phase::Ready(s) => Some(s.version.clone()),
            _ => None,
        };
        let changed = ready_version().lock().map(|mut r| std::mem::replace(&mut *r, v.clone()) != v).unwrap_or(false);
        cx.default_global::<Updates>().phase = phase;
        if changed || ready {
            crate::refresh_menus(cx);
        }
        cx.refresh_windows();
    }

    impl Default for Updates {
        fn default() -> Self {
            Updates {
                saved: Saved::default(),
                phase: Phase::Idle,
                place: Place::Download,
                asked: false,
                dismissed: false,
                updated: None,
                progress: Arc::default(),
                stop: Arc::default(),
                restart: false,
            }
        }
    }

    /// At launch: notices an update that took, picks up one still waiting, checks 10 s in, and
    /// looks again every 10 minutes for whether a check is due.
    pub fn launched(cx: &mut App) {
        let mut saved: Saved = file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut updated = None;
        if just_updated(&saved, OURS) {
            log(format!("updated from {:?} to {OURS}", saved.last_version));
            updated = Some((OURS.to_string(), Instant::now()));
            tidy(&mut saved);
        }
        saved.last_version = Some(OURS.into());
        let waiting = saved.ready.clone().filter(|s| newer(&s.version, OURS) && s.path.exists() && !gave_up(&saved, &s.version));
        if waiting.is_none() && saved.ready.is_some() {
            tidy(&mut saved);
        }
        save(&saved);
        let place = update::place();
        cx.set_global(Updates { saved, place, updated, ..Default::default() });
        if let Some(s) = waiting {
            set_phase(Phase::Ready(s), cx);
        }
        cx.on_app_quit(|cx| {
            install_at_quit(cx);
            async {}
        })
        .detach();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(LAUNCH_DELAY).await;
            cx.update(|cx| {
                if Prefs::get(cx).updates_on() {
                    check(false, cx);
                }
            });
            loop {
                cx.background_executor().timer(Duration::from_secs(10 * 60)).await;
                cx.update(check_if_due);
            }
        })
        .detach();
    }

    fn check_if_due(cx: &mut App) {
        let Some(u) = cx.try_global::<Updates>() else { return };
        let idle = matches!(u.phase, Phase::Idle | Phase::Available { .. });
        if idle && Prefs::get(cx).updates_on() && due(&u.saved, now()) {
            check(false, cx);
        }
    }

    /// Check for Updates… and Check Now: report either way.
    pub fn check_now(cx: &mut App) {
        let u = cx.default_global::<Updates>();
        u.asked = true;
        u.dismissed = false;
        match u.phase {
            Phase::Downloading { .. } | Phase::Checking => cx.refresh_windows(),
            Phase::Ready(_) => restart_to_update(cx),
            _ => check(true, cx),
        }
    }

    fn check(asked: bool, cx: &mut App) {
        {
            let u = cx.default_global::<Updates>();
            if matches!(u.phase, Phase::Checking | Phase::Downloading { .. }) {
                return;
            }
            u.asked |= asked;
        }
        let was = cx.default_global::<Updates>().phase.clone();
        set_phase(Phase::Checking, cx);
        let (tx, rx) = smol::channel::bounded(1);
        std::thread::spawn(move || {
            let trust = Trust::get();
            let feed = net::fetch_feed(&net::feed_url(), OURS, &trust);
            #[cfg(target_os = "macos")]
            let os = update::mac::os_version();
            #[cfg(not(target_os = "macos"))]
            let os: Option<String> = None;
            let _ = tx.send_blocking((feed, os));
        });
        cx.spawn(async move |cx| {
            let Ok((feed, os)) = rx.recv().await else { return };
            cx.update(|cx| checked(feed, os, was, cx));
        })
        .detach();
    }

    fn checked(feed: update::Result<Feed>, os: Option<String>, was: Phase, cx: &mut App) {
        let platform = Platform::current();
        let u = cx.default_global::<Updates>();
        u.saved.last_check = now();
        let asked = u.asked;
        let feed = match feed {
            Ok(f) => {
                u.saved.fails = 0;
                f
            }
            Err(e) => {
                u.saved.fails = u.saved.fails.saturating_add(1);
                save(&u.saved);
                log(format!("check: {e}"));
                done_asking(cx);
                set_phase(if matches!(was, Phase::Ready(_)) { was } else { Phase::Idle }, cx);
                if asked {
                    status(tr!("Couldn't check for updates.").into(), cx);
                }
                return;
            }
        };
        save(&u.saved);
        let fits = platform.is_some_and(|p| feed.runs_on(p, os.as_deref()));
        if !newer(&feed.version, OURS) || !fits {
            done_asking(cx);
            set_phase(Phase::Idle, cx);
            if asked {
                status(tr!("Dostoevsky {version} is the newest version.", version = OURS), cx);
            }
            return;
        }
        if let Phase::Ready(s) = &was {
            if s.version == feed.version {
                done_asking(cx);
                set_phase(was, cx);
                return;
            }
        }
        let u = cx.default_global::<Updates>();
        let installable = matches!(u.place, Place::InPlace(_))
            && platform.and_then(|p| feed.asset(p)).is_some()
            && !gave_up(&u.saved, &feed.version)
            && (Prefs::get(cx).updates_on() || asked);
        if installable {
            download(feed, cx);
        } else {
            done_asking(cx);
            set_phase(Phase::Available { version: feed.version.clone(), page: feed.url.clone() }, cx);
        }
    }

    fn done_asking(cx: &mut App) {
        cx.default_global::<Updates>().asked = false;
    }

    fn download(feed: Feed, cx: &mut App) {
        let Some(platform) = Platform::current() else { return };
        let Some(asset) = feed.asset(platform).cloned() else { return };
        let Some(d) = dir() else { return };
        let u = cx.default_global::<Updates>();
        let Place::InPlace(app) = u.place.clone() else { return };
        let progress = u.progress.clone();
        progress.store(0, Ordering::Relaxed);
        let stop = u.stop.clone();
        let old = u.saved.ready.take();
        save(&u.saved);
        let version = feed.version.clone();
        let notes = feed.notes_url().to_string();
        set_phase(Phase::Downloading { version: version.clone(), size: asset.size }, cx);
        let (tx, rx) = smol::channel::bounded(1);
        std::thread::spawn(move || {
            let r = (|| -> update::Result<PathBuf> {
                if let Some(old) = old.filter(|o| o.version != version) {
                    remove_staged(&old.path);
                }
                let trust = Trust::get();
                let dest = net::file_in(&d, &asset);
                net::download(&asset, &dest, OURS, &trust, &progress, &stop)?;
                if let Err(e) = sign::verify_file(&dest, &asset, &version, platform, &trust.keys) {
                    let _ = std::fs::remove_file(&dest);
                    return Err(e);
                }
                stage(&dest, &app, &version, &trust)
            })();
            let _ = tx.send_blocking(r);
        });
        // Progress shows only when the writer asked; the line redraws while it runs.
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let going = cx.update(|cx| {
                let u = cx.try_global::<Updates>();
                let going = u.is_some_and(|u| matches!(u.phase, Phase::Downloading { .. }));
                if going && u.is_some_and(|u| u.asked) {
                    cx.refresh_windows();
                }
                going
            });
            if !going {
                break;
            }
        })
        .detach();
        let page = feed.url.clone();
        cx.spawn(async move |cx| {
            let Ok(r) = rx.recv().await else { return };
            cx.update(|cx| {
                let u = cx.default_global::<Updates>();
                let asked = u.asked;
                u.asked = false;
                match r {
                    Ok(path) => {
                        let s = Staged { version: feed.version.clone(), path, notes };
                        u.saved.ready = Some(s.clone());
                        u.saved.fails = 0;
                        save(&u.saved);
                        log(format!("{} ready", s.version));
                        set_phase(Phase::Ready(s), cx);
                    }
                    Err(e) => {
                        u.saved.fails = u.saved.fails.saturating_add(1);
                        save(&u.saved);
                        log(format!("download {}: {e}", feed.version));
                        set_phase(Phase::Available { version: feed.version.clone(), page }, cx);
                        if asked {
                            status(tr!("Couldn't download the update.").into(), cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// The Mac's app out of the disk image, beside the installed one; Windows' .msi as it is; the
    /// AppImage beside the running one, executable, once it has said its version.
    #[allow(unused_variables)]
    fn stage(dest: &Path, app: &Path, version: &str, trust: &Trust) -> update::Result<PathBuf> {
        #[cfg(target_os = "macos")]
        return update::mac::stage_dmg(dest, app, version, trust);
        #[cfg(target_os = "linux")]
        return update::linux::stage(dest, app, version);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        return Ok(dest.to_path_buf());
    }

    /// Restart to Update: quits as Quit does (autosave saves; an unsaved new document asks), then
    /// the helper installs and opens the app on the same files.
    pub fn restart_to_update(cx: &mut App) {
        let Some(Phase::Ready(_)) = cx.try_global::<Updates>().map(|u| u.phase.clone()) else { return };
        if !write_reopen(cx) {
            return;
        }
        cx.default_global::<Updates>().restart = true;
        if !crate::quit(cx) {
            // Something asked first: the writer restarts again when it's settled.
            cx.default_global::<Updates>().restart = false;
            if let Some(f) = reopen_file() {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    fn write_reopen(cx: &mut App) -> bool {
        let mut paths = Vec::new();
        for (_, ws) in crate::workspaces(cx) {
            let ws = ws.read(cx);
            match ws.project_root() {
                Some(root) => paths.push(root.to_path_buf()),
                None => paths.extend(ws.model.read(cx).path.clone()),
            }
        }
        paths.dedup();
        let Some(f) = reopen_file() else { return false };
        serde_json::to_vec(&Reopen { paths }).ok().is_some_and(|b| crate::files::write_atomic(&f, &b).is_ok())
    }

    /// The app is going: a waiting update goes to the helper, when the writer chose to quit.
    fn install_at_quit(cx: &mut App) {
        let Some(u) = cx.try_global::<Updates>() else { return };
        let Phase::Ready(s) = u.phase.clone() else { return };
        let restart = u.restart;
        if !restart && !by_choice() {
            log("quitting for the system: the update waits for the next quit");
            return;
        }
        let Place::InPlace(app) = u.place.clone() else { return };
        let (Ok(exe), Some(d)) = (std::env::current_exe(), dir()) else { return };
        let job_log = Some(d.join("updates.log"));
        let Some((program, kind)) = handoff(&exe, &d, &s, app) else { return };
        let job = helper::Job { pid: std::process::id(), kind, relaunch: restart, log: job_log };
        let u = cx.default_global::<Updates>();
        let tries = match &u.saved.tries {
            Some((v, n)) if *v == s.version => n + 1,
            _ => 1,
        };
        u.saved.tries = Some((s.version.clone(), tries));
        save(&u.saved);
        match job.spawn(&program) {
            Ok(()) => log(format!("installing {} (try {tries}){}", s.version, if restart { ", then reopening" } else { "" })),
            Err(e) => log(format!("helper didn't start: {e}")),
        }
    }

    /// Who installs, and what: on the Mac this binary swaps the bundles; on Windows a copy of it
    /// outside the install folder runs the installer; on Linux a copy outside the AppImage's mount
    /// renames the staged AppImage over the running one.
    #[cfg(target_os = "macos")]
    fn handoff(exe: &Path, _dir: &Path, s: &Staged, app: PathBuf) -> Option<(PathBuf, helper::Kind)> {
        Some((exe.to_path_buf(), helper::Kind::Mac { staged: s.path.clone(), app, version: Some(s.version.clone()) }))
    }

    #[cfg(windows)]
    fn handoff(exe: &Path, dir: &Path, s: &Staged, app: PathBuf) -> Option<(PathBuf, helper::Kind)> {
        match update::win::helper_copy(exe, dir) {
            Ok(h) => Some((h, helper::Kind::Windows { msi: s.path.clone(), exe: app })),
            Err(e) => {
                log(format!("helper: {e}"));
                None
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn handoff(exe: &Path, dir: &Path, s: &Staged, appimage: PathBuf) -> Option<(PathBuf, helper::Kind)> {
        match update::linux::helper_copy(exe, dir) {
            Ok(h) => Some((h, helper::Kind::Linux { staged: s.path.clone(), appimage })),
            Err(e) => {
                log(format!("helper: {e}"));
                None
            }
        }
    }

    /// Nothing installs itself here (`Place` is always Download).
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    fn handoff(_exe: &Path, _dir: &Path, _s: &Staged, _app: PathBuf) -> Option<(PathBuf, helper::Kind)> {
        None
    }

    /// The AppImage was moved (Add Dostoevsky to your apps, desktop_entry.rs): updates replace it
    /// at its new path.
    pub fn moved_to(appimage: PathBuf, cx: &mut App) {
        if let Some(u) = cx.try_global::<Updates>() {
            if matches!(u.place, Place::InPlace(_)) {
                cx.global_mut::<Updates>().place = Place::InPlace(appimage);
            }
        }
    }

    /// Move to Applications: copies this app there (replacing an older copy), and the helper opens
    /// it once this one has quit.
    #[cfg(target_os = "macos")]
    fn move_to_applications(cx: &mut App) {
        let Some(Place::MoveToApplications(here)) = cx.try_global::<Updates>().map(|u| u.place.clone()) else { return };
        let target = PathBuf::from("/Applications/Dostoevsky.app");
        let failed = |cx: &mut App| status(tr!("Couldn't move Dostoevsky to Applications.").into(), cx);
        let (tx, rx) = smol::channel::bounded(1);
        std::thread::spawn(move || {
            let r = (|| -> update::Result<helper::Kind> {
                if update::mac::bundle_version(&target).is_some_and(|v| !newer(OURS, &v)) {
                    return Ok(helper::Kind::Open { app: target });
                }
                let staged = update::mac::stage_copy(&here, &target, "move")?;
                Ok(helper::Kind::Mac { staged, app: target, version: None })
            })();
            let _ = tx.send_blocking(r);
        });
        cx.spawn(async move |cx| {
            let Ok(r) = rx.recv().await else { return };
            cx.update(|cx| {
                let kind = match r {
                    Ok(k) => k,
                    Err(e) => {
                        log(format!("move: {e}"));
                        return failed(cx);
                    }
                };
                let Ok(exe) = std::env::current_exe() else { return failed(cx) };
                let job = helper::Job { pid: std::process::id(), kind, relaunch: true, log: dir().map(|d| d.join("updates.log")) };
                if !write_reopen(cx) || job.spawn(&exe).is_err() {
                    return failed(cx);
                }
                // The helper waits for this process; if a prompt holds the quit, it gives up.
                crate::quit(cx);
            });
        })
        .detach();
    }

    fn status(msg: String, cx: &mut App) {
        let all = crate::workspaces(cx);
        let active = cx.active_window();
        if let Some((_, ws)) = all.iter().find(|(h, _)| Some(*h) == active).or(all.first()).cloned() {
            ws.update(cx, |ws, cx| ws.flash_status(msg, cx));
        }
    }

    fn change(cx: &mut App, f: impl FnOnce(&mut Updates)) {
        f(cx.default_global::<Updates>());
        cx.refresh_windows();
    }

    fn link(id: &'static str, label: impl Into<SharedString>, on_click: impl Fn(&mut App) + 'static) -> impl IntoElement {
        let label = label.into();
        div()
            .id(id)
            .role(Role::Link)
            .aria_label(label.clone())
            .cursor_pointer()
            .text_color(c(theme::accent()))
            .hover(|d| d.underline())
            .child(label)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| on_click(cx))
            .test_support()
    }

    fn line_of(text: impl Into<SharedString>, links: Vec<AnyElement>) -> AnyElement {
        div().flex().gap(px(12.)).child(text.into()).children(links).into_any_element()
    }

    fn percent(u: &Updates, size: u64) -> u64 {
        (u.progress.load(Ordering::Relaxed) * 100).checked_div(size).unwrap_or(0).min(100)
    }

    /// The quiet line at the foot of the window, or nothing.
    pub fn line(cx: &App) -> Option<AnyElement> {
        let u = cx.try_global::<Updates>()?;
        // What's new says it in its own card (whats_new.rs).
        if let Some((version, at)) = &u.updated {
            if at.elapsed() < UPDATED_FOR && !crate::whats_new::shown_at_launch(cx) {
                return Some(line_of(tr!("Updated to {version}", version = version), vec![]));
            }
        }
        match &u.phase {
            Phase::Ready(s) => {
                let notes = s.notes.clone();
                Some(line_of(
                    tr!("Dostoevsky {version} is ready", version = s.version),
                    vec![
                        link("update-restart", tr!("Restart to Update"), restart_to_update).into_any_element(),
                        link("update-notes", tr!("What's New"), move |cx| cx.open_url(&notes)).into_any_element(),
                    ],
                ))
            }
            Phase::Checking if u.asked => Some(line_of(tr!("Checking for updates…"), vec![])),
            Phase::Downloading { version, size } if u.asked => {
                Some(line_of(tr!("Downloading Dostoevsky {version}… {percent}%", version = version, percent = percent(u, *size)), vec![]))
            }
            Phase::Available { version, page } if !u.dismissed => {
                let not_now = link("update-not-now", tr!("Not Now"), |cx| change(cx, |u| u.dismissed = true)).into_any_element();
                #[cfg(target_os = "macos")]
                if matches!(u.place, Place::MoveToApplications(_)) {
                    return Some(line_of(
                        tr!("Move Dostoevsky to Applications to keep it up to date"),
                        vec![link("update-move", tr!("Move"), move_to_applications).into_any_element(), not_now],
                    ));
                }
                let page = page.clone();
                Some(line_of(
                    tr!("Dostoevsky {version} is available", version = version),
                    vec![
                        link("update-download", tr!("Download"), move |cx| {
                            cx.open_url(&page);
                            change(cx, |u| u.dismissed = true);
                        })
                        .into_any_element(),
                        not_now,
                    ],
                ))
            }
            _ => None,
        }
    }

    /// Preferences → General: where updating stands, and Check Now.
    pub fn status_control(cx: &App) -> AnyElement {
        let text = cx.try_global::<Updates>().and_then(|u| match &u.phase {
            Phase::Checking => Some(tr!("checking…").to_string()),
            Phase::Downloading { size, .. } => Some(tr!("downloading {percent}%", percent = percent(u, *size))),
            Phase::Ready(s) => Some(tr!("{version} is ready", version = s.version)),
            Phase::Available { version, .. } => Some(tr!("{version} is available", version = version)),
            Phase::Idle if u.saved.last_check > 0 && u.saved.fails == 0 => Some(tr!("up to date").to_string()),
            Phase::Idle => None,
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .children(text.map(|t| div().text_color(c(theme::muted())).child(t)))
            .child(
                crate::sheets::button("update-check-now", tr!("Check Now"), false)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| check_now(cx))
                    .test_support(),
            )
            .into_any_element()
    }

    /// The setting: switched on, it checks at once if a check is due.
    pub fn set_enabled(cx: &mut App, on: bool) {
        crate::sheets::set_prefs(cx, |p| p.auto_update = Some(on));
        if on {
            check_if_due(cx);
        } else {
            let u = cx.default_global::<Updates>();
            if matches!(u.phase, Phase::Downloading { .. }) && !u.asked {
                u.stop.store(true, Ordering::Relaxed);
            }
        }
        cx.refresh_windows();
    }
}

#[cfg(test)]
mod tests {
    use super::{due, gave_up, just_updated, next_check, Saved, EVERY, HOUR};

    #[test]
    fn every_six_hours_and_sooner_after_a_failure() {
        let at = |last_check, fails| Saved { last_check, fails, ..Saved::default() };
        assert_eq!(next_check(1000, 0), 1000 + EVERY);
        assert_eq!(next_check(1000, 1), 1000 + HOUR);
        assert_eq!(next_check(1000, 2), 1000 + 2 * HOUR);
        assert_eq!(next_check(1000, 3), 1000 + 4 * HOUR);
        assert_eq!(next_check(1000, 9), 1000 + EVERY);
        assert!(due(&at(0, 0), 1_000_000));
        assert!(!due(&at(1_000_000, 0), 1_000_000 + EVERY - 1));
        assert!(due(&at(1_000_000, 0), 1_000_000 + EVERY));
        assert!(due(&at(1_000_000, 1), 1_000_000 + HOUR));
        assert!(due(&at(1_000_000, 0), 999_000), "a clock set back");
    }

    #[test]
    fn two_tries_then_its_the_writers() {
        let s = |tries: Option<(&str, u32)>| Saved { tries: tries.map(|(v, n)| (v.to_string(), n)), ..Saved::default() };
        assert!(!gave_up(&s(None), "1.2.0"));
        assert!(!gave_up(&s(Some(("1.2.0", 1))), "1.2.0"));
        assert!(gave_up(&s(Some(("1.2.0", 2))), "1.2.0"));
        assert!(!gave_up(&s(Some(("1.2.0", 2))), "1.2.1"), "a newer version gets its own tries");
    }

    #[test]
    fn notices_an_update_that_took() {
        let s = |v: Option<&str>| Saved { last_version: v.map(Into::into), ..Saved::default() };
        assert!(just_updated(&s(Some("1.1.0")), "1.2.0"));
        assert!(!just_updated(&s(Some("1.2.0")), "1.2.0"));
        assert!(!just_updated(&s(None), "1.2.0"), "a first launch");
        assert!(!just_updated(&s(Some("1.3.0")), "1.2.0"), "an older copy opened");
    }

    #[test]
    fn on_unless_the_writer_said_no() {
        let p = |check_updates, auto_update| crate::prefs::Prefs { check_updates, auto_update, ..Default::default() }.updates_on();
        assert!(p(None, None), "never asked: on");
        assert!(p(Some(true), None));
        assert!(!p(Some(false), None), "said no to the daily check: off");
        assert!(p(Some(false), Some(true)), "then switched it on");
        assert!(!p(None, Some(false)));
    }

    #[test]
    fn old_updates_json_still_reads() {
        let old = r#"{"launches":3,"asked":true,"last_check":1700000000,"skipped":"1.0.1"}"#;
        let s: Saved = serde_json::from_str(old).unwrap();
        assert_eq!(s.last_check, 1_700_000_000);
        assert_eq!(s.ready, None);
    }
}
