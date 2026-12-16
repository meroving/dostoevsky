//! The helper: the app hands it a [`Job`] as it quits (`dostoevsky --apply-update …`), and it
//! waits for the app's process to end, installs, and opens the app again if asked. It runs before
//! anything else in `main` (no window, no Dock icon, no single-instance pipe) and logs to the job's
//! log file, since nobody sees its output.
//!
//! On the Mac the helper is the running app's own binary: the code that checked the update is the
//! code that installs it, and its file stays open while its bundle is swapped away. On Windows it's a
//! copy outside the install folder, since the installer replaces the installed .exe; on Linux a copy
//! outside the AppImage's mount, which goes when the app quits.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const FLAG: &str = "--apply-update";

/// How long the helper waits for the app to quit.
const WAIT: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Swap the staged bundle with the installed one; the staged one must say `version`.
    Mac { staged: PathBuf, app: PathBuf, version: Option<String> },
    /// Run the verified installer; `exe` is the installed app to open afterwards.
    Windows { msi: PathBuf, exe: PathBuf },
    /// Rename the staged AppImage over the running one's file (checked when it was staged).
    Linux { staged: PathBuf, appimage: PathBuf },
    /// Only open `app` once this one is gone (after moving to Applications with nothing to swap).
    Open { app: PathBuf },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub pid: u32,
    pub kind: Kind,
    /// Open the app afterwards (Restart to Update); not when it was quitting anyway.
    pub relaunch: bool,
    pub log: Option<PathBuf>,
}

impl Job {
    pub fn to_args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = vec![FLAG.into(), "--pid".into(), self.pid.to_string().into()];
        let mut path = |k: &str, p: &Path| {
            a.push(k.into());
            a.push(p.as_os_str().to_owned());
        };
        match &self.kind {
            Kind::Mac { staged, app, version } => {
                path("--staged", staged);
                path("--app", app);
                if let Some(v) = version {
                    a.push("--version".into());
                    a.push(v.into());
                }
            }
            Kind::Windows { msi, exe } => {
                path("--msi", msi);
                path("--exe", exe);
            }
            Kind::Linux { staged, appimage } => {
                path("--staged", staged);
                path("--appimage", appimage);
            }
            Kind::Open { app } => path("--open", app),
        }
        if let Some(l) = &self.log {
            a.push("--log".into());
            a.push(l.as_os_str().to_owned());
        }
        if self.relaunch {
            a.push("--relaunch".into());
        }
        a
    }

    /// The arguments after the program's name, if they're a helper's.
    pub fn parse(args: &[OsString]) -> Option<Job> {
        if args.first()? != FLAG {
            return None;
        }
        let mut pid = None;
        let (mut staged, mut app, mut version, mut msi, mut exe, mut open, mut log) = (None, None, None, None, None, None, None);
        let mut appimage = None;
        let mut relaunch = false;
        let mut it = args[1..].iter();
        while let Some(k) = it.next() {
            let k = k.to_str()?;
            if k == "--relaunch" {
                relaunch = true;
                continue;
            }
            let v = it.next()?;
            match k {
                "--pid" => pid = v.to_str()?.parse().ok(),
                "--staged" => staged = Some(PathBuf::from(v)),
                "--app" => app = Some(PathBuf::from(v)),
                "--version" => version = Some(v.to_str()?.to_string()),
                "--msi" => msi = Some(PathBuf::from(v)),
                "--exe" => exe = Some(PathBuf::from(v)),
                "--open" => open = Some(PathBuf::from(v)),
                "--appimage" => appimage = Some(PathBuf::from(v)),
                "--log" => log = Some(PathBuf::from(v)),
                _ => return None,
            }
        }
        let kind = match (staged, app, msi, exe, open, appimage) {
            (Some(staged), Some(app), None, None, None, None) => Kind::Mac { staged, app, version },
            (None, None, Some(msi), Some(exe), None, None) => Kind::Windows { msi, exe },
            (Some(staged), None, None, None, None, Some(appimage)) if version.is_none() => Kind::Linux { staged, appimage },
            (None, None, None, None, Some(app), None) => Kind::Open { app },
            _ => return None,
        };
        Some(Job { pid: pid?, kind, relaunch, log })
    }

    /// Starts the helper `program` on this job, on its own: it outlives the app.
    pub fn spawn(&self, program: &Path) -> std::io::Result<()> {
        let mut cmd = Command::new(program);
        cmd.args(self.to_args()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }
        cmd.spawn().map(|_| ())
    }
}

/// `Some(exit code)` when this process is a helper: `main` returns it before anything else runs.
pub fn main_if_helper() -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.first().is_none_or(|a| a != FLAG) {
        return None;
    }
    Some(match Job::parse(&args) {
        Some(job) => run(&job),
        None => 2,
    })
}

struct Log(Option<std::fs::File>);

impl Log {
    fn line(&mut self, s: impl AsRef<str>) {
        if let Some(f) = &mut self.0 {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "{t} {}", s.as_ref());
        }
    }
}

pub fn run(job: &Job) -> i32 {
    let mut log = Log(job.log.as_ref().and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()));
    log.line(format!("helper: {:?}", job.kind));
    if !wait_for_exit(job.pid, WAIT) {
        log.line(format!("the app (pid {}) didn't quit; nothing installed", job.pid));
        return 1;
    }
    let code = install(job, &mut log);
    log.line(format!("done: {code}"));
    code
}

fn wait_for_exit(pid: u32, wait: Duration) -> bool {
    #[cfg(target_os = "macos")]
    return crate::mac::wait_for_exit(pid, wait);
    #[cfg(windows)]
    return crate::win::wait_for_exit(pid, wait);
    #[cfg(target_os = "linux")]
    return crate::linux::wait_for_exit(pid, wait);
    #[allow(unreachable_code)]
    {
        let _ = (pid, wait);
        true
    }
}

#[allow(unused_variables)]
fn install(job: &Job, log: &mut Log) -> i32 {
    match &job.kind {
        #[cfg(target_os = "macos")]
        Kind::Mac { staged, app, version } => {
            use crate::mac;
            if let Err(e) = mac::swap(staged, app) {
                log.line(format!("swap: {e}"));
                if job.relaunch {
                    mac::open(app);
                }
                return 1;
            }
            // `staged` now holds the old app.
            let now = mac::bundle_version(app);
            if version.is_some() && now != *version {
                log.line(format!("installed app says {now:?}, expected {version:?}: swapping back"));
                if let Err(e) = mac::swap(staged, app) {
                    log.line(format!("swap back: {e}"));
                }
                if job.relaunch {
                    mac::open(app);
                }
                return 1;
            }
            mac::register(app);
            if job.relaunch {
                mac::open(app);
            }
            if let Err(e) = std::fs::remove_dir_all(staged) {
                log.line(format!("removing the old app: {e}"));
            }
            0
        }
        #[cfg(target_os = "macos")]
        Kind::Open { app } => {
            crate::mac::register(app);
            crate::mac::open(app);
            0
        }
        #[cfg(windows)]
        Kind::Windows { msi, exe } => {
            let msi_log = msi.with_extension("log");
            let code = match crate::win::msiexec(msi, !job.relaunch, &msi_log) {
                Ok(c) => c,
                Err(e) => {
                    log.line(format!("msiexec: {e}"));
                    -1
                }
            };
            log.line(format!("msiexec: exit {code}"));
            if job.relaunch {
                if let Err(e) = crate::win::open(exe) {
                    log.line(format!("relaunch: {e}"));
                }
            }
            if crate::win::installed(code) {
                0
            } else {
                1
            }
        }
        #[cfg(windows)]
        Kind::Open { app } => {
            let _ = crate::win::open(app);
            0
        }
        #[cfg(target_os = "linux")]
        Kind::Linux { staged, appimage } => {
            use crate::linux;
            let code = match linux::swap(staged, appimage) {
                Ok(()) => 0,
                Err(e) => {
                    log.line(format!("swap: {e}"));
                    1
                }
            };
            if job.relaunch {
                if let Err(e) = linux::open(appimage) {
                    log.line(format!("relaunch: {e}"));
                }
            }
            code
        }
        #[allow(unreachable_patterns)]
        other => {
            log.line(format!("not on this system: {other:?}"));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(job: Job) {
        let args = job.to_args();
        assert_eq!(Job::parse(&args), Some(job));
    }

    #[test]
    fn jobs_go_through_arguments() {
        round_trip(Job {
            pid: 42,
            kind: Kind::Mac { staged: "/Applications/.Dostoevsky-1.2.0.app".into(), app: "/Applications/Dostoevsky.app".into(), version: Some("1.2.0".into()) },
            relaunch: true,
            log: Some("/tmp/u log.txt".into()),
        });
        round_trip(Job {
            pid: 7,
            kind: Kind::Windows { msi: r"C:\Users\a b\AppData\Local\Dostoevsky\Updates\D.msi".into(), exe: r"C:\x\dostoevsky.exe".into() },
            relaunch: false,
            log: None,
        });
        round_trip(Job { pid: 1, kind: Kind::Open { app: "/Applications/Dostoevsky.app".into() }, relaunch: true, log: None });
        round_trip(Job {
            pid: 9,
            kind: Kind::Linux { staged: "/home/a/Applications/.Dostoevsky-1.3.2.AppImage".into(), appimage: "/home/a/Applications/Dostoevsky.AppImage".into() },
            relaunch: true,
            log: Some("/home/a/.cache/dostoevsky/Updates/updates.log".into()),
        });
    }

    #[test]
    fn anything_else_isnt_a_job() {
        let os = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(Job::parse(&os(&["notes.md"])), None);
        assert_eq!(Job::parse(&os(&[FLAG, "--pid", "1"])), None, "nothing to do");
        assert_eq!(Job::parse(&os(&[FLAG, "--pid", "1", "--open", "/a", "--msi", "/b"])), None, "two things at once");
        assert_eq!(Job::parse(&os(&[FLAG, "--pid", "x", "--open", "/a"])), None);
        assert_eq!(Job::parse(&os(&[FLAG, "--open", "/a", "--what", "1"])), None);
    }
}
