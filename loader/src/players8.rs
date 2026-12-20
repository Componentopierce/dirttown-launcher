//! players8.rs: let a Dirt Town host take up to 8 players instead of 4. In memory only.
//!
//! Full game, Steam app 5275590, build 27140130 (exe 0.1.0-32f1c090b71d, PE time stamp 0x6b128eec,
//! SizeOfImage 0x276a000, SHA-256 2c00bcf74f0c00ba3afa26fb5290cf8ffe9e77e64d12885ad0e3b2d5cff731ee).
//! Written 2026-12-04. Notes and test results: docs/ONLINE_PLAYERS.md.
//!
//! What it changes (all found by byte pattern, each checked before it is written):
//!
//! 1. HOST ONLY, the one change that matters. In the hello handler (function RVA 0xb50db0) the
//!    host hands a joiner the lowest free player id and turns it away when that id is over 3:
//!        RVA 0xb53d7e  lea rax,[rsp+250h] ; mov [rsp+70h],rax
//!        RVA 0xb53d8b  cmp r8d,3          ; 41 83 f8 03   <- the 03 becomes players-1
//!        RVA 0xb53d8f  jg  turned_away
//!    The stock game already keeps 8 of everything a player needs (8 walker figures, 8-entry
//!    tables, an 8-bit link mask), so ids 4..7 work with no other change. Joiners need no patch:
//!    seven unpatched copies joined a patched host as players 1..7 (tested 2026-12-04).
//!
//! 2. HOST, messages only. The turned-away block loads the count twice ("mov edx,4"), for the log
//!    line "the session holds %d players" and for the joiner's "the game is full: N players are
//!    in". Both immediates become `players`.
//!
//! 3. EVERY PEER, optional, looks only: the start ring. A joiner stands on a ring round the
//!    host's start, at angle (id-1) * 2*pi / 3 (function RVA 0x489440), so ids 4..7 land on the
//!    spots of ids 1..3. `ring_spots` retargets the divisor's rip-relative operand to a float of
//!    that value found in .rdata (7.0 for 8 players). Each peer works out its own spot, so this
//!    one must run on every peer to have its full effect. Harmless when only some have it.
//!
//! 4. EVERY PEER, optional, looks only: the player colours (name tags, arrows). The game picks
//!    `table[id % 4]` from 4 colours (function RVA 0xd94a90, table RVA 0x1bf7800: orange, blue,
//!    green, magenta), so players 4..7 show in the colours of 0..3. With `looks` the function
//!    becomes `table8[id & 7]` over a new 8-entry table (the 4 stock colours, then yellow, cyan,
//!    red, violet) kept in a page allocated near the exe, and the one other user of the table
//!    (RVA 0xdbc317, a machine's owner colour, `(b + 3) & 3`) becomes `(b + 7) & 7` on the same
//!    table. A peer without it just sees the stock four.
//!
//! Not changed, and why: the Steam lobby is made with room for 250 already (CreateLobby(type 3,
//! 250), RVA 0x11babb0), crew pay clamps to the last figure of world.toml's `[pay] crew` (4
//! figures; a mod may add more), players 5..8 wear the outfits of 1..4 (avatar.toml has 3
//! `[[figure.outfit]]` and the game wraps round them; a mod may add more).
//!
//! More than 8 is not on offer: the tables hold 8, the world builds 8 walkers and the link mask
//! is one byte. `apply` refuses anything over 8.
//!
//! Use from the loader, once, before a session starts (the host's site screen is early enough):
//!
//!     match unsafe { players8::apply(exe_base, 8, true) } {   // true: parts 3 and 4 too
//!         Ok(r) => log(&r.summary()),
//!         Err(e) => log(&format!("players8: not applied: {e}")),
//!     }
//!
//! It stands down (Err, nothing written) on any other build, or when a pattern does not match
//! exactly once.

#![allow(dead_code)]

pub const BUILD_PE_TIMESTAMP: u32 = 0x6b12_8eec;
pub const BUILD_IMAGE_SIZE: u32 = 0x0276_a000;
pub const MAX_PLAYERS: u8 = 8;

/// One build's join check and turned-away block (2026-12-06: Steam staging 27184849 added). The ring and colour
/// patterns match both builds as they are; the join check's frame code changed (staging keeps the `lea` in r15 and
/// drops the store), so each build has its own pattern. Same patch: the cmp's 03 and the two `mov edx,4`.
pub struct Build {
    pub id: u32,
    pub stamp: u32,
    pub image_size: u32,
    /// the join check pattern, ending with `cmp r8d,3 ; jg rel32` (0f 8f)
    pub cap: &'static [u8],
    /// offset of the `cmp r8d,3` in `cap`; the jg's rel32 follows 6 bytes on
    pub cap_cmp_at: usize,
    /// the turned-away block's bytes from +AWAY_MID_AT, ending with the second `mov edx,` opcode (ba)
    pub away_mid: &'static [u8],
    /// the owner colour site: add r,3 ; and r,3 ; lea ..,[r+r*2] ; lea ..,[rip+table] (register differs per build)
    pub colour_use: &'static [u8; 13],
}
pub const BUILDS: [Build; 9] = [
    // public 27140130: lea rax,[rsp+250h] ; mov [rsp+70h],rax ; cmp r8d,3 ; jg (RVA 0xb53d8b)
    Build { id: 27140130, stamp: 0x6b12_8eec, image_size: 0x0276_a000, cap: &CAP_PATTERN, cap_cmp_at: 13, away_mid: &AWAY_MID, colour_use: &COLOUR_USE },
    // staging 27184849: lea r15,[rsp+250h] ; cmp r8d,3 ; jg (RVA 0xb9487a, function 0xb91780 = public 0xb50db0);
    // turned away at 0xb97050: mov edx,4 ; lea rcx ; call ; mov rdi,[rsp+80h] ; mov dword [rbx+8],-1 ; mov edx,4
    Build { id: 27184849, stamp: 0x6b15_7f54, image_size: 0x027f_5000, cap: &CAP_PATTERN_STAGING, cap_cmp_at: 8, away_mid: &AWAY_MID_STAGING, colour_use: &COLOUR_USE },
    // staging2 27212622 (2026-12-07): mov [rsp+88h],rax ; cmp r8d,3 ; jg (RVA 0xaddd4e, hello handler 0xadb6c0);
    // turned away at 0xae11aa: mov edx,4 ; lea rcx ; call ; mov dword [rbx+8],-1 ; lea rax,[rsp+270h] ; mov edx,4
    Build { id: 27212622, stamp: 0x6b17_0c28, image_size: 0x020e_8000, cap: &CAP_PATTERN_STAGING2, cap_cmp_at: 8, away_mid: &AWAY_MID_STAGING2, colour_use: &COLOUR_USE_STAGING2 },
    Build { id: 27236198, stamp: 0x6b18_2d9d, image_size: 0x0211_6000, cap: &CAP_PATTERN_STAGING3, cap_cmp_at: 8, away_mid: &AWAY_MID_STAGING3, colour_use: &COLOUR_USE_STAGING2 },
    // The staging 27267753 executable retains these instruction sequences at new RVAs.
    Build { id: 27267753, stamp: 0x6b19_a344, image_size: 0x0212_c000, cap: &CAP_PATTERN_STAGING3, cap_cmp_at: 8, away_mid: &AWAY_MID_STAGING3, colour_use: &COLOUR_USE_STAGING2 },
    // public 27290801 (2026-12-10): the same sequences as 27267753.
    Build { id: 27290801, stamp: 0x6b1a_bb12, image_size: 0x0217_3000, cap: &CAP_PATTERN_STAGING3, cap_cmp_at: 8, away_mid: &AWAY_MID_STAGING3, colour_use: &COLOUR_USE_STAGING2 },
    // December 13 uses cmp r10d,3 followed by jle, test sil,sil, jne.
    Build { id: 27345207, stamp: 0x6b1d_9278, image_size: 0x021f_b000, cap: &[0x8d, 0x51, 0x18, 0x49, 0x39, 0xd0, 0x75, 0xa8, 0x41, 0x83, 0xfa, 0x3, 0x7e, 0x9, 0x40, 0x84, 0xf6, 0xf, 0x85], cap_cmp_at: 8, away_mid: &[0x2, 0x0, 0x0, 0x4c, 0x8d, 0xa4, 0x24, 0x60, 0x2, 0x0, 0x0, 0xe8, 0x63, 0x65, 0xe2, 0x0, 0x48, 0x8b, 0xbc, 0x24, 0x88, 0x0, 0x0, 0x0, 0xba], colour_use: &COLOUR_USE_STAGING2 },
    Build { id: 27366926, stamp: 0x6b1f_24c2, image_size: 0x021f_c000, cap: &[0x8d, 0x51, 0x18, 0x49, 0x39, 0xd0, 0x75, 0xa8, 0x41, 0x83, 0xfa, 0x3, 0x7e, 0x9, 0x40, 0x84, 0xf6, 0xf, 0x85], cap_cmp_at: 8, away_mid: &[0x2, 0x0, 0x0, 0x4c, 0x8d, 0xa4, 0x24, 0x60, 0x2, 0x0, 0x0, 0xe8, 0xe3, 0x70, 0xe2, 0x0, 0x48, 0x8b, 0xbc, 0x24, 0x88, 0x0, 0x0, 0x0, 0xba], colour_use: &COLOUR_USE_STAGING2 },
    Build { id: 27535554, stamp: 0x6b26_da3e, image_size: 0x0230_5000, cap: &[141, 82, 24, 76, 57, 202, 117, 168, 65, 131, 253, 3, 126, 9, 64, 132, 246, 15, 133], cap_cmp_at: 8, away_mid: &[72, 141, 132, 36, 144, 2, 0, 0, 72, 137, 132, 36, 128, 0, 0, 0, 232, 240, 203, 237, 0, 72, 141, 132, 36, 200, 2, 0, 0, 186], colour_use: &COLOUR_USE_STAGING2 },
];
const CAP_PATTERN_STAGING3: [u8; 14] = [0x4c, 0x8d, 0xa4, 0x24, 0x60, 0x02, 0x00, 0x00, 0x41, 0x83, 0xf8, 0x03, 0x0f, 0x8f];
const AWAY_MID_STAGING3: [u8; 17] = [0x48, 0x8b, 0xbc, 0x24, 0xd0, 0x00, 0x00, 0x00, 0x41, 0xc7, 0x46, 0x08, 0xff, 0xff, 0xff, 0xff, 0xba];
const CAP_PATTERN_STAGING2: [u8; 14] = [0x48, 0x89, 0x84, 0x24, 0x88, 0x00, 0x00, 0x00, 0x41, 0x83, 0xf8, 0x03, 0x0f, 0x8f];
const AWAY_MID_STAGING2: [u8; 16] = [0xc7, 0x43, 0x08, 0xff, 0xff, 0xff, 0xff, 0x48, 0x8d, 0x84, 0x24, 0x70, 0x02, 0x00, 0x00, 0xba];
/// add eax,3 ; and eax,3 ; lea rdx,[rax+rax*2] ; lea rax,[rip+table] (0xd61362 in staging2)
const COLOUR_USE_STAGING2: [u8; 13] = [0x83, 0xc0, 0x03, 0x83, 0xe0, 0x03, 0x48, 0x8d, 0x14, 0x40, 0x48, 0x8d, 0x05];
const CAP_PATTERN_STAGING: [u8; 14] = [0x4c, 0x8d, 0xbc, 0x24, 0x50, 0x02, 0x00, 0x00, 0x41, 0x83, 0xf8, 0x03, 0x0f, 0x8f];
const AWAY_MID_STAGING: [u8; 16] = [0x48, 0x8b, 0xbc, 0x24, 0x80, 0x00, 0x00, 0x00, 0xc7, 0x43, 0x08, 0xff, 0xff, 0xff, 0xff, 0xba];

/// lea rax,[rsp+250h] ; mov [rsp+70h],rax ; cmp r8d,3 ; jg rel32
const CAP_PATTERN: [u8; 19] = [
    0x48, 0x8d, 0x84, 0x24, 0x50, 0x02, 0x00, 0x00, 0x48, 0x89, 0x44, 0x24, 0x70, 0x41, 0x83, 0xf8, 0x03, 0x0f, 0x8f,
];
const CAP_IMM_AT: usize = 16; // the 03
const CAP_JG_REL_AT: usize = 19; // rel32 of the jg

/// The turned-away block: mov edx,4 ; lea rcx,[rip+..] ; call .. ; mov rsi,[rsp+78h] ;
/// mov dword [rbx+8],-1 ; mov edx,4
// 27236198 welcome: load the assigned ID; subtract one; compare the unsigned result with 2.
// The unchanged unsigned branch rejects zero by wraparound and every ID above the configured maximum.
const GUEST_WELCOME_STAGING3: [u8; 15] = [
    0x8b, 0xb4, 0x24, 0x90, 0x01, 0x00, 0x00, 0x8d, 0x46, 0xff, 0x83, 0xf8, 0x02, 0x0f, 0x87,
];
const GUEST_WELCOME_LIMIT_AT: usize = 12;
// The roster parser already retains IDs up to seven and drops IDs beyond its walker array.
// This later comparison only chooses whether to log the old four-seat warning.
const GUEST_ROSTER_DIAGNOSTIC_STAGING3: [u8; 21] = [
    0x45, 0x31, 0xc9, 0x41, 0x83, 0xfc, 0x03, 0x76, 0x15, 0x41, 0xb8,
    0x04, 0x00, 0x00, 0x00, 0x44, 0x89, 0xe2, 0x48, 0x8d, 0x0d,
];
const GUEST_REFUSAL_STAGING3: [u8; 11] = [0x41, 0xb8, 0x04, 0x00, 0x00, 0x00, 0x89, 0xf2, 0x48, 0x8d, 0x0d];

const AWAY_HEAD: [u8; 8] = [0xba, 0x04, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x0d];
const AWAY_MID: [u8; 13] = [0x48, 0x8b, 0x74, 0x24, 0x78, 0xc7, 0x43, 0x08, 0xff, 0xff, 0xff, 0xff, 0xba];
const AWAY_MID_AT: usize = 17;
const AWAY_IMM1_AT: usize = 1;
const AWAY_IMM2_AT: usize = 30;

/// The ring spot: test edx,edx ; jle ; lea r8d,[rdx-1] ; lea rdx,[rsp+2ch] ; mov [rsp+40h],rcx ;
/// vcvtsi2ss xmm0,xmm0,r8d ; lea r8,[rsp+28h] ; vmulss xmm0,xmm0,[rip+A] ; vdivss xmm0,xmm0,[rip+B]
const RING_PATTERN: [u8; 30] = [
    0x85, 0xd2, 0x7e, 0x5a, 0x44, 0x8d, 0x42, 0xff, 0x48, 0x8d, 0x54, 0x24, 0x2c, 0x48, 0x89, 0x4c, 0x24, 0x40, 0xc4,
    0xc1, 0x7a, 0x2a, 0xc0, 0x4c, 0x8d, 0x44, 0x24, 0x28, 0xc5, 0xfa,
];
// after the pattern: 59 05 <rel32 A> c5 fa 5e 05 <rel32 B>
const RING_TAIL_AT: usize = 30;

/// The colour pick: mov edx,ecx ; sar edx,31 ; shr edx,30 ; lea eax,[rcx+rdx] ; and eax,3 ;
/// sub eax,edx ; cdqe ; lea rdx,[rax+rax*2] ; lea rax,[rip+table] ; lea rax,[rax+rdx*4] ; ret
const COLOUR_FN: [u8; 25] = [
    0x89, 0xca, 0xc1, 0xfa, 0x1f, 0xc1, 0xea, 0x1e, 0x8d, 0x04, 0x11, 0x83, 0xe0, 0x03, 0x29, 0xd0, 0x48, 0x98, 0x48,
    0x8d, 0x14, 0x40, 0x48, 0x8d, 0x05,
];
const COLOUR_FN_TAIL: [u8; 5] = [0x48, 0x8d, 0x04, 0x90, 0xc3]; // after the rel32
const COLOUR_FN_LEN: usize = 34;
/// The owner colour: add edx,3 ; and edx,3 ; lea rcx,[rdx+rdx*2] ; lea rdx,[rip+table]
const COLOUR_USE: [u8; 13] = [0x83, 0xc2, 0x03, 0x83, 0xe2, 0x03, 0x48, 0x8d, 0x0c, 0x52, 0x48, 0x8d, 0x15];
/// Colours for players 4..7: yellow, cyan, red, violet
const MORE_COLOURS: [[f32; 3]; 4] = [[1.0, 0.85, 0.10], [0.10, 0.90, 0.90], [0.95, 0.15, 0.20], [0.60, 0.45, 1.00]];

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// RVA of the `cmp r8d,3` instruction
    pub cap_cmp_rva: u32,
    /// RVA of the turned-away block, when its bytes are as expected
    pub away_rva: Option<u32>,
    /// Immediate operands for the guest welcome range and its refusal message.
    pub guest_welcome: Option<(u32, u32)>,
    /// Immediate operands for the diagnostic that follows native roster validation.
    pub guest_roster_diagnostic: Option<(u32, u32)>,
    /// RVA of the divisor operand's rel32 and of the instruction's end, when the ring code is as expected
    pub ring_rel_rva: Option<u32>,
    /// RVAs of the colour function, of the owner colour site and of the 4-colour table, when all agree
    pub colours: Option<(u32, u32, u32)>,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub players: u8,
    pub found: Found,
    pub messages: bool,
    pub ring: bool,
    pub colours: bool,
}

impl Report {
    pub fn summary(&self) -> String {
        format!(
            "players8: the host takes {} players (join check at RVA 0x{:x}); full-game messages {}; start ring {}; player colours {}; guest welcome range {}",
            self.players,
            self.found.cap_cmp_rva,
            if self.messages { "patched" } else { "left" },
            if self.ring { "widened" } else { "left" },
            if self.colours { "8" } else { "left at 4" },
            self.found.guest_welcome.map_or_else(|| "stock".to_owned(), |_| format!("1..={}", self.players - 1))
        )
    }
}

fn find_all(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() || hay.len() < needle.len() {
        return out;
    }
    let first = needle[0];
    let last = hay.len() - needle.len();
    let mut i = 0;
    while i <= last {
        if hay[i] == first && &hay[i..i + needle.len()] == needle {
            out.push(i);
        }
        i += 1;
    }
    out
}

/// Find the patch points in the .text bytes. `text_rva` is the section's RVA.
pub fn find(text: &[u8], text_rva: u32, b: &Build) -> Result<Found, String> {
    let cap_jg_rel_at = b.cap_cmp_at + if matches!(b.id, 27345207 | 27366926 | 27535554) { 11 } else { 6 };
    let away_imm2_at = AWAY_MID_AT + b.away_mid.len();
    let hits = find_all(text, b.cap);
    if hits.len() != 1 {
        return Err(format!("the join check pattern matched {} times, wanted 1", hits.len()));
    }
    let at = hits[0];
    if at + cap_jg_rel_at + 4 > text.len() {
        return Err("the join check sits at the section's end".into());
    }
    let rel = i32::from_le_bytes(text[at + cap_jg_rel_at..at + cap_jg_rel_at + 4].try_into().unwrap());
    let away = (at as i64 + cap_jg_rel_at as i64 + 4 + rel as i64) as usize + if b.id == 27535554 { 8 } else { 0 };
    let away_ok = away + away_imm2_at + 5 <= text.len()
        && text[away..away + AWAY_HEAD.len()] == AWAY_HEAD
        && text[away + AWAY_MID_AT..away + AWAY_MID_AT + b.away_mid.len()] == *b.away_mid
        && text[away + away_imm2_at] == 0x04;
    let ring = {
        let r = find_all(text, &RING_PATTERN);
        if r.len() == 1 {
            let t = r[0] + RING_TAIL_AT;
            if t + 16 <= text.len() && text[t..t + 2] == [0x59, 0x05] && text[t + 6..t + 10] == [0xc5, 0xfa, 0x5e, 0x05] {
                Some(text_rva + (t + 10) as u32)
            } else {
                None
            }
        } else {
            None
        }
    };
    let colours = {
        let f = find_all(text, &COLOUR_FN);
        let u = find_all(text, b.colour_use);
        if f.len() == 1 && u.len() == 1 {
            let (f, u) = (f[0], u[0]);
            let rel_at = |at: usize| i32::from_le_bytes(text[at..at + 4].try_into().unwrap()) as i64;
            let ft = text_rva as i64 + (f + COLOUR_FN.len() + 4) as i64 + rel_at(f + COLOUR_FN.len());
            let ut = text_rva as i64 + (u + COLOUR_USE.len() + 4) as i64 + rel_at(u + COLOUR_USE.len());
            let tail = f + COLOUR_FN.len() + 4;
            if ft == ut && text[tail..tail + COLOUR_FN_TAIL.len()] == COLOUR_FN_TAIL {
                Some((text_rva + f as u32, text_rva + u as u32, ft as u32))
            } else {
                None
            }
        } else {
            None
        }
    };
    let guest_checks = match b.id {
        27236198 => Some((0xad1ec4, 0xaf4ac4)),
        27267753 => Some((0xaf4ec4, 0xb17ac4)),
        27290801 => Some((0xb2ee84, 0xb51a84)),
        27345207 => Some((0xba1aa4, 0xbc4ce2)),
        27366926 => Some((0xba1ae4, 0xbc4d22)),
        27535554 => Some((0xbff9d2, 0xc1d230)),
        _ => None,
    };
    let guest_welcome = if let Some((welcome_rva, _)) = guest_checks {
        let (welcome, limit_at, rejection): (&[u8], usize, &[u8]) = if matches!(b.id, 27345207 | 27366926 | 27535554) {
            // This build reads the guest slot into r9d instead of esi.
            (&[0x44,0x8b,0x8c,0x24,0xb0,1,0,0,0x41,0x8d,0x41,0xff,0x83,0xf8,2,0x0f,0x87], 14,
             &[0x41,0xb8,4,0,0,0,0x44,0x89,0xca,0x48,0x8d,0x0d])
        } else {
            (&GUEST_WELCOME_STAGING3, GUEST_WELCOME_LIMIT_AT, &GUEST_REFUSAL_STAGING3)
        };
        let hits = find_all(text, welcome);
        let [at] = hits.as_slice() else {
            return Err(format!("the guest welcome capacity matched {} times, wanted 1", hits.len()));
        };
        let rel_at = *at + welcome.len();
        let target = text.get(rel_at..rel_at + 4)
            .map(|disp| (rel_at as i64 + 4 + i32::from_le_bytes(disp.try_into().unwrap()) as i64) as usize)
            .ok_or("the guest welcome capacity branch is incomplete")?;
        let refusal = text.get(target..target.saturating_add(rejection.len()));
        if text_rva + *at as u32 != welcome_rva || refusal != Some(rejection) {
            return Err("the guest welcome capacity or rejection path is different from stock".into());
        }
        Some((text_rva + (*at + limit_at) as u32, text_rva + (target + 2) as u32))
    } else {
        None
    };
    let guest_roster_diagnostic = if b.id == 27535554 {
        let at = 0xc1d230 - text_rva as usize;
        let refusal = 0xc1f290 - text_rva as usize;
        if text.get(at..at+9) != Some(&[131, 254, 3, 15, 135, 87, 32, 0, 0][..]) || text.get(refusal..refusal+13) != Some(&[73, 137, 193, 65, 184, 4, 0, 0, 0, 137, 242, 72, 141][..]) {
            return Err("roster diagnostic mismatch".into());
        }
        Some((0xc1d232, 0xc1f295))
    } else if let Some((_, roster_rva)) = guest_checks {
        let hits = find_all(text, &GUEST_ROSTER_DIAGNOSTIC_STAGING3);
        let [at] = hits.as_slice() else {
            return Err(format!("the roster diagnostic matched {} times, wanted 1", hits.len()));
        };
        if text_rva + *at as u32 != roster_rva {
            return Err("the roster diagnostic is at an unexpected address".into());
        }
        Some((text_rva + (*at + 6) as u32, text_rva + (*at + 11) as u32))
    } else {
        None
    };
    Ok(Found {
        guest_welcome,
        guest_roster_diagnostic,
        cap_cmp_rva: text_rva + (at + b.cap_cmp_at) as u32,
        away_rva: if away_ok { Some(text_rva + away as u32) } else { None },
        ring_rel_rva: ring,
        colours,
    })
}

#[cfg(windows)]
mod win {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn VirtualProtect(addr: *mut u8, size: usize, new: u32, old: *mut u32) -> i32;
        pub fn FlushInstructionCache(process: isize, addr: *const u8, size: usize) -> i32;
        pub fn GetCurrentProcess() -> isize;
        pub fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    }
    pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    pub const PAGE_READWRITE: u32 = 0x04;
    pub const MEM_COMMIT_RESERVE: u32 = 0x3000;

    /// One page within reach of a rip-relative operand anywhere in the image (2 GB).
    pub unsafe fn alloc_near(image: *mut u8, image_size: usize) -> Option<*mut u8> {
        let base = image as usize;
        let step = 0x10000usize;
        let span = 0x7000_0000usize;
        let mut d = step;
        while d < span {
            for cand in [base.wrapping_add(image_size).wrapping_add(d), base.wrapping_sub(d)] {
                let cand = cand & !(step - 1);
                let p = VirtualAlloc(cand as *mut u8, 4096, MEM_COMMIT_RESERVE, PAGE_READWRITE);
                if !p.is_null() {
                    let far = (p as i64 - base as i64).abs().max((p as i64 - (base + image_size) as i64).abs());
                    if far < 0x7fff_0000 {
                        return Some(p);
                    }
                }
            }
            d += step * 16;
        }
        None
    }

    pub unsafe fn write(at: *mut u8, bytes: &[u8]) -> Result<(), String> {
        let mut old = 0u32;
        if VirtualProtect(at, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err("VirtualProtect failed".into());
        }
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        let mut back = 0u32;
        VirtualProtect(at, bytes.len(), old, &mut back);
        FlushInstructionCache(GetCurrentProcess(), at, bytes.len());
        Ok(())
    }
}

/// The sections of a loaded image: (name, rva, virtual size). Also checks the build.
unsafe fn sections(exe: *const u8) -> Result<(Vec<([u8; 8], u32, u32)>, &'static Build), String> {
    let rd32 = |o: usize| u32::from_le_bytes(core::slice::from_raw_parts(exe.add(o), 4).try_into().unwrap());
    let rd16 = |o: usize| u16::from_le_bytes(core::slice::from_raw_parts(exe.add(o), 2).try_into().unwrap());
    if rd16(0) != 0x5a4d {
        return Err("no MZ header".into());
    }
    let pe = rd32(0x3c) as usize;
    if rd32(pe) != 0x0000_4550 {
        return Err("no PE header".into());
    }
    let stamp = rd32(pe + 8);
    let nsec = rd16(pe + 6) as usize;
    let opt = pe + 24;
    let opt_size = rd16(pe + 20) as usize;
    let image_size = rd32(opt + 56);
    let Some(build) = BUILDS.iter().find(|b| b.stamp == stamp && b.image_size == image_size) else {
        return Err(format!(
            "unknown build (time stamp {stamp:08x}, image size {image_size:x}); no eight-player patch applied"
        ));
    };
    let mut out = Vec::new();
    for i in 0..nsec {
        let s = opt + opt_size + i * 40;
        let mut name = [0u8; 8];
        name.copy_from_slice(core::slice::from_raw_parts(exe.add(s), 8));
        out.push((name, rd32(s + 12), rd32(s + 8)));
    }
    Ok((out, build))
}

/// Apply to the running game. `exe` is the module base of dirttown.exe. `players` is 5..=8.
/// `looks` also widens the start ring to `players - 1` spots and the player colours to 8 (every
/// peer should run those parts). Nothing is written unless the build and the join check pattern
/// are as expected.
#[cfg(windows)]
pub unsafe fn apply(exe: *mut u8, players: u8, looks: bool) -> Result<Report, String> {
    let ring = looks;
    if !(5..=MAX_PLAYERS).contains(&players) {
        return Err(format!("players must be 5..={MAX_PLAYERS}, got {players}"));
    }
    let (secs, build) = sections(exe)?;
    let (_, text_rva, text_size) =
        *secs.iter().find(|s| &s.0[..5] == b".text").ok_or_else(|| "no .text section".to_string())?;
    let text = core::slice::from_raw_parts(exe.add(text_rva as usize), text_size as usize);
    let found = find(text, text_rva, build)?;
    // 1. the join check
    win::write(exe.add(found.cap_cmp_rva as usize + 3), &[players - 1])?;
    // 2. the exact-build welcome range. The host's data-stamp check remains on its normal path.
    if let Some((limit, message)) = found.guest_welcome {
        win::write(exe.add(limit as usize), &[players - 2])?;
        win::write(exe.add(message as usize), &[players])?;
    }
    if let Some((limit, message)) = found.guest_roster_diagnostic {
        win::write(exe.add(limit as usize), &[players - 1])?;
        win::write(exe.add(message as usize), &[players])?;
    }
    // 3. the messages
    let mut messages = false;
    if let Some(a) = found.away_rva {
        win::write(exe.add(a as usize + AWAY_IMM1_AT), &[players])?;
        win::write(exe.add(a as usize + AWAY_MID_AT + build.away_mid.len()), &[players])?;
        messages = true;
    }
    // 3. the start ring
    let mut ring_done = false;
    if ring {
        if let (Some(rel_rva), Some((_, rd_rva, rd_size))) =
            (found.ring_rel_rva, secs.iter().find(|s| &s.0[..6] == b".rdata").copied())
        {
            let cur = i32::from_le_bytes(core::slice::from_raw_parts(exe.add(rel_rva as usize), 4).try_into().unwrap());
            let cur_target = (rel_rva as i64 + 4 + cur as i64) as usize;
            let cur_val = f32::from_le_bytes(core::slice::from_raw_parts(exe.add(cur_target), 4).try_into().unwrap());
            if cur_val == 3.0 {
                let want = ((players - 1) as f32).to_le_bytes();
                let rd = core::slice::from_raw_parts(exe.add(rd_rva as usize), rd_size as usize);
                let mut i = 0usize;
                while i + 4 <= rd.len() {
                    if rd[i..i + 4] == want {
                        let new_rel = (rd_rva as i64 + i as i64) - (rel_rva as i64 + 4);
                        win::write(exe.add(rel_rva as usize), &(new_rel as i32).to_le_bytes())?;
                        ring_done = true;
                        break;
                    }
                    i += 4;
                }
            }
        }
    }
    // 4. the player colours
    let mut colours_done = false;
    if looks {
        if let Some((fn_rva, use_rva, table_rva)) = found.colours {
            if let Some(page) = win::alloc_near(exe, build.image_size as usize) {
                // the 4 stock colours, then 4 more
                core::ptr::copy_nonoverlapping(exe.add(table_rva as usize), page, 48);
                let mut o = 48usize;
                for c in MORE_COLOURS.iter() {
                    for v in c.iter() {
                        core::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), page.add(o), 4);
                        o += 4;
                    }
                }
                // mov eax,ecx ; and eax,7 ; lea rdx,[rax+rax*2] ; lea rax,[rip+table8] ; lea rax,[rax+rdx*4] ; ret
                let mut code = [0x90u8; COLOUR_FN_LEN];
                let head = [0x89u8, 0xc8, 0x83, 0xe0, 0x07, 0x48, 0x8d, 0x14, 0x40, 0x48, 0x8d, 0x05];
                code[..head.len()].copy_from_slice(&head);
                let fn_at = exe.add(fn_rva as usize);
                let rel = page as i64 - (fn_at as i64 + head.len() as i64 + 4);
                code[head.len()..head.len() + 4].copy_from_slice(&(rel as i32).to_le_bytes());
                code[head.len() + 4..head.len() + 9].copy_from_slice(&COLOUR_FN_TAIL);
                win::write(fn_at, &code)?;
                // add edx,7 ; and edx,7 ; lea rcx,[rdx+rdx*2] ; lea rdx,[rip+table8]
                let use_at = exe.add(use_rva as usize);
                win::write(use_at.add(2), &[7])?;
                win::write(use_at.add(5), &[7])?;
                let rel = page as i64 - (use_at as i64 + COLOUR_USE.len() as i64 + 4);
                win::write(use_at.add(COLOUR_USE.len()), &(rel as i32).to_le_bytes())?;
                colours_done = true;
            }
        }
    }
    Ok(Report { players, found, messages, ring: ring_done, colours: colours_done })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_native_seats_and_guest_slots_in_build_27267753() {
        let exe = std::env::var_os("DT_STAGING4_EXE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| r"F:\DirtTown-QA\stock-27267753\dirttown.exe".into());
        let bytes = std::fs::read(&exe).unwrap_or_else(|err| panic!("{}: {err}", exe.display()));
        let u16_at = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize;
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let pe = u32_at(0x3c) as usize;
        let opt = pe + 24;
        let build = BUILDS.iter().find(|build| build.id == 27267753).unwrap();
        assert_eq!(u32_at(pe + 8), build.stamp);
        assert_eq!(u32_at(opt + 56), build.image_size);
        let headers = opt + u16_at(pe + 20);
        let text_header = (0..u16_at(pe + 6))
            .map(|i| headers + 40 * i)
            .find(|at| &bytes[*at..*at + 8] == b".text\0\0\0")
            .expect(".text section");
        let text_rva = u32_at(text_header + 12);
        let text_raw = u32_at(text_header + 20) as usize;
        let text = &bytes[text_raw..text_raw + u32_at(text_header + 16) as usize];
        let verified = find(text, text_rva, build).unwrap();
        assert_eq!(verified.cap_cmp_rva, 0xb17148);
        assert_eq!(verified.away_rva, Some(0xb1c88c));
        assert_eq!(verified.guest_welcome, Some((0xaf4ed0, 0xaf525a)));
        assert_eq!(verified.guest_roster_diagnostic, Some((0xb17aca, 0xb17acf)));
        assert_eq!(verified.ring_rel_rva, Some(0x54a725));
        assert_eq!(verified.colours, Some((0xd74d60, 0xda25c8, 0x1c6be00)));

        let prior = BUILDS.iter().find(|build| build.id == 27236198).unwrap();
        assert!(find(text, text_rva, prior).is_err());
    }

    #[test]
    fn verifies_native_seats_and_guest_slots_in_build_27290801() {
        let exe = std::env::var_os("DT_PUBLIC2_EXE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| r"D:\dt_public_27290801\dirttown.exe".into());
        let Ok(bytes) = std::fs::read(&exe) else {
            eprintln!("skipped: {} is not here", exe.display());
            return;
        };
        let u16_at = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize;
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let pe = u32_at(0x3c) as usize;
        let opt = pe + 24;
        let build = BUILDS.iter().find(|build| build.id == 27290801).unwrap();
        assert_eq!(u32_at(pe + 8), build.stamp);
        assert_eq!(u32_at(opt + 56), build.image_size);
        let headers = opt + u16_at(pe + 20);
        let text_header = (0..u16_at(pe + 6))
            .map(|i| headers + 40 * i)
            .find(|at| &bytes[*at..*at + 8] == b".text\0\0\0")
            .expect(".text section");
        let text_rva = u32_at(text_header + 12);
        let text_raw = u32_at(text_header + 20) as usize;
        let text = &bytes[text_raw..text_raw + u32_at(text_header + 16) as usize];
        let v = find(text, text_rva, build).unwrap();
        println!("{v:x?}");
        assert!(v.away_rva.is_some() && v.guest_welcome.is_some() && v.guest_roster_diagnostic.is_some());
        assert!(v.ring_rel_rva.is_some() && v.colours.is_some());
    }

    #[test]
    fn verifies_native_seats_and_guest_slots_in_build_27345207() {
        let exe = std::env::var_os("DT_PUBLIC3_EXE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| r"D:\dt_public_27345207\dirttown.exe".into());
        let Ok(bytes) = std::fs::read(&exe) else {
            eprintln!("skipped: {} is not here", exe.display());
            return;
        };
        let u16_at = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) as usize;
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let pe = u32_at(0x3c) as usize;
        let opt = pe + 24;
        let build = BUILDS.iter().find(|build| build.id == 27345207).unwrap();
        assert_eq!(u32_at(pe + 8), build.stamp);
        assert_eq!(u32_at(opt + 56), build.image_size);
        let headers = opt + u16_at(pe + 20);
        let text_header = (0..u16_at(pe + 6))
            .map(|i| headers + 40 * i)
            .find(|at| &bytes[*at..*at + 8] == b".text\0\0\0")
            .expect(".text section");
        let text_rva = u32_at(text_header + 12);
        let text_raw = u32_at(text_header + 20) as usize;
        let text = &bytes[text_raw..text_raw + u32_at(text_header + 16) as usize];
        let v = find(text, text_rva, build).unwrap();
        assert_eq!(v.guest_welcome, Some((0xba1ab2, 0xba1d46)));
        assert_eq!(v.cap_cmp_rva, 0xbc567e);
        assert_eq!(v.away_rva, Some(0xbca9cc));
        assert!(v.away_rva.is_some() && v.guest_welcome.is_some() && v.guest_roster_diagnostic.is_some());
        assert!(v.ring_rel_rva.is_some() && v.colours.is_some());
    }

    /// Reads the clean exe from disk (never the Steam folder) and checks every address.
    #[test]
    fn finds_the_patch_points_in_build_27140130() {
        // 2026-12-06: the clean copy moved; D:\dt_public_27140130 holds the same exe (sha 2c00bcf7...)
        let path = [r"D:\dt_full_clean_27140130\dirttown.exe", r"D:\dt_public_27140130\dirttown.exe"]
            .into_iter().find(|p| std::path::Path::new(p).exists()).unwrap_or("none");
        let Ok(file) = std::fs::read(path) else {
            eprintln!("skipped: {path} is not here");
            return;
        };
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap());
        let pe = rd32(0x3c) as usize;
        assert_eq!(rd32(pe + 8), BUILD_PE_TIMESTAMP);
        let opt = pe + 24;
        assert_eq!(rd32(opt + 56), BUILD_IMAGE_SIZE);
        let nsec = rd16(pe + 6) as usize;
        let opt_size = rd16(pe + 20) as usize;
        let mut text = None;
        let mut rdata = None;
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            let name = &file[s..s + 8];
            let (vsize, rva, rawsize, raw) = (rd32(s + 8), rd32(s + 12), rd32(s + 16), rd32(s + 20));
            let n = vsize.min(rawsize) as usize;
            if &name[..5] == b".text" {
                text = Some((rva, &file[raw as usize..raw as usize + n]));
            }
            if &name[..6] == b".rdata" {
                rdata = Some((rva, &file[raw as usize..raw as usize + n]));
            }
        }
        let (text_rva, text) = text.unwrap();
        let f = find(text, text_rva, &BUILDS[0]).unwrap();
        assert_eq!(f.cap_cmp_rva, 0xb53d8b);
        assert_eq!(f.away_rva, Some(0xb55a82));
        assert_eq!(f.ring_rel_rva, Some(0x489475));
        assert_eq!(f.colours, Some((0xd94a90, 0xdbc317, 0x1bf7800)));
        // the bytes that would change
        let t = |rva: u32| text[(rva - text_rva) as usize];
        assert_eq!(t(0xb53d8b + 3), 3);
        assert_eq!(t(0xb55a82 + 1), 4);
        assert_eq!(t(0xb55a82 + 30), 4);
        // the ring's divisor is 3.0 today and a 7.0 exists in .rdata
        let (rd_rva, rd) = rdata.unwrap();
        let rel_at = (0x489475 - text_rva) as usize;
        let rel = i32::from_le_bytes(text[rel_at..rel_at + 4].try_into().unwrap());
        let target = (0x489475i64 + 4 + rel as i64) as u32;
        let o = (target - rd_rva) as usize;
        assert_eq!(f32::from_le_bytes(rd[o..o + 4].try_into().unwrap()), 3.0);
        let seven = 7.0f32.to_le_bytes();
        assert!((0..rd.len() / 4).any(|i| rd[i * 4..i * 4 + 4] == seven), "no 7.0 in .rdata");
        for p in 4u8..=6 {
            let v = (p as f32).to_le_bytes();
            assert!((0..rd.len() / 4).any(|i| rd[i * 4..i * 4 + 4] == v), "no {p}.0 in .rdata");
        }
    }

    /// The staging2 build 27212622 (2026-12-07), from the clean copy (never the Steam folder).
    #[test]
    fn finds_the_patch_points_in_build_27212622() {
        let path = r"D:\dt_staging_27212622\dirttown.exe";
        let Ok(file) = std::fs::read(path) else {
            eprintln!("skipped: {path} is not here");
            return;
        };
        let b = &BUILDS[2];
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap());
        let pe = rd32(0x3c) as usize;
        assert_eq!(rd32(pe + 8), b.stamp);
        let opt = pe + 24;
        assert_eq!(rd32(opt + 56), b.image_size);
        let nsec = rd16(pe + 6) as usize;
        let opt_size = rd16(pe + 20) as usize;
        let (mut text, mut rdata) = (None, None);
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            let name = &file[s..s + 8];
            let (vsize, rva, rawsize, raw) = (rd32(s + 8), rd32(s + 12), rd32(s + 16), rd32(s + 20));
            let n = vsize.min(rawsize) as usize;
            if &name[..5] == b".text" {
                text = Some((rva, &file[raw as usize..raw as usize + n]));
            }
            if &name[..6] == b".rdata" {
                rdata = Some((rva, &file[raw as usize..raw as usize + n]));
            }
        }
        let (text_rva, text) = text.unwrap();
        assert!(find(text, text_rva, &BUILDS[0]).is_err());
        assert!(find(text, text_rva, &BUILDS[1]).is_err());
        let f = find(text, text_rva, b).unwrap();
        assert_eq!(f.cap_cmp_rva, 0xaddd4e);
        assert_eq!(f.away_rva, Some(0xae11aa));
        let t = |rva: u32| text[(rva - text_rva) as usize];
        assert_eq!(t(0xaddd4e + 3), 3);
        assert_eq!(t(0xae11aa + 1), 4);
        assert_eq!(t(0xae11aa + AWAY_MID_AT as u32 + b.away_mid.len() as u32), 4);
        let ring = f.ring_rel_rva.expect("ring code");
        let (fn_rva, use_rva, table) = f.colours.expect("colour code");
        eprintln!("staging2: ring rel32 at {ring:#x}, colour fn {fn_rva:#x}, use {use_rva:#x}, table {table:#x}");
        assert_eq!((fn_rva, use_rva, table), (0xd33860, 0xd61362, 0x1c2b020));
        let (rd_rva, rd) = rdata.unwrap();
        let rel_at = (ring - text_rva) as usize;
        let rel = i32::from_le_bytes(text[rel_at..rel_at + 4].try_into().unwrap());
        let target = (ring as i64 + 4 + rel as i64) as u32;
        let o = (target - rd_rva) as usize;
        assert_eq!(f32::from_le_bytes(rd[o..o + 4].try_into().unwrap()), 3.0);
        assert!((0..rd.len() / 4).any(|i| rd[i * 4..i * 4 + 4] == 7.0f32.to_le_bytes()), "no 7.0 in .rdata");
    }

    /// The staging build 27184849 (2026-12-06), from the clean copy (never the Steam folder).
    #[test]
    fn finds_the_patch_points_in_build_27184849() {
        let path = r"D:\dt_staging_27184849\dirttown.exe";
        let Ok(file) = std::fs::read(path) else {
            eprintln!("skipped: {path} is not here");
            return;
        };
        let b = &BUILDS[1];
        let rd32 = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap());
        let pe = rd32(0x3c) as usize;
        assert_eq!(rd32(pe + 8), b.stamp);
        let opt = pe + 24;
        assert_eq!(rd32(opt + 56), b.image_size);
        let nsec = rd16(pe + 6) as usize;
        let opt_size = rd16(pe + 20) as usize;
        let (mut text, mut rdata) = (None, None);
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            let name = &file[s..s + 8];
            let (vsize, rva, rawsize, raw) = (rd32(s + 8), rd32(s + 12), rd32(s + 16), rd32(s + 20));
            let n = vsize.min(rawsize) as usize;
            if &name[..5] == b".text" {
                text = Some((rva, &file[raw as usize..raw as usize + n]));
            }
            if &name[..6] == b".rdata" {
                rdata = Some((rva, &file[raw as usize..raw as usize + n]));
            }
        }
        let (text_rva, text) = text.unwrap();
        // the public pattern is not in staging, and staging's is not in public's place
        assert!(find(text, text_rva, &BUILDS[0]).is_err());
        let f = find(text, text_rva, b).unwrap();
        assert_eq!(f.cap_cmp_rva, 0xb9487a);
        assert_eq!(f.away_rva, Some(0xb97050));
        let t = |rva: u32| text[(rva - text_rva) as usize];
        assert_eq!(t(0xb9487a + 3), 3);
        assert_eq!(t(0xb97050 + 1), 4);
        assert_eq!(t(0xb97050 + AWAY_MID_AT as u32 + b.away_mid.len() as u32), 4);
        let ring = f.ring_rel_rva.expect("ring code");
        let (fn_rva, use_rva, table) = f.colours.expect("colour code");
        eprintln!("staging: ring rel32 at {ring:#x}, colour fn {fn_rva:#x}, use {use_rva:#x}, table {table:#x}");
        let (rd_rva, rd) = rdata.unwrap();
        let rel_at = (ring - text_rva) as usize;
        let rel = i32::from_le_bytes(text[rel_at..rel_at + 4].try_into().unwrap());
        let target = (ring as i64 + 4 + rel as i64) as u32;
        let o = (target - rd_rva) as usize;
        assert_eq!(f32::from_le_bytes(rd[o..o + 4].try_into().unwrap()), 3.0);
        assert!((0..rd.len() / 4).any(|i| rd[i * 4..i * 4 + 4] == 7.0f32.to_le_bytes()), "no 7.0 in .rdata");
        // the 4 stock colours are the same in both builds
        let o = (table - rd_rva) as usize;
        let cols: Vec<f32> = (0..12).map(|i| f32::from_le_bytes(rd[o + 4 * i..o + 4 * i + 4].try_into().unwrap())).collect();
        eprintln!("staging colours {cols:?}");
        assert!(cols.iter().all(|c| (0.0..=1.0).contains(c)));
    }
}
