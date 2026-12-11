//! Picks the sideloader (version.dll) this launcher carries and copies it into OUT_DIR, where core.rs embeds it with
//! include_bytes!. 2026-12-04, for the full game port (one DLL for both builds: it picks the build by the exe's hash).
//!
//! Which DLL:
//!   DT_SIDELOADER_DLL=<path>     if set (a build of scratch_full_loader/, a test DLL)
//!   else                         ../loader/target_sideload/release/version.dll   (loader/ built with
//!                                `cargo build --release --target-dir target_sideload`, as before)
//! Its version is the `version` of the Cargo.toml of the crate it was built in (three folders above the DLL), or
//! DT_SIDELOADER_VERSION if set, else 2.0.0. The path itself is not put into the exe (it holds the user's folders).
//! Which game builds the DLL knows is not decided here: core.rs looks for each build's stock hashes in its bytes.
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=DT_SIDELOADER_DLL");
    println!("cargo:rerun-if-env-changed=DT_SIDELOADER_VERSION");
    println!("cargo:rerun-if-env-changed=DT_PACK_KEY");
    println!("cargo:rerun-if-env-changed=DT_PACK_KEY_FILE");
    // the Bugs and wishes relay address (src/feedback.rs reads it with option_env!)
    println!("cargo:rerun-if-env-changed=DT_FEEDBACK_URL");
    println!("cargo:rerun-if-changed=build.rs");
    let dll = match std::env::var_os("DT_SIDELOADER_DLL") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => root.parent().unwrap().join("loader").join("target_sideload").join("release").join("version.dll"),
    };
    println!("cargo:rerun-if-changed={}", dll.display());
    let bytes = std::fs::read(&dll).unwrap_or_else(|e| panic!("the sideloader DLL {} could not be read ({e}); build loader/ first or set DT_SIDELOADER_DLL", dll.display()));
    let mark = b"Dirt Town mod loader";
    assert!(bytes.windows(mark.len()).any(|w| w == mark), "{} is not the Dirt Town sideloader (its log line is not in it)", dll.display());
    let default_key = root.parent().unwrap().join("keys").join("pack_master.key");
    println!("cargo:rerun-if-changed={}", default_key.display());
    if std::env::var_os("DT_PACK_KEY").is_some() || std::env::var_os("DT_PACK_KEY_FILE").is_some() || default_key.is_file() {
        let capability = b"DT_PROTECTED_PACKS=1";
        assert!(bytes.windows(capability.len()).any(|w| w == capability),
            "the official launcher needs a sideloader built with protected-pack support");
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("version.dll");
    std::fs::write(&out, &bytes).unwrap();

    let version = std::env::var("DT_SIDELOADER_VERSION").ok().filter(|v| !v.is_empty()).or_else(|| {
        // <crate>/<target dir>/release/version.dll -> <crate>/Cargo.toml
        let manifest = dll.parent()?.parent()?.parent()?.join("Cargo.toml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        let text = std::fs::read_to_string(manifest).ok()?;
        let line = text.lines().find(|l| l.trim_start().starts_with("version"))?;
        Some(line.split('"').nth(1)?.to_string())
    }).unwrap_or_else(|| "2.0.0".to_string());
    println!("cargo:rustc-env=DT_SIDELOADER_VERSION_BUILT={version}");
    println!("cargo:warning=sideloader carried: {} ({} bytes, version {version})", dll.display(), bytes.len());

    // the exe's own icon (1.5.8): the DT badge in Dirt Town's colours, 16 to 256 px, shown by Explorer and the taskbar
    let ico = root.join("icons").join("launcher.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(&ico.to_string_lossy());
        res.compile().unwrap_or_else(|e| panic!("the launcher's icon could not be put into the exe ({e})"));
    }
}
