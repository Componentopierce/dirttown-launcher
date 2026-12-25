//! Locked mod containers for Dirt Town (2026-12-06). One file a mod, `mods/<id>/mod.dtenc`, holds all of that mod's
//! game files; mod.toml, preview.png and plug-in DLLs stay plain beside it. The launcher writes and checks containers,
//! the sideloader (version.dll) reads them into memory and hands the bytes to the game. Nothing here ever writes a
//! decrypted file.
//!
//! Container layout (all numbers little endian):
//!   0   8   magic "DTMODENC"
//!   8   4   container version (1)
//!   12  16  pack salt (random, the same for every mod of one pack)
//!   28  16  key check: SHA-256("dirttown key check\0" | pack key)[..16]
//!   44  4   index length (ciphertext with its 16 byte tag)
//!   48  12  index nonce
//!   60  ..  index, AES-256-GCM, additional data = bytes 0..60
//!   ..      the files, each AES-256-GCM with its own nonce, additional data = its path
//! Index plaintext: u32 count, then per file: u16 path length, path (UTF-8, '/' separated, relative to the mod folder),
//! u64 offset, u64 ciphertext length, u64 plain size, u8 deflated (0/1), 12 byte nonce.
//! Pack key = SHA-256("dirttown pack key v2\0" | master key | pack salt).
//!
//! What this protects: the files cannot be copied out of the mods folder and re-uploaded as they are. What it does
//! not: the master key is inside the official launcher and sideloader, so a determined reverser can get it.

pub mod look;
pub mod visual;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

mod key {
    include!(concat!(env!("OUT_DIR"), "/key.rs"));
}

pub const MAGIC: &[u8; 8] = b"DTMODENC";
pub const VERSION: u32 = 1;
pub const FILE_NAME: &str = "mod.dtenc";
const HEAD: usize = 60;
const ENTRY_FIXED: usize = 2 + 8 + 8 + 8 + 1 + 12;

/// What a build without the key says about a locked pack or mod.
pub const NEED_OFFICIAL: &str = "this is a protected (encrypted) official mod: it needs the official Dirt Town launcher from the releases page. A launcher built from the public source has no key and runs plain mods only";

/// true when this build carries the pack master key (an official build).
pub const HAVE_KEY: bool = key::HAVE;
pub fn have_key() -> bool {
    HAVE_KEY
}

fn master() -> Option<[u8; 32]> {
    let (m, k) = key::MASKED.as_ref()?;
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = m[i] ^ k[i];
    }
    Some(out)
}

/// The key of one pack, from the master key and the pack's salt. None in a build without the master key.
pub fn pack_key(salt: &[u8; 16]) -> Option<[u8; 32]> {
    let m = master()?;
    let mut h = Sha256::new();
    h.update(b"dirttown pack key v2\0");
    h.update(m);
    h.update(salt);
    Some(h.finalize().into())
}

fn key_check(key: &[u8; 32]) -> [u8; 16] {
    let mut h = Sha256::new();
    h.update(b"dirttown key check\0");
    h.update(key);
    h.finalize()[..16].try_into().unwrap()
}

pub fn random_salt() -> [u8; 16] {
    let mut s = [0u8; 16];
    getrandom::getrandom(&mut s).expect("no random numbers from the system");
    s
}

fn nonce() -> [u8; 12] {
    let mut n = [0u8; 12];
    getrandom::getrandom(&mut n).expect("no random numbers from the system");
    n
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn salt_hex(s: &[u8; 16]) -> String {
    hex(s)
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub offset: u64,
    pub clen: u64,
    pub size: u64,
    pub deflated: bool,
    pub nonce: [u8; 12],
}

/// Writes one mod's container. `names`: the files' paths relative to the mod folder; `read(i)` gives file i's bytes
/// (from disk, or from another container in memory). Each file is deflated when that makes it smaller, then
/// encrypted. `progress` gets the plain bytes done.
pub fn write_container<W: Write + Seek>(out: &mut W, salt: &[u8; 16], names: &[String], mut read: impl FnMut(usize) -> Result<Vec<u8>, String>, mut progress: impl FnMut(u64)) -> Result<Vec<Entry>, String> {
    let files: Vec<(&String, usize)> = names.iter().zip(0..).collect();
    let key = pack_key(salt).ok_or_else(|| "this launcher has no pack key, so it cannot make a protected pack (only the official build can)".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let index_plain_len = 4 + names.iter().map(|p| ENTRY_FIXED + p.len()).sum::<usize>();
    let index_len = index_plain_len + 16;
    let mut head = [0u8; HEAD];
    head[..8].copy_from_slice(MAGIC);
    head[8..12].copy_from_slice(&VERSION.to_le_bytes());
    head[12..28].copy_from_slice(salt);
    head[28..44].copy_from_slice(&key_check(&key));
    head[44..48].copy_from_slice(&(index_len as u32).to_le_bytes());
    let inonce = nonce();
    head[48..60].copy_from_slice(&inonce);
    let start = out.stream_position().map_err(|e| e.to_string())?;
    out.write_all(&head).map_err(|e| e.to_string())?;
    out.write_all(&vec![0u8; index_len]).map_err(|e| e.to_string())?;
    let mut entries = Vec::with_capacity(files.len());
    let mut at = (HEAD + index_len) as u64;
    for (rel, idx) in files {
        if rel.len() > u16::MAX as usize || !safe_rel(rel) {
            return Err(format!("{rel}: not a plain relative path"));
        }
        let plain = read(idx)?;
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&plain).map_err(|e| e.to_string())?;
        let packed = z.finish().map_err(|e| e.to_string())?;
        let deflated = packed.len() + 64 < plain.len();
        let body = if deflated { &packed } else { &plain };
        let n = nonce();
        let ct = cipher.encrypt(nonce_of(&n), Payload { msg: body, aad: rel.as_bytes() }).map_err(|_| "encryption failed".to_string())?;
        out.write_all(&ct).map_err(|e| e.to_string())?;
        entries.push(Entry { path: rel.to_string(), offset: at, clen: ct.len() as u64, size: plain.len() as u64, deflated, nonce: n });
        at += ct.len() as u64;
        progress(plain.len() as u64);
    }
    let mut ix = Vec::with_capacity(index_plain_len);
    ix.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in &entries {
        ix.extend_from_slice(&(e.path.len() as u16).to_le_bytes());
        ix.extend_from_slice(e.path.as_bytes());
        ix.extend_from_slice(&e.offset.to_le_bytes());
        ix.extend_from_slice(&e.clen.to_le_bytes());
        ix.extend_from_slice(&e.size.to_le_bytes());
        ix.push(e.deflated as u8);
        ix.extend_from_slice(&e.nonce);
    }
    debug_assert_eq!(ix.len(), index_plain_len);
    let ict = cipher.encrypt(nonce_of(&inonce), Payload { msg: &ix, aad: &head }).map_err(|_| "encryption failed".to_string())?;
    out.seek(SeekFrom::Start(start + HEAD as u64)).map_err(|e| e.to_string())?;
    out.write_all(&ict).map_err(|e| e.to_string())?;
    out.seek(SeekFrom::Start(start + at)).map_err(|e| e.to_string())?;
    Ok(entries)
}

/// Why a container could not be opened.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenError {
    /// not a container file at all, or cut short
    NotContainer(String),
    /// a locked mod, and this build has no key
    NoKey,
    /// made with another master key (another official line, or a forged file)
    WrongKey,
    /// the key fits, but the index does not decrypt: the file was changed or is damaged
    Damaged(String),
}
impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            OpenError::NotContainer(s) => write!(f, "not a protected mod container ({s})"),
            OpenError::NoKey => write!(f, "{NEED_OFFICIAL}"),
            OpenError::WrongKey => write!(f, "this protected mod was made for another launcher (its key does not fit this one)"),
            OpenError::Damaged(s) => write!(f, "the protected mod is damaged or was changed ({s}); import its pack again"),
        }
    }
}

/// An open container: its index in memory, the file kept open, the key in memory. Files are read and decrypted on
/// demand, into memory only.
pub struct Container {
    file: File,
    cipher: Aes256Gcm,
    pub salt: [u8; 16],
    pub entries: Vec<Entry>,
}

fn read_at(f: &File, off: u64, buf: &mut [u8]) -> std::io::Result<()> {
    let mut done = 0;
    while done < buf.len() {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(f, &mut buf[done..], off + done as u64)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(f, &mut buf[done..], off + done as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "cut short"));
        }
        done += n;
    }
    Ok(())
}

/// true when the file starts with the container magic (no key needed).
pub fn is_container(p: &Path) -> bool {
    let mut m = [0u8; 8];
    File::open(p).and_then(|mut f| f.read_exact(&mut m)).is_ok() && &m == MAGIC
}

impl Container {
    pub fn open(p: &Path) -> Result<Container, OpenError> {
        let file = File::open(p).map_err(|e| OpenError::NotContainer(e.to_string()))?;
        let mut head = [0u8; HEAD];
        read_at(&file, 0, &mut head).map_err(|e| OpenError::NotContainer(e.to_string()))?;
        if &head[..8] != MAGIC {
            return Err(OpenError::NotContainer("no DTMODENC magic".into()));
        }
        let ver = u32::from_le_bytes(head[8..12].try_into().unwrap());
        if ver != VERSION {
            return Err(OpenError::NotContainer(format!("container version {ver}; this build reads {VERSION}")));
        }
        let salt: [u8; 16] = head[12..28].try_into().unwrap();
        let key = pack_key(&salt).ok_or(OpenError::NoKey)?;
        if head[28..44] != key_check(&key) {
            return Err(OpenError::WrongKey);
        }
        let ilen = u32::from_le_bytes(head[44..48].try_into().unwrap()) as usize;
        let flen = file.metadata().map(|m| m.len()).unwrap_or(0);
        if (HEAD + ilen) as u64 > flen || ilen < 20 {
            return Err(OpenError::Damaged("index runs past the end".into()));
        }
        let mut ict = vec![0u8; ilen];
        read_at(&file, HEAD as u64, &mut ict).map_err(|e| OpenError::Damaged(e.to_string()))?;
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let ix = cipher.decrypt(nonce_of(&head[48..60]), Payload { msg: &ict, aad: &head }).map_err(|_| OpenError::Damaged("index does not authenticate".into()))?;
        let bad = || OpenError::Damaged("index is malformed".into());
        let n = u32::from_le_bytes(ix.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
        let mut p = 4;
        let mut entries = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n {
            let pl = u16::from_le_bytes(ix.get(p..p + 2).ok_or_else(bad)?.try_into().unwrap()) as usize;
            p += 2;
            let path = String::from_utf8(ix.get(p..p + pl).ok_or_else(bad)?.to_vec()).map_err(|_| bad())?;
            p += pl;
            let rest = ix.get(p..p + ENTRY_FIXED - 2).ok_or_else(bad)?;
            let offset = u64::from_le_bytes(rest[0..8].try_into().unwrap());
            let clen = u64::from_le_bytes(rest[8..16].try_into().unwrap());
            let size = u64::from_le_bytes(rest[16..24].try_into().unwrap());
            let deflated = rest[24] != 0;
            let nonce: [u8; 12] = rest[25..37].try_into().unwrap();
            p += ENTRY_FIXED - 2;
            if offset.checked_add(clen).map_or(true, |e| e > flen) || !safe_rel(&path) {
                return Err(bad());
            }
            entries.push(Entry { path, offset, clen, size, deflated, nonce });
        }
        Ok(Container { file, cipher, salt, entries })
    }

    /// One file's bytes, decrypted (and inflated) in memory.
    pub fn read(&self, i: usize) -> Result<Vec<u8>, String> {
        let e = self.entries.get(i).ok_or("no such entry")?;
        let mut ct = vec![0u8; e.clen as usize];
        read_at(&self.file, e.offset, &mut ct).map_err(|x| format!("{}: {x}", e.path))?;
        let body = self.cipher.decrypt(nonce_of(&e.nonce), Payload { msg: &ct, aad: e.path.as_bytes() }).map_err(|_| format!("{}: does not authenticate (damaged or changed)", e.path))?;
        let out = if e.deflated {
            let mut d = Vec::with_capacity(e.size as usize);
            flate2::read::DeflateDecoder::new(&body[..]).read_to_end(&mut d).map_err(|x| format!("{}: {x}", e.path))?;
            d
        } else {
            body
        };
        if out.len() as u64 != e.size {
            return Err(format!("{}: size is not the index's", e.path));
        }
        Ok(out)
    }

    pub fn find(&self, path: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.path == path)
    }

    pub fn read_path(&self, path: &str) -> Option<Vec<u8>> {
        self.read(self.find(path)?).ok()
    }

    /// Decrypts every file once (into memory, then drops it): the whole container checks out.
    pub fn verify(&self) -> Result<u64, String> {
        let mut n = 0;
        for i in 0..self.entries.len() {
            n += self.read(i)?.len() as u64;
        }
        Ok(n)
    }
}

pub fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.contains('\\') && !p.contains(':') && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        if !have_key() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("dtcrypt_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.bin");
        let b = dir.join("b.txt");
        std::fs::write(&a, (0..100000u32).map(|x| (x * 7) as u8).collect::<Vec<_>>()).unwrap();
        std::fs::write(&b, "hello ".repeat(1000)).unwrap();
        let c = dir.join("mod.dtenc");
        let salt = random_salt();
        let mut f = std::fs::OpenOptions::new().create(true).write(true).read(true).truncate(true).open(&c).unwrap();
        let src = [a.clone(), b.clone()];
        write_container(&mut f, &salt, &["x/a.bin".into(), "b.txt".into()], |i| std::fs::read(&src[i]).map_err(|e| e.to_string()), |_| {}).unwrap();
        drop(f);
        let k = Container::open(&c).unwrap();
        assert_eq!(k.read_path("x/a.bin").unwrap(), std::fs::read(&a).unwrap());
        assert_eq!(k.read_path("b.txt").unwrap(), std::fs::read(&b).unwrap());
        k.verify().unwrap();
        drop(k);
        // a flipped byte in a file's ciphertext fails that file only
        let mut raw = std::fs::read(&c).unwrap();
        let last = raw.len() - 5;
        raw[last] ^= 1;
        std::fs::write(&c, &raw).unwrap();
        let k = Container::open(&c).unwrap();
        assert!(k.verify().is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[allow(deprecated)]
fn nonce_of(n: &[u8]) -> &Nonce<aes_gcm::aead::consts::U12> {
    Nonce::from_slice(n)
}
