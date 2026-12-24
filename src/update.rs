//! Updates the program in place.
//!
//! The feed is a small text file:
//!
//! ```text
//! version=1.0.1
//! size=8000000
//! sha256=<64 hex digits>
//! url=https://.../Hummingbird.exe
//! signature=<128 hex digits>
//! ```
//!
//! The ed25519 signature covers version, size and hash (see [`signed_message`]).
//! The address needs no signature: a file from anywhere must match the hash.

use crate::wide;
use ed25519_compact::{PublicKey, Signature};
use std::ffi::{c_void, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

/// The newest release of the repository; tests give another address.
const FEED_URL: &str = match option_env!("HUMMINGBIRD_FEED_URL") {
    Some(url) => url,
    None => "https://github.com/adamwang99/hummingbird/releases/latest/download/update.txt",
};
/// Given at build time. Without it updating is off.
const PUBLIC_KEY: Option<&str> = option_env!("HUMMINGBIRD_PUBLIC_KEY");

const MAX_FEED: usize = 16 * 1024;
const MAX_EXE: usize = 64 * 1024 * 1024;

pub fn is_available() -> bool {
    PUBLIC_KEY.is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub size: usize,
    pub sha256: [u8; 32],
    pub url: String,
}

/// The exact bytes that are signed.
pub fn signed_message(version: &str, size: usize, sha256: &[u8; 32]) -> String {
    format!("hummingbird-update\n{version}\n{size}\n{}\n", to_hex(sha256))
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != N * 2 {
        return None;
    }
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(digits.chunks_exact(2)) {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        *byte = (high * 16 + low) as u8;
    }
    Some(out)
}

fn version_number(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut out = [0; 3];
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Reads the feed. `Ok(None)` means there is nothing newer than `current`.
pub fn check_feed(feed: &str, key: &[u8; 32], current: &str) -> Result<Option<Release>, String> {
    let field = |name: &str| {
        feed.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim())
            .ok_or(format!("the feed has no {name}"))
    };
    let version = field("version")?;
    let size: usize = field("size")?.parse().map_err(|_| "bad size")?;
    let sha256 = from_hex(field("sha256")?).ok_or("bad sha256")?;
    let signature = from_hex(field("signature")?).ok_or("bad signature text")?;
    PublicKey::new(*key)
        .verify(
            signed_message(version, size, &sha256),
            &Signature::new(signature),
        )
        .map_err(|_| "the signature is wrong")?;
    if size == 0 || size > MAX_EXE {
        return Err("bad size".into());
    }
    let new = version_number(version).ok_or("bad version")?;
    let old = version_number(current).ok_or("bad current version")?;
    if new <= old {
        return Ok(None);
    }
    Ok(Some(Release {
        version: version.to_string(),
        size,
        sha256,
        url: field("url")?.to_string(),
    }))
}

pub fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
    let mut out = [0; 32];
    // SAFETY: the lengths match the buffers; the input is only read.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            out.as_mut_ptr(),
            32,
        )
    };
    if status == 0 {
        Ok(out)
    } else {
        Err(format!("BCryptHash failed with {status:#x}"))
    }
}

fn beside(exe: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(exe);
    name.push(ending);
    name.into()
}

/// A checked download that waits for the program to close.
#[derive(Clone, Debug)]
pub struct Ready {
    pub version: String,
    sha256: [u8; 32],
    file: PathBuf,
}

/// Looks for a newer version and downloads it beside the exe.
pub fn check_and_download() -> Result<Option<Ready>, String> {
    let Some(key) = PUBLIC_KEY else {
        return Ok(None);
    };
    let key = from_hex(key).ok_or("bad public key in this build")?;
    let feed = http_get(FEED_URL, MAX_FEED)?;
    let feed = String::from_utf8(feed).map_err(|_| "the feed is not text")?;
    let Some(release) = check_feed(&feed, &key, crate::VERSION)? else {
        return Ok(None);
    };
    let data = http_get(&release.url, release.size)?;
    if data.len() != release.size || sha256(&data)? != release.sha256 {
        return Err("the downloaded file does not match the feed".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = beside(&exe, ".new");
    fs::write(&file, &data).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(Some(Ready {
        version: release.version,
        sha256: release.sha256,
        file,
    }))
}

impl Ready {
    /// Puts the new exe in place of the running one. The old one stays beside it
    /// until the next start.
    pub fn install(&self) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        self.install_over(&exe)
    }

    fn install_over(&self, exe: &Path) -> Result<(), String> {
        let data = fs::read(&self.file).map_err(|e| e.to_string())?;
        if sha256(&data)? != self.sha256 {
            self.discard();
            return Err("the waiting update was changed".into());
        }
        let old = beside(exe, ".old");
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).map_err(|e| e.to_string())?;
        if let Err(e) = fs::rename(&self.file, exe) {
            // Never leave the owner without a program.
            let _ = fs::rename(&old, exe);
            return Err(e.to_string());
        }
        Ok(())
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(&self.file);
    }
}

/// Removes what an earlier run left beside the exe.
pub fn clean_up() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = fs::remove_file(beside(&exe, ".new"));
    let old = beside(&exe, ".old");
    if old.exists() {
        // After "Restart now" the old program may still be closing.
        std::thread::spawn(move || {
            for _ in 0..40 {
                if fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
    }
}

/// Closes a WinHTTP handle when it goes out of scope.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void, what: &str) -> Result<Self, String> {
        if handle.is_null() {
            Err(format!("{what}: {}", std::io::Error::last_os_error()))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

struct Address<'a> {
    secure: bool,
    host: &'a str,
    port: u16,
    path: &'a str,
}

/// Accepts https, and plain http only on this computer (for tests).
fn parse_url(url: &str) -> Result<Address<'_>, String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("the address must start with https://".into());
    };
    let (place, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match place.split_once(':') {
        Some((host, port)) => (host, port.parse().map_err(|_| "bad port")?),
        None => (place, if secure { 443 } else { 80 }),
    };
    if host.is_empty() || (!secure && host != "127.0.0.1") {
        return Err("the address must start with https://".into());
    }
    Ok(Address {
        secure,
        host,
        port,
        path: if path.is_empty() { "/" } else { path },
    })
}

/// Downloads `url`. Fails when there is more than `limit` bytes.
fn http_get(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let address = parse_url(url)?;
    let agent = wide(&format!("Hummingbird/{}", crate::VERSION));
    let (host, path, get) = (wide(address.host), wide(address.path), wide("GET"));
    let check = |ok: i32, what: &str| {
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("{what}: {}", std::io::Error::last_os_error()))
        }
    };
    // SAFETY: all strings are zero-terminated and outlive the calls; the handles
    // close in reverse order of creation.
    unsafe {
        let session = Handle::new(
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            "WinHttpOpen",
        )?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let connection = Handle::new(
            WinHttpConnect(session.0, host.as_ptr(), address.port, 0),
            "WinHttpConnect",
        )?;
        let request = Handle::new(
            WinHttpOpenRequest(
                connection.0,
                get.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_REFRESH | if address.secure { WINHTTP_FLAG_SECURE } else { 0 },
            ),
            "WinHttpOpenRequest",
        )?;
        check(
            WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0),
            "cannot reach the update server",
        )?;
        check(
            WinHttpReceiveResponse(request.0, null_mut()),
            "no answer from the update server",
        )?;
        let mut status = 0u32;
        let mut size = 4u32;
        check(
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            ),
            "WinHttpQueryHeaders",
        )?;
        if status != 200 {
            return Err(format!("the update server answered {status}"));
        }
        let mut data = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            check(
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut read,
                ),
                "the download broke off",
            )?;
            if read == 0 {
                return Ok(data);
            }
            data.extend_from_slice(&buffer[..read as usize]);
            if data.len() > limit {
                return Err("the download is larger than it should be".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_compact::{KeyPair, Seed};

    fn feed(pair: &KeyPair, version: &str, signed_version: &str) -> String {
        let hash = [7; 32];
        let signature = pair.sk.sign(signed_message(signed_version, 100, &hash), None);
        format!(
            "version={version}\nsize=100\nsha256={}\nurl=https://example.com/a.exe\nsignature={}\n",
            to_hex(&hash),
            to_hex(signature.as_ref())
        )
    }

    #[test]
    fn accepts_only_newer_signed_versions() {
        let pair = KeyPair::from_seed(Seed::new([1; 32]));
        let other = KeyPair::from_seed(Seed::new([2; 32]));
        let key: [u8; 32] = *pair.pk;
        let good = feed(&pair, "1.0.1", "1.0.1");
        let release = check_feed(&good, &key, "1.0.0").unwrap().unwrap();
        assert_eq!((release.version.as_str(), release.size), ("1.0.1", 100));
        // Same or older version.
        assert_eq!(check_feed(&good, &key, "1.0.1"), Ok(None));
        assert_eq!(check_feed(&good, &key, "1.0.10"), Ok(None));
        // Another key, a changed version, a changed size, a missing field.
        assert!(check_feed(&feed(&other, "1.0.1", "1.0.1"), &key, "1.0.0").is_err());
        assert!(check_feed(&feed(&pair, "9.0.0", "1.0.1"), &key, "1.0.0").is_err());
        assert!(check_feed(&good.replace("size=100", "size=101"), &key, "1.0.0").is_err());
        assert!(check_feed("version=2.0.0", &key, "1.0.0").is_err());
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        assert!(parse_url("http://127.0.0.1:8123/feed.txt").is_ok());
        assert!(parse_url("http://example.com/feed.txt").is_err());
        assert!(parse_url("http://127.0.0.1.example.com/").is_err());
        assert!(parse_url("ftp://example.com/").is_err());
        let a = parse_url("https://example.com/a/b?c").unwrap();
        assert_eq!((a.host, a.port, a.path), ("example.com", 443, "/a/b?c"));
    }

    #[test]
    fn hash_is_sha256() {
        assert_eq!(
            to_hex(&sha256(b"abc").unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn install_swaps_and_refuses_a_changed_file() {
        let dir = std::env::temp_dir().join(format!("hummingbird-swap-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("app.exe");
        fs::write(&exe, "old").unwrap();
        fs::write(beside(&exe, ".new"), "new").unwrap();
        let ready = Ready {
            version: "1.0.1".into(),
            sha256: sha256(b"new").unwrap(),
            file: beside(&exe, ".new"),
        };
        ready.install_over(&exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(fs::read(beside(&exe, ".old")).unwrap(), b"old");
        fs::write(beside(&exe, ".new"), "evil").unwrap();
        assert!(ready.install_over(&exe).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert!(!beside(&exe, ".new").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
