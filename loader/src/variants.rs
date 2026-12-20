//! The patch group "variants" on Steam builds 27212622, 27236198 and 27267753 loads machines/<class>_<kind>.toml.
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
const LOADERS_STAGING2: [(usize, usize, usize); 11] = [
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

const LOADERS_STAGING3: [(usize, usize, usize); 11] = [
    (0x199d51c, 0x199d67b, 0x199d6de), // feeder
    (0x199df11, 0x199e078, 0x199e0d8), // hauler
    (0x199e8f2, 0x199ea5b, 0x199eabe), // wheel loaders
    (0x199f4c1, 0x199f628, 0x199f688), // bandvagn
    (0x199fe0c, 0x199ff68, 0x199ffc8), // dirtbike
    (0x19a06a1, 0x19a0808, 0x19a0868), // hooklift
    (0x19a1121, 0x19a1288, 0x19a12e8), // compactor
    (0x19a1907, 0x19a1a6b, 0x19a1ace), // excavator
    (0x19a266c, 0x19a27c8, 0x19a2828), // snowmobile
    (0x19a2dac, 0x19a2f08, 0x19a2f68), // dozer
    (0x19a3581, 0x19a36e8, 0x19a3748), // truck
];

const LOADERS_STAGING4: [(usize, usize, usize); 11] = [
    (0x19ae6bc, 0x19ae81b, 0x19ae87e), // feeder
    (0x19af0d1, 0x19af238, 0x19af298), // hauler
    (0x19afa82, 0x19afbeb, 0x19afc4e), // wheel loaders
    (0x19b0651, 0x19b07b8, 0x19b0818), // bandvagn
    (0x19b0f9c, 0x19b10f8, 0x19b1158), // dirtbike
    (0x19b1801, 0x19b1968, 0x19b19c8), // hooklift
    (0x19b2281, 0x19b23e8, 0x19b2448), // compactor
    (0x19b2a67, 0x19b2bcb, 0x19b2c2e), // excavator
    (0x19b37cc, 0x19b3928, 0x19b3988), // snowmobile
    (0x19b3ecc, 0x19b4028, 0x19b4088), // dozer
    (0x19b46a1, 0x19b4808, 0x19b4868), // truck
];

const LOADERS_PUBLIC2: [(usize, usize, usize); 11] = [
    (0x19edcbc, 0x19ede1b, 0x19ede7e), // feeder
    (0x19ee6c1, 0x19ee828, 0x19ee888), // hauler
    (0x19ef082, 0x19ef1eb, 0x19ef24e), // wheel loaders
    (0x19efc51, 0x19efdb8, 0x19efe18), // bandvagn
    (0x19f059c, 0x19f06f8, 0x19f0758), // dirtbike
    (0x19f0e01, 0x19f0f68, 0x19f0fc8), // hooklift
    (0x19f1881, 0x19f19e8, 0x19f1a48), // compactor
    (0x19f2057, 0x19f21bb, 0x19f221e), // excavator
    (0x19f2dbc, 0x19f2f18, 0x19f2f78), // snowmobile
    (0x19f34ac, 0x19f3608, 0x19f3668), // dozer
    (0x19f3c81, 0x19f3de8, 0x19f3e48), // truck
];
// Public build 27345207.
const LOADERS_PUBLIC3: [(usize, usize, usize); 11] = [
    (0x1a65f5c, 0x1a660bb, 0x1a6611e), // feeder
    (0x1a66921, 0x1a66a88, 0x1a66ae8), // hauler
    (0x1a672e2, 0x1a6744b, 0x1a674ae), // wheel loaders
    (0x1a67eb1, 0x1a68018, 0x1a68078), // bandvagn
    (0x1a687fc, 0x1a68958, 0x1a689b8), // dirtbike
    (0x1a69061, 0x1a691c8, 0x1a69228), // hooklift
    (0x1a69ae1, 0x1a69c48, 0x1a69ca8), // compactor
    (0x1a6a267, 0x1a6a3cb, 0x1a6a42e), // excavator
    (0x1a6afcc, 0x1a6b128, 0x1a6b188), // snowmobile
    (0x1a6b68c, 0x1a6b7e8, 0x1a6b848), // dozer
    (0x1a6be51, 0x1a6bfb8, 0x1a6c018), // truck
];
// Steam build 27366926
const LOADERS_PUBLIC4: [(usize, usize, usize); 11] = [
    (0x1a66b1c, 0x1a66c7b, 0x1a66cde), // feeder
    (0x1a674e1, 0x1a67648, 0x1a676a8), // hauler
    (0x1a67ea2, 0x1a6800b, 0x1a6806e), // wheel loaders
    (0x1a68a71, 0x1a68bd8, 0x1a68c38), // bandvagn
    (0x1a693bc, 0x1a69518, 0x1a69578), // dirtbike
    (0x1a69c21, 0x1a69d88, 0x1a69de8), // hooklift
    (0x1a6a6a1, 0x1a6a808, 0x1a6a868), // compactor
    (0x1a6ae27, 0x1a6af8b, 0x1a6afee), // excavator
    (0x1a6bb8c, 0x1a6bce8, 0x1a6bd48), // snowmobile
    (0x1a6c24c, 0x1a6c3a8, 0x1a6c408), // dozer
    (0x1a6ca11, 0x1a6cb78, 0x1a6cbd8), // truck
];

unsafe fn rd(base: usize, rva: usize, n: usize) -> &'static [u8] {
    std::slice::from_raw_parts((base + rva) as *const u8, n)
}

const LOADERS_PUBLIC5: [(usize, usize, usize); 11] = [
    (0x1b79581, 0x1b796e8, 0x1b79748),
    (0x1b7a481, 0x1b7a5e8, 0x1b7a648),
    (0x1b7adf7, 0x1b7af58, 0x1b7afb8),
    (0x1b7ba71, 0x1b7bbd8, 0x1b7bc38),
    (0x1b7c3e1, 0x1b7c548, 0x1b7c5a8),
    (0x1b7cca1, 0x1b7ce08, 0x1b7ce68),
    (0x1b7d701, 0x1b7d868, 0x1b7d8c8),
    (0x1b7de4c, 0x1b7dfb0, 0x1b7e010),
    (0x1b7ede1, 0x1b7ef48, 0x1b7efa8),
    (0x1b7f4a1, 0x1b7f608, 0x1b7f668),
    (0x1b7fc41, 0x1b7fda8, 0x1b7fe08),
];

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

fn stub(ctor: usize, append: usize, kind_ptr: u32) -> Vec<u8> {
    let mut c: Vec<u8> = vec![0x57, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xcf]; // push rdi ; sub rsp,20h ; mov rdi,rcx
    let call = |c: &mut Vec<u8>, f: usize| {
        c.extend_from_slice(&[0x48, 0xb8]);
        c.extend_from_slice(&(f as u64).to_le_bytes());
        c.extend_from_slice(&[0xff, 0xd0]); // mov rax,f ; call rax
    };
    call(&mut c, ctor);
    c.extend_from_slice(&[0x48, 0x83, 0xbb]); // cmp qword [rbx+kind_len],0
    c.extend_from_slice(&(kind_ptr + 8).to_le_bytes());
    c.push(0);
    let je_at = c.len();
    c.extend_from_slice(&[0x74, 0x00]); // je done
    c.extend_from_slice(&[0x48, 0x89, 0xf9]); // mov rcx,rdi
    let lea_at = c.len();
    c.extend_from_slice(&[0x48, 0x8d, 0x15, 0, 0, 0, 0]); // lea rdx,[rip+underscore]
    call(&mut c, append);
    c.extend_from_slice(&[0x48, 0x89, 0xf9]); // mov rcx,rdi
    c.extend_from_slice(&[0x48, 0x8b, 0x93]); // mov rdx,[rbx+kind_ptr]
    c.extend_from_slice(&kind_ptr.to_le_bytes());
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
pub unsafe fn apply(base: usize, build: u32) -> Result<(usize, String), String> {
    // 27236198 and 27267753 keep the kind string 0x150 bytes after the first string.
    // In 27267753 the parser anchors both reads 0x20 further from rbx.
    let (kind_check, kind_disp, string_ctor, string_append, kind_ptr, loaders) = match build {
        crate::BUILD_STAGING2 => (RVA_KIND_CHECK, 0x30, RVA_STRING_CTOR, RVA_STRING_APPEND, 0x170, &LOADERS_STAGING2),
        crate::BUILD_STAGING3 => (0x579684, 0x30, 0xe0d750, 0x1afe1b0, 0x150, &LOADERS_STAGING3),
        crate::BUILD_STAGING4 => (0x5aa9e4, 0x10, 0xe2de40, 0x1b0e710, 0x150, &LOADERS_STAGING4),
        crate::BUILD_PUBLIC2 => (0x5e2ae4, 0x10, 0xe688c0, 0x1b4e510, 0x150, &LOADERS_PUBLIC2),
        crate::BUILD_PUBLIC3 => (0x650ac4, 0x10, 0xed1dc0, 0x1bc8a50, 0x150, &LOADERS_PUBLIC3),
        crate::BUILD_PUBLIC4 => (0x650ac4, 0x10, 0xed1e00, 0x1bc9610, 0x150, &LOADERS_PUBLIC4),
        crate::BUILD_PUBLIC5 => (0x6d434c, 0, 0xf2c350, 0x1cb53b0, 0x150, &LOADERS_PUBLIC5),
        _ => return Err(format!("variants are unavailable on build {build}")),
    };
    let pe = base + *((base + 0x3c) as *const u32) as usize;
    let image = *((pe + 0x18 + 56) as *const u32) as usize;
    let kind_branch = if build == crate::BUILD_PUBLIC5 { 10 } else { 8 };
    if build == crate::BUILD_PUBLIC5 {
        if rd(base, kind_check, 12) != [72, 139, 187, 0, 255, 255, 255, 72, 133, 255, 15, 133] { return Err("changed machine kind test".into()); }
    } else if rd(base, kind_check, 8) != [0x48, 0x83, 0xbb, kind_disp, 0xff, 0xff, 0xff, 0x00] || rd(base, kind_check + 8, 2) != [0x0f, 0x85] {
        return Err(format!("the row parser's kind check at {kind_check:#x} is not the expected code"));
    }
    if rd(base, string_ctor, 8) != CTOR_HEAD || rd(base, string_append, 9) != APPEND_HEAD {
        return Err(format!("std::string constructor or append ({string_ctor:#x}, {string_append:#x}) is not the expected code"));
    }
    let mut already = 0;
    for (k, (je, call, row)) in loaders.iter().enumerate() {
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
        let r14 = build == crate::BUILD_PUBLIC5 && *je == 0x1b7ba71;
        if sh[..3] != [0x49, 0x39, if r14 {0xde} else {0xdd}] || sh[3..5] != [0x0f, 0x84] {
            return Err(format!("loader {k}: the test after the slot test ({:#x}) is not `cmp r13,rbx ; je rel32`", je + 6));
        }
        if rd(base, *row, 3) != [0x4c, 0x89, if r14 {0xf2} else {0xea}] { // mov rdx,r13
            return Err(format!("loader {k}: file resolver at {row:#x} did not use the first row"));
        }
        let c = rd(base, *call, 5);
        let target = (*call as i64 + 5 + i32::from_le_bytes(c[1..5].try_into().unwrap()) as i64) as usize;
        if c[0] != 0xe8 || target != string_ctor {
            return Err(format!("loader {k}: the call at {call:#x} is not `call {string_ctor:#x}`"));
        }
    }
    let page = alloc_near(base, image).ok_or("no memory near the exe for the stub")?;
    let code = stub(base + string_ctor, base + string_append, kind_ptr);
    std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    let mut n = 0;
    write(base + kind_check + kind_branch, &[0x90; 6])?;
    n += 1;
    for (je, call, row) in loaders.iter() {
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
    Ok((n, format!("row parser's kind refusal removed, {} loaders reload each spawn ({} already by always_load), explicit files are resolved per row, class names get _<kind> from a stub at {:#x}", loaders.len(), already, page)))
}
