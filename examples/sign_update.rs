//! Developer tool for updates.
//!
//! `sign_update --new-key FILE.key` makes a key and prints the public half.
//! `sign_update --public FILE.key` prints the public half again.
//! `sign_update FILE.key VERSION EXE URL` prints the feed for EXE.
//!
//! The key file is secret: `*.key` is ignored by git and must stay out of it.

use ed25519_compact::{KeyPair, Seed};
use hummingbird::update::{from_hex, sha256, signed_message, to_hex};
use std::fs;
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--new-key", file] => {
            let mut seed = [0u8; 32];
            // SAFETY: the length matches the buffer.
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    seed.as_mut_ptr(),
                    32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            assert_eq!(status, 0, "no random numbers");
            // Never replaces a key: losing one means no more updates.
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(file)
                .expect("the key file must not exist yet");
            std::io::Write::write_all(&mut out, to_hex(&seed).as_bytes()).unwrap();
            println!("{}", to_hex(KeyPair::from_seed(Seed::new(seed)).pk.as_ref()));
        }
        ["--public", key] => {
            println!("{}", to_hex(KeyPair::from_seed(read_seed(key)).pk.as_ref()));
        }
        [key, version, exe, url] => {
            let data = fs::read(exe).unwrap();
            let hash = sha256(&data).unwrap();
            let pair = KeyPair::from_seed(read_seed(key));
            let signature = pair
                .sk
                .sign(signed_message(version, data.len(), &hash), None);
            println!("version={version}");
            println!("size={}", data.len());
            println!("sha256={}", to_hex(&hash));
            println!("url={url}");
            println!("signature={}", to_hex(signature.as_ref()));
        }
        _ => panic!("see the top of examples/sign_update.rs"),
    }
}

fn read_seed(key: &str) -> Seed {
    Seed::new(from_hex(fs::read_to_string(key).unwrap().trim()).expect("bad key file"))
}
