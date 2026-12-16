//! What the release key signs: not the file itself but a short statement naming the version,
//! the system, the file's SHA-256 and its size. A signed file can't be offered as another version
//! (no replaying an old release as a new one), and checking it doesn't need the whole file in memory.

use std::io::Read;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::{err, Asset, Platform, Result};

const DOMAIN: &str = "dostoevsky-update-v1";

pub fn statement(version: &str, platform: Platform, sha256: &str, size: u64) -> String {
    format!("{DOMAIN}\n{version}\n{}\n{}\n{size}\n", platform.key(), sha256.to_ascii_lowercase())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// `ed25519:<hex>` over the statement.
pub fn sign(secret: &[u8; 32], version: &str, platform: Platform, sha256: &str, size: u64) -> String {
    let key = SigningKey::from_bytes(secret);
    let sig = key.sign(statement(version, platform, sha256, size).as_bytes());
    format!("ed25519:{}", hex::encode(sig.to_bytes()))
}

pub fn public_key(secret: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}

pub fn parse_key(hex_key: &str) -> Option<[u8; 32]> {
    hex::decode(hex_key.trim()).ok()?.try_into().ok()
}

/// Some signature on the asset is one of `keys`' over this version and system.
pub fn verify_statement(asset: &Asset, version: &str, platform: Platform, keys: &[[u8; 32]]) -> Result<()> {
    let msg = statement(version, platform, &asset.sha256, asset.size);
    let sigs: Vec<Signature> = asset
        .sig
        .iter()
        .filter_map(|s| s.strip_prefix("ed25519:"))
        .filter_map(|h| hex::decode(h).ok())
        .filter_map(|b| <[u8; 64]>::try_from(b).ok())
        .map(|b| Signature::from_bytes(&b))
        .collect();
    let ok = keys
        .iter()
        .filter_map(|k| VerifyingKey::from_bytes(k).ok())
        .any(|k| sigs.iter().any(|s| k.verify(msg.as_bytes(), s).is_ok()));
    if ok {
        Ok(())
    } else {
        err("no valid signature from a release key")
    }
}

/// The downloaded file is the one the feed describes, and the feed's description is signed.
pub fn verify_file(path: &Path, asset: &Asset, version: &str, platform: Platform, keys: &[[u8; 32]]) -> Result<()> {
    verify_statement(asset, version, platform, keys)?;
    let size = std::fs::metadata(path)?.len();
    if size != asset.size {
        return err(format!("size {size}, the feed says {}", asset.size));
    }
    let sum = sha256_file(path)?;
    if !sum.eq_ignore_ascii_case(&asset.sha256) {
        return err("SHA-256 doesn't match the feed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: [u8; 32] = [7; 32];

    fn asset(bytes: &[u8], version: &str) -> Asset {
        let sha = hex::encode(Sha256::digest(bytes));
        Asset {
            url: "https://example.org/f".into(),
            size: bytes.len() as u64,
            sig: vec![sign(&SECRET, version, Platform::Mac, &sha, bytes.len() as u64)],
            sha256: sha,
            min_os: None,
        }
    }

    fn file(bytes: &[u8]) -> (std::path::PathBuf, impl Drop) {
        struct Gone(std::path::PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("update-sign-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&p, bytes).unwrap();
        (p.clone(), Gone(p))
    }

    #[test]
    fn a_signed_file_verifies() {
        let keys = [public_key(&SECRET)];
        let a = asset(b"the release", "1.2.0");
        let (p, _g) = file(b"the release");
        assert_eq!(verify_file(&p, &a, "1.2.0", Platform::Mac, &keys), Ok(()));
    }

    #[test]
    fn anything_else_doesnt() {
        let keys = [public_key(&SECRET)];
        let a = asset(b"the release", "1.2.0");
        let (p, _g) = file(b"the release");
        assert!(verify_file(&p, &a, "1.3.0", Platform::Mac, &keys).is_err(), "offered as another version");
        assert!(verify_file(&p, &a, "1.2.0", Platform::Windows, &keys).is_err(), "offered to another system");
        assert!(verify_file(&p, &a, "1.2.0", Platform::LinuxAarch64, &keys).is_err(), "or another AppImage's architecture");
        assert!(verify_file(&p, &a, "1.2.0", Platform::Mac, &[public_key(&[8; 32])]).is_err(), "another key");
        let (q, _h) = file(b"the relEase");
        assert!(verify_file(&q, &a, "1.2.0", Platform::Mac, &keys).is_err(), "other bytes");
        let mut b = a.clone();
        b.sha256 = hex::encode(Sha256::digest(b"the relEase"));
        assert!(verify_file(&q, &b, "1.2.0", Platform::Mac, &keys).is_err(), "a feed that changed the sum");
        let mut c = a.clone();
        c.sig = vec!["ed25519:zz".into(), "rsa:00".into()];
        assert!(verify_file(&p, &c, "1.2.0", Platform::Mac, &keys).is_err(), "garbage signatures");
    }

    #[test]
    fn any_of_several_keys_and_signatures() {
        let mut a = asset(b"x", "2.0.0");
        a.sig.insert(0, "ed25519:00".into());
        assert_eq!(verify_statement(&a, "2.0.0", Platform::Mac, &[public_key(&[9; 32]), public_key(&SECRET)]), Ok(()));
    }

    #[test]
    fn keys_read_from_hex() {
        let k = public_key(&SECRET);
        assert_eq!(parse_key(&hex::encode(k)), Some(k));
        assert_eq!(parse_key("abc"), None);
    }
}
