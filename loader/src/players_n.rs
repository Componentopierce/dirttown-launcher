//! playersN.rs: more than 8 players (9..=32) in Dirt Town. In memory only. EXPERIMENTAL.
//!
//! Full game, Steam app 5275590, build 27140130 (exe 0.1.0-32f1c090b71d, PE time stamp 0x6b128eec,
//! SizeOfImage 0x276a000). Written 2026-12-04. Notes and test results: docs/ONLINE_PLAYERS.md,
//! section "More than 8 players".
//!
//! EVERY PLAYER MUST RUN IT, WITH THE SAME NUMBER. Each copy of the game builds one walker figure
//! per player slot, and the walkers are machines: a host with 20 slots has 6 + 20 machines on
//! Flower Hill, a stock copy 6 + 8, and a joiner whose count differs does not take the host's
//! roster. (players8.rs is host only; this one is not.)
//!
//! Why 8 is the stock ceiling (all read in the exe, 2026-12-04):
//!   - the world holds 8 walker avatars (world+0x11dd8, 8 x 0x268) and builds 8 walker machines
//!     (site build, RVA 0xed6f4f, `cmp rbx,8` at 0xed73d3); player p walks machine
//!     [world+0x14b90] + p, so player 8 asks for a machine that is not there
//!     ("fatal: no machine has number 14 of 14", seen with the join check alone lifted);
//!   - the Steam id of each player is kept in world+0x15430, u64[8];
//!   - four receive tables of the net session, 8 x 0x88 each (session +0x110/+0x550/+0x990/
//!     +0xdd0), drop every message of those kinds from a player id over 7.
//!
//! What it changes (each site found by a byte pattern that must match exactly once; nothing is
//! written unless every pattern matches):
//!
//!   1. the host's join check takes `players` (as players8.rs part 1 and 2);
//!   2. a side block per world (heap, 0x3c00 bytes) holds the avatars and Steam ids of ids
//!      8..players-1. Its pointer lives in 8 bytes of padding after the avatar array
//!      (world+0x13118: only ever used as the loop end pointer, never read or written). The
//!      world constructor (0xeef562) claims and builds the extra avatars with its own loop body,
//!      the destructor (0xef7b5f) destroys them and frees the block;
//!   3. the site build gives the extra avatars their walker defaults (0xed6f1a), builds
//!      `players` walker machines (0xed73d6 count, 0xed73e4 avatar pointer), named walker_9,
//!      walker_10, ... (0xed737c; stock writes one digit); the start-point loop (0xf7bcf2,
//!      0xf7bddd) places the extra walkers too;
//!   4. the Steam id table reads and writes for ids 8.. go to the side block (0xb4ad44 leave,
//!      0xb53e4f join, 0xb55cfe redial check, 0xc7a45b, 0xc7b858 with its guard 0xc7b75d,
//!      0xfc2a2f);
//!   5. the four net receive tables take ids 8.. in a side table in this DLL: each handler's
//!      `cmp id,7 ; ja drop` (0xb56dde, 0xb578f7, 0xb58564, 0xb5afba, and the +110h handler's
//!      second way in at 0xb5b0fa) becomes a jump that hands a side id the slot the stock code
//!      would have computed; the per-player resets 0xb4aa52 (leave) and 0xb5161a clear them.
//!      The +DD0h table is the "found" frame's;
//!   6. the "found" frame decoder (0x705921) takes a "by player" field up to players-1, not 7
//!      (seen: without it every copy logged "a malformed found frame of 22 byte(s) from player 8").
//!   No direct jump in the exe lands inside any replaced range (checked over the whole .text).
//!
//! Left as stock, and what that means for ids 8 and up (read, not seen):
//!   - the link mask is one byte (link+0x69); `bt` on it says "not linked" for ids 8..31, so
//!     the host relays everything to and from them (more upload on the host; seen in the traffic);
//!   - the paint table (world+0x15470, 8 std::maps, one per player) skips ids over 7 (guard
//!     0xb2d237), and a machine owned by id 8.. takes player 0's paint (0xc82a64);
//!   - the per-player machine slot at world+0x10e10 (8 x 8 bytes, filled by a frame at 0xb58044,
//!     read unrolled for 8 at 0xf15c50 and 0xdb9af5) is not kept for ids 8..;
//!   - the load containers keep per-sender counters for 8 (guards 0xb51d42, 0x141130d3f): loads
//!     from ids 8.. are not counted there.
//!   Optional (`looks`): the start ring spreads `players - 1` spots and the tag colours come from
//!   a 32-entry table (players8.rs parts 3 and 4, widened).
//!
//! Apply it at the sideloader's entry point, before the first world is built. A world built
//! before it has no side block, and the 8 padding bytes hold whatever was there.
//!
//! It stands down (Err, nothing written) on any other build, or when a pattern does not match
//! exactly once. `rustc --edition 2021 --test playersN.rs` checks every pattern and address
//! against the clean exe (D:\dt_full_clean_27140130\dirttown.exe).
//!
//! Use once before calling the game's entry point (every player, same number):
//!
//!     match unsafe { players_n::apply(exe_base, 20, true) } {   // true: start ring + colours
//!         Ok(r) => log(&r.summary()),
//!         Err(e) => log(&format!("players_n: not applied: {e}")),
//!     }

#![allow(dead_code)]
#![allow(static_mut_refs)]

use core::arch::naked_asm;

pub const BUILD_PE_TIMESTAMP: u32 = 0x6b12_8eec;
pub const BUILD_IMAGE_SIZE: u32 = 0x0276_a000;
pub const MAX_PLAYERS: u8 = 32;

/// Extra slots a side block holds (ids 8..31)
const SIDE_MAX: usize = 24;
/// The world's 8 padding bytes after the avatar array: the side block pointer
const WORLD_SIDE_PTR: usize = 0x13118;
/// The Steam id table in the world
const WORLD_STEAM_IDS: usize = 0x15430;
/// One avatar
const AV_SIZE: usize = 0x268;
/// Side block layout
const SB_OWNER: usize = 0x00;
const SB_MAGIC: usize = 0x08;
const SB_AV: usize = 0x40;
const SB_STEAM: usize = SB_AV + SIDE_MAX * AV_SIZE;
/// Steam id of player p (p >= 8) sits at block + SB_STEAM + (p - 8) * 8 = block + SB_STEAM_M64 + p * 8
const SB_STEAM_M64: usize = SB_STEAM - 64;
const SB_SIZE: usize = 0x3c00;
const SB_MAGIC_VALUE: u64 = 0x4e50_5444_6b72_6f77; // "workDTPN"
/// One net receive slot
const NET_SLOT: usize = 0x88;
const NET_KIND: usize = SIDE_MAX * NET_SLOT;

// Jump targets in the exe, filled by `apply` (absolute addresses)
const T_CTOR_LOOP: usize = 0;
const T_CTOR_EXIT: usize = 1;
const T_DTOR_LOOP: usize = 2;
const T_DTOR_EXIT: usize = 3;
const T_INIT_LOOP: usize = 4;
const T_INIT_EXIT: usize = 5;
const T_CREATE_BACK: usize = 6;
const T_CREATE_STOP: usize = 7;
const T_NAME_BACK: usize = 8;
const T_SPAWN_CONT: usize = 9;
const T_SPAWN_EXIT: usize = 10;
const T_SID_LEAVE: usize = 11;
const T_SID_JOIN: usize = 12;
const T_SID_REDIAL: usize = 13;
const T_SID_READ1: usize = 14;
const T_SID_READ2: usize = 15;
const T_SID_READ3: usize = 16;
const T_NET_C: usize = 17;
const T_NET_C_IN: usize = 18;
const T_NET_C_DROP: usize = 19;
const T_NET_B: usize = 20;
const T_NET_B_IN: usize = 21;
const T_NET_B_DROP: usize = 22;
const T_NET_D: usize = 23;
const T_NET_D_IN: usize = 24;
const T_NET_D_DROP: usize = 25;
const T_NET_A: usize = 26;
const T_NET_A_IN: usize = 27;
const T_NET_A_DROP: usize = 28;
const T_NET_A2_DROP: usize = 29;
const T_LEAVE_CONT: usize = 30;
const T_LEAVE_SKIP: usize = 31;
const T_RESET_DO: usize = 32;
const T_RESET_SKIP: usize = 33;
const T_COUNT: usize = 34;

static mut DTPN_T: [u64; 40] = [0; 40];
/// players
static mut DTPN_N: u64 = 8;
/// players - 9: the constructor loop's counter for the extra avatars
static mut DTPN_SIDE_M1: u64 = 0;
/// (players - 8) * 0x268
static mut DTPN_SIDE_BYTES: u64 = 0;
/// the game's avatar destructor (RVA 0x18986d0)
static mut DTPN_AV_DTOR: usize = 0;
/// net receive slots of ids 8.., kinds in session order: +0x110, +0x550, +0x990, +0xdd0
static mut DTPN_NET: [u8; 4 * NET_KIND] = [0; 4 * NET_KIND];
/// side blocks handed out (world, block), so a destructor only frees what was claimed
static mut DTPN_BLOCKS: [(usize, usize); 16] = [(0, 0); 16];
static DTPN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static mut DTPN_CLAIMED: u64 = 0;
static mut DTPN_RELEASED: u64 = 0;

/// Called by the world constructor stub once the 8 stock avatars are built. Returns the block
/// (its avatars are then built by the constructor's own loop body) or null. Always sets the
/// world's side pointer.
unsafe extern "C" fn dtpn_claim(world: *mut u8) -> *mut u8 {
    let slot = world.add(WORLD_SIDE_PTR) as *mut usize;
    *slot = 0;
    let _g = match DTPN_LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let Some(free) = DTPN_BLOCKS.iter().position(|b| b.0 == 0) else { return core::ptr::null_mut() };
    let layout = std::alloc::Layout::from_size_align_unchecked(SB_SIZE, 64);
    let p = std::alloc::alloc_zeroed(layout);
    if p.is_null() {
        return p;
    }
    *(p.add(SB_OWNER) as *mut usize) = world as usize;
    *(p.add(SB_MAGIC) as *mut u64) = SB_MAGIC_VALUE;
    DTPN_BLOCKS[free] = (world as usize, p as usize);
    DTPN_CLAIMED += 1;
    *slot = p as usize;
    p
}

/// Called by the world destructor stub after the 8 stock avatars are gone.
unsafe extern "C" fn dtpn_release(world: *mut u8) {
    let slot = world.add(WORLD_SIDE_PTR) as *mut usize;
    let p = *slot;
    let _g = match DTPN_LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let Some(i) = DTPN_BLOCKS.iter().position(|b| b.0 == world as usize && b.1 == p && p != 0) else { return };
    let block = p as *mut u8;
    if *(block.add(SB_MAGIC) as *const u64) == SB_MAGIC_VALUE && DTPN_AV_DTOR != 0 {
        let dtor: unsafe extern "C" fn(*mut u8) = core::mem::transmute(DTPN_AV_DTOR);
        let n = (DTPN_N as usize).saturating_sub(8).min(SIDE_MAX);
        for k in (0..n).rev() {
            dtor(block.add(SB_AV + k * AV_SIZE));
        }
    }
    *(block.add(SB_MAGIC) as *mut u64) = 0;
    std::alloc::dealloc(block, std::alloc::Layout::from_size_align_unchecked(SB_SIZE, 64));
    DTPN_BLOCKS[i] = (0, 0);
    DTPN_RELEASED += 1;
    *slot = 0;
}

// ---- stubs. Reached by jmp from the exe (through a bounce near the exe), leave by jmp. ----
// Labels are 2..9 (LLVM reads 0/1-only labels as binary numbers).

/// World constructor, at the end of its avatar loop (`cmp rdi,-1 ; jne top`). rbx = world,
/// rsi = next avatar, rdi = count left - 1.
#[unsafe(naked)]
unsafe extern "C" fn s_ctor() {
    naked_asm!(
        "cmp rdi, -1",
        "jne 2f",
        "lea rax, [rbx + {wsp}]",
        "cmp rsi, rax",
        "jne 3f",
        "mov rcx, rbx",
        "sub rsp, 0x20",
        "call {claim}",
        "add rsp, 0x20",
        "test rax, rax",
        "jz 3f",
        "lea rsi, [rax + {av}]",
        "mov rdi, qword ptr [rip + {m1}]",
        "2:",
        "jmp qword ptr [rip + {t} + {a}]",
        "3:",
        "jmp qword ptr [rip + {t} + {b}]",
        wsp = const WORLD_SIDE_PTR,
        av = const SB_AV,
        claim = sym dtpn_claim,
        m1 = sym DTPN_SIDE_M1,
        t = sym DTPN_T,
        a = const 8 * T_CTOR_LOOP,
        b = const 8 * T_CTOR_EXIT,
    )
}

/// World destructor, at the end of its avatar loop (`cmp rdi,rbx ; jne top`). rsi = world.
#[unsafe(naked)]
unsafe extern "C" fn s_dtor() {
    naked_asm!(
        "cmp rdi, rbx",
        "jne 2f",
        "mov rcx, rsi",
        "sub rsp, 0x20",
        "call {release}",
        "add rsp, 0x20",
        "jmp qword ptr [rip + {t} + {b}]",
        "2:",
        "jmp qword ptr [rip + {t} + {a}]",
        release = sym dtpn_release,
        t = sym DTPN_T,
        a = const 8 * T_DTOR_LOOP,
        b = const 8 * T_DTOR_EXIT,
    )
}

/// Site build, end of the walker defaults loop (`cmp rbx,rsi ; jne top`). r14 = world,
/// rbx = next avatar, rsi = end.
#[unsafe(naked)]
unsafe extern "C" fn s_init() {
    naked_asm!(
        "cmp rbx, rsi",
        "jne 2f",
        "lea rax, [r14 + {wsp}]",
        "cmp rbx, rax",
        "jne 4f",
        "mov rax, qword ptr [r14 + {wsp}]",
        "test rax, rax",
        "jz 3f",
        "lea rbx, [rax + {av}]",
        "mov rsi, qword ptr [rip + {bytes}]",
        "add rsi, rbx",
        "2:",
        "jmp qword ptr [rip + {t} + {a}]",
        "4:",
        "lea rbx, [r14 + {wsp}]",
        "mov rsi, rbx",
        "3:",
        "jmp qword ptr [rip + {t} + {b}]",
        wsp = const WORLD_SIDE_PTR,
        av = const SB_AV,
        bytes = sym DTPN_SIDE_BYTES,
        t = sym DTPN_T,
        a = const 8 * T_INIT_LOOP,
        b = const 8 * T_INIT_EXIT,
    )
}

/// Site build, walker machines loop: replaces `add rdi,0x268` (rdi = this walker's avatar,
/// rbx = next player index, rcx = allocator argument of the next call: kept).
#[unsafe(naked)]
unsafe extern "C" fn s_create() {
    naked_asm!(
        "add rdi, 0x268",
        "cmp rbx, 8",
        "jne 2f",
        "mov rax, qword ptr [r14 + {wsp}]",
        "test rax, rax",
        "jz 3f",
        "lea rdi, [rax + {av}]",
        "2:",
        "jmp qword ptr [rip + {t} + {a}]",
        "3:",
        "jmp qword ptr [rip + {t} + {b}]",
        wsp = const WORLD_SIDE_PTR,
        av = const SB_AV,
        t = sym DTPN_T,
        a = const 8 * T_CREATE_BACK,
        b = const 8 * T_CREATE_STOP,
    )
}

/// Site build, walker name: replaces `mov qword [rsp+0x1188],1` (the length of the one digit
/// the game wrote at [[rsp+0x1180]]). From index 9 on the name gets two digits.
#[unsafe(naked)]
unsafe extern "C" fn s_name() {
    naked_asm!(
        "mov qword ptr [rsp + 0x1188], 1",
        "cmp rbx, 9",
        "jb 2f",
        "mov rax, qword ptr [rsp + 0x1180]",
        "lea r10, [rbx + 1]",
        "mov r11d, 0x30",
        "3:",
        "cmp r10, 10",
        "jb 4f",
        "sub r10, 10",
        "inc r11d",
        "jmp 3b",
        "4:",
        "mov byte ptr [rax], r11b",
        "add r10d, 0x30",
        "mov byte ptr [rax + 1], r10b",
        "mov byte ptr [rax + 2], 0",
        "mov qword ptr [rsp + 0x1188], 2",
        "2:",
        "jmp qword ptr [rip + {t} + {a}]",
        t = sym DTPN_T,
        a = const 8 * T_NAME_BACK,
    )
}

/// Start-point loop over the avatars (both of its `cmp rbx,r15 ; je/jne` ends). rsi = world,
/// rbx = next avatar, r15 = end, al = live.
#[unsafe(naked)]
unsafe extern "C" fn s_spawn() {
    naked_asm!(
        "cmp rbx, r15",
        "je 2f",
        "jmp qword ptr [rip + {t} + {c}]",
        "2:",
        "push rcx",
        "lea rcx, [rsi + {wsp}]",
        "cmp rbx, rcx",
        "jne 3f",
        "mov rcx, qword ptr [rsi + {wsp}]",
        "test rcx, rcx",
        "jz 3f",
        "lea rbx, [rcx + {av}]",
        "mov r15, qword ptr [rip + {bytes}]",
        "add r15, rbx",
        "pop rcx",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "lea rbx, [rsi + {wsp}]",
        "mov r15, rbx",
        "pop rcx",
        "jmp qword ptr [rip + {t} + {e}]",
        wsp = const WORLD_SIDE_PTR,
        av = const SB_AV,
        bytes = sym DTPN_SIDE_BYTES,
        t = sym DTPN_T,
        c = const 8 * T_SPAWN_CONT,
        e = const 8 * T_SPAWN_EXIT,
    )
}

/// Leave: `mov qword [rsi+rax*8+0x15430],0`
#[unsafe(naked)]
unsafe extern "C" fn s_sid_leave() {
    naked_asm!(
        "cmp rax, 8",
        "jae 2f",
        "mov qword ptr [rsi + rax*8 + {sid}], 0",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "push r10",
        "mov r10, qword ptr [rsi + {wsp}]",
        "test r10, r10",
        "jz 4f",
        "mov qword ptr [r10 + rax*8 + {ss}], 0",
        "4:",
        "pop r10",
        "3:",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_LEAVE,
    )
}

/// Join: `mov qword [rbp+rax*8+0x15430],rsi`
#[unsafe(naked)]
unsafe extern "C" fn s_sid_join() {
    naked_asm!(
        "cmp rax, 8",
        "jae 2f",
        "mov qword ptr [rbp + rax*8 + {sid}], rsi",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "push r10",
        "mov r10, qword ptr [rbp + {wsp}]",
        "test r10, r10",
        "jz 4f",
        "mov qword ptr [r10 + rax*8 + {ss}], rsi",
        "4:",
        "pop r10",
        "3:",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_JOIN,
    )
}

/// Redial check: `cmp qword [rbp+rcx*8+0x15430],rsi` (a jne follows)
#[unsafe(naked)]
unsafe extern "C" fn s_sid_redial() {
    naked_asm!(
        "cmp rcx, 8",
        "jae 2f",
        "cmp qword ptr [rbp + rcx*8 + {sid}], rsi",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "cmp rcx, qword ptr [rip + {n}]",
        "jae 3f",
        "push r10",
        "mov r10, qword ptr [rbp + {wsp}]",
        "test r10, r10",
        "jz 4f",
        "cmp qword ptr [r10 + rcx*8 + {ss}], rsi",
        "pop r10",
        "jmp qword ptr [rip + {t} + {a}]",
        "4:",
        "pop r10",
        "3:",
        "test rsp, rsp",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_REDIAL,
    )
}

/// `mov rbx, qword [rcx+rax*8+0x15430]`
#[unsafe(naked)]
unsafe extern "C" fn s_sid_read1() {
    naked_asm!(
        "cmp rax, 8",
        "jae 2f",
        "mov rbx, qword ptr [rcx + rax*8 + {sid}]",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "xor ebx, ebx",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "mov rbx, qword ptr [rcx + {wsp}]",
        "test rbx, rbx",
        "jz 3f",
        "mov rbx, qword ptr [rbx + rax*8 + {ss}]",
        "3:",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_READ1,
    )
}

/// `mov r13, qword [rbx+r12*8+0x15430]`
#[unsafe(naked)]
unsafe extern "C" fn s_sid_read2() {
    naked_asm!(
        "cmp r12, 8",
        "jae 2f",
        "mov r13, qword ptr [rbx + r12*8 + {sid}]",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "xor r13d, r13d",
        "cmp r12, qword ptr [rip + {n}]",
        "jae 3f",
        "mov r13, qword ptr [rbx + {wsp}]",
        "test r13, r13",
        "jz 3f",
        "mov r13, qword ptr [r13 + r12*8 + {ss}]",
        "3:",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_READ2,
    )
}

/// `cmp r8d,7 ; ja skip ; mov eax,r8d ; mov rdi, qword [rcx+rax*8+0x15430]` (rdi is 0 before)
#[unsafe(naked)]
unsafe extern "C" fn s_sid_read3() {
    naked_asm!(
        "cmp r8d, 7",
        "ja 2f",
        "mov eax, r8d",
        "mov rdi, qword ptr [rcx + rax*8 + {sid}]",
        "jmp qword ptr [rip + {t} + {a}]",
        "2:",
        "mov eax, r8d",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "mov rdi, qword ptr [rcx + {wsp}]",
        "test rdi, rdi",
        "jz 3f",
        "mov rdi, qword ptr [rdi + rax*8 + {ss}]",
        "3:",
        "jmp qword ptr [rip + {t} + {a}]",
        sid = const WORLD_STEAM_IDS,
        wsp = const WORLD_SIDE_PTR,
        ss = const SB_STEAM_M64,
        n = sym DTPN_N,
        t = sym DTPN_T,
        a = const 8 * T_SID_READ3,
    )
}

/// Net receive handler, kind +0x990, id in edx: replaces `cmp edx,7 ; ja drop`. A side id gets
/// what the stock sequence after it leaves (eax/rax, rcx = slot, edx = [rsp+514h]) and goes on
/// at its `cmp byte [rax+990h],0`.
#[unsafe(naked)]
unsafe extern "C" fn s_net_c() {
    naked_asm!(
        "cmp edx, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {i}]",
        "2:",
        "mov eax, edx",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "imul rax, rax, 0x88",
        "lea rcx, [rip + {net} + {k}]",
        "add rcx, rax",
        "lea rax, [rcx - 0x990]",
        "mov edx, dword ptr [rsp + 0x514]",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "jmp qword ptr [rip + {t} + {d}]",
        n = sym DTPN_N,
        net = sym DTPN_NET,
        k = const 2 * NET_KIND,
        t = sym DTPN_T,
        i = const 8 * T_NET_C_IN,
        c = const 8 * T_NET_C,
        d = const 8 * T_NET_C_DROP,
    )
}

/// kind +0x550, id in esi
#[unsafe(naked)]
unsafe extern "C" fn s_net_b() {
    naked_asm!(
        "cmp esi, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {i}]",
        "2:",
        "mov eax, esi",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "imul rax, rax, 0x88",
        "lea rcx, [rip + {net} + {k}]",
        "add rcx, rax",
        "lea rax, [rcx - 0x550]",
        "mov edx, dword ptr [rsp + 0x514]",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "jmp qword ptr [rip + {t} + {d}]",
        n = sym DTPN_N,
        net = sym DTPN_NET,
        k = const NET_KIND,
        t = sym DTPN_T,
        i = const 8 * T_NET_B_IN,
        c = const 8 * T_NET_B,
        d = const 8 * T_NET_B_DROP,
    )
}

/// kind +0xdd0, id in edi
#[unsafe(naked)]
unsafe extern "C" fn s_net_d() {
    naked_asm!(
        "cmp edi, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {i}]",
        "2:",
        "mov eax, edi",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "imul rax, rax, 0x88",
        "lea rcx, [rip + {net} + {k}]",
        "add rcx, rax",
        "lea rax, [rcx - 0xdd0]",
        "mov edx, dword ptr [rsp + 0x514]",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "jmp qword ptr [rip + {t} + {d}]",
        n = sym DTPN_N,
        net = sym DTPN_NET,
        k = const 3 * NET_KIND,
        t = sym DTPN_T,
        i = const 8 * T_NET_D_IN,
        c = const 8 * T_NET_D,
        d = const 8 * T_NET_D_DROP,
    )
}

/// kind +0x110, id in eax (the sequence after it loads r8d = [rsp+294h])
#[unsafe(naked)]
unsafe extern "C" fn s_net_a() {
    naked_asm!(
        "cmp eax, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {i}]",
        "2:",
        "mov eax, eax",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "imul rax, rax, 0x88",
        "lea rcx, [rip + {net} + {k}]",
        "add rcx, rax",
        "lea rax, [rcx - 0x110]",
        "mov r8d, dword ptr [rsp + 0x294]",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "jmp qword ptr [rip + {t} + {d}]",
        n = sym DTPN_N,
        net = sym DTPN_NET,
        k = const 0,
        t = sym DTPN_T,
        i = const 8 * T_NET_A_IN,
        c = const 8 * T_NET_A,
        d = const 8 * T_NET_A_DROP,
    )
}

/// kind +0x110, its second way in: replaces `cmp eax,7 ; jbe in` (a later retry path)
#[unsafe(naked)]
unsafe extern "C" fn s_net_a2() {
    naked_asm!(
        "cmp eax, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {i}]",
        "2:",
        "mov eax, eax",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "imul rax, rax, 0x88",
        "lea rcx, [rip + {net} + {k}]",
        "add rcx, rax",
        "lea rax, [rcx - 0x110]",
        "mov r8d, dword ptr [rsp + 0x294]",
        "jmp qword ptr [rip + {t} + {c}]",
        "3:",
        "jmp qword ptr [rip + {t} + {d}]",
        n = sym DTPN_N,
        net = sym DTPN_NET,
        k = const 0,
        t = sym DTPN_T,
        i = const 8 * T_NET_A_IN,
        c = const 8 * T_NET_A,
        d = const 8 * T_NET_A2_DROP,
    )
}

/// Zero the four receive slots of side index rax (id - 8). Keeps every register but the flags.
#[unsafe(naked)]
unsafe extern "C" fn dtpn_net_zero() {
    naked_asm!(
        "push rdi",
        "push rcx",
        "push rdx",
        "push rax",
        "imul rdx, rax, 0x88",
        "xor eax, eax",
        "lea rdi, [rip + {net}]",
        "add rdi, rdx",
        "mov ecx, 0x88",
        "rep stosb",
        "lea rdi, [rip + {net} + {k1}]",
        "add rdi, rdx",
        "mov ecx, 0x88",
        "rep stosb",
        "lea rdi, [rip + {net} + {k2}]",
        "add rdi, rdx",
        "mov ecx, 0x88",
        "rep stosb",
        "lea rdi, [rip + {net} + {k3}]",
        "add rdi, rdx",
        "mov ecx, 0x88",
        "rep stosb",
        "pop rax",
        "pop rdx",
        "pop rcx",
        "pop rdi",
        "ret",
        net = sym DTPN_NET,
        k1 = const NET_KIND,
        k2 = const 2 * NET_KIND,
        k3 = const 3 * NET_KIND,
    )
}

/// A player leaves: `cmp edi,7 ; ja skip` before the stock slot reset
#[unsafe(naked)]
unsafe extern "C" fn s_net_leave() {
    naked_asm!(
        "cmp edi, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {c}]",
        "2:",
        "push rax",
        "mov eax, edi",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "sub eax, 8",
        "call {zero}",
        "3:",
        "pop rax",
        "jmp qword ptr [rip + {t} + {s}]",
        n = sym DTPN_N,
        zero = sym dtpn_net_zero,
        t = sym DTPN_T,
        c = const 8 * T_LEAVE_CONT,
        s = const 8 * T_LEAVE_SKIP,
    )
}

/// A player's slots are reset: `cmp rax,7 ; jbe reset` (rax = id)
#[unsafe(naked)]
unsafe extern "C" fn s_net_reset() {
    naked_asm!(
        "cmp rax, 7",
        "ja 2f",
        "jmp qword ptr [rip + {t} + {r}]",
        "2:",
        "cmp rax, qword ptr [rip + {n}]",
        "jae 3f",
        "push rax",
        "sub rax, 8",
        "call {zero}",
        "pop rax",
        "3:",
        "jmp qword ptr [rip + {t} + {s}]",
        n = sym DTPN_N,
        zero = sym dtpn_net_zero,
        t = sym DTPN_T,
        r = const 8 * T_RESET_DO,
        s = const 8 * T_RESET_SKIP,
    )
}

// ---- patterns ----

/// One patch site: a byte pattern that must match exactly once in .text.
struct Site {
    name: &'static str,
    pat: &'static [u8],
    /// where the jump to the stub goes, and how many bytes it replaces (>= 5)
    at: usize,
    len: usize,
}

macro_rules! site {
    ($name:expr, $at:expr, $len:expr, [$($b:expr),* $(,)?]) => {
        Site { name: $name, pat: &[$($b),*], at: $at, len: $len }
    };
}

// world constructor: vmovlps [rsi-0Ch],xmm9 ; cmp rdi,-1 ; jne top ; lea rax,[rbx+13120h]
const S_CTOR: Site = site!("world constructor", 5, 10, [
    0xc5, 0x78, 0x13, 0x4e, 0xf4, 0x48, 0x83, 0xff, 0xff, 0x0f, 0x85, 0xb4, 0xfe, 0xff, 0xff, 0x48, 0x8d, 0x83, 0x20,
    0x31, 0x01, 0x00,
]);
// world destructor: lea rdi,[rsi+11B70h] ; call ; nops ; mov rcx,rbx ; sub rbx,268h ; call dtor ;
// cmp rdi,rbx ; jne top
const S_DTOR: Site = site!("world destructor", 42, 5, [
    0x48, 0x8d, 0xbe, 0x70, 0x1b, 0x01, 0x00, 0xe8, 0x6f, 0xb7, 0x98, 0x00, 0x0f, 0x1f, 0x40, 0x00, 0x66, 0x66, 0x2e,
    0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x89, 0xd9, 0x48, 0x81, 0xeb, 0x68, 0x02, 0x00, 0x00, 0xe8,
    0x71, 0x0b, 0x9a, 0x00, 0x48, 0x39, 0xdf, 0x75, 0xec,
]);
const DTOR_LOOP_AT: usize = 27;
const DTOR_CALL_AT: usize = 37;
// site build, walker defaults loop setup: lea rbx,[r14+11DD8h] ; lea rsi,[r14+13118h]
const P_INIT_SETUP: [u8; 14] = [0x49, 0x8d, 0x9e, 0xd8, 0x1d, 0x01, 0x00, 0x49, 0x8d, 0xb6, 0x18, 0x31, 0x01, 0x00];
// ... its end: vmovss [rbx-238h],xmm0 ; cmp rbx,rsi ; jne top ; mov rax,[r14+14C68h]
const S_INIT: Site = site!("walker defaults", 8, 9, [
    0xc5, 0xfa, 0x11, 0x83, 0xc8, 0xfd, 0xff, 0xff, 0x48, 0x39, 0xf3, 0x0f, 0x85, 0x2b, 0xfe, 0xff, 0xff, 0x49, 0x8b,
    0x86, 0x68, 0x4c, 0x01, 0x00,
]);
// walker machines: add rbx,1 ; cmp rbx,8 ; je out ; mov rcx,[r14+11DD0h] ; add rdi,268h ; call ; jmp
const S_CREATE: Site = site!("walker machines", 21, 7, [
    0x48, 0x83, 0xc3, 0x01, 0x48, 0x83, 0xfb, 0x08, 0x0f, 0x84, 0x5f, 0x05, 0x00, 0x00, 0x49, 0x8b, 0x8e, 0xd0, 0x1d,
    0x01, 0x00, 0x48, 0x81, 0xc7, 0x68, 0x02, 0x00, 0x00, 0xe8, 0x70, 0xad, 0xb7, 0x00, 0xe9, 0x82, 0xfb, 0xff, 0xff,
]);
const CREATE_COUNT_AT: usize = 7;
// walker name: mov byte [rax+1],0 ; mov qword [rsp+20h],7 ; mov qword [rsp+1188h],1
const S_NAME: Site = site!("walker names", 13, 12, [
    0xc6, 0x40, 0x01, 0x00, 0x48, 0xc7, 0x44, 0x24, 0x20, 0x07, 0x00, 0x00, 0x00, 0x48, 0xc7, 0x84, 0x24, 0x88, 0x11,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
]);
// ... and the digit before it: lea edx,[rbx+31h] ; xor r8d,r8d ; mov rcx,r13 ; mov rax,[rsp+1180h]
const P_NAME_DIGIT: [u8; 17] =
    [0x8d, 0x53, 0x31, 0x45, 0x31, 0xc0, 0x4c, 0x89, 0xe9, 0x48, 0x8b, 0x84, 0x24, 0x80, 0x11, 0x00, 0x00];
// start-point loop setup: lea rbx,[rsi+11DD8h] ; lea r15,[rsi+13118h]
const P_SPAWN_SETUP: [u8; 14] = [0x48, 0x8d, 0x9e, 0xd8, 0x1d, 0x01, 0x00, 0x4c, 0x8d, 0xbe, 0x18, 0x31, 0x01, 0x00];
// cmp rbx,r15 ; je out ; test al,al ; jne
const S_SPAWN1: Site = site!("start points (1)", 0, 9, [0x4c, 0x39, 0xfb, 0x0f, 0x84, 0xeb, 0x00, 0x00, 0x00, 0x84, 0xc0, 0x75, 0xb1]);
// cmp rbx,r15 ; jne top ; vmovss xmm0,[rdi+1C18h]
const S_SPAWN2: Site = site!("start points (2)", 0, 9, [
    0x4c, 0x39, 0xfb, 0x0f, 0x85, 0x15, 0xff, 0xff, 0xff, 0xc5, 0xfa, 0x10, 0x87, 0x18, 0x1c, 0x00, 0x00,
]);
// mov eax,edi ; mov edx,edi ; mov rcx,rsi ; mov qword [rsi+rax*8+15430h],0 ; call
const S_SID_LEAVE: Site = site!("Steam id, leave", 7, 12, [
    0x89, 0xf8, 0x89, 0xfa, 0x48, 0x89, 0xf1, 0x48, 0xc7, 0x84, 0xc6, 0x30, 0x54, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0xe8,
]);
// movsxd rax,[rbx+8] ; mov rcx,rbp ; mov [rbp+rax*8+15430h],rsi ; mov rdx,rax ; call
const S_SID_JOIN: Site = site!("Steam id, join", 7, 8, [
    0x48, 0x63, 0x43, 0x08, 0x48, 0x89, 0xe9, 0x48, 0x89, 0xb4, 0xc5, 0x30, 0x54, 0x01, 0x00, 0x48, 0x89, 0xc2, 0xe8,
]);
// mov ecx,edx ; cmp [rbp+rcx*8+15430h],rsi ; jne
const S_SID_REDIAL: Site =
    site!("Steam id, redial", 2, 8, [0x89, 0xd1, 0x48, 0x39, 0xb4, 0xcd, 0x30, 0x54, 0x01, 0x00, 0x75, 0xd8]);
// movsxd rax,edx ; mov r11,rcx ; mov rbx,[rcx+rax*8+15430h] ; mov r8,rax
const S_SID_READ1: Site = site!("Steam id, owner", 6, 8, [
    0x48, 0x63, 0xc2, 0x49, 0x89, 0xcb, 0x48, 0x8b, 0x9c, 0xc1, 0x30, 0x54, 0x01, 0x00, 0x49, 0x89, 0xc0,
]);
// cmp r12d,7 ; ja ; test bpl,bpl ; jne read
const P_SID_GUARD2: [u8; 15] = [0x41, 0x83, 0xfc, 0x07, 0x77, 0x09, 0x40, 0x84, 0xed, 0x0f, 0x85, 0xec, 0x00, 0x00, 0x00];
const SID_GUARD2_IMM_AT: usize = 3;
// the "found" frame decoder (RVA 0x705890) takes its "by player" field only up to 7:
// mov rax,[rsp+28h] ; cmp [rsp+20h],rax ; sete al ; cmp dword [r9+8],7 ; setbe dl ; and eax,edx
const P_FOUND_CHECK: [u8; 23] = [
    0x48, 0x8b, 0x44, 0x24, 0x28, 0x48, 0x39, 0x44, 0x24, 0x20, 0x0f, 0x94, 0xc0, 0x41, 0x83, 0x79, 0x08, 0x07, 0x0f,
    0x96, 0xc2, 0x21, 0xd0,
];
const FOUND_CHECK_IMM_AT: usize = 17;
// mov r13,[rbx+r12*8+15430h] ; test r13,r13
const S_SID_READ2: Site = site!("Steam id, keep", 0, 8, [0x4e, 0x8b, 0xac, 0xe3, 0x30, 0x54, 0x01, 0x00, 0x4d, 0x85, 0xed]);
// cmp r8d,7 ; ja ; mov eax,r8d ; mov rdi,[rcx+rax*8+15430h] ; lea rcx,[rsp+20h]
const S_SID_READ3: Site = site!("Steam id, machines", 0, 17, [
    0x41, 0x83, 0xf8, 0x07, 0x77, 0x0b, 0x44, 0x89, 0xc0, 0x48, 0x8b, 0xbc, 0xc1, 0x30, 0x54, 0x01, 0x00, 0x48, 0x8d,
    0x4c, 0x24, 0x20,
]);
const S_NET_C: Site = site!("net slots +990h", 0, 9, [
    0x83, 0xfa, 0x07, 0x0f, 0x87, 0xb8, 0x19, 0x00, 0x00, 0x89, 0xd0, 0x8b, 0x94, 0x24, 0x14, 0x05, 0x00, 0x00, 0x48,
    0x69, 0xc0, 0x88, 0x00, 0x00, 0x00, 0x49, 0x8d, 0x8c, 0x04, 0x90, 0x09, 0x00, 0x00, 0x4c, 0x01, 0xe0, 0x80, 0xb8,
    0x90, 0x09, 0x00, 0x00, 0x00,
]);
const S_NET_B: Site = site!("net slots +550h", 0, 9, [
    0x83, 0xfe, 0x07, 0x0f, 0x87, 0x02, 0x06, 0x00, 0x00, 0x89, 0xf0, 0x8b, 0x94, 0x24, 0x14, 0x05, 0x00, 0x00, 0x48,
    0x69, 0xc0, 0x88, 0x00, 0x00, 0x00, 0x49, 0x8d, 0x8c, 0x04, 0x50, 0x05, 0x00, 0x00, 0x4c, 0x01, 0xe0, 0x80, 0xb8,
    0x50, 0x05, 0x00, 0x00, 0x00,
]);
const S_NET_D: Site = site!("net slots +DD0h", 0, 9, [
    0x83, 0xff, 0x07, 0x0f, 0x87, 0xb9, 0x00, 0x00, 0x00, 0x89, 0xf8, 0x8b, 0x94, 0x24, 0x14, 0x05, 0x00, 0x00, 0x48,
    0x69, 0xc0, 0x88, 0x00, 0x00, 0x00, 0x49, 0x8d, 0x8c, 0x04, 0xd0, 0x0d, 0x00, 0x00, 0x4c, 0x01, 0xe0, 0x80, 0xb8,
    0xd0, 0x0d, 0x00, 0x00, 0x00,
]);
const S_NET_A: Site = site!("net slots +110h", 0, 9, [
    0x83, 0xf8, 0x07, 0x0f, 0x87, 0xc3, 0xfe, 0xff, 0xff, 0x48, 0x69, 0xc0, 0x88, 0x00, 0x00, 0x00, 0x44, 0x8b, 0x84,
    0x24, 0x94, 0x02, 0x00, 0x00, 0x49, 0x8d, 0x8c, 0x04, 0x10, 0x01, 0x00, 0x00, 0x4c, 0x01, 0xe0, 0x80, 0xb8, 0x10,
    0x01, 0x00, 0x00, 0x00,
]);
// mov eax,[rsp+290h] ; cmp eax,7 ; jbe in ; test rsi,rsi
const S_NET_A2: Site = site!("net slots +110h (2)", 7, 9, [
    0x8b, 0x84, 0x24, 0x90, 0x02, 0x00, 0x00, 0x83, 0xf8, 0x07, 0x0f, 0x86, 0xc0, 0xfe, 0xff, 0xff, 0x48, 0x85, 0xf6,
]);
// mov r8d,edi ; cmp edi,7 ; ja skip ; imul rax,r8,88h
const S_NET_LEAVE: Site = site!("net slots, leave", 3, 9, [
    0x41, 0x89, 0xf8, 0x83, 0xff, 0x07, 0x0f, 0x87, 0xf5, 0xfb, 0xff, 0xff, 0x49, 0x69, 0xc0, 0x88, 0x00, 0x00, 0x00,
]);
// movsxd rax,[rdi] ; cmp rax,7 ; jbe reset ; mov r14,[rsp+240h]
const S_NET_RESET: Site = site!("net slots, reset", 3, 10, [
    0x48, 0x63, 0x07, 0x48, 0x83, 0xf8, 0x07, 0x0f, 0x86, 0xcb, 0x05, 0x00, 0x00, 0x4c, 0x8b, 0xb4, 0x24, 0x40, 0x02,
    0x00, 0x00,
]);

/// The join check and its two messages (as players8.rs)
const CAP_PATTERN: [u8; 19] = [
    0x48, 0x8d, 0x84, 0x24, 0x50, 0x02, 0x00, 0x00, 0x48, 0x89, 0x44, 0x24, 0x70, 0x41, 0x83, 0xf8, 0x03, 0x0f, 0x8f,
];
const CAP_IMM_AT: usize = 16;
const CAP_JG_REL_AT: usize = 19;
const AWAY_HEAD: [u8; 8] = [0xba, 0x04, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x0d];
const AWAY_MID: [u8; 13] = [0x48, 0x8b, 0x74, 0x24, 0x78, 0xc7, 0x43, 0x08, 0xff, 0xff, 0xff, 0xff, 0xba];
const AWAY_MID_AT: usize = 17;
const AWAY_IMM1_AT: usize = 1;
const AWAY_IMM2_AT: usize = 30;
/// The start ring (players8.rs part 3)
const RING_PATTERN: [u8; 30] = [
    0x85, 0xd2, 0x7e, 0x5a, 0x44, 0x8d, 0x42, 0xff, 0x48, 0x8d, 0x54, 0x24, 0x2c, 0x48, 0x89, 0x4c, 0x24, 0x40, 0xc4,
    0xc1, 0x7a, 0x2a, 0xc0, 0x4c, 0x8d, 0x44, 0x24, 0x28, 0xc5, 0xfa,
];
const RING_TAIL_AT: usize = 30;
/// The colour pick (players8.rs part 4)
const COLOUR_FN: [u8; 25] = [
    0x89, 0xca, 0xc1, 0xfa, 0x1f, 0xc1, 0xea, 0x1e, 0x8d, 0x04, 0x11, 0x83, 0xe0, 0x03, 0x29, 0xd0, 0x48, 0x98, 0x48,
    0x8d, 0x14, 0x40, 0x48, 0x8d, 0x05,
];
const COLOUR_FN_TAIL: [u8; 5] = [0x48, 0x8d, 0x04, 0x90, 0xc3];
const COLOUR_FN_LEN: usize = 34;
const COLOUR_USE: [u8; 13] = [0x83, 0xc2, 0x03, 0x83, 0xe2, 0x03, 0x48, 0x8d, 0x0c, 0x52, 0x48, 0x8d, 0x15];
/// players8.rs's colours for 4..7, then more for 8..31
const MORE_COLOURS: [[f32; 3]; 4] = [[1.0, 0.85, 0.10], [0.10, 0.90, 0.90], [0.95, 0.15, 0.20], [0.60, 0.45, 1.00]];

fn find_all(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if needle.is_empty() || hay.len() < needle.len() {
        return out;
    }
    let last = hay.len() - needle.len();
    let mut i = 0;
    while i <= last {
        if hay[i] == needle[0] && &hay[i..i + needle.len()] == needle {
            out.push(i);
        }
        i += 1;
    }
    out
}

fn once(text: &[u8], pat: &[u8], what: &str) -> Result<usize, String> {
    let h = find_all(text, pat);
    if h.len() != 1 {
        return Err(format!("{what}: pattern matched {} times, wanted 1", h.len()));
    }
    Ok(h[0])
}

fn rel32_target(text: &[u8], text_rva: u32, at: usize) -> u32 {
    let rel = i32::from_le_bytes(text[at..at + 4].try_into().unwrap());
    (text_rva as i64 + at as i64 + 4 + rel as i64) as u32
}

/// Every address `apply` needs, as RVAs.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub cap_cmp: u32,
    pub away: u32,
    /// (site name, RVA of the patched instruction)
    pub sites: Vec<(&'static str, u32)>,
    pub targets: [u32; T_COUNT],
    pub create_count: u32,
    pub sid_guard2_imm: u32,
    pub found_check_imm: u32,
    pub av_dtor: u32,
    pub ring_rel: Option<u32>,
    pub colours: Option<(u32, u32, u32)>,
}

/// The stubs in site order (as `Found::sites`)
fn stubs() -> [usize; SITES] {
    [
        s_ctor as *const () as usize,
        s_dtor as *const () as usize,
        s_init as *const () as usize,
        s_create as *const () as usize,
        s_name as *const () as usize,
        s_spawn as *const () as usize,
        s_spawn as *const () as usize,
        s_sid_leave as *const () as usize,
        s_sid_join as *const () as usize,
        s_sid_redial as *const () as usize,
        s_sid_read1 as *const () as usize,
        s_sid_read2 as *const () as usize,
        s_sid_read3 as *const () as usize,
        s_net_c as *const () as usize,
        s_net_b as *const () as usize,
        s_net_d as *const () as usize,
        s_net_a as *const () as usize,
        s_net_a2 as *const () as usize,
        s_net_leave as *const () as usize,
        s_net_reset as *const () as usize,
    ]
}

/// Find every patch point in the .text bytes. `text_rva` is the section's RVA.
const SITES: usize = 20;

pub fn find(text: &[u8], text_rva: u32) -> Result<Found, String> {
    let r = |o: usize| text_rva + o as u32;
    // the join check
    let cap = once(text, &CAP_PATTERN, "join check")?;
    let away = rel32_target(text, text_rva, cap + CAP_JG_REL_AT);
    let aw = (away - text_rva) as usize;
    if !(aw + AWAY_IMM2_AT + 5 <= text.len()
        && text[aw..aw + AWAY_HEAD.len()] == AWAY_HEAD
        && text[aw + AWAY_MID_AT..aw + AWAY_MID_AT + AWAY_MID.len()] == AWAY_MID
        && text[aw + AWAY_IMM2_AT] == 0x04)
    {
        return Err("the turned-away block is not as expected".into());
    }
    // layout checks: the avatar loops run from world+0x11dd8 to world+0x13118
    once(text, &P_INIT_SETUP, "walker defaults setup")?;
    once(text, &P_SPAWN_SETUP, "start points setup")?;
    once(text, &P_NAME_DIGIT, "walker name digit")?;
    let g2 = once(text, &P_SID_GUARD2, "Steam id guard")?;
    let fc = once(text, &P_FOUND_CHECK, "found frame check")?;
    let order: [&Site; SITES] = [
        &S_CTOR,
        &S_DTOR,
        &S_INIT,
        &S_CREATE,
        &S_NAME,
        &S_SPAWN1,
        &S_SPAWN2,
        &S_SID_LEAVE,
        &S_SID_JOIN,
        &S_SID_REDIAL,
        &S_SID_READ1,
        &S_SID_READ2,
        &S_SID_READ3,
        &S_NET_C,
        &S_NET_B,
        &S_NET_D,
        &S_NET_A,
        &S_NET_A2,
        &S_NET_LEAVE,
        &S_NET_RESET,
    ];
    let mut hit = [0usize; SITES];
    for (i, s) in order.iter().enumerate() {
        hit[i] = once(text, s.pat, s.name)?;
    }
    let mut t = [0u32; T_COUNT];
    let (ctor, dtor, init, create, name, sp1, sp2) = (hit[0], hit[1], hit[2], hit[3], hit[4], hit[5], hit[6]);
    t[T_CTOR_LOOP] = rel32_target(text, text_rva, ctor + 11);
    t[T_CTOR_EXIT] = r(ctor + 15);
    t[T_DTOR_LOOP] = r(dtor + DTOR_LOOP_AT);
    t[T_DTOR_EXIT] = r(dtor + 47);
    t[T_INIT_LOOP] = rel32_target(text, text_rva, init + 13);
    t[T_INIT_EXIT] = r(init + 17);
    t[T_CREATE_BACK] = r(create + 28);
    t[T_CREATE_STOP] = rel32_target(text, text_rva, create + 10);
    t[T_NAME_BACK] = r(name + 25);
    t[T_SPAWN_CONT] = r(sp1 + 9);
    t[T_SPAWN_EXIT] = rel32_target(text, text_rva, sp1 + 5);
    if rel32_target(text, text_rva, sp2 + 5) != t[T_SPAWN_CONT] || r(sp2 + 9) != t[T_SPAWN_EXIT] {
        return Err("the two ends of the start-point loop do not agree".into());
    }
    t[T_SID_LEAVE] = r(hit[7] + 19);
    t[T_SID_JOIN] = r(hit[8] + 15);
    t[T_SID_REDIAL] = r(hit[9] + 10);
    t[T_SID_READ1] = r(hit[10] + 14);
    t[T_SID_READ2] = r(hit[11] + 8);
    t[T_SID_READ3] = r(hit[12] + 17);
    t[T_NET_C_IN] = r(hit[13] + 9);
    t[T_NET_C] = r(hit[13] + 36);
    t[T_NET_C_DROP] = rel32_target(text, text_rva, hit[13] + 5);
    t[T_NET_B_IN] = r(hit[14] + 9);
    t[T_NET_B] = r(hit[14] + 36);
    t[T_NET_B_DROP] = rel32_target(text, text_rva, hit[14] + 5);
    t[T_NET_D_IN] = r(hit[15] + 9);
    t[T_NET_D] = r(hit[15] + 36);
    t[T_NET_D_DROP] = rel32_target(text, text_rva, hit[15] + 5);
    t[T_NET_A_IN] = r(hit[16] + 9);
    t[T_NET_A] = r(hit[16] + 35);
    t[T_NET_A_DROP] = rel32_target(text, text_rva, hit[16] + 5);
    if rel32_target(text, text_rva, hit[17] + 12) != t[T_NET_A_IN] {
        return Err("the second way into the +110h handler does not go where the first does".into());
    }
    t[T_NET_A2_DROP] = r(hit[17] + 16);
    t[T_LEAVE_CONT] = r(hit[18] + 12);
    t[T_LEAVE_SKIP] = rel32_target(text, text_rva, hit[18] + 8);
    t[T_RESET_DO] = rel32_target(text, text_rva, hit[19] + 9);
    t[T_RESET_SKIP] = r(hit[19] + 13);
    let av_dtor = rel32_target(text, text_rva, dtor + DTOR_CALL_AT + 1);
    // the jne of the destructor loop goes back to its top
    if (dtor + 47) as isize + (text[dtor + 46] as i8) as isize != (dtor + DTOR_LOOP_AT) as isize {
        return Err("the destructor loop is not as expected".into());
    }
    let ring_rel = {
        let h = find_all(text, &RING_PATTERN);
        if h.len() == 1 {
            let at = h[0] + RING_TAIL_AT;
            if at + 16 <= text.len() && text[at..at + 2] == [0x59, 0x05] && text[at + 6..at + 10] == [0xc5, 0xfa, 0x5e, 0x05] {
                Some(r(at + 10))
            } else {
                None
            }
        } else {
            None
        }
    };
    let colours = {
        let f = find_all(text, &COLOUR_FN);
        let u = find_all(text, &COLOUR_USE);
        if f.len() == 1 && u.len() == 1 {
            let (f, u) = (f[0], u[0]);
            let ft = rel32_target(text, text_rva, f + COLOUR_FN.len());
            let ut = rel32_target(text, text_rva, u + COLOUR_USE.len());
            let tail = f + COLOUR_FN.len() + 4;
            if ft == ut && text[tail..tail + COLOUR_FN_TAIL.len()] == COLOUR_FN_TAIL {
                Some((r(f), r(u), ft))
            } else {
                None
            }
        } else {
            None
        }
    };
    let sites = order.iter().zip(hit.iter()).map(|(s, h)| (s.name, r(h + s.at))).collect();
    Ok(Found {
        cap_cmp: r(cap + 13),
        away,
        sites,
        targets: t,
        create_count: r(create + CREATE_COUNT_AT),
        sid_guard2_imm: r(g2 + SID_GUARD2_IMM_AT),
        found_check_imm: r(fc + FOUND_CHECK_IMM_AT),
        av_dtor,
        ring_rel,
        colours,
    })
}

fn site_len(i: usize) -> usize {
    [
        S_CTOR.len,
        S_DTOR.len,
        S_INIT.len,
        S_CREATE.len,
        S_NAME.len,
        S_SPAWN1.len,
        S_SPAWN2.len,
        S_SID_LEAVE.len,
        S_SID_JOIN.len,
        S_SID_REDIAL.len,
        S_SID_READ1.len,
        S_SID_READ2.len,
        S_SID_READ3.len,
        S_NET_C.len,
        S_NET_B.len,
        S_NET_D.len,
        S_NET_A.len,
        S_NET_A2.len,
        S_NET_LEAVE.len,
        S_NET_RESET.len,
    ][i]
}

#[derive(Debug, Clone)]
pub struct Report {
    pub players: u8,
    pub sites: usize,
    pub ring: bool,
    pub colours: bool,
}

impl Report {
    pub fn summary(&self) -> String {
        format!(
            "playersN: {} players (every copy must run this with the same number); {} sites patched; start ring {}; tag colours {}",
            self.players,
            self.sites,
            if self.ring { "widened" } else { "left" },
            if self.colours { "32" } else { "left at 4" }
        )
    }
}

/// The stub addresses in site order, and the jump target table (for checks and crash reading).
pub fn stub_addresses() -> (Vec<usize>, usize, usize) {
    (stubs().to_vec(), core::ptr::addr_of!(DTPN_T) as usize, core::ptr::addr_of!(DTPN_NET) as usize)
}

/// How many side blocks the worlds have claimed and released so far (for logs).
pub fn counters() -> (u64, u64) {
    unsafe { (DTPN_CLAIMED, DTPN_RELEASED) }
}

#[cfg(windows)]
mod win {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
        pub fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    }
    pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    pub const PAGE_EXECUTE_READ: u32 = 0x20;
    pub const PAGE_READWRITE: u32 = 0x04;
    pub const MEM_COMMIT_RESERVE: u32 = 0x3000;
    pub const MEM_RELEASE: u32 = 0x8000;

    /// One page within reach of a rel32 from anywhere in the image (2 GB).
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
                    VirtualFree(p, 0, MEM_RELEASE);
                }
            }
            d += step * 16;
        }
        None
    }

    // Every original page must be writable before the first instruction is changed.
    pub unsafe fn write_all(writes: Vec<(*mut u8, Vec<u8>)>) -> Result<(), String> {
        use super::super::{FlushInstructionCache, VirtualProtect};
        use std::collections::BTreeSet;

        const PAGE_SIZE: usize = 4096;
        let mut pages = BTreeSet::new();
        for (at, bytes) in &writes {
            let start = (*at as usize) & !(PAGE_SIZE - 1);
            let end = (*at as usize + bytes.len() - 1) & !(PAGE_SIZE - 1);
            pages.extend((start..=end).step_by(PAGE_SIZE));
        }
        let mut writable = Vec::new();
        for page in pages {
            let page = page as *mut core::ffi::c_void;
            let mut old = 0;
            if VirtualProtect(page, PAGE_SIZE, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                for (page, protection) in writable {
                    VirtualProtect(page, PAGE_SIZE, protection, &mut old);
                }
                return Err("could not make every patch page writable".into());
            }
            writable.push((page, old));
        }
        for (at, bytes) in writes {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        }
        let mut old = 0;
        for (page, protection) in writable {
            VirtualProtect(page, PAGE_SIZE, protection, &mut old);
        }
        FlushInstructionCache(-1, std::ptr::null(), 0);
        Ok(())
    }
}

/// The sections of a loaded image: (name, rva, virtual size). Also checks the build.
unsafe fn sections(exe: *const u8) -> Result<Vec<([u8; 8], u32, u32)>, String> {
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
    if stamp != BUILD_PE_TIMESTAMP || image_size != BUILD_IMAGE_SIZE {
        return Err(format!(
            "unknown build (time stamp {stamp:08x}, image size {image_size:x}); this is for build 27140130 ({BUILD_PE_TIMESTAMP:08x}, {BUILD_IMAGE_SIZE:x})"
        ));
    }
    let mut out = Vec::new();
    for i in 0..nsec {
        let s = opt + opt_size + i * 40;
        let mut name = [0u8; 8];
        name.copy_from_slice(core::slice::from_raw_parts(exe.add(s), 8));
        out.push((name, rd32(s + 12), rd32(s + 8)));
    }
    Ok(out)
}

/// A colour for player `id` >= 8: hues round the wheel, skipping close neighbours
fn colour(id: usize) -> [f32; 3] {
    let h = ((id - 8) as f32 * 0.381_966) % 1.0; // golden ratio steps
    let (s, v) = if id % 2 == 0 { (0.75, 1.0) } else { (0.55, 0.85) };
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match i as i32 % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Apply to the running game, at start (before the first world is built). `exe` is the module
/// base of dirttown.exe, `players` is 9..=32. `looks` also widens the start ring to
/// `players - 1` spots and the tag colours to 32. Every peer must run it with the same `players`.
#[cfg(windows)]
pub unsafe fn apply(exe: *mut u8, players: u8, looks: bool) -> Result<Report, String> {
    if !(9..=MAX_PLAYERS).contains(&players) {
        return Err(format!("players must be 9..={MAX_PLAYERS}, got {players}"));
    }
    let secs = sections(exe)?;
    let (_, text_rva, text_size) =
        *secs.iter().find(|s| &s.0[..5] == b".text").ok_or_else(|| "no .text section".to_string())?;
    let text = core::slice::from_raw_parts(exe.add(text_rva as usize), text_size as usize);
    let f = find(text, text_rva)?;
    let page = win::alloc_near(exe, BUILD_IMAGE_SIZE as usize).ok_or("no memory near the exe for the jumps")?;
    // the data the stubs read
    for (i, rva) in f.targets.iter().enumerate() {
        DTPN_T[i] = exe as u64 + *rva as u64;
    }
    DTPN_N = players as u64;
    DTPN_SIDE_M1 = players as u64 - 9;
    DTPN_SIDE_BYTES = (players as u64 - 8) * AV_SIZE as u64;
    DTPN_AV_DTOR = exe as usize + f.av_dtor as usize;
    // the bounces: jmp [rip+0] ; dq stub, 16 bytes each
    let st = stubs();
    for (i, s) in st.iter().enumerate() {
        let b = page.add(i * 16);
        core::ptr::copy_nonoverlapping([0xffu8, 0x25, 0, 0, 0, 0].as_ptr(), b, 6);
        core::ptr::copy_nonoverlapping((*s as u64).to_le_bytes().as_ptr(), b.add(6), 8);
    }
    // the ring's divisor and the colour table live in the same page
    let ring_float = page.add(0x400);
    core::ptr::copy_nonoverlapping(((players - 1) as f32).to_le_bytes().as_ptr(), ring_float, 4);
    let table = page.add(0x500);
    let mut ring = false;
    let mut colours = false;
    if looks {
        if let Some((_, _, table_rva)) = f.colours {
            core::ptr::copy_nonoverlapping(exe.add(table_rva as usize), table, 48);
            let mut o = 48usize;
            for id in 4..32usize {
                let c = if id < 8 { MORE_COLOURS[id - 4] } else { colour(id) };
                for v in c.iter() {
                    core::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), table.add(o), 4);
                    o += 4;
                }
            }
        }
    }
    let mut old = 0u32;
    if super::VirtualProtect(page.cast(), 4096, win::PAGE_EXECUTE_READ, &mut old) == 0 {
        win::VirtualFree(page, 0, win::MEM_RELEASE);
        return Err("VirtualProtect on the jump page failed".into());
    }
    let mut writes = vec![
        (exe.add(f.cap_cmp as usize + 3), vec![players - 1]),
        (exe.add(f.away as usize + AWAY_IMM1_AT), vec![players]),
        (exe.add(f.away as usize + AWAY_IMM2_AT), vec![players]),
        (exe.add(f.create_count as usize), vec![players]),
        (exe.add(f.sid_guard2_imm as usize), vec![players - 1]),
        (exe.add(f.found_check_imm as usize), vec![players - 1]),
    ];
    for (i, (_, rva)) in f.sites.iter().enumerate() {
        let at = exe.add(*rva as usize);
        let len = site_len(i);
        let mut code = vec![0x90u8; len];
        code[0] = 0xe9;
        let rel = page.add(i * 16) as i64 - (at as i64 + 5);
        code[1..5].copy_from_slice(&(rel as i32).to_le_bytes());
        writes.push((at, code));
    }
    if looks {
        if let Some(rel_rva) = f.ring_rel {
            let at = exe.add(rel_rva as usize);
            let rel = ring_float as i64 - (at as i64 + 4);
            writes.push((at, (rel as i32).to_le_bytes().to_vec()));
            ring = true;
        }
        if let Some((fn_rva, use_rva, _)) = f.colours {
            // mov eax,ecx ; and eax,31 ; lea rdx,[rax+rax*2] ; lea rax,[rip+table] ; lea rax,[rax+rdx*4] ; ret
            let mut code = [0x90u8; COLOUR_FN_LEN];
            let head = [0x89u8, 0xc8, 0x83, 0xe0, 0x1f, 0x48, 0x8d, 0x14, 0x40, 0x48, 0x8d, 0x05];
            code[..head.len()].copy_from_slice(&head);
            let fn_at = exe.add(fn_rva as usize);
            let rel = table as i64 - (fn_at as i64 + head.len() as i64 + 4);
            code[head.len()..head.len() + 4].copy_from_slice(&(rel as i32).to_le_bytes());
            code[head.len() + 4..head.len() + 9].copy_from_slice(&COLOUR_FN_TAIL);
            writes.push((fn_at, code.to_vec()));
            // add edx,31 ; and edx,31 ; lea rcx,[rdx+rdx*2] ; lea rdx,[rip+table]
            let use_at = exe.add(use_rva as usize);
            writes.push((use_at.add(2), vec![31]));
            writes.push((use_at.add(5), vec![31]));
            let rel = table as i64 - (use_at as i64 + COLOUR_USE.len() as i64 + 4);
            writes.push((use_at.add(COLOUR_USE.len()), (rel as i32).to_le_bytes().to_vec()));
            colours = true;
        }
    }
    if let Err(err) = win::write_all(writes) {
        win::VirtualFree(page, 0, win::MEM_RELEASE);
        return Err(err);
    }
    Ok(Report { players, sites: f.sites.len(), ring, colours })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the clean exe from disk (never the Steam folder) and checks every address.
    #[test]
    fn finds_the_patch_points_in_build_27140130() {
        let path = r"D:\dt_full_clean_27140130\dirttown.exe";
        let Ok(file) = std::fs::read(path).or_else(|_| std::fs::read(r"D:\dt_public_27140130\dirttown.exe")) else {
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
        for i in 0..nsec {
            let s = opt + opt_size + i * 40;
            let (vsize, rva, rawsize, raw) = (rd32(s + 8), rd32(s + 12), rd32(s + 16), rd32(s + 20));
            if &file[s..s + 5] == b".text" {
                text = Some((rva, &file[raw as usize..raw as usize + vsize.min(rawsize) as usize]));
            }
        }
        let (text_rva, text) = text.unwrap();
        let f = find(text, text_rva).unwrap();
        assert_eq!(f.cap_cmp, 0xb53d8b);
        assert_eq!(f.away, 0xb55a82);
        let want: [(&str, u32); SITES] = [
            ("world constructor", 0xeef562),
            ("world destructor", 0xef7b5f),
            ("walker defaults", 0xed6f1a),
            ("walker machines", 0xed73e4),
            ("walker names", 0xed737c),
            ("start points (1)", 0xf7bcf2),
            ("start points (2)", 0xf7bddd),
            ("Steam id, leave", 0xb4ad44),
            ("Steam id, join", 0xb53e4f),
            ("Steam id, redial", 0xb55cfe),
            ("Steam id, owner", 0xc7a45b),
            ("Steam id, keep", 0xc7b858),
            ("Steam id, machines", 0xfc2a2f),
            ("net slots +990h", 0xb56dde),
            ("net slots +550h", 0xb578f7),
            ("net slots +DD0h", 0xb58564),
            ("net slots +110h", 0xb5afba),
            ("net slots +110h (2)", 0xb5b0fa),
            ("net slots, leave", 0xb4aa52),
            ("net slots, reset", 0xb5161a),
        ];
        assert_eq!(f.sites, want.to_vec());
        let t = f.targets;
        assert_eq!(
            t,
            [
                0xeef420, 0xeef56c, 0xef7b50, 0xef7b64, 0xed6d4e, 0xed6f23, 0xed73eb, 0xed793c, 0xed7388, 0xf7bcfb,
                0xf7bde6, 0xb4ad50, 0xb53e57, 0xb55d06, 0xc7a463, 0xc7b860, 0xfc2a40, 0xb56e02, 0xb56de7, 0xb5879f,
                0xb5791b, 0xb57900, 0xb57f02, 0xb58588, 0xb5856d, 0xb58626, 0xb5afdd, 0xb5afc3, 0xb5ae86, 0xb5b103,
                0xb4aa5b, 0xb4a650, 0xb51bef, 0xb51624,
            ]
        );
        assert_eq!(f.create_count, 0xed73d6);
        assert_eq!(f.sid_guard2_imm, 0xc7b760);
        assert_eq!(f.found_check_imm, 0x705925);
        assert_eq!(f.av_dtor, 0x18986d0);
        assert_eq!(f.ring_rel, Some(0x489475));
        assert_eq!(f.colours, Some((0xd94a90, 0xdbc317, 0x1bf7800)));
        let b = |rva: u32| text[(rva - text_rva) as usize];
        assert_eq!(b(0xed73d6), 8);
        assert_eq!(b(0xc7b760), 7);
        assert_eq!(b(0x705925), 7);
        // every site is long enough for a jmp rel32
        for i in 0..SITES {
            assert!(site_len(i) >= 5);
        }
        // the side block holds what it says
        assert!(SB_STEAM + SIDE_MAX * 8 <= SB_SIZE);
        assert_eq!(SB_STEAM_M64 + 8 * 8, SB_STEAM);
    }
}
