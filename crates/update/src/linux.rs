//! Linux: only the AppImage updates itself (dsky-67pw.1), and only where its file can be
//! replaced. The new AppImage is copied beside the running one (a hidden
//! `.Dostoevsky-X.Y.Z.AppImage` in the same folder, so the swap stays on one filesystem), made
//! executable and asked for its version; after the app quits, the helper `rename`s it over the old
//! file in one step. The path stays the same, so a desktop entry pointing at it keeps working, and
//! a running AppImage can be replaced: its process holds the old file open.
//!
//! The helper is a copy of the running binary outside the AppImage's mount (which goes when the
//! app quits); the AppImage carries no libraries, so the copy runs as it is.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{err, Place, Result};

fn writable(p: &Path) -> bool {
    let Ok(c) = CString::new(p.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// The AppImage the app runs from (`$APPIMAGE`, set by its runtime), if this is one.
pub fn appimage() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (p.is_absolute() && p.is_file()).then_some(p)
}

/// An AppImage in a folder the writer can change updates itself; anything else (a build, a
/// distribution's package, an AppImage in a read-only `/opt`) downloads from the release page.
pub fn place() -> Place {
    place_of(appimage())
}

pub fn place_of(appimage: Option<PathBuf>) -> Place {
    match appimage {
        Some(p) if p.parent().is_some_and(writable) && writable(&p) => Place::InPlace(p),
        _ => Place::Download,
    }
}

/// Where a staged copy of version `tag` waits beside `appimage`.
pub fn staged_path(appimage: &Path, tag: &str) -> PathBuf {
    appimage.parent().unwrap_or(Path::new("/")).join(format!(".Dostoevsky-{tag}.AppImage"))
}

/// Copies the verified download beside `appimage`, executable, and checks it runs and says
/// `version` (`dostoevsky --version`).
pub fn stage(download: &Path, appimage: &Path, version: &str) -> Result<PathBuf> {
    let staged = staged_path(appimage, version);
    let r = (|| {
        std::fs::copy(download, &staged)?;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        let says = run_version(&staged)?;
        if !says.split_whitespace().any(|w| w == version) {
            return err(format!("the AppImage says {says:?}, the feed {version}"));
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(staged),
        Err(e) => {
            let _ = std::fs::remove_file(&staged);
            Err(e)
        }
    }
}

/// `program --version`'s first line, given 30 s (an AppImage mounts itself first).
fn run_version(program: &Path) -> Result<String> {
    let mut child = Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let mut out = String::new();
            if let Some(mut s) = child.stdout.take() {
                use std::io::Read;
                let _ = s.read_to_string(&mut out);
            }
            if !status.success() {
                return err(format!("{} --version: {status}", program.display()));
            }
            return Ok(out.lines().next().unwrap_or("").trim().to_string());
        }
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return err(format!("{} --version didn't answer", program.display()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The helper's copy of the running binary, in `dir`.
pub fn helper_copy(exe: &Path, dir: &Path) -> Result<PathBuf> {
    let d = dir.join("helper");
    std::fs::create_dir_all(&d)?;
    let to = d.join("dostoevsky-update");
    let _ = std::fs::remove_file(&to);
    std::fs::copy(exe, &to)?;
    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))?;
    Ok(to)
}

/// Gone, or a zombie nobody has reaped yet.
fn alive(pid: u32) -> bool {
    if unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
        return std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH);
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // `pid (comm) S …`: the state follows the last `)`.
    !stat.rsplit_once(')').is_some_and(|(_, rest)| rest.trim_start().starts_with('Z'))
}

pub fn wait_for_exit(pid: u32, wait: Duration) -> bool {
    let start = Instant::now();
    while alive(pid) {
        if start.elapsed() > wait {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

/// The staged AppImage takes the old one's place in one step.
pub fn swap(staged: &Path, appimage: &Path) -> Result<()> {
    if !staged.is_file() {
        return err(format!("{} is gone", staged.display()));
    }
    std::fs::rename(staged, appimage)?;
    Ok(())
}

/// Opens the AppImage on its own, outliving the helper.
pub fn open(appimage: &Path) -> Result<()> {
    if !appimage.exists() {
        return err(format!("{} is gone", appimage.display()));
    }
    Command::new(appimage)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dostoevsky-linux-update-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_an_appimage_that_can_be_replaced_updates() {
        let d = temp("place");
        let img = d.join("Dostoevsky.AppImage");
        std::fs::write(&img, "x").unwrap();
        assert_eq!(place_of(Some(img.clone())), Place::InPlace(img.clone()));
        assert_eq!(place_of(None), Place::Download, "not an AppImage");
        assert_eq!(staged_path(&img, "1.3.2"), d.join(".Dostoevsky-1.3.2.AppImage"));
    }

    #[test]
    fn staging_checks_the_version_and_the_swap_is_one_rename() {
        let d = temp("stage");
        let img = d.join("Dostoevsky.AppImage");
        std::fs::write(&img, "old").unwrap();
        let download = d.join("Dostoevsky-1.3.2-x86_64.AppImage");
        std::fs::write(&download, "#!/bin/sh\necho Dostoevsky 1.3.2\n").unwrap();
        let staged = stage(&download, &img, "1.3.2").unwrap();
        assert_eq!(std::fs::metadata(&staged).unwrap().permissions().mode() & 0o111, 0o111, "executable");
        assert!(stage(&download, &img, "1.3.3").is_err(), "a file that says another version");
        assert!(!staged_path(&img, "1.3.3").exists(), "and nothing is left of it");
        swap(&staged, &img).unwrap();
        assert!(std::fs::read_to_string(&img).unwrap().contains("1.3.2"));
        assert!(!staged.exists());
        assert!(swap(&staged, &img).is_err(), "nothing staged");
    }

    #[test]
    fn a_process_that_has_quit_is_gone() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        let _ = child.wait();
        assert!(wait_for_exit(pid, Duration::from_secs(5)));
        assert!(alive(std::process::id()));
    }
}
