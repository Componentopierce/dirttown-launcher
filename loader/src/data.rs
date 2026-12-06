//! Reading the game's data the way the game will see it: a mod's file if one carries it, else the stock pack's.
//! The pack format follows tools/digp.py (2026-11-17, build 26690600).

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

const KEY: [u8; 32] = [
    0xdf, 0x02, 0x2f, 0x76, 0xca, 0xc1, 0x0a, 0x0a, 0x53, 0xbe, 0xc4, 0x44, 0xb6, 0xd5, 0x16, 0x5d, 0x27, 0xbf, 0xf9, 0x68, 0x5e, 0xe5, 0x5d, 0x3f,
    0xec, 0xd6, 0xf7, 0x5a, 0x13, 0xd2, 0x7a, 0x8a,
];

pub fn sha256_file(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).ok()?;
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn xor(buf: &mut [u8], file_off: u64) {
    for (i, b) in buf.iter_mut().enumerate() {
        *b ^= KEY[((file_off + i as u64 - 4) & 31) as usize];
    }
}

/// One file out of data.pack, by its pack-relative name.
pub fn pack_file(pack: &Path, name: &str) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(pack).ok()?;
    let mut head = [0u8; 24];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"DIGP" {
        return None;
    }
    xor(&mut head[4..], 4);
    let ioff = u64::from_le_bytes(head[8..16].try_into().ok()?);
    let isz = u64::from_le_bytes(head[16..24].try_into().ok()?) as usize;
    let mut ix = vec![0u8; isz];
    f.seek(SeekFrom::Start(ioff)).ok()?;
    f.read_exact(&mut ix).ok()?;
    xor(&mut ix, ioff);
    let n = u32::from_le_bytes(ix.get(..4)?.try_into().ok()?);
    let mut p = 4;
    for _ in 0..n {
        let ln = u16::from_le_bytes(ix.get(p..p + 2)?.try_into().ok()?) as usize;
        p += 2;
        let nm = ix.get(p..p + ln)?;
        p += ln;
        let comp = *ix.get(p)?;
        let off = u64::from_le_bytes(ix.get(p + 1..p + 9)?.try_into().ok()?);
        let usz = u64::from_le_bytes(ix.get(p + 9..p + 17)?.try_into().ok()?) as usize;
        let csz = u64::from_le_bytes(ix.get(p + 17..p + 25)?.try_into().ok()?) as usize;
        p += 25;
        if nm == name.as_bytes() {
            let mut b = vec![0u8; csz];
            f.seek(SeekFrom::Start(off)).ok()?;
            f.read_exact(&mut b).ok()?;
            xor(&mut b, off);
            if comp == 0 {
                return Some(b);
            }
            let mut d = Vec::with_capacity(usz);
            flate2::read::DeflateDecoder::new(&b[..]).read_to_end(&mut d).ok()?;
            return (d.len() == usz).then_some(d);
        }
    }
    None
}

/// The file the game will get for a pack-relative name: the loaded mods' copy if there is one, else the stock pack's.
#[allow(dead_code)]
pub fn game_file(name: &str) -> Option<Vec<u8>> {
    let st = crate::STATE.get()?;
    if st.files.contains_key(name) {
        if let Some(b) = st.bytes(name) {
            return Some(b);
        }
    }
    pack_file(&st.game.join("data.pack"), name)
}
