//! Automatic updates with no UI (TECH-NOTES §14). The app reads `version.json`, downloads this
//! system's file in the background, checks its SHA-256 and Ed25519 signature (and on the Mac
//! Apple's signature from the project's team), stages it, and hands it to a helper (`dostoevsky
//! --apply-update`, [`helper`]) that installs it once the app has quit and opens the new version.
//!
//! - [`feed`]: `version.json`, versions, which file is this system's.
//! - [`sign`]: SHA-256 and the Ed25519 statement the release key signs.
//! - [`net`]: the feed request and resumable downloads.
//! - [`trust`]: the release key and the Mac team the app accepts.
//! - [`mac`] / [`win`] / [`linux`]: where the app is installed, staging and installing.
//! - [`helper`]: the job the app hands over, and running it.

pub mod feed;
pub mod helper;
pub mod net;
pub mod sign;
pub mod trust;

#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(windows)]
pub mod win;
// Built for tests on any Unix: it needs nothing of Linux's but /proc, which it can do without.
#[cfg(any(target_os = "linux", all(unix, test)))]
pub mod linux;

pub use feed::{newer, Asset, Feed, Platform};

use std::fmt;
use std::path::PathBuf;

/// What went wrong, in words for the log; the app shows its own sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}

/// Where the running app is, and whether it can update itself there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Installed where it can be replaced: the Mac's .app bundle, Windows' installed .exe, an
    /// AppImage in a folder the writer can change.
    InPlace(PathBuf),
    /// The Mac app runs from a disk image or a translocated copy (opened from Downloads without
    /// being moved): it updates once it's in Applications.
    MoveToApplications(PathBuf),
    /// Not ours to replace (no write access, a copy the installer didn't put there, a dev build):
    /// the writer downloads new versions from the release page.
    Download,
}

/// The running app's place.
pub fn place() -> Place {
    // The AppImage's file, not the binary inside its mount.
    #[cfg(target_os = "linux")]
    return linux::place();
    #[allow(unreachable_code)]
    let Ok(exe) = std::env::current_exe() else { return Place::Download };
    #[cfg(target_os = "macos")]
    return mac::place(&exe);
    #[cfg(windows)]
    return win::place(&exe);
    #[allow(unreachable_code)]
    {
        let _ = exe;
        Place::Download
    }
}
