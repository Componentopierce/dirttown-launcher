//! The patch group "variants" on Steam staging2 27212622 (2026-12-07): a machine row's `kind = "x"` loads machines/<class>_<x>.toml.
//!
//! The older builds had a variant lookup (class + kind -> a stem) and a config slot per variant; their groups are byte patches in
//! patches_27140130.toml / patches_27184849.toml. Staging2 dropped the lookup: the row parser (0x564980) refuses any row with a
//! kind ("kind = ... names no variant"), and the eleven per-class config loaders (0x1973a80 .. 0x19798c0) read only
//! machines/<class>.toml, into one cached slot per class. This group restores per-row variants in memory:
//!   1. the row parser's refusal, `cmp qword [row+178h],0 ; jne error` at 0x564bb2, becomes `cmp ; nop x6`;
//!   2. in each loader the slot test `cmp qword [rsi],0 ; je load` becomes `je load` always (every spawn reads the file again;
//!      the same patch as the group always_load, left alone when that group has already made it), so a variant never
//!      reuses the class's cached config and a stock machine never reuses a variant's;
//!   3. in each loader's load block the call that builds the class name, `call 0xdec550` (std::string(const char *), rcx = this,
//!      rdx = class), goes through a stub that appends "_" and the row's kind (row+170h) when the kind is not empty. rbx is the
//!      row in all eleven loaders (arg 5, kept in rbx from the prologue on), rdi the class;
//!   4. resolve the current row's explicit `file` (rbx) rather than passing the class's first row (r13);
//!   5. the test after the slot test, `cmp r13,rbx ; je skip` (this row is not the class's first table), only validates and is FATAL
//!      for a row that names its own file (`file = ...`, as every variant row of our sites does): its `je` becomes `jmp`.
//! Every place is checked against its expected bytes first; one mismatch and nothing is written.

use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    fn VirtualProtect(addr: *mut c_void, len: usize, prot: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: isize, addr: *const c_void, len: usize) -> i32;
}

const RVA_KIND_CHECK: usize = 0x564bb2; // cmp qword [rbx-0D0h],0 ; jne rel32 (the parser's `kind` refusal)
const RVA_STRING_CTOR: usize = 0xdec550; // std::string::string(const char *)
const RVA_STRING_APPEND: usize = 0x1ad04f0; // std::string::append(const char *)
const CTOR_HEAD: [u8; 8] = [0x55, 0x57, 0x56, 0x53, 0x48, 0x83, 0xec, 0x28];
const APPEND_HEAD: [u8; 9] = [0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xcb];
/// Offsets of the slot test, class string construction and row passed to the file resolver.
const LOADERS: [(usize, usize, usize); 11] = [
    (0x1973b1c, 0x1973c7b, 0x1973cde), // feeder
    (0x1974501, 0x1974668, 0x19746c8), // hauler
    (0x1974eb2, 0x197501b, 0x197507e), // wheel loaders
    (0x1975a81, 0x1975be8, 0x1975c48), // bandvagn
    (0x19763cc, 0x1976528, 0x1976588), // dirtbike
    (0x1976c2c, 0x1976d88, 0x1976de8), // hooklift
    (0x1977551, 0x19776b8, 0x1977718), // compactor
    (0x1977d27, 0x1977e8b, 0x1977eee), // excavator
    (0x1978a8c, 0x1978be8, 0x1978c48), // snowmobile
    (0x197918c, 0x19792e8, 0x1979348), // dozer
    (0x1979961, 0x1979ac8, 0x1979b28), // truck
];

unsafe fn rd(base: usize, rva: usize, n: usize) -> &'static [u8] {
    std::slice::from_raw_parts((base + rva) as *const u8, n)
}

unsafe fn write(at: usize, bytes: &[u8]) -> Result<(), String> {
    let mut old = 0u32;
    if VirtualProtect(at as *mut c_void, bytes.len(), 0x40, &mut old) == 0 {
        return Err(format!("{at:#x} could not be made writable"));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
    VirtualProtect(at as *mut c_void, bytes.len(), old, &mut old);
    FlushInstructionCache(-1, at as *const c_void, bytes.len());
    Ok(())
}

/// One RWX page within 2 GB of the image, for the stub.
unsafe fn alloc_near(base: usize, image: usize) -> Option<usize> {
    let (step, span) = (0x10000usize, 0x6000_0000usize);
    let mut d = step;
    while d < span {
        for cand in [base.wrapping_add(image).wrapping_add(d), base.wrapping_sub(d)] {
            let cand = cand & !(step - 1);
            let p = VirtualAlloc(cand as *mut c_void, 4096, 0x3000, 0x40) as usize;
            if p != 0 {
                let far = (p as i64 - base as i64).abs().max((p as i64 - (base + image) as i64).abs());
                if far < 0x7fff_0000 {
                    return Some(p);
                }
            }
        }
        d += step * 16;
    }
    None
}

fn stub(ctor: usize, append: usize) -> Vec<u8> {
    let mut c: Vec<u8> = vec![0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xcf]; // push rdi ; sub rsp,20h ; mov rdi,rcx
    let call = |c: &mut Vec<u8>, f: usize| {
        c.extend_from_slice(&[0x48, 0xb8]);
        c.extend_from_slice(&(f as u64).to_le_bytes());
        c.extend_from_slice(&[0xff, 0xd0]); // mov rax,f ; call rax
    };
    call(&mut c, ctor);
    c.extend_from_slice(&[0x48, 0x83, 0xbb, 0x78, 0x01, 0x00, 0x00, 0x00]); // cmp qword [rbx+178h],0
    let je_at = c.len();
    c.extend_from_slice(&[0x74, 0x00]); // je done
    c.extend_from_slice(&[0x48, 0x89, 0xf9]); // mov rcx,rdi
    let lea_at = c.len();
    c.extend_from_slice(&[0x48, 0x8d, 0x15, 0, 0, 0, 0]); // lea rdx,[rip+underscore]
    call(&mut c, append);
    c.extend_from_slice(&[0x48, 0x89, 0xf9]); // mov rcx,rdi
    c.extend_from_slice(&[0x48, 0x8b, 0x93, 0x70, 0x01, 0x00, 0x00]); // mov rdx,[rbx+170h]
    call(&mut c, append);
    let done = c.len();
    c[je_at + 1] = (done - (je_at + 2)) as u8;
    c.extend_from_slice(&[0x48, 0x89, 0xf8, 0x48, 0x83, 0xc4, 0x20, 0x5f, 0xc3]); // mov rax,rdi ; add rsp,20h ; pop rdi ; ret
    let us = c.len();
    c.extend_from_slice(&[b'_', 0]);
    let rel = us as i64 - (lea_at as i64 + 7);
    c[lea_at + 3..lea_at + 7].copy_from_slice(&(rel as i32).to_le_bytes());
    c
}

/// Applies the group. Ok((patches written, log text)).
pub unsafe fn apply(base: usize) -> Result<(usize, String), String> {
    let pe = base + *((base + 0x3c) as *const u32) as usize;
    let image = *((pe + 0x18 + 56) as *const u32) as usize;
    if rd(base, RVA_KIND_CHECK, 8) != [0x48, 0x83, 0xbb, 0x30, 0xff, 0xff, 0xff, 0x00] || rd(base, RVA_KIND_CHECK + 8, 2) != [0x0f, 0x85] {
        return Err("the row parser's kind check at 0x564bb2 is not the expected code".into());
    }
    if rd(base, RVA_STRING_CTOR, 8) != CTOR_HEAD || rd(base, RVA_STRING_APPEND, 9) != APPEND_HEAD {
        return Err("std::string constructor or append (0xdec550, 0x1ad04f0) is not the expected code".into());
    }
    let mut already = 0;
    for (k, (je, call, row)) in LOADERS.iter().enumerate() {
        let s = rd(base, je - 4, 6 + 4);
        if s[..4] != [0x48, 0x83, 0x3e, 0x00] {
            return Err(format!("loader {k}: the slot test at {:#x} is not `cmp qword [rsi],0`", je - 4));
        }
        match s[4..6] {
            [0x0f, 0x84] => {}
            [0x90, 0xe9] => already += 1,
            _ => return Err(format!("loader {k}: the slot test's jump at {je:#x} is not a je rel32")),
        }
        let sh = rd(base, je + 6, 9);
        if sh[..3] != [0x49, 0x39, 0xdd] || sh[3..5] != [0x0f, 0x84] {
            return Err(format!("loader {k}: the test after the slot test ({:#x}) is not `cmp r13,rbx ; je rel32`", je + 6));
        }
        if rd(base, *row, 3) != [0x4c, 0x89, 0xea] { // mov rdx,r13
            return Err(format!("loader {k}: file resolver at {row:#x} did not use the first row"));
        }
        let c = rd(base, *call, 5);
        let target = (*call as i64 + 5 + i32::from_le_bytes(c[1..5].try_into().unwrap()) as i64) as usize;
        if c[0] != 0xe8 || target != RVA_STRING_CTOR {
            return Err(format!("loader {k}: the call at {call:#x} is not `call 0xdec550`"));
        }
    }
    let page = alloc_near(base, image).ok_or("no memory near the exe for the stub")?;
    let code = stub(base + RVA_STRING_CTOR, base + RVA_STRING_APPEND);
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    let mut n = 0;
    write(base + RVA_KIND_CHECK + 8, &[0x90; 6])?;
    n += 1;
    for (je, call, row) in LOADERS.iter() {
        let b = rd(base, *je, 6);
        if b[..2] == [0x0f, 0x84] {
            let mut new = [0x90, 0xe9, 0, 0, 0, 0];
            new[2..].copy_from_slice(&b[2..]);
            write(base + je, &new)?;
            n += 1;
        }
        let b = rd(base, je + 9, 6);
        let mut new = [0x90, 0xe9, 0, 0, 0, 0];
        new[2..].copy_from_slice(&b[2..]);
        write(base + je + 9, &new)?;
        n += 1;
        let rel = page as i64 - (base + call + 5) as i64;
        let mut new = [0xe8, 0, 0, 0, 0];
        new[1..].copy_from_slice(&(rel as i32).to_le_bytes());
        write(base + call, &new)?;
        write(base + row, &[0x48, 0x89, 0xda])?; // mov rdx,rbx
        n += 2;
    }
    Ok((n, format!("row parser's kind refusal removed, {} loaders reload each spawn ({} already by always_load), explicit files are resolved per row, class names get _<kind> from a stub at {:#x}", LOADERS.len(), already, page)))
}
