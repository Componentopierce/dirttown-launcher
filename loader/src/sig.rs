//! Masked byte signatures, looked for in the exe's .text at load (2026-12-04, for the full game's build 27140130).
//!
//! A signature is text like "48 8b 05 ?? ?? ?? ?? c3": a byte in hex, or ?? for any byte. Each one names the address it
//! stands for (`delta` bytes past where it starts) and the RVA it had in the build it was made from. All of a table's
//! signatures are looked for in one pass over .text. A signature counts as found only if it occurs exactly once, and
//! on a known build only if that one place is the RVA it was made from; anything else and its user stands down.
//! Patterns come from tools/full_port_sigs.py (shortest unique pattern, branch targets and RIP displacements wild).

pub struct Sig {
    pub name: &'static str,
    pub pat: &'static str,
    pub delta: usize,
    pub rva: usize,
}

struct Parsed {
    bytes: Vec<u8>,
    wild: Vec<bool>,
    key_at: usize, // first index of two bytes in a row that are not wild: the pass looks those up
}

fn parse(p: &str) -> Option<Parsed> {
    let mut bytes = Vec::new();
    let mut wild = Vec::new();
    for t in p.split_whitespace() {
        if t == "??" || t == "?" {
            bytes.push(0);
            wild.push(true);
        } else {
            bytes.push(u8::from_str_radix(t, 16).ok()?);
            wild.push(false);
        }
    }
    let key_at = (0..bytes.len().saturating_sub(1)).find(|&i| !wild[i] && !wild[i + 1])?;
    Some(Parsed { bytes, wild, key_at })
}

/// .text of the loaded exe: (start address, length).
pub unsafe fn text(base: usize) -> Option<(usize, usize)> {
    let pe = base + *((base + 0x3c) as *const u32) as usize;
    let nsec = *((pe + 6) as *const u16) as usize;
    let opt = *((pe + 0x14) as *const u16) as usize;
    let sec = pe + 0x18 + opt;
    for i in 0..nsec {
        let s = sec + i * 40;
        let name = std::slice::from_raw_parts(s as *const u8, 8);
        if name.starts_with(b".text\0") {
            let vsize = *((s + 8) as *const u32) as usize;
            let va = *((s + 12) as *const u32) as usize;
            return Some((base + va, vsize));
        }
    }
    None
}

/// Every signature's matches in .text, in one pass: (matches as RVAs of the address each stands for).
pub unsafe fn scan(base: usize, sigs: &[Sig]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = sigs.iter().map(|_| Vec::new()).collect();
    let Some((t0, tn)) = text(base) else { return out };
    let text = std::slice::from_raw_parts(t0 as *const u8, tn);
    let parsed: Vec<Option<Parsed>> = sigs.iter().map(|s| parse(s.pat)).collect();
    // two-byte key -> the signatures that have it at their key position
    let mut first = vec![u16::MAX; 65536];
    let mut chain: Vec<(usize, u16)> = Vec::new(); // (signature index, next in the bucket)
    for (i, p) in parsed.iter().enumerate() {
        let Some(p) = p else { continue };
        let k = (p.bytes[p.key_at] as usize) | ((p.bytes[p.key_at + 1] as usize) << 8);
        chain.push((i, first[k]));
        first[k] = (chain.len() - 1) as u16;
    }
    if text.len() < 2 {
        return out;
    }
    for pos in 0..text.len() - 1 {
        let k = (text[pos] as usize) | ((text[pos + 1] as usize) << 8);
        let mut c = first[k];
        while c != u16::MAX {
            let (i, next) = chain[c as usize];
            c = next;
            let p = parsed[i].as_ref().unwrap();
            if pos < p.key_at {
                continue;
            }
            let start = pos - p.key_at;
            if start + p.bytes.len() > text.len() {
                continue;
            }
            let hay = &text[start..start + p.bytes.len()];
            if hay.iter().zip(p.bytes.iter().zip(p.wild.iter())).all(|(h, (b, w))| *w || h == b) {
                out[i].push(t0 - base + start + sigs[i].delta);
            }
        }
    }
    out
}

/// Looks up a whole table: Ok(the RVAs, in the table's order) when every signature is found once and where its build
/// had it, else Err(one line per signature that was not).
pub unsafe fn resolve(base: usize, sigs: &[Sig]) -> Result<Vec<usize>, Vec<String>> {
    let t = std::time::Instant::now();
    let hits = scan(base, sigs);
    let mut bad = Vec::new();
    let mut got = Vec::new();
    for (s, h) in sigs.iter().zip(hits.iter()) {
        match h.as_slice() {
            [one] if *one == s.rva => got.push(*one),
            [one] => bad.push(format!("{}: found once at {one:#x}, not at {:#x} where it was made", s.name, s.rva)),
            [] => bad.push(format!("{}: not found", s.name)),
            many => bad.push(format!("{}: found {} times", s.name, many.len())),
        }
    }
    crate::log(&format!("signatures: {} looked for in .text in {} ms, {} found", sigs.len(), t.elapsed().as_millis(), got.len()));
    if bad.is_empty() {
        Ok(got)
    } else {
        Err(bad)
    }
}
