//! `version.json`, written by the site's build from the newest `vX.Y.Z` release
//! (`internal/scripts/build_site.sh`). Version 1 had `version`, `url`, `dmg` and `min_macos`, which
//! 1.0.x reads and which stay; version 2 adds one signed file per system.

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    /// The AppImages, one per architecture (dsky-67pw.1).
    LinuxX86_64,
    LinuxAarch64,
}

impl Platform {
    /// The system this build runs on, if it has updates.
    pub fn current() -> Option<Platform> {
        if cfg!(target_os = "macos") {
            Some(Platform::Mac)
        } else if cfg!(windows) {
            Some(Platform::Windows)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Platform::LinuxX86_64)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Some(Platform::LinuxAarch64)
        } else {
            None
        }
    }

    /// Its key in the feed, and in the signed statement.
    pub fn key(self) -> &'static str {
        match self {
            Platform::Mac => "mac",
            Platform::Windows => "windows",
            Platform::LinuxX86_64 => "linux-x86_64",
            Platform::LinuxAarch64 => "linux-aarch64",
        }
    }

    pub fn from_key(s: &str) -> Option<Platform> {
        match s {
            "mac" => Some(Platform::Mac),
            "windows" => Some(Platform::Windows),
            "linux-x86_64" => Some(Platform::LinuxX86_64),
            "linux-aarch64" => Some(Platform::LinuxAarch64),
            _ => None,
        }
    }
}

/// One system's file in a release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    /// `ed25519:<hex>`, one per key that signed it (more than one while a key is being replaced).
    #[serde(deserialize_with = "one_or_many")]
    pub sig: Vec<String>,
    /// The oldest system it runs on (`13.0`; Windows' `10.0.17763`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_os: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Feed {
    pub version: String,
    /// The release page.
    pub url: String,
    /// Version 1's: read by 1.0.x.
    #[serde(default)]
    pub min_macos: Option<String>,
    /// What's new; the release page when there's no page of its own.
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub mac: Option<Asset>,
    #[serde(default)]
    pub windows: Option<Asset>,
    #[serde(default, rename = "linux-x86_64")]
    pub linux_x86_64: Option<Asset>,
    #[serde(default, rename = "linux-aarch64")]
    pub linux_aarch64: Option<Asset>,
}

impl Feed {
    pub fn parse(json: &str) -> Option<Feed> {
        serde_json::from_str(json).ok()
    }

    pub fn asset(&self, p: Platform) -> Option<&Asset> {
        match p {
            Platform::Mac => self.mac.as_ref(),
            Platform::Windows => self.windows.as_ref(),
            Platform::LinuxX86_64 => self.linux_x86_64.as_ref(),
            Platform::LinuxAarch64 => self.linux_aarch64.as_ref(),
        }
    }

    pub fn notes_url(&self) -> &str {
        self.notes.as_deref().filter(|s| !s.is_empty()).unwrap_or(&self.url)
    }

    /// Whether this release runs on a system of version `os` (unknown: yes).
    pub fn runs_on(&self, p: Platform, os: Option<&str>) -> bool {
        let min = self.asset(p).and_then(|a| a.min_os.as_deref()).or(match p {
            Platform::Mac => self.min_macos.as_deref(),
            _ => None,
        });
        match (min, os) {
            (Some(min), Some(os)) => !newer(min, os),
            _ => true,
        }
    }
}

fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::One(s) => vec![s],
        OneOrMany::Many(v) => v,
    })
}

/// `1.2.10` → [1, 2, 10]; anything after a `-` or `+` is dropped, a part that isn't a number is 0.
fn parts(v: &str) -> Vec<u64> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next().unwrap_or("");
    let mut p: Vec<u64> = core.split('.').map(|s| s.trim().parse().unwrap_or(0)).collect();
    while p.len() > 1 && p.last() == Some(&0) {
        p.pop();
    }
    p
}

/// Whether `theirs` is a later version than `ours`.
pub fn newer(theirs: &str, ours: &str) -> bool {
    parts(theirs) > parts(ours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("1.0.1", "1.0.0"));
        assert!(newer("1.10.0", "1.9.3"));
        assert!(newer("v2", "1.99.99"));
        assert!(!newer("1.0", "1.0.0"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("0.9.9", "1.0.0"));
        assert!(!newer("1.0.0-beta", "1.0.0"));
        assert!(!newer("garbage", "1.0.0"));
    }

    #[test]
    fn version_one_still_reads() {
        let json = r#"{"version":"1.0.1","url":"https://github.com/meroving/dostoevsky/releases/tag/v1.0.1","dmg":"https://github.com/meroving/dostoevsky/releases/download/v1.0.1/Dostoevsky-1.0.1.dmg","min_macos":"13.0"}"#;
        let f = Feed::parse(json).unwrap();
        assert_eq!(f.version, "1.0.1");
        assert_eq!(f.asset(Platform::Mac), None, "nothing to install: the release page");
        assert!(f.runs_on(Platform::Mac, Some("14.1")));
        assert!(!f.runs_on(Platform::Mac, Some("12.7")));
        assert_eq!(f.notes_url(), f.url);
    }

    #[test]
    fn version_two_has_a_file_per_system() {
        let json = r#"{"version":"1.2.0","url":"https://example.org/r","min_macos":"13.0","notes":"https://example.org/n",
          "mac":{"url":"https://example.org/a.dmg","size":10,"sha256":"ab","sig":"ed25519:00","min_os":"14.0"},
          "windows":{"url":"https://example.org/a.msi","size":11,"sha256":"cd","sig":["ed25519:01","ed25519:02"]}}"#;
        let f = Feed::parse(json).unwrap();
        assert_eq!(f.asset(Platform::Mac).unwrap().sig, vec!["ed25519:00"]);
        assert_eq!(f.asset(Platform::Windows).unwrap().sig.len(), 2);
        assert!(!f.runs_on(Platform::Mac, Some("13.6")), "the file's own minimum wins over min_macos");
        assert!(f.runs_on(Platform::Windows, Some("10.0.19045")));
        assert!(f.runs_on(Platform::Mac, None), "an unknown system doesn't hide it");
        assert_eq!(f.notes_url(), "https://example.org/n");
        assert_eq!(f.asset(Platform::LinuxX86_64), None, "no AppImage in this one");
    }

    #[test]
    fn each_appimage_has_its_architecture() {
        let json = r#"{"version":"1.3.1","url":"https://example.org/r",
          "linux-x86_64":{"url":"https://example.org/D-x86_64.AppImage","size":10,"sha256":"ab","sig":"ed25519:00"},
          "linux-aarch64":{"url":"https://example.org/D-aarch64.AppImage","size":11,"sha256":"cd","sig":"ed25519:01"}}"#;
        let f = Feed::parse(json).unwrap();
        assert!(f.asset(Platform::LinuxX86_64).unwrap().url.ends_with("x86_64.AppImage"));
        assert!(f.asset(Platform::LinuxAarch64).unwrap().url.ends_with("aarch64.AppImage"));
        assert!(f.runs_on(Platform::LinuxAarch64, None));
        for p in [Platform::Mac, Platform::Windows, Platform::LinuxX86_64, Platform::LinuxAarch64] {
            assert_eq!(Platform::from_key(p.key()), Some(p));
        }
    }
}
