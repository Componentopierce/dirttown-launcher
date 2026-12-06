//! Puts the pack master key into the build, if there is one. The key is never in the source tree:
//!   DT_PACK_KEY       64 hex digits, or
//!   DT_PACK_KEY_FILE  a file holding those 64 hex digits, or
//!   ../keys/pack_master.key (beside this crate's folder; gitignored)
//! With none of them the build has no key: it runs the game and plain (format 1) mods, and says that a locked
//! (format 2) pack needs the official launcher. The key is stored masked with a mask made fresh for each build, so it
//! is not one 32 byte constant in the binary. That stops a casual look, not a reverser.

use std::path::PathBuf;

fn parse_hex(s: &str) -> Option<[u8; 32]> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() != 64 {
        return None;
    }
    let mut k = [0u8; 32];
    for i in 0..32 {
        k[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
}

fn main() {
    println!("cargo:rerun-if-env-changed=DT_PACK_KEY");
    println!("cargo:rerun-if-env-changed=DT_PACK_KEY_FILE");
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let default_file = dir.parent().unwrap().join("keys").join("pack_master.key");
    println!("cargo:rerun-if-changed={}", default_file.display());
    let mut from = String::new();
    let key = if let Ok(v) = std::env::var("DT_PACK_KEY") {
        from = "DT_PACK_KEY".into();
        Some(parse_hex(&v).expect("DT_PACK_KEY must be 64 hex digits"))
    } else {
        let f = std::env::var("DT_PACK_KEY_FILE").map(PathBuf::from).unwrap_or(default_file);
        println!("cargo:rerun-if-changed={}", f.display());
        match std::fs::read_to_string(&f) {
            Ok(t) => {
                from = "a key file".into();
                Some(parse_hex(&t).unwrap_or_else(|| panic!("{} must hold 64 hex digits", f.display())))
            }
            Err(_) => None,
        }
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("key.rs");
    let text = match key {
        Some(k) => {
            let mut mask = [0u8; 32];
            getrandom::getrandom(&mut mask).unwrap();
            let masked: Vec<u8> = k.iter().zip(mask.iter()).map(|(a, b)| a ^ b).collect();
            println!("cargo:warning=dtcrypt: pack key built in (from {from})");
            format!("pub(crate) static MASKED: Option<([u8; 32], [u8; 32])> = Some(({masked:?}, {mask:?}));\npub const HAVE: bool = true;\n")
        }
        None => "pub(crate) static MASKED: Option<([u8; 32], [u8; 32])> = None;\npub const HAVE: bool = false;\n".to_string(),
    };
    std::fs::write(out, text).unwrap();
}
