//! One system's entry in `version.json`, signed with the release key (`internal/scripts/build_site.sh`
//! runs it on the release's own files):
//!
//!     cargo run -q -p update --example sign -- <version> <mac|windows|linux-x86_64|linux-aarch64> <file> <url> [min_os]
//!
//! prints `{"url":…,"size":…,"sha256":…,"sig":["ed25519:…"],"min_os":…}`; `sign --public` prints
//! the key's public half. The key comes from
//! `DOSTOEVSKY_UPDATE_SECRET` (hex) or the login Keychain (`examples/keygen.rs`), and must be one
//! of the app's release keys, so a file signed with the wrong key can't reach the feed
//! (`DOSTOEVSKY_UPDATE_ANY_KEY=1` with `DOSTOEVSKY_UPDATE_SECRET` signs with a test key).

use std::path::Path;
use std::process::Command;

use update::{sign, trust::Trust, Asset, Platform};

fn secret() -> [u8; 32] {
    let hex_key = std::env::var("DOSTOEVSKY_UPDATE_SECRET").ok().unwrap_or_else(|| {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", "dostoevsky-update-signing", "-w"])
            .output()
            .expect("security");
        if !out.status.success() {
            eprintln!("no release key: set DOSTOEVSKY_UPDATE_SECRET or run the keygen example");
            std::process::exit(1);
        }
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    });
    sign::parse_key(&hex_key).unwrap_or_else(|| {
        eprintln!("the release key isn't 64 hex digits");
        std::process::exit(1);
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `sign --public`: the key's public half (a test key's, for DOSTOEVSKY_UPDATE_KEY).
    if args == ["--public"] {
        println!("{}", hex::encode(sign::public_key(&secret())));
        return;
    }
    let [version, platform, file, url, rest @ ..] = &args[..] else {
        eprintln!("usage: sign <version> <mac|windows|linux-x86_64|linux-aarch64> <file> <url> [min_os]");
        std::process::exit(2);
    };
    let platform = Platform::from_key(platform).unwrap_or_else(|| {
        eprintln!("the system is mac, windows, linux-x86_64 or linux-aarch64");
        std::process::exit(2);
    });
    let secret = secret();
    let public = sign::public_key(&secret);
    let test_key = std::env::var("DOSTOEVSKY_UPDATE_SECRET").is_ok() && std::env::var_os("DOSTOEVSKY_UPDATE_ANY_KEY").is_some();
    if !test_key && !Trust::release().keys.contains(&public) {
        eprintln!("this key isn't one the app accepts (crates/update/src/trust.rs)");
        std::process::exit(1);
    }
    let path = Path::new(file);
    let sha256 = sign::sha256_file(path).expect("read the file");
    let size = std::fs::metadata(path).expect("the file").len();
    let asset = Asset {
        url: url.clone(),
        size,
        sig: vec![sign::sign(&secret, version, platform, &sha256, size)],
        sha256,
        min_os: rest.first().cloned().filter(|s| !s.is_empty()),
    };
    sign::verify_file(path, &asset, version, platform, &[public]).expect("the signature just made checks out");
    println!("{}", serde_json::to_string(&asset).expect("json"));
}
