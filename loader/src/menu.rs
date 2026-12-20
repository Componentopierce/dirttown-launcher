//! The mod manager, drawn on the game's main menu in the game's own look.
//!
//! How the game draws its menus (read 2026-11-24, build 26690600, static reading; RVAs):
//!   The start screen is `MainMenu_Draw` 0xc8c3f0 (result block, ?, site rows, menu state, ?, ?). It runs inside the
//!   game's Dear ImGui frame: it opens one borderless ImGui window named "start screen" over the whole display and
//!   draws everything by hand on that window's draw list with ImDrawList calls, using the game's own small kit:
//!     0x1145620  ImGuiIO *GetIO()                      (context pointer at 0x1e084e8, IO at +0x30, DisplaySize at IO+8)
//!     0x11492f0  float GetFontSize()
//!     0x1145860  ImDrawList *GetForegroundDrawList(ImGuiViewport *)   (0x11456b0 is the background one)
//!     0x11bddf0  ImDrawList::AddText(font, size, &pos, col, begin, end, wrap, clip)
//!     0x11a8720  ImDrawList::AddRectFilled(&min, &max, col, rounding, flags)
//!     0xcd8890   ImFont *body_font(bool)      0xcd88c0  ImFont *heading_font()
//!     0xcb9450   float ui_size(int role)      text sizes: 2, 4, 8 with the heading font; 3, 5, 9 with the body font
//!     0xcd8970   void palette(u32 out[5], int accent)   out[0] ink 2a2318, out[1] muted 6a5c44 (736652 for accent 3),
//!                                                       out[2] mid, out[3] paper (f0e7d0 / efe0a6 / efd5cd / f1e6c0), out[4] red b33a2b
//!     0xcd8da0   void panel(drawlist, ImVec2 min, ImVec2 max, int accent, bool notched)   the paper card: ten soft shadow
//!                                                       rects, a top-to-bottom gradient, faint stripes, a thin dark outline
//!   So the look is cream paper cards with dark brown ink and one red. The manager calls the same functions, so font,
//!   colours, card shape and scale are the game's own. Mouse hits in the game's menu go through ImGui items; this
//!   screen reads the mouse from Windows instead (cursor position in the game window, left button), to stay clear of
//!   ImGui structure layouts that were not read.
//! While the manager is open the game's own start screen is not run at all, so it cannot react to the same click or key.
//! While it is closed this code reads nothing but the mouse position and the left button.
//!
//! The manager screen (2026-11-25): a list on the left (ON / off, name, version, state: loaded, "on after restart",
//! "off after restart", "moved", trouble in red), a card on the right for the row under the mouse or the last one
//! clicked (name, author, version, description wrapped, what it needs, where it came from, its problems), and a
//! PROBLEMS view with everything the last start found (crate::ISSUES). Every change takes a restart: the file table
//! and the patches are made once, before the game's own start-up.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

// The kit's addresses. Demo: the RVAs above (static reading, 2026-11-24). Full game, build 27140130 (2026-12-04): the
// same functions, matched by tools/full_port_match.py (code-identical except the start screen) and found at load by
// signature. The full game split the demo's MainMenu_Draw: the start screen 0x121d320 opens the "start screen" window
// and draws the saves list, the bottom bar and the job ticket, and calls 0x120aec0 for the site register. It takes
// seven arguments (result block, ?, rows, state, three more on the stack) and its result block is 24 bytes, which it
// zeroes itself first ("nothing chosen").
#[derive(Clone, Copy)]
struct Kit {
    main_menu: usize,
    get_io: usize,
    font_size: usize,
    fg_drawlist: usize,
    add_text: usize,
    add_rect_filled: usize,
    body_font: usize,
    head_font: usize,
    palette: usize,
    panel: usize,
}
const DEMO_KIT: Kit = Kit {
    main_menu: 0xc8c3f0,
    get_io: 0x1145620,
    font_size: 0x11492f0,
    fg_drawlist: 0x1145860,
    add_text: 0x11bddf0,
    add_rect_filled: 0x11a8720,
    body_font: 0xcd8890,
    head_font: 0xcd88c0,
    palette: 0xcd8970,
    panel: 0xcd8da0,
};
const FULL_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig { name: "start screen", rva: 0x121d320, delta: 0, pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 68 05 00 00 c5 f8 11 b4 24 c0 04 00 00" },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x17659e0, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? 48 83 c0 30 c3" },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x17696b0, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? f3 0f 10 80 38 13 00 00 c3 48 8b 05 ?? ?? ?? ?? 48 8b 80 50 13 00 00" },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x1765c20, delta: 0, pat: "57 56 53 48 83 ec 40 48 8b 3d ?? ?? ?? ?? 48 89 cb 48 85 c9 0f 84 ?? ?? ?? ?? 48 8b b3 c0 00 00 00" },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x17de1b0, delta: 0, pat: "48 81 ec 88 00 00 00 0f 11 74 24 60 0f 11 7c 24 70 4c 8b 84 24 c0 00 00 00" },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x17c8ae0, delta: 0, pat: "53 48 83 ec 30 48 89 cb 49 89 d2 4d 89 c3" },
    crate::sig::Sig { name: "body font", rva: 0x1293d70, delta: 0, pat: "84 c9 74 ?? 48 8b 05 ?? ?? ?? ?? 48 85 c0" },
    crate::sig::Sig { name: "heading font", rva: 0x1293da0, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? 48 85 c0 74 ?? c3 0f 1f 00 e9 ?? ?? ?? ?? 66 66 2e 0f 1f 84 00 00 00 00 00 48 8b 05 ?? ?? ?? ??" },
    crate::sig::Sig { name: "palette", rva: 0x1293e50, delta: 0, pat: "56 53 48 81 ec a8 00 00 00 c5 f8 11 74 24 70 c5 f8 11 bc 24 80 00 00 00 c5 78 11 84 24 90 00 00 00 c5 f8 10 05 ?? ?? ?? ??" },
    crate::sig::Sig { name: "paper panel", rva: 0x1294280, delta: 0, pat: "55 57 56 53 48 81 ec 08 01 00 00 c5 f8 11 74 24 60 c5 f8 11 7c 24 70 c5 78 11 84 24 80 00 00 00 c5 78 11 8c 24 90 00 00 00 c5 78 11 94 24 a0 00 00 00 c5 78 11 9c 24 b0 00 00 00 c5 78 11 a4 24 c0 00 00 00 c5 78 11 ac 24 d0 00 00 00 c5 78 11 b4 24 e0 00 00 00 c5 78 11 bc 24 f0 00 00 00 c4 41 20 57 db" },
];
/// The staging build 27184849 (2026-12-06): the same kit; the start screen's prologue changed (frame 0x568 -> 0x4a8 bytes, xmm6..15
/// saved), its seven arguments and 24 byte result are as before (both callers read the same way).
const STAGING_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig { name: "start screen", rva: 0x128f340, delta: 0, pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec a8 04 00 00 c5 f8 11 b4 24 00 04 00 00 c5 f8 11 bc 24 10 04 00 00 c5 78 11 84 24 20 04 00 00 c5 78 11 8c 24 30 04 00 00 c5 78 11 94 24 40 04 00 00 c5 78 11 9c 24 50 04 00 00 c5 78 11 a4 24 60 04 00 00 c5 78 11 ac 24 70 04 00 00 c5 78 11 b4 24 80 04 00 00 c5 78 11 bc 24 90 04 00 00 48 89 d6" },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x17d8d20, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? 48 83 c0 30 c3" },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x17dc9f0, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? f3 0f 10 80 38 13 00 00 c3 48 8b 05 ?? ?? ?? ?? 48 8b 80 50 13 00 00" },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x17d8f60, delta: 0, pat: "57 56 53 48 83 ec 40 48 8b 3d ?? ?? ?? ?? 48 89 cb 48 85 c9 0f 84 ?? ?? ?? ?? 48 8b b3 c0 00 00 00" },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x18514f0, delta: 0, pat: "48 81 ec 88 00 00 00 0f 11 74 24 60 0f 11 7c 24 70 4c 8b 84 24 c0 00 00 00" },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x183be20, delta: 0, pat: "53 48 83 ec 30 48 89 cb 49 89 d2 4d 89 c3" },
    crate::sig::Sig { name: "body font", rva: 0x13067b0, delta: 0, pat: "84 c9 74 ?? 48 8b 05 ?? ?? ?? ?? 48 85 c0" },
    crate::sig::Sig { name: "heading font", rva: 0x13067e0, delta: 0, pat: "48 8b 05 ?? ?? ?? ?? 48 85 c0 74 ?? c3 0f 1f 00 e9 ?? ?? ?? ?? 66 66 2e 0f 1f 84 00 00 00 00 00 48 8b 05 ?? ?? ?? ??" },
    crate::sig::Sig { name: "palette", rva: 0x1306890, delta: 0, pat: "56 53 48 81 ec a8 00 00 00 c5 f8 11 74 24 70 c5 f8 11 bc 24 80 00 00 00 c5 78 11 84 24 90 00 00 00 c5 f8 10 05 ?? ?? ?? ??" },
    crate::sig::Sig { name: "paper panel", rva: 0x1306cc0, delta: 0, pat: "55 57 56 53 48 81 ec 08 01 00 00 c5 f8 11 74 24 60 c5 f8 11 7c 24 70 c5 78 11 84 24 80 00 00 00 c5 78 11 8c 24 90 00 00 00 c5 78 11 94 24 a0 00 00 00 c5 78 11 9c 24 b0 00 00 00 c5 78 11 a4 24 c0 00 00 00 c5 78 11 ac 24 d0 00 00 00 c5 78 11 b4 24 e0 00 00 00 c5 78 11 bc 24 f0 00 00 00 c4 41 20 57 db" },
];
/// Staging2 27212622 (2026-12-07): the kit's code is unchanged and sits at new places; the start screen is rewritten (frame 0x528,
/// still seven arguments and a 24 byte result block), its prologue is the pattern below.
const STAGING2_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig { name: "start screen", rva: 0x11a86d0, delta: 0, pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 28 05 00 00 c5 f8 11 b4 24 a0 04 00 00 c5 f8 11 bc 24 b0 04 00 00 c5 78 11 84 24 c0 04 00 00 c5 78 11 8c 24 d0 04 00 00" },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x16dd720, delta: 0, pat: STAGING_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x16e13f0, delta: 0, pat: STAGING_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x16dd960, delta: 0, pat: STAGING_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x1755ef0, delta: 0, pat: STAGING_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x1740820, delta: 0, pat: STAGING_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x120fcf0, delta: 0, pat: STAGING_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x120fd20, delta: 0, pat: STAGING_KIT_SIGS[7].pat },
    crate::sig::Sig { name: "palette", rva: 0x120fdd0, delta: 0, pat: STAGING_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x1210200, delta: 0, pat: STAGING_KIT_SIGS[9].pat },
];
const STAGING3_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig { name: "start screen", rva: 0x11ced10, delta: 0, pat: STAGING2_KIT_SIGS[0].pat },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x1703320, delta: 0, pat: STAGING2_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x1706ff0, delta: 0, pat: STAGING2_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x1703560, delta: 0, pat: STAGING2_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x177baf0, delta: 0, pat: STAGING2_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x1766420, delta: 0, pat: STAGING2_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x1235970, delta: 0, pat: STAGING2_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x12359a0, delta: 0, pat: "48 8b 05 b1 39 c7 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x1235aa0, delta: 0, pat: STAGING2_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x1235ed0, delta: 0, pat: STAGING2_KIT_SIGS[9].pat },
];
// In staging 27267753 two functions share the short prologue. The rest of
// this signature checks the start screen's register saves and arguments.
// Its caller at 0x84a50b still passes seven arguments and reads the same
// 24-byte answer. The start screen keeps the site-row vector in r15.
const STAGING4_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig {
        name: "start screen",
        rva: 0x11e4a90,
        delta: 0,
        pat: concat!(
            "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 28 05 00 00 ",
            "c5 f8 11 b4 24 a0 04 00 00 c5 f8 11 bc 24 b0 04 00 00 ",
            "c5 78 11 84 24 c0 04 00 00 c5 78 11 8c 24 d0 04 00 00 ",
            "c5 78 11 94 24 e0 04 00 00 c5 78 11 9c 24 f0 04 00 00 ",
            "c5 78 11 a4 24 00 05 00 00 c5 78 11 ac 24 10 05 00 00 ",
            "c5 c8 57 f6 48 89 d3 4d 89 c7 4d 89 cc 48 89 8c 24 70 05 00 00"
        ),
    },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x17120a0, delta: 0, pat: STAGING3_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x1715d70, delta: 0, pat: STAGING3_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x17122e0, delta: 0, pat: STAGING3_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x178a870, delta: 0, pat: STAGING3_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x17751a0, delta: 0, pat: STAGING3_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x124aaf0, delta: 0, pat: STAGING3_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x124ab20, delta: 0, pat: "48 8b 05 91 48 c7 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x124ac20, delta: 0, pat: STAGING3_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x124b050, delta: 0, pat: STAGING3_KIT_SIGS[9].pat },
];
// Public build 27290801 (2026-12-10): the start screen keeps its fourth argument in rbp (was r12); the caller passes
// the same seven arguments. The heading font's pattern carries a new global address.
const PUBLIC2_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig {
        name: "start screen",
        rva: 0x1224c00,
        delta: 0,
        pat: concat!(
            "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 28 05 00 00 ",
            "c5 f8 11 b4 24 a0 04 00 00 c5 f8 11 bc 24 b0 04 00 00 ",
            "c5 78 11 84 24 c0 04 00 00 c5 78 11 8c 24 d0 04 00 00 ",
            "c5 78 11 94 24 e0 04 00 00 c5 78 11 9c 24 f0 04 00 00 ",
            "c5 78 11 a4 24 00 05 00 00 c5 78 11 ac 24 10 05 00 00 ",
            "c5 c8 57 f6 48 89 d3 4d 89 c7 4c 89 cd 48 89 8c 24 70 05 00 00"
        ),
    },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x1751620, delta: 0, pat: STAGING3_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x17552f0, delta: 0, pat: STAGING3_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x1751860, delta: 0, pat: STAGING3_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x17c9df0, delta: 0, pat: STAGING3_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x17b4720, delta: 0, pat: STAGING3_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x128b2f0, delta: 0, pat: STAGING3_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x128b320, delta: 0, pat: "48 8b 05 71 b0 c7 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x128b420, delta: 0, pat: STAGING3_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x128b850, delta: 0, pat: STAGING3_KIT_SIGS[9].pat },
];
// Public build 27345207.
const PUBLIC3_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig {
        name: "start screen",
        rva: 0x1293d10,
        delta: 0,
        pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 98 04 00 00 c5 f8 11 b4 24 10 04 00 00 c5 f8 11 bc 24 20 04 00 00 c5 78 11 84 24 30 04 00 00 c5 78 11 8c 24 40 04 00 00 c5 78 11 94 24 50 04 00 00 c5 78 11 9c 24 60 04 00 00 c5 78 11 a4 24 70 04 00 00 c5 78 11 ac 24 80 04 00 00 c5 c8 57 f6 48 89 d6 4c 89 c5 4c 89",
    },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x17c65e0, delta: 0, pat: STAGING3_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x17ca2b0, delta: 0, pat: STAGING3_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x17c6820, delta: 0, pat: STAGING3_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x183edb0, delta: 0, pat: STAGING3_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x18296e0, delta: 0, pat: STAGING3_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x13007b0, delta: 0, pat: STAGING3_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x13007e0, delta: 0, pat: "48 8b 05 f1 cc c8 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x13008e0, delta: 0, pat: STAGING3_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x1300d10, delta: 0, pat: STAGING3_KIT_SIGS[9].pat },
];
// Steam build 27366926
const PUBLIC4_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig {
        name: "start screen",
        rva: 0x1294410,
        delta: 0,
        pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 98 04 00 00 c5 f8 11 b4 24 10 04 00 00 c5 f8 11 bc 24 20 04 00 00 c5 78 11 84 24 30 04 00 00 c5 78 11 8c 24 40 04 00 00 c5 78 11 94 24 50 04 00 00 c5 78 11 9c 24 60 04 00 00 c5 78 11 a4 24 70 04 00 00 c5 78 11 ac 24 80 04 00 00 c5 c8 57 f6 48 89 d6 4d 89 c4 4c 89",
    },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x17c7160, delta: 0, pat: STAGING3_KIT_SIGS[1].pat },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x17cae30, delta: 0, pat: STAGING3_KIT_SIGS[2].pat },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x17c73a0, delta: 0, pat: STAGING3_KIT_SIGS[3].pat },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x183f930, delta: 0, pat: STAGING3_KIT_SIGS[4].pat },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x182a260, delta: 0, pat: STAGING3_KIT_SIGS[5].pat },
    crate::sig::Sig { name: "body font", rva: 0x1301330, delta: 0, pat: STAGING3_KIT_SIGS[6].pat },
    crate::sig::Sig { name: "heading font", rva: 0x1301360, delta: 0, pat: "48 8b 05 71 d1 c8 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x1301460, delta: 0, pat: STAGING3_KIT_SIGS[8].pat },
    crate::sig::Sig { name: "paper panel", rva: 0x1301890, delta: 0, pat: STAGING3_KIT_SIGS[9].pat },
];
// Steam build 27535554
const PUBLIC5_KIT_SIGS: [crate::sig::Sig; 10] = [
    crate::sig::Sig { name: "start screen", rva: 0x12e7070, delta: 0, pat: "41 57 41 56 41 55 41 54 55 57 56 53 48 81 ec 68 05 00 00 c5 f8 11 b4 24 e0 04 00 00 c5 f8 11 bc" },
    crate::sig::Sig { name: "ImGui GetIO", rva: 0x18403e0, delta: 0, pat: "48 8b 05 41 a3 a7 00 48 83 c0 30 c3 0f 1f 40 00" },
    crate::sig::Sig { name: "ImGui GetFontSize", rva: 0x18440b0, delta: 0, pat: "48 8b 05 71 66 a7 00 f3 0f 10 80 38 13 00 00 c3" },
    crate::sig::Sig { name: "ImGui GetForegroundDrawList", rva: 0x1840620, delta: 0, pat: "57 56 53 48 83 ec 40 48 8b 3d fa a0 a7 00 48 89" },
    crate::sig::Sig { name: "ImDrawList AddText", rva: 0x18b8bb0, delta: 0, pat: "48 81 ec 88 00 00 00 0f 11 74 24 60 0f 11 7c 24 70 4c 8b 84 24 c0 00 00" },
    crate::sig::Sig { name: "ImDrawList AddRectFilled", rva: 0x18a34e0, delta: 0, pat: "53 48 83 ec 30 48 89 cb 49 89 d2 4d 89 c3 41 81" },
    crate::sig::Sig { name: "body font", rva: 0x13786b0, delta: 0, pat: "84 c9 74 14 48 8b 05 25 ec d1 00 48 85 c0 74 14" },
    crate::sig::Sig { name: "heading font", rva: 0x13786e0, delta: 0, pat: "48 8b 05 f1 eb d1 00 48 85 c0 74 04 c3 0f 1f 00" },
    crate::sig::Sig { name: "palette", rva: 0x13787e0, delta: 0, pat: "56 53 48 81 ec a8 00 00 00 c5 f8 11 74 24 70 c5 f8 11 bc 24 80 00 00 00 c5 78 11 84 24 90 00 00 00 c5 f8 10 05 d7 f3 ad 00 c5 c8 57 f6 48 89 cb" },
    crate::sig::Sig { name: "paper panel", rva: 0x1378c10, delta: 0, pat: "55 57 56 53 48 81 ec 08 01 00 00 c5 f8 11 74 24 60 c5 f8 11 7c 24 70 c5 78 11 84 24 80 00 00 00 c5 78 11 8c 24 90 00 00 00 c5 78 11 94 24 a0 00 00 00 c5 78 11 9c 24 b0 00 00 00 c5 78 11 a4 24 c0 00 00 00 c5 78 11 ac 24 d0 00 00 00 c5 78 11 b4 24 e0 00 00 00 c5 78 11 bc 24 f0 00 00 00 c4 41 20 57 db bb 0a 00 00 00 c5 79 6e fa 48 c1 ea 20 48 89 ce 44 89 cf 4c 89 84 24 40 01 00 00 c5" },
];
static mut KIT: Kit = DEMO_KIT;
/// Test switch for the full game (2026-12-04), the plug-in's autostart moved into the loader: a file
/// <game>\dt_autostart.toml (site = "<stem>", wait_frames = 90, action = 1) makes the start screen answer PLAY on that
/// site's row once, as if it had been clicked, and is then renamed dt_autostart.toml.used. Only test copies carry it.
/// The answer block (read 2026-12-04 in the main loop 0x1407a5060): u32 action at +0 (the main loop switches on it,
/// 16 cases, table 0x141b72458), u64 row at +8 (an index into the site files, 0x28 bytes a path), u64 at +0x10.
struct Auto {
    site: String,
    wait: u32,
    action: u32,
    file: PathBuf,
    frames: u32,
    done: bool,
    listed: bool,
}
static AUTO: Mutex<Option<Auto>> = Mutex::new(None);

/// The bottom bar with SETTINGS and QUIT, in units of the display height: (top, bottom, right end, box inset, box line).
/// Demo: measured on a 3440 x 1440 screenshot, 2026-11-24. Full game: on a 1280 x 720 one of the copy, 2026-12-04
/// (bar x 151..331, y 657..697; boxes inset 5 px, line 2 px).
static mut BAR: [f32; 5] = [0.9556, 0.9847, 0.268, 0.0042, 0.0021];

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> usize;
    fn GetWindowThreadProcessId(hwnd: usize, pid: *mut u32) -> u32;
    fn GetCursorPos(p: *mut [i32; 2]) -> i32;
    fn ScreenToClient(hwnd: usize, p: *mut [i32; 2]) -> i32;
    fn GetClientRect(hwnd: usize, r: *mut [i32; 4]) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
}

type Manifest = crate::ModToml;
#[derive(Clone)]
struct Row {
    id: String,
    on: bool,
    m: Manifest,
}
struct Menu {
    open: bool,
    rows: Vec<Row>,
    loaded: Vec<String>, // what this run of the game loaded, in order
    features: Vec<String>, // the code features that started this run
    dirty: bool,
    saved_note: String,
    page: usize,
    was_down: bool,
    operator: bool,
    host_pending: Option<Preparation>,
    mods_dir: PathBuf,
    picked: Option<String>, // the row whose card shows when the mouse is on none
    problems: bool,         // the PROBLEMS view in place of the list
}
static MENU: Mutex<Option<Menu>> = Mutex::new(None);
static mut T_MAIN_MENU: usize = 0;
static mut BASE: usize = 0;

type FnMainMenu = unsafe extern "system" fn(*mut [u64; 2], usize, usize, usize, usize, usize) -> *mut [u64; 2];

fn read_rows(mods_dir: &std::path::Path, order: &[String]) -> Vec<Row> {
    let mut rows = Vec::new();
    for id in order {
        if mods_dir.join(id).is_dir() {
            rows.push(Row { id: id.clone(), on: true, m: crate::mod_card(mods_dir, id).0 });
        }
    }
    let mut rest: Vec<String> = std::fs::read_dir(mods_dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with('_') && !n.starts_with('.') && !order.contains(n)).collect();
    rest.sort();
    for id in rest {
        let m = crate::mod_card(mods_dir, &id).0;
        rows.push(Row { id, on: false, m });
    }
    rows
}

// Only replace the stock logo once the matching Studio UI hook is installed.
static STUDIO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn studio_enabled() -> bool {
    STUDIO.load(Ordering::Acquire)
}

/// Called once at start-up, after the mods are loaded. `loaded` is the load order in effect for this run.
pub unsafe fn init(base: usize, mods_dir: PathBuf, loaded: Vec<String>, all_on_by_default: bool, features: Vec<String>) -> String {
    BASE = base;
    let mut rows = read_rows(&mods_dir, &loaded);
    if all_on_by_default {
        rows.iter_mut().for_each(|r| r.on = true);
    }
    if let Ok(mut g) = MENU.lock() {
        *g = Some(Menu { open: false, rows, loaded, features, dirty: false, saved_note: String::new(), page: 0, was_down: false, operator: false, host_pending: None, mods_dir, picked: None, problems: false });
    }
    let full = crate::is_full(crate::build());
    if full {
        let sigs = match crate::build() {
            crate::BUILD_STAGING => &STAGING_KIT_SIGS,
            crate::BUILD_STAGING2 => &STAGING2_KIT_SIGS,
            crate::BUILD_STAGING3 => &STAGING3_KIT_SIGS,
            crate::BUILD_STAGING4 => &STAGING4_KIT_SIGS,
            crate::BUILD_PUBLIC2 => &PUBLIC2_KIT_SIGS,
            crate::BUILD_PUBLIC3 => &PUBLIC3_KIT_SIGS,
            crate::BUILD_PUBLIC4 => &PUBLIC4_KIT_SIGS,
            crate::BUILD_PUBLIC5 => &PUBLIC5_KIT_SIGS,
            _ => &FULL_KIT_SIGS,
        };
        match crate::sig::resolve(base, sigs) {
            Ok(r) => {
                KIT = Kit { main_menu: r[0], get_io: r[1], font_size: r[2], fg_drawlist: r[3], add_text: r[4], add_rect_filled: r[5], body_font: r[6], head_font: r[7], palette: r[8], panel: r[9] };
                BAR = [657.0 / 720.0, 697.0 / 720.0, 331.0 / 720.0, 5.0 / 720.0, 2.0 / 720.0];
            }
            Err(bad) => return format!("menu: the start screen's kit was not all found by its signatures ({}); no mod manager in game this run", bad.join("; ")),
        }
    } else if crate::build() != crate::BUILD_DEMO {
        return "menu: no mod manager on this build".to_string();
    }
    if full {
        let f = crate::STATE.get().map(|st| st.game.join("dt_autostart.toml"));
        if let Some(f) = f.filter(|f| f.is_file()) {
            let v: toml::Value = std::fs::read_to_string(&f).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or(toml::Value::Integer(0));
            let site = v.get("site").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
            let wait = v.get("wait_frames").and_then(|x| x.as_integer()).unwrap_or(90).max(1) as u32;
            let action = v.get("action").and_then(|x| x.as_integer()).unwrap_or(1) as u32;
            crate::log(&format!("autostart: {} asks for PLAY (action {action}) on the site '{site}' after {wait} start-screen frames", f.display()));
            if let Ok(mut g) = AUTO.lock() {
                *g = Some(Auto { site, wait, action, file: f, frames: 0, done: false, listed: false });
            }
        }
    }
    let hook = if full { h_start_screen as usize } else { h_main_menu as usize };
    match crate::detour(base + KIT.main_menu, hook) {
        Ok(t) => {
            T_MAIN_MENU = t;
            if crate::build() == crate::BUILD_PUBLIC4 && KIT.get_io == 0x17c7160 || crate::build() == crate::BUILD_PUBLIC5 && KIT.get_io == 0x18403e0 {
                STUDIO.store(true, Ordering::Release);
            }
            format!("menu: the start screen {:#x} is hooked; a MODS button on the main menu opens the mod manager", KIT.main_menu)
        }
        Err(e) => format!("menu: the start screen could not be hooked ({e}); no mod manager in game this run"),
    }
}

// ------------------------------------------------------------------ drawing with the game's own kit
#[allow(dead_code)] // head, muted and link: the game-look manager's, kept for the MODS button and later use
struct Ui {
    dl: usize,
    body: usize,
    head: usize,
    ink: u32,
    muted: u32,
    red: u32,
    mx: f32,
    my: f32,
    click: bool,
}
impl Ui {
    unsafe fn text(&self, font: usize, size: f32, x: f32, y: f32, col: u32, s: &str) {
        let f: unsafe extern "system" fn(usize, usize, f32, *const [f32; 2], u32, *const u8, *const u8, f32, *const c_void) =
            std::mem::transmute(BASE + KIT.add_text);
        let pos = [x.round(), y.round()];
        f(self.dl, font, size, &pos, col, s.as_ptr(), s.as_ptr().add(s.len()), 0.0, std::ptr::null());
    }
    unsafe fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, col: u32) {
        let f: unsafe extern "system" fn(usize, *const [f32; 2], *const [f32; 2], u32, f32, i32) = std::mem::transmute(BASE + KIT.add_rect_filled);
        f(self.dl, &[x0, y0], &[x1, y1], col, 0.0, 0);
    }
    #[allow(dead_code)] // the game's own card; the manager draws the launcher's sheet since 2026-12-06
    unsafe fn panel(&self, x0: f32, y0: f32, x1: f32, y1: f32, accent: i32) {
        let f: unsafe extern "system" fn(usize, u64, u64, i32, u8) = std::mem::transmute(BASE + KIT.panel);
        let pack = |a: f32, b: f32| (a.to_bits() as u64) | ((b.to_bits() as u64) << 32);
        f(self.dl, pack(x0, y0), pack(x1, y1), accent, 0);
    }
    fn over(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        self.mx >= x0 && self.mx < x1 && self.my >= y0 && self.my < y1
    }
    /// A word that can be clicked: red while the mouse is on it. The width is an estimate (text is not measured).
    unsafe fn link(&self, x: f32, y: f32, size: f32, s: &str, col: u32) -> bool {
        let (w, h) = (s.len() as f32 * size * 0.6, size * 1.15);
        let hot = self.over(x - size * 0.2, y, x + w, y + h);
        if hot {
            self.rect(x - size * 0.2, y + h - 2.0, x + w, y + h, self.red);
        }
        self.text(self.head, size, x, y, if hot { self.red } else { col }, s);
        hot && self.click
    }
    /// Body text wrapped by a character count (text is not measured: about 0.5 of the size a character). Returns the y after it.
    unsafe fn wrapped(&self, size: f32, x: f32, mut y: f32, width: f32, max_lines: usize, col: u32, s: &str) -> f32 {
        let per = ((width / (size * 0.58)).floor() as usize).max(12);
        let (mut line, mut n) = (String::new(), 0);
        for word in s.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per {
                n += 1;
                if n == max_lines {
                    line.push_str(" ...");
                }
                self.text(self.body, size, x, y, col, &line);
                y += size * 1.3;
                line.clear();
                if n == max_lines {
                    return y;
                }
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            self.text(self.body, size, x, y, col, &line);
            y += size * 1.3;
        }
        y
    }
}

/// Mouse position in the game's own UI units and whether the left button went down this frame.
unsafe fn mouse(w: f32, h: f32, was_down: &mut bool) -> (f32, f32, bool) {
    #[cfg(feature="tour_test")]
    if std::path::Path::new("THIS_IS_A_NET_TEST_COPY.txt").exists(){
        if let Ok(spec)=std::fs::read_to_string("studio-test.txt"){
            let v:Vec<f32>=spec.split_whitespace().filter_map(|q|q.parse().ok()).collect();
            if v.len()==3{let down=v[2]>0.;let click=down&&!*was_down;*was_down=down;return(v[0],v[1],click)}
        }
    }
    let hwnd = GetForegroundWindow();
    let mut pid = 0u32;
    if hwnd == 0 || GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid != GetCurrentProcessId() {
        *was_down = false;
        return (-1.0, -1.0, false); // the game is not in front: no input at all
    }
    let (mut p, mut r) = ([0i32; 2], [0i32; 4]);
    if GetCursorPos(&mut p) == 0 || ScreenToClient(hwnd, &mut p) == 0 || GetClientRect(hwnd, &mut r) == 0 || r[2] <= 0 || r[3] <= 0 {
        return (-1.0, -1.0, false);
    }
    let down = GetAsyncKeyState(1) as u16 & 0x8000 != 0;
    let click = down && !*was_down;
    *was_down = down;
    (p[0] as f32 * w / r[2] as f32, p[1] as f32 * h / r[3] as f32, click)
}

fn save(m: &mut Menu) {
    let on: Vec<&Row> = m.rows.iter().filter(|r| r.on).collect();
    let off: Vec<&Row> = m.rows.iter().filter(|r| !r.on).collect();
    let mut t = String::from("# The mods that load, in this order. When two carry the same file, the later one wins.\n# Written by the in-game mod manager. `off` is only the manager's memory of what is switched off.\norder = [\n");
    for r in &on {
        t.push_str(&format!("  \"{}\",\n", r.id));
    }
    t.push_str("]\noff = [\n");
    for r in &off {
        t.push_str(&format!("  \"{}\",\n", r.id));
    }
    t.push_str("]\n");
    let p = m.mods_dir.join("loadorder.toml");
    let tmp = m.mods_dir.join("loadorder.toml.new");
    let ok = std::fs::write(&tmp, t).is_ok() && std::fs::rename(&tmp, &p).is_ok();
    let now: Vec<String> = on.iter().map(|r| r.id.clone()).collect();
    m.dirty = false;
    m.saved_note = if !ok {
        "Could not write mods\\loadorder.toml.".to_string()
    } else if now == m.loaded {
        "Saved. This is what is loaded now.".to_string()
    } else {
        "Saved. Restart the game to apply.".to_string()
    };
    crate::log(&format!("menu: loadorder.toml {} ({} on, {} off)", if ok { "written" } else { "could NOT be written" }, on.len(), off.len()));
}

/// What a row says about itself against what this run loaded: (text, is it a pending change).
/// "moved" compares places among the mods that are both on now and loaded in this run, so switching one mod off
/// does not mark every mod below it.
fn state_of(r: &Row, rows: &[Row], loaded: &[String]) -> (&'static str, bool) {
    let was = loaded.iter().position(|l| l == &r.id);
    let place_now = rows.iter().filter(|x| x.on && loaded.contains(&x.id)).position(|x| x.id == r.id);
    let place_was = loaded.iter().filter(|l| rows.iter().any(|x| x.on && &x.id == *l)).position(|l| l == &r.id);
    match (r.on, was) {
        (true, Some(_)) if place_now == place_was => ("loaded", false),
        (true, Some(_)) => ("moved, restart", true),
        (true, None) => ("on after restart", true),
        (false, Some(_)) => ("off after restart", true),
        (false, None) => ("", false),
    }
}

struct Preparation { action:[u64;3], since:std::time::Instant, down:bool }
unsafe fn hosting_card(task:&mut Preparation,waiting:bool)->bool{
 let io = std::mem::transmute::<usize,unsafe extern "system" fn()->usize>(BASE+KIT.get_io)();
 let [w,h]=*((io+8) as *const [f32;2]);
 let dl=std::mem::transmute::<usize,unsafe extern "system" fn(usize)->usize>(BASE+KIT.fg_drawlist)(0);
 if dl==0||w<240.||h<160.{return false}
 let body=std::mem::transmute::<usize,unsafe extern "system" fn(u8)->usize>(BASE+KIT.body_font)(1);
 let (mx,my,click)=mouse(w,h,&mut task.down);
 let ui=Ui{dl,body,head:body,ink:0,muted:0,red:0,mx,my,click};
 let s=(h/1000.).min(w/860.);
 let(x,y)=(w*0.5-238.*s,h*0.50-90.*s);
 let ink=0xff18232a;let red=0xff2b3ab3;
 ui.rect(0.,0.,w,h,0x640e1216);
 ui.rect(x+6.*s,y+7.*s,x+482.*s,y+184.*s,0x51151613);
 ui.rect(x,y,x+476.*s,y+177.*s,0xffd0e7f0);
 for j in 1..32{let l=x+j as f32*14.8*s;ui.rect(l,y,l+0.9*s,y+177.*s,0x0818232a);}
 ui.text(body,23.*s,x+19.*s,y+15.*s,ink,if task.action[0]==3{"HOST NEW SITE"}else{"HOST SITE"});
 ui.rect(x+18.*s,y+49.*s,x+458.*s,y+51.*s,ink);
 ui.text(body,16.*s,x+19.*s,y+65.*s,ink,if waiting{"Checking game data and installed mods..."}else{"Opening site..."});
 let t=task.since.elapsed().as_secs_f32();
 ui.text(body,15.*s,x+19.*s,y+124.*s,ink,&format!("ELAPSED   {:02}:{:02}",(t as u32)/60,(t as u32)%60));
 ui.rect(x+19.*s,y+99.*s,x+456.*s,y+102.*s,0x3018232a);
 let l=if waiting{(1.-(t*2.55).cos())*182.}else{0.};
 ui.rect(x+(19.+l)*s,y+99.*s,x+(if waiting{92.+l}else{456.})*s,y+102.*s,red);
 let (l,u,r,b)=(x+363.*s,y+117.*s,x+457.*s,y+154.*s);
 let hot=ui.over(l,u,r,b);
 if waiting{
  let col=if hot{red}else{ink};
  outline(&ui,l,u,r,b,1.9*s,col);
  ui.text(body,16.*s,l+16.*s,u+9.*s,col,"CANCEL");
 }
 let mut pid=0;
 let focused=GetWindowThreadProcessId(GetForegroundWindow(),&mut pid)!=0 && pid==GetCurrentProcessId();
 waiting && ((hot&&click)||(focused&&GetAsyncKeyState(27)<0))
}


unsafe fn draw(m: &mut Menu) {
    let io: usize = std::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(BASE + KIT.get_io)();
    let (w, h) = (*((io + 8) as *const f32), *((io + 12) as *const f32));
    if !(w > 100.0 && h > 100.0) {
        return;
    }
    let fs: f32 = std::mem::transmute::<usize, unsafe extern "system" fn() -> f32>(BASE + KIT.font_size)();
    let dl: usize = std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(BASE + KIT.fg_drawlist)(0);
    if dl == 0 || !(fs > 4.0) {
        return;
    }
    let body: usize = std::mem::transmute::<usize, unsafe extern "system" fn(u8) -> usize>(BASE + KIT.body_font)(0);
    let head: usize = std::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(BASE + KIT.head_font)();
    let mut pal = [0u32; 5];
    std::mem::transmute::<usize, unsafe extern "system" fn(*mut [u32; 5], i32) -> usize>(BASE + KIT.palette)(&mut pal, 0);
    let (mx, my, click) = mouse(w, h, &mut m.was_down);
    let ui = Ui { dl, body, head, ink: pal[0], muted: pal[1], red: pal[4], mx, my, click };
    // ui_size() gives multiples of the base size that are small on their own (seen 2026-11-24 at 1440 lines: base 20, roles 4 and 5
    // 12.4, role 9 14.4), so the menu's sizes are set from the base, as the game's cards do with their own factors
    let (s_title, s_head, s_body, s_small) = (fs * 1.4, fs * 1.0, fs * 0.92, fs * 0.74);
    let bold: usize = std::mem::transmute::<usize, unsafe extern "system" fn(u8) -> usize>(BASE + KIT.body_font)(1);
    let issues: Vec<crate::Issue> = crate::ISSUES.lock().map(|g| g.clone()).unwrap_or_default();

    if !m.open {
        // A button in the look of the game's own SETTINGS and QUIT (a cream bar, a dark outlined box, heading type),
        // placed just right of QUIT. Measured on a 3440 x 1440 screenshot of the main menu, 2026-11-24: the game's bar
        // runs from y = 0.9556 h to 0.9847 h and ends at x = 0.268 h; its boxes are inset 0.0042 h with a 0.0021 h line.
        let on = m.rows.iter().filter(|r| r.on).count();
        // staging2 (2026-12-07): the game has its own MODS button (bar: SETTINGS, MODS, QUIT), so ours is "DT MODS" and sits
        // above the bar's left end, on no button of the game's (measured on a 1280 x 720 shot: bar x 151.., y 657..697)
        let above = matches!(crate::build(), crate::BUILD_STAGING2 | crate::BUILD_STAGING3);
        let name = "DT MODS";
        let label = if issues.is_empty() { format!("{name} {on}/{}", m.rows.len()) } else if above { format!("{name} {on}/{}  !{}", m.rows.len(), issues.len()) } else { format!("{name} {on}/{}  {} PROBLEM{}", m.rows.len(), issues.len(), if issues.len() == 1 { "" } else { "S" }) };
        let bar = BAR;
        let (mut y0, mut y1) = (h * bar[0], h * bar[1]);
        let mut x0 = h*(bar[2]+0.0084);
        if let Some([left,top,right,bottom])=motion::TRAY.try_lock().ok().and_then(|g| *g){
            x0=right+9.;y0=top;y1=bottom;
            // The name ticket sits just to the left of Settings. Width varies with Steam name.
            let u=(bottom-top)/42.;
            let badge=ui.over(9.*u,top-4.*u,left-3.*u,bottom+3.*u);
            if click {m.operator=badge && !m.operator; if m.operator {crate::log("studio: operator opened");}}
            if badge || m.operator {
                ui.rect(24.*u,bottom+1.,left-6.*u,bottom+4.*u,ui.red);
            }
            if m.operator && u>0. {
                let x=27.*u;
                let y=top-155.*u;
                let font=if bold!=0 {bold} else {head};
                ui.rect(x+4.*u,y+6.*u,x+375.*u,y+145.*u,0x68081014);
                ui.rect(x,y,x+370.*u,y+139.*u,pal[3]);
                ui.rect(x+17.*u,y+42.*u,x+352.*u,y+44.*u,ui.ink);

                ui.text(font,20.*u,x+18.*u,y+10.*u,ui.ink,"OPERATOR");
                ui.text(font,18.*u,x+337.*u,y+11.*u,ui.red,"X");
                ui.text(font,18.*u,x+17.*u,y+56.*u,0xff141d23,&format!("{} MODS LOADED   /   {} OFF",m.loaded.len(),m.rows.len().saturating_sub(m.loaded.len())));
                ui.text(body,16.*u,x+17.*u,y+94.*u,0xff141d23,if issues.is_empty() {"No mod problems reported"} else {"Check Problems in DT Mods"});
            }
        }
        let ts=(y1-y0)*0.41;
        let x1=x0+label.len() as f32*ts*0.65+ts*1.45;
        let hot=ui.over(x0,y0,x1,y1);
        let ink=if hot||!issues.is_empty(){ui.red}else{ui.ink};
        let inset=(y1-y0)*0.14;
        ui.rect(x0+3.,y0+4.,x1+3.,y1+4.,0x3318232a);
        ui.rect(x0,y0,x1,y1,pal[3]);
        outline(&ui,x0+inset,y0+inset,x1-inset,y1-inset,(ts*0.13).max(1.),ink);
        ui.text(if bold!=0{bold}else{head},ts,x0+ts*0.74,y0+(y1-y0-ts)*0.5,ink,&label);
        if !LOGGED_METRICS.swap(true, Ordering::Relaxed) {
            crate::log(&format!("menu: display {w:.0} x {h:.0}, ImGui font size {fs:.2}, ui sizes title {s_title:.2} head {s_head:.2} body {s_body:.2} small {s_small:.2}, palette ink {:08x} muted {:08x} mid {:08x} paper {:08x} red {:08x}", pal[0], pal[1], pal[2], pal[3], pal[4]));
        }
        if hot && click {
            m.open = true;
            m.saved_note.clear();
        }
        return;
    }

    // the open manager (2026-12-06, the user: "change look of mod manager to match our launcher"): the launcher's sheet
    // of graph paper with tape at the corners, a yellow banner title, tab chips, the mod register with tick boxes,
    // bold capital names and ruled lines, the picked row on a yellow ticket, and an ink SAVE button
    let lk = Look::new();
    ui.rect(0.0, 0.0, w, h, 0x8c00_0000);
    let (pw, ph) = ((w * 0.86).min(fs * 94.0), h * 0.88);
    let (x0, y0) = ((w - pw) * 0.5, (h - ph) * 0.5);
    let (x1, y1) = (x0 + pw, y0 + ph);
    sheet(&ui, &lk, fs, x0, y0, x1, y1);
    let pad = fs * 1.3;
    let mut y = y0 + pad * 0.9;
    let hb = if bold != 0 { bold } else { head };
    let banner_w = banner(&ui, &lk, hb, s_title * 1.1, x0 + pad, y, "MOD MANAGER");
    let st = crate::STATUS.get().map(|s| s.as_str()).unwrap_or("");
    // the status line, cut to the sheet (text is not measured: about 0.6 of the size a character)
    let sx = x0 + pad + banner_w + fs * 0.8;
    let fit = ((x1 - pad - sx) / (s_small * 0.6)).max(10.0) as usize;
    let status = format!("{st}; {} file reads served from mod folders", crate::SERVED.load(Ordering::Relaxed));
    let status: String = if status.chars().count() > fit { status.chars().take(fit.saturating_sub(3)).collect::<String>() + "..." } else { status };
    ui.text(body, s_small, sx, y + s_title * 0.55, lk.muted, &status);
    // the two views, as the launcher's chips
    let tab_y = y + s_title * 1.7 + fs * 0.8;
    let mut tx = x0 + pad;
    let n_on = m.rows.iter().filter(|r| r.on).count();
    let t_mods = format!("MODS {n_on}/{}", m.rows.len());
    if chip_button(&ui, &lk, hb, s_head * 0.92, tx, tab_y, &t_mods, !m.problems, false) {
        m.problems = false;
    }
    tx += chip_w(s_head * 0.92, &t_mods) + fs * 0.6;
    let t_prob = format!("PROBLEMS {}", issues.len());
    if chip_button(&ui, &lk, hb, s_head * 0.92, tx, tab_y, &t_prob, m.problems, !issues.is_empty()) {
        m.problems = true;
    }
    tx += chip_w(s_head * 0.92, &t_prob) + fs * 1.0;
    ui.text(body, s_small, tx, tab_y + s_head * 0.35, lk.muted,
            &format!("code running: {}", if m.features.is_empty() { "none".to_string() } else { m.features.join(", ") }));
    y = tab_y + s_head * 1.75;
    ui.rect(x0 + pad, y, x1 - pad, y + 2.0, lk.ink);
    y += fs * 0.6;
    let foot = s_body * 4.6;
    let mut page_note = String::new();
    let list_top = y;
    let list_bottom = y1 - foot;

    if m.problems {
        // everything the last start found, as the log has it
        if issues.is_empty() {
            ui.text(body, s_body, x0 + pad, y, lk.muted, "The last start found no problem: the game's build is the one this was made for, every patch found its bytes,");
            ui.text(body, s_body, x0 + pad, y + s_body * 1.4, lk.muted, "and every loaded mod's folder, needs and pack files were there. The full record is dirttown_loader.log in the game's folder.");
        }
        for i in &issues {
            if y + s_body * 2.8 > list_bottom {
                ui.text(body, s_small, x0 + pad, y, lk.red, "... more in dirttown_loader.log");
                break;
            }
            let who = if i.mod_id.is_empty() { "SIDELOADER".to_string() } else { i.mod_id.to_uppercase() };
            ui.text(hb, s_small, x0 + pad, y + (s_body - s_small) * 0.6, lk.red, &who);
            y = ui.wrapped(s_body, x0 + pad + s_small * 0.62 * 24.0, y, pw - pad * 2.0 - s_small * 0.62 * 24.0, 3, lk.ink, &i.text) + s_body * 0.35;
            ui.rect(x0 + pad, y - s_body * 0.2, x1 - pad, y - s_body * 0.2 + 1.0, lk.line);
        }
    } else {
        let enabled: BTreeSet<String> = m.rows.iter().filter(|r| r.on).map(|r| r.id.clone()).collect();
        let known: BTreeSet<String> = m.rows.iter().map(|r| r.id.clone()).collect();
        let split = x0 + pw * 0.56; // the list ends here, the card begins
        let row_h = s_body * 1.75;
        let per_page = ((list_bottom - y) / row_h).floor().max(1.0) as usize;
        let pages = m.rows.len().div_ceil(per_page).max(1);
        m.page = m.page.min(pages - 1);
        let (lx0, lx1) = (x0 + pad, split - pad * 0.6);
        let mut act: Option<(usize, u8)> = None;
        let mut hover: Option<usize> = None;
        let picked_i = m.picked.as_ref().and_then(|p| m.rows.iter().position(|r| &r.id == p)).unwrap_or(0);
        for i in m.page * per_page..((m.page + 1) * per_page).min(m.rows.len()) {
            let r = &m.rows[i];
            let is_picked = i == picked_i;
            let row_over = ui.over(lx0, y, lx1, y + row_h);
            if is_picked {
                ui.rect(lx0, y, lx1, y + row_h, lk.ticket);
            } else if row_over {
                ui.rect(lx0, y, lx1, y + row_h, lk.field);
            }
            if row_over {
                hover = Some(i);
            }
            // the register's ruled line
            ui.rect(lx0, y + row_h - 1.0, lx1, y + row_h, lk.line);
            let cy = y + row_h * 0.5;
            // the tick box
            let bs = s_body * 0.95;
            let (bx0, by0) = (lx0 + fs * 0.35, cy - bs * 0.5);
            let box_hot = ui.over(bx0 - 2.0, by0 - 2.0, bx0 + bs + 2.0, by0 + bs + 2.0);
            ui.rect(bx0, by0, bx0 + bs, by0 + bs, lk.paper);
            outline(&ui, bx0, by0, bx0 + bs, by0 + bs, 1.6, if box_hot { lk.red } else { lk.ink });
            if r.on {
                tick(&ui, bx0, by0, bs, lk.ink);
            }
            let tx = bx0 + bs + fs * 0.6;
            let name: String = r.m.name.to_uppercase().chars().take(30).collect();
            ui.text(hb, s_body * 1.02, tx, cy - s_body * 0.55, if r.on { lk.ink } else { lk.muted }, &name);
            let trouble = issues.iter().any(|x| x.mod_id == r.id)
                || (r.on && (r.m.depends.iter().any(|d| !enabled.contains(d)) || r.m.conflicts.iter().any(|c| enabled.contains(c))));
            let (state, pending) = state_of(r, &m.rows, &m.loaded);
            // at the right: UP / DOWN on the picked row (as the launcher), else the version and any state as a chip
            let mut rx = lx1 - fs * 0.4;
            if is_picked {
                let bw = chip_w(s_small, "DOWN");
                if i + 1 < m.rows.len() && chip_button(&ui, &lk, hb, s_small, rx - bw, cy - s_small * 0.75, "DOWN", false, false) {
                    act = Some((i, 2));
                }
                rx -= bw + fs * 0.3;
                let bw = chip_w(s_small, "UP");
                if i > 0 && chip_button(&ui, &lk, hb, s_small, rx - bw, cy - s_small * 0.75, "UP", false, false) {
                    act = Some((i, 1));
                }
                rx -= bw + fs * 0.5;
            } else {
                let v = &if r.m.native { format!("game format  {}", r.m.version) } else { r.m.version.clone() };
                let vw = v.len() as f32 * s_small * 0.55;
                ui.text(body, s_small, rx - vw, cy - s_small * 0.55, lk.muted, v);
                rx -= vw + fs * 0.6;
            }
            let label = if trouble { "PROBLEM".to_string() } else if pending { state.to_uppercase() } else { String::new() };
            if !label.is_empty() {
                let cw = chip_w(s_small * 0.85, &label);
                chip(&ui, body, s_small * 0.85, rx - cw, cy - s_small * 0.6, &label, if trouble { lk.red } else { lk.amber });
            }
            if ui.click && row_over && act.is_none() {
                act = Some((i, if box_hot { 0 } else { 3 }));
            }
            y += row_h;
        }
        if let Some((i, what)) = act {
            match what {
                0 => m.rows[i].on = !m.rows[i].on,
                1 => m.rows.swap(i, i - 1),
                2 => m.rows.swap(i, i + 1),
                _ => {}
            }
            // the picked row follows a move, as in the launcher
            let at = match what { 1 => i - 1, 2 => i + 1, _ => i };
            m.picked = Some(m.rows[at].id.clone());
            if what < 3 {
                m.dirty = true;
                m.saved_note.clear();
            }
        }
        page_note = if pages > 1 { format!("page {} of {pages}", m.page + 1) } else { String::new() };

        // a rule between the list and the card
        ui.rect(split, list_top, split + 1.0, list_bottom - s_body * 0.3, lk.line);
        let shown = hover.or(Some(picked_i)).filter(|_| !m.rows.is_empty());
        if let Some(r) = shown.and_then(|i| m.rows.get(i)) {
            let (cx, cw) = (split + pad, x1 - pad - (split + pad));
            let mut cy = list_top + s_body * 0.3;
            let name: String = r.m.name.chars().take(34).collect();
            ui.text(hb, s_head * 1.35, cx, cy, lk.ink, &name.to_uppercase());
            cy += s_head * 1.8;
            let by = if r.m.author.is_empty() { String::new() } else { format!("by {}   ", r.m.author) };
            ui.text(body, s_small, cx, cy, lk.muted, &format!("{by}version {}{}", if r.m.version.is_empty() { "?" } else { &r.m.version }, if r.m.native { "   game format" } else { "" }));
            cy += s_small * 1.9;
            // 2026-12-06, the user ("get rid of all this"): no build notes, no state or patch lines; only a real
            // description, and only what is wrong (a missing mod it needs, a clash, a problem at the last start)
            if !r.m.description.is_empty() && !build_note(&r.m.description) {
                cy = ui.wrapped(s_body, cx, cy, cw, 9, lk.ink, &r.m.description) + s_body * 0.6;
            }
            let fact = |cy: &mut f32, label: &str, value: &str, col: u32| {
                if value.is_empty() {
                    return;
                }
                ui.text(hb, s_small * 0.95, cx, *cy + (s_body - s_small) * 0.5, lk.muted, label);
                *cy = ui.wrapped(s_small * 1.1, cx + s_small * 0.62 * 13.0, *cy, cw - s_small * 0.62 * 13.0, 4, col, value) + s_small * 0.3;
            };
            let missing: Vec<String> = r.m.depends.iter().filter(|d| !enabled.contains(*d))
                .map(|d| if known.contains(d) { format!("{d} (OFF)") } else { format!("{d} (NOT INSTALLED)") }).collect();
            if r.on {
                fact(&mut cy, "NEEDS", &missing.join(", "), lk.red);
            }
            let clash: Vec<&str> = r.m.conflicts.iter().filter(|c| enabled.contains(*c)).map(|s| s.as_str()).collect();
            fact(&mut cy, "SHARES FILES", &clash.join(", "), lk.red);
            for i in issues.iter().filter(|x| x.mod_id == r.id) {
                fact(&mut cy, "PROBLEM", &i.text, lk.red);
            }
        }
    }

    // foot: what a change means, then the buttons (SAVE in ink, as the launcher's PLAY)
    let fy = y1 - foot + s_body * 0.4;
    ui.rect(x0 + pad, fy - s_body * 0.3, x1 - pad, fy - s_body * 0.3 + 2.0, lk.ink);
    let now: Vec<String> = m.rows.iter().filter(|r| r.on).map(|r| r.id.clone()).collect();
    let note = if !m.saved_note.is_empty() {
        m.saved_note.clone()
    } else if now == m.loaded {
        "Nothing changed. Mods load when the game starts.".to_string()
    } else {
        "Every change needs a restart: SAVE, quit the game and start it again (mod files, exe patches and code features are set up once, as the game starts).".to_string()
    };
    ui.text(body, s_small, x0 + pad, fy + s_body * 0.1, if m.dirty { lk.red } else { lk.muted }, &note);
    let by = fy + s_body * 1.45;
    let bh = s_head * 1.75;
    let mut bx = x0 + pad;
    let sw = s_head * 0.62 * 4.0 + fs * 2.4;
    if big_button(&ui, &lk, hb, s_head, bx, by, sw, bh, "SAVE", m.dirty) && m.dirty {
        save(m);
    }
    bx += sw + fs * 0.8;
    let esc = GetAsyncKeyState(0x1b) as u16 & 0x8000 != 0 && mx >= 0.0;
    let cw = s_head * 0.62 * 5.0 + fs * 2.0;
    if outline_button(&ui, &lk, hb, s_head, bx, by, cw, bh, "CLOSE") || esc {
        if m.dirty {
            // closing without saving puts the list back as it is on disk
            let order: Vec<String> = std::fs::read_to_string(m.mods_dir.join("loadorder.toml")).ok()
                .and_then(|t| toml::from_str::<crate::LoadOrder>(&t).ok()).map(|o| o.order).unwrap_or_else(|| m.loaded.clone());
            m.rows = read_rows(&m.mods_dir, &order);
            m.dirty = false;
        }
        m.open = false;
    }
    bx += cw + fs * 1.6;
    if !m.problems {
        let pw2 = s_head * 0.62 * 4.0 + fs * 1.6;
        if m.page > 0 && outline_button(&ui, &lk, hb, s_head * 0.9, bx, by, pw2, bh, "PREV") {
            m.page -= 1;
        }
        bx += pw2 + fs * 0.6;
        if outline_button(&ui, &lk, hb, s_head * 0.9, bx, by, pw2, bh, "NEXT") {
            m.page += 1; // clamped to the last page where the list is drawn
        }
        ui.text(body, s_small, bx + pw2 + fs * 0.8, by + (bh - s_small) * 0.5, lk.muted, &page_note);
    }
}

/// A description that is the project's own build note ("full port 2026-12-04: ... tools/x.py ..."), not words for players.
pub fn build_note(d: &str) -> bool {
    let l = d.to_ascii_lowercase();
    l.contains("tools/") || l.contains(".py") || l.starts_with("full port") || l.contains("2026-")
}

// ------------------------------------------------------------------ the launcher's look, with the game's draw kit
// Colours are ImGui's ABGR. The same values as the launcher's gui.rs (2026-12-06).
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    0xff00_0000 | (b << 16) | (g << 8) | r
}
struct Look {
    ink: u32,
    muted: u32,
    red: u32,
    amber: u32,
    paper: u32,
    field: u32,
    ticket: u32,
    line: u32,
    yellow: u32,
}
impl Look {
    fn new() -> Look {
        Look {
            ink: rgb(0x23, 0x1d, 0x14),
            muted: rgb(0x74, 0x68, 0x52),
            red: rgb(0xb3, 0x3a, 0x2b),
            amber: rgb(0x9a, 0x62, 0x08),
            paper: rgb(0xff, 0xf8, 0xe7),
            field: rgb(0xe4, 0xd8, 0xbb),
            ticket: rgb(0xff, 0xe1, 0x78),
            line: rgb(0xc7, 0xb9, 0x97),
            yellow: rgb(0xff, 0xca, 0x08),
        }
    }
}
unsafe fn outline(ui: &Ui, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, col: u32) {
    ui.rect(x0, y0, x1, y0 + t, col);
    ui.rect(x0, y1 - t, x1, y1, col);
    ui.rect(x0, y0, x0 + t, y1, col);
    ui.rect(x1 - t, y0, x1, y1, col);
}
/// A tick in the box: two strokes made of small squares (the kit has no lines).
unsafe fn tick(ui: &Ui, x: f32, y: f32, s: f32, col: u32) {
    let t = (s * 0.13).max(2.0);
    let pts = 10;
    for k in 0..=pts {
        let f = k as f32 / pts as f32;
        // short stroke down-right, then long stroke up-right
        let (ax, ay) = (x + s * (0.18 + 0.2 * f), y + s * (0.52 + 0.24 * f));
        ui.rect(ax - t * 0.5, ay - t * 0.5, ax + t * 0.5, ay + t * 0.5, col);
        let (bx, by) = (x + s * (0.38 + 0.44 * f), y + s * (0.76 - 0.56 * f));
        ui.rect(bx - t * 0.5, by - t * 0.5, bx + t * 0.5, by + t * 0.5, col);
    }
}
/// The sheet: a soft shadow, cream paper, a faint graph-paper grid (a stronger line every fifth), a thin dark edge,
/// and two strips of tape at the top corners.
unsafe fn sheet(ui: &Ui, lk: &Look, fs: f32, x0: f32, y0: f32, x1: f32, y1: f32) {
    for k in 0..6 {
        let o = fs * (0.15 + 0.12 * k as f32);
        ui.rect(x0 + o * 0.6, y0 + o, x1 + o * 0.6, y1 + o, 0x1400_0000);
    }
    ui.rect(x0,y0,x1,y1,lk.paper);
    ui.rect(x0,y0,x1,y0+fs*0.48,lk.ink);
    ui.rect(x0,y0+fs*0.48,x1,y0+fs*0.66,lk.yellow);
    ui.rect(x0,y1-fs*0.23,x1,y1,lk.ink);
    let step = (fs * 0.72).max(8.0);
    let (faint, strong) = (0x1014_1006u32, 0x1e14_1006u32);
    let mut k = 1;
    let mut y = y0 + step;
    while y < y1 - 2.0 {
        ui.rect(x0 + 1.0, y, x1 - 1.0, y + 1.0, if k % 5 == 0 { strong } else { faint });
        y += step;
        k += 1;
    }
    k = 1;
    let mut x = x0 + step;
    while x < x1 - 2.0 {
        ui.rect(x, y0 + 1.0, x + 1.0, y1 - 1.0, if k % 5 == 0 { strong } else { faint });
        x += step;
        k += 1;
    }
    outline(ui, x0, y0, x1, y1, 1.0, 0x2800_0000);
    let tape = 0xc8b0_dce8u32; // e8dcb0 at 200
    let (tw, th) = (fs * 3.4, fs * 0.95);
    ui.rect(x0 + fs * 0.2, y0 - th * 0.45, x0 + fs * 0.2 + tw, y0 + th * 0.55, tape);
    ui.rect(x1 - fs * 0.2 - tw, y0 - th * 0.45, x1 - fs * 0.2, y0 + th * 0.55, tape);
}
/// A page title on a yellow banner, ink letters with a cream shadow, an ink edge. Returns its width.
unsafe fn banner(ui: &Ui, lk: &Look, font: usize, size: f32, x: f32, y: f32, text: &str) -> f32 {
    let w = text.len() as f32 * size * 0.64 + size * 1.4;
    let h = size * 1.55;
    ui.rect(x + size * 0.18, y + size * 0.2, x + w + size * 0.18, y + h + size * 0.2, 0x5a00_0000);
    ui.rect(x, y, x + w, y + h, lk.yellow);
    outline(ui, x, y, x + w, y + h, 2.0, lk.ink);
    let ty = y + (h - size) * 0.5;
    ui.text(font, size, x + size * 0.72, ty + 2.0, lk.paper, text);
    ui.text(font, size, x + size * 0.7, ty, lk.ink, text);
    w
}
fn chip_w(size: f32, s: &str) -> f32 {
    s.len() as f32 * size * 0.62 + size * 1.2
}
/// A small outlined label (the launcher's chips), not clickable.
unsafe fn chip(ui: &Ui, font: usize, size: f32, x: f32, y: f32, s: &str, col: u32) {
    let (w, h) = (chip_w(size, s), size * 1.35);
    outline(ui, x, y, x + w, y + h, 1.3, col);
    ui.text(font, size, x + size * 0.6, y + (h - size) * 0.5, col, s);
}
/// A chip that is a button: ticket yellow with an ink edge when `on`, the paper field otherwise; red while hot.
unsafe fn chip_button(ui: &Ui, lk: &Look, font: usize, size: f32, x: f32, y: f32, s: &str, on: bool, alarm: bool) -> bool {
    let (w, h) = (chip_w(size, s), size * 1.5);
    let hot = ui.over(x, y, x + w, y + h);
    ui.rect(x, y, x + w, y + h, if hot {lk.yellow} else if on {lk.ticket} else {lk.field});
    outline(ui, x, y, x + w, y + h, if on { 1.8 } else { 1.0 }, if hot { lk.red } else if on { lk.ink } else { lk.line });
    let col = if hot || alarm { lk.red } else if on { lk.ink } else { lk.muted };
    ui.text(font, size, x + size * 0.6, y + (h - size) * 0.5, col, s);
    hot && ui.click
}
/// The big ink button with paper letters, as the launcher's PLAY. Greyed (muted fill) when not `enabled`.
unsafe fn big_button(ui: &Ui, lk: &Look, font: usize, size: f32, x: f32, y: f32, w: f32, h: f32, s: &str, enabled: bool) -> bool {
    let hot = enabled && ui.over(x, y, x + w, y + h);
    let fill = if !enabled { lk.muted } else if hot { rgb(0x45, 0x3a, 0x29) } else { lk.ink };
    ui.rect(x, y, x + w, y + h, fill);
    outline(ui, x, y, x + w, y + h, 2.0, lk.ink);
    ui.text(font, size, x + (w - s.len() as f32 * size * 0.62) * 0.5, y + (h - size) * 0.5, lk.paper, s);
    hot && ui.click
}
/// An ink-outlined button on the paper (the launcher's ordinary buttons).
unsafe fn outline_button(ui: &Ui, lk: &Look, font: usize, size: f32, x: f32, y: f32, w: f32, h: f32, s: &str) -> bool {
    let hot = ui.over(x, y, x + w, y + h);
    if hot {
        ui.rect(x, y, x + w, y + h, lk.yellow);
    }
    outline(ui, x, y, x + w, y + h, if hot { 2.0 } else { 1.6 }, lk.ink);
    ui.text(font, size, x + (w - s.len() as f32 * size * 0.62) * 0.5, y + (h - size) * 0.5, if hot { lk.red } else { lk.ink }, s);
    hot && ui.click
}

/// A way to drive the manager without the mouse, for tests and scripts: a text file mods\menu.cmd, one command a line
/// (open, close, save, problems, mods, pick ID, toggle ID, up ID, down ID, page N). It is read about twice a second
/// while the main menu shows, then deleted.
fn commands(m: &mut Menu) {
    let p = m.mods_dir.join("menu.cmd");
    let Ok(t) = std::fs::read_to_string(&p) else { return };
    let _ = std::fs::remove_file(&p);
    for line in t.lines() {
        let mut w = line.split_whitespace();
        let (cmd, arg) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
        let at = m.rows.iter().position(|r| r.id == arg);
        match (cmd, at) {
            ("open", _) => m.open = true,
            ("close", _) => m.open = false,
            ("save", _) => save(m),
            ("problems", _) => m.problems = true,
            ("mods", _) => m.problems = false,
            ("page", _) => m.page = arg.parse().unwrap_or(0),
            ("pick", Some(i)) => m.picked = Some(m.rows[i].id.clone()),
            ("toggle", Some(i)) => { m.rows[i].on = !m.rows[i].on; m.dirty = true; m.saved_note.clear(); }
            ("up", Some(i)) if i > 0 => { m.rows.swap(i, i - 1); m.dirty = true; m.saved_note.clear(); }
            ("down", Some(i)) if i + 1 < m.rows.len() => { m.rows.swap(i, i + 1); m.dirty = true; m.saved_note.clear(); }
            _ => crate::log(&format!("menu: menu.cmd line not understood: {line}")),
        }
    }
}
static LOGGED_METRICS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FRAME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// start screen frames drawn (the settle module reads it for a frame rate on its test lever)
pub static FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
unsafe extern "system" fn h_main_menu(ret: *mut [u64; 2], a: usize, rows: usize, state: usize, e: usize, f: usize) -> *mut [u64; 2] {
    FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let orig: FnMainMenu = std::mem::transmute(T_MAIN_MENU);
    let Ok(mut g) = MENU.try_lock() else { return orig(ret, a, rows, state, e, f) };
    let Some(m) = g.as_mut() else { return orig(ret, a, rows, state, e, f) };
    if FRAME.fetch_add(1, Ordering::Relaxed) % 30 == 0 {
        commands(m);
    }
    if m.open {
        // the game's start screen is not run this frame: its result block left as "nothing chosen" (it zeroes it itself)
        *ret = [0, 0];
        draw(m);
        ret
    } else {
        let r = orig(ret, a, rows, state, e, f);
        draw(m);
        r
    }
}

/// The full game's start screen (build 27140130): seven arguments and a 24 byte result block.
type FnStartScreen = unsafe extern "system" fn(*mut [u64; 3], usize, usize, usize, usize, usize, usize) -> *mut [u64; 3];
unsafe extern "system" fn h_start_screen(ret: *mut [u64; 3], a: usize, rows: usize, state: usize, e: usize, f: usize, g: usize) -> *mut [u64; 3] {
    FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let orig: FnStartScreen = std::mem::transmute(T_MAIN_MENU);
    let Ok(mut gd) = MENU.try_lock() else { return orig(ret, a, rows, state, e, f, g) };
    let Some(m) = gd.as_mut() else { return orig(ret, a, rows, state, e, f, g) };
    // Leave the native title world alone. The data check is guarded by OnceLock.
    let studio = studio_enabled();
    if studio {
        crate::meter::tick();
        crate::prepare::begin(BASE);
        timing_overlay(m.operator);
    }
    // Bypassing the menu also bypasses the native construction of the
    // optional string in the new return structure. Initialize its inline buffer.
    if crate::build() == crate::BUILD_PUBLIC5 && (m.open || m.host_pending.is_some()) {
        let base = ret.cast::<u8>();
        std::ptr::write_bytes(base.add(0x18), 0, 0x29);
        base.add(0x18).cast::<*mut u8>().write(base.add(0x28));
    }
    if let Some(mut task)=m.host_pending.take(){
        *ret=[0;3];
        let pending=crate::prepare::loading();
        if hosting_card(&mut task,pending){
            crate::log("studio: host cancelled");
        }else if pending{
            m.host_pending=Some(task);
        }else{
            *ret=task.action;
            crate::log(&format!("studio: host dispatched after {:.3}s",task.since.elapsed().as_secs_f64()));
        }
        return ret;
    }
    if FRAME.fetch_add(1, Ordering::Relaxed) % 30 == 0 {
        commands(m);
    }
    if m.open {
        // the game's start screen is not run this frame: its result block left as "nothing chosen" (it zeroes it itself)
        *ret = [0, 0, 0];
        draw(m);
        ret
    } else {
        let r = orig(ret, a, rows, state, e, f, g);
        if studio {
            pad_site_register();
        }
        let register_visible = !studio || motion::paint();
        autostart(ret, rows);
        if studio {
            let action=(*ret)[0] as u32;
            if matches!(action,2|3){
                crate::log(&format!("studio: host requested {action}, checking {}",crate::prepare::loading()));
                let mut task=Preparation{action:*ret,since:std::time::Instant::now(),down:true};
                hosting_card(&mut task,crate::prepare::loading());
                m.operator=false;
                m.host_pending=Some(task);
                *ret=[0;3];
                return r
            }
        }
        if !register_visible || (*ret)[0] as u32!=0 {m.operator=false;}
        if register_visible { draw(m); }

        r
    }
}

/// The site files (a std::vector of std::filesystem::path, 0x28 bytes each, wide text first): (row, file stem).
unsafe fn site_rows(files: usize) -> Option<Vec<(usize, String)>> {
    if files == 0 {
        return None;
    }
    let (b, e) = (*(files as *const usize), *((files + 8) as *const usize));
    if b == 0 { return None; }
    let count = if crate::build() == crate::BUILD_PUBLIC5 {
        e
    } else {
        if e < b || (e-b) % 0x28 != 0 { return None; }
        (e-b)/0x28
    };
    if count > 4096 { return None; }
    let mut out = Vec::new();
    for i in 0..count {
        let p = b + i * 0x28;
        let (ptr, len) = (*(p as *const usize), *((p + 8) as *const usize));
        let text = if ptr == 0 || len == 0 || len > 1024 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len)) };
        let name = text.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("").to_string();
        out.push((i, name.strip_suffix(".toml").unwrap_or(&name).to_ascii_lowercase()));
    }
    Some(out)
}

unsafe fn autostart(ret: *mut [u64; 3], rows: usize) {
    let Ok(mut g) = AUTO.try_lock() else { return };
    let Some(au) = g.as_mut() else { return };
    if au.done {
        return;
    }
    au.frames += 1;
    let Some(list) = site_rows(rows) else { return };
    if !au.listed && !list.is_empty() {
        au.listed = true;
        crate::log(&format!("autostart: start-screen frame {}: {} site row(s): {}", au.frames, list.len(),
                            list.iter().map(|(i, s)| format!("{i} {s}")).collect::<Vec<_>>().join(", ")));
    }
    if au.frames < au.wait {
        return;
    }
    let Some((row, _)) = list.iter().find(|(_, s)| *s == au.site) else {
        if au.frames == au.wait || au.frames % 600 == 0 {
            crate::log(&format!("autostart: frame {}: no row is '{}'; still waiting", au.frames, au.site));
        }
        return;
    };
    au.done = true;
    if (*ret)[0] as u32 != 0 {
        crate::log(&format!("autostart: frame {}: the menu already answered {} this frame; left alone", au.frames, (*ret)[0] as u32));
        return;
    }
    *ret = [au.action as u64, *row as u64, 0];
    crate::log(&format!("autostart: frame {}: answered action {} on row {row} ({})", au.frames, au.action, au.site));
    let used = au.file.with_extension("toml.used");
    let _ = std::fs::remove_file(&used);
    match std::fs::rename(&au.file, &used) {
        Ok(()) => crate::log(&format!("autostart: {} renamed to {} (one launch only)", au.file.display(), used.display())),
        Err(e) => crate::log(&format!("autostart: could not rename {}: {e}", au.file.display())),
    }
}

/// Keep native row ink below the Site / Saved rule. The rotating paper needs
/// overscan at the sides, but the stock half-em top overscan lets the previous
/// row bleed through the heading when the scroll bar reaches its lower limit.
/// Apply this only to the register's existing ImDrawCmd, after child rendering.
unsafe fn pad_site_register() {
    let find=std::mem::transmute::<usize,unsafe extern "system" fn(*const u8)->usize>(BASE + if crate::build() == crate::BUILD_PUBLIC5 { 0x1841f50 } else { 0x17c8cd0 });
    let win=find(b"start screen/register_7329DD08\0".as_ptr());
    if win<0x10000 || win%8!=0 {return}
    let [x,y,w,h]=*((win+0x60)as *const [f32;4]);
    if !(x>0. && y>0. && w>130. && h>110. && w<6000. && h<6000.) {return}
    let dl=*((win+0x320)as *const usize);
    if dl<0x10000||dl%8!=0{return}
    let count=*(dl as *const i32);
    if !(1..=96).contains(&count){return}
    let first=*((dl+8)as *const *mut [f32;4]);
    if first.is_null(){return}
    let [left,top,right,bottom]=*first;
    let extra=y-top;
    if !(extra>1. && extra<=48. && (x-left-extra).abs()<2. && (right-x-w-extra).abs()<2. && (bottom-y-h-extra).abs()<2.){return}
    (*first)[1]=(y+0.42*extra).ceil();
    (*first)[3]=(y+h+0.15*extra).floor();
}

#[path="motion.rs"] mod motion;



unsafe fn timing_overlay(operator: bool) {
    static TOGGLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static KEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let mut pid = 0u32;
    let hwnd = GetForegroundWindow();
    let pressed = hwnd != 0
        && GetWindowThreadProcessId(hwnd, &mut pid) != 0
        && pid == GetCurrentProcessId()
        && GetAsyncKeyState(0x79) < 0;
    if !KEY.swap(pressed, Ordering::Relaxed) && pressed {
        TOGGLE.fetch_xor(true, Ordering::Relaxed);
    }
    if !TOGGLE.load(Ordering::Relaxed) && !cfg!(feature = "tour_test") {
        return;
    }
    let io: usize =
        std::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(BASE + KIT.get_io)();
    let [w, h] = *((io + 8) as *const [f32; 2]);
    if !(w > 100. && h > 100.) {
        return;
    }
    let dl = std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(
        BASE + if crate::build() == crate::BUILD_PUBLIC5 { 0x1840470 } else { 0x17c71f0 },
    )(0);
    if dl == 0 {
        return;
    }
    let body = std::mem::transmute::<usize, unsafe extern "system" fn(u8) -> usize>(
        BASE + KIT.body_font,
    )(1);
    let ui = Ui {
        dl,
        body,
        head: body,
        ink: 0,
        muted: 0,
        red: 0,
        mx: -1.,
        my: -1.,
        click: false,
    };
    let k = (h / 1000.).min(w / 1400.);
    let x = 23. * k;
    let y = h - (if operator { 270. } else { 148. }) * k;
    ui.rect(x, y, x + 238. * k, y + 30. * k, 0xe0d3e7f3);
    ui.text(body, 14. * k, x + 10. * k, y + 7. * k, 0xff18232a, &crate::meter::summary());
}
