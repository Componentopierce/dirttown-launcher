//! The Controls page (2026-12-06): one sheet per kind of machine, keyboard and controller side by side.
//! Controller: the "operator" layout of docs/PAD_CHEAT_SHEET.md (full game build 27140130, pressed by a virtual pad in
//! a test copy on 2026-12-05). Keyboard: the game's own defaults (data.pack `bindings.toml`) and the mod tools' keys
//! (mods/dt_tools: dt_simple, dt_heli, dt_logging, dt_rigid, dt_rotor, dt_coupler, dt_radio, dt_drone; mods/ski_town wings).
//! The same text is written to docs/CONTROLS.md by `DirtTownLauncher controls-md`.

pub struct Sheet {
    pub id: &'static str,
    pub title: &'static str,
    pub covers: &'static str,
    /// what it does, keyboard, controller
    pub rows: &'static [(&'static str, &'static str, &'static str)],
    pub notes: &'static [&'static str],
}

pub const SHEETS: &[Sheet] = &[
    Sheet {
        id: "everywhere",
        title: "Everywhere",
        covers: "In every seat and on foot",
        rows: &[
            ("Get in, get out (use)", "F", "X"),
            ("Look around", "Mouse, arrow keys", "Right stick"),
            ("Chase or cab view", "C", "Right stick click"),
            ("Look behind (hold)", "V", "Left stick click"),
            ("Respawn (the recovery costs $100)", "Backspace", "Back"),
            ("Menu", "Esc", "Start"),
            ("The wheel: everything with no button of its own", "-", "Y, point with the right stick, A picks, B closes"),
            ("Grade grid", "G", "Wheel"),
            ("Backup beepers on / off (one chirp on, two off)", "F5", "Hold Y, press Back"),
            ("Spawner: open / close", "` (the key left of 1)", "Left stick click + right stick click together"),
            ("Spawner: move / change tab", "Up / Down, Left / Right", "D-pad up / down, left / right"),
            ("Spawner: pick (spawn, yes)", "Enter or Space", "A"),
            ("Spawner: close / no", "Backspace or Esc", "B or Start"),
            ("Spawner: BRING TO ME or AT THE STATION", "Tab", "Y"),
            ("Spawner: put away the machine NEAR YOU / step to another", "Delete / Page Up, Page Down", "X / LB, RB"),
            ("Spawner: pick the player to teleport to / teleport (on foot)", "[ ] / T", "Mouse: TELEPORT TO"),
            ("Debug dump / record take", "F8 / F9", "-"),
        ],
        notes: &["The spawner brings any machine, attachment or trailer free (tabs MACHINES, ATTACHMENTS, TRAILERS): BRING TO ME, or AT THE STATION on maps with a Forward Station. Its NEAR YOU row puts away the machine beside you, after a confirm; a machine put away can be fetched back from the Forward Station board. The keys work only while the panel is open, and the mouse works on every button. Online, only the host spawns and puts away. The host can let guests spawn with guests = true in dt_spawner_user.toml (beside settings.machine.toml in the game's data folder; updates keep it); the Players row teleports you beside another player while you are on foot.", "The wheel holds Range, Horn, Warning light, Diff lock, Hitch, Rear hydraulics, Attachment lock, Arm lock, Lift axle, Switch attachment, Tilt lock, Hold offset, Grade grid, Hide or show jobs and Record take. Each machine shows only its own."],
    },
    Sheet {
        id: "rigging",
        title: "Rigging (tow chains between machines)",
        covers: "Any machine with tow eyes to any other: dozers, excavators, loaders, trucks, haulers, graders, the crusher, helicopters",
        rows: &[
            ("Rig the nearest machine (chain eye to eye), or take your rig off", "Insert", "Hold Y, press right stick click"),
            ("Chain shorter (takes up slack; taut, it tensions)", "Numpad -", "Hold Y, press Start"),
            ("Chain longer", "Numpad +", "-"),
            ("On foot: the game's own tow chain from the belt / put it away", "2 / T", "Tool belt / Back"),
        ],
        notes: &[
            "Sit in the machine that pulls (or stand by it) and press Insert: a chain goes from its nearest tow eye to the nearest eye of the closest other machine within 15 m, a little slack in it. Drive off and the chain pulls: a dozer drags a stuck truck out of a ditch with what its own tracks grip, and a chain pulled past the game's limit breaks. Press Insert again in the same machine to take the chain off.",
            "It is the game's own tow chain, so everyone online sees the same chain and the host decides it. Settings: mods/dt_tools/dt_rigging.toml (keys, reach_m, slack_m, step_m). Dirt bikes and the snowmobile have no tow eyes yet. The rollers have five: both drum corners and three on the rear frame.",
        ],
    },
    Sheet {
        id: "excavator",
        title: "Excavators",
        covers: "Every excavator: the game's own, Kubota KX080 family, SK480 family, R924, JCB 220X, Cat M314",
        rows: &[
            ("Refit delivered starter bucket", "Raise boom, hold Shift + R", ""),
            ("C.A.E.G. Smooth Grading (host)", "On foot F7 or Ctrl+G", "Emotes, then RB"),
            ("Smoothing strength (host)", "Ctrl+Shift+G", "Grading, second row"),
            ("Snap to grade (host)", "F at stick, then G", "Grading, fourth row"),
            ("Level or release road stick (host)", "L near stick or Ctrl+L", "Grading, third row"),
            ("Arm (stick) out / in", "W / S", "Left stick up / down"),
            ("Boom", "Up / Down", "Right stick up / down"),
            ("Curl / dump", "Left / Right, or left / right mouse button", "Right stick left / right"),
            ("Swing", "A / D", "Left stick left / right"),
            ("Tracks", "Left Shift + W / S / A / D", "RT / LT forward, RB / LB back (right / left)"),
            ("Simple: bucket out / in, in a straight line", "X / Z", "Left stick up / down"),
            ("Simple: bucket up / down, in a straight line", "Up / Down", "Right stick up / down"),
            ("Simple: drive forward / back; A / D steer while driving", "W / S", "RT / LT"),
            ("Tiltrotator tilt", "Q / E", "Hold LB + right stick"),
            ("Tiltrotator turn", "[ / ]", "Hold LB + right stick"),
            ("Tiltrotator straight again", "\\", "LB + A"),
            ("Thumb (and the game's tiltrotator, when fitted)", "Left Shift + Up / Down", "B + left stick"),
            ("Tiltrotator tongs close / open", "Left Alt + Up / Down", "B + RT / LT"),
            ("Swap the tool (quick coupler)", "T, or F7", "Hold Y, press B"),
            ("Grade hold on / off", "J", "A"),
            ("Simple controls on / off", "F2", "Hold Y, left stick click"),
            ("Range / warning light / horn / attachment lock", "1-9 / L / M / U", "Wheel"),
        ],
        notes: &[
            "You start with the game's own controls (since 1.3.5). F2 (pad: hold Y, left stick click) switches to the simple ones, the rows marked Simple: the bucket moves in a straight line and the triggers drive. F2 again goes back.",
            "Logging heads: F6 grip, F10 saw (hold), F11 let go. Pad: hold Y, then RB grip, RT saw (hold), LB let go.",
            "Kubota rotor bucket: [ / ] turn, ; / ' tilt, \\ straight. Pad: hold Y, then d-pad left / right turn, up / down tilt, A straight.",
        ],
    },
    Sheet {
        id: "dozer",
        title: "Dozers and graders",
        covers: "D4, D6N, D7, D8T, D355A, compact, Leitwolf, both graders, the track loader",
        rows: &[
            ("Forward / reverse", "W / S", "Left stick up / down"),
            ("Turn", "A / D", "Left stick left / right"),
            ("Blade up / down", "Down / Up", "LT / RT"),
            ("Blade tilt left / right", "Left / Right, or left / right mouse button", "LB / RB"),
            ("Cat 259D3 bucket curl / dump", "Z / X (blade pitch)", "D-pad down / up"),
            ("Blade angle: left end back / right end back", "Q / E", "D-pad left / right"),
            ("Blade pitch back / forward", "Z / X", "D-pad down / up"),
            ("Grade hold on / off", "J", "A"),
            ("Blade float", "N", "B"),
            ("Range / horn / attachment", "1-9 / M / T", "Wheel"),
            ("Ripper up / down, hold (D6N, D7, D8T, D355A)", "I / O", "Hold Y, d-pad up / down"),
            ("Leitwolf tiller up / down / follow or static", "Page Up / Page Down / Home", "Hold Y, d-pad up / down / left"),
        ],
        notes: &[
            "Leitwolf wings: [ fold, ] open, \\ picks both, left or right. One wing: ; / ' left fold / open, - / = right. Tiller: Page Up raise, Delete (or Page Down) lower, Home follow or static, 0 all the way. Pad: hold Y, then LB / RB fold / open, left stick click picks the wing, d-pad up / down / left the tiller.",
            "Ripper: hold O to lower it, I to raise it; down and driving forward, it loosens the ground behind the shanks. The box above the dozer's window says UP, DOWN and how far. Other players online see it raised.",
        ],
    },
    Sheet {
        id: "loader",
        title: "Wheel loaders and skid steers",
        covers: "Medium, large and compact loaders, Volvo L90s, L580, Bobcat S590, 863",
        rows: &[
            ("Drive forward / reverse", "W / S", "Left stick up / down"),
            ("Steer", "A / D", "Left stick left / right"),
            ("Arm up / down", "Down / Up", "RT / LT"),
            ("Bucket curl / dump", "Left / Right, or left / right mouse button", "RB / LB"),
            ("Attachment lever (forks, tines)", "E / Q", "D-pad up / down"),
            ("Brake", "Space", "D-pad left"),
            ("Grade hold on / off (the arm keeps its height)", "J", "A"),
            ("Couple or set down the bucket or forks", "T", "B"),
            ("Quick coupler tool step", "F7", "Hold Y, press B"),
            ("Range / switch attachment / warning light / horn / attachment lock", "1-9 / R / L / M / U", "Wheel"),
        ],
        notes: &["The steering stays where you leave it at low speed, as the game's own steering does."],
    },
    Sheet {
        id: "tractor",
        title: "Tractors and rollers",
        covers: "Tractors, and the tandem, padfoot, monodrum and Terror rollers (compactors to the game)",
        rows: &[
            ("Drive forward / reverse", "W / S", "Left stick up / down"),
            ("Steer", "A / D", "Left stick left / right"),
            ("Rear hitch up / down", "Down / Up", "RT / LT"),
            ("Front loader bucket curl / dump", "Left / Right", "RB / LB"),
            ("Work the front loader instead of the hitch (hold)", "Left Alt", "D-pad right"),
            ("Rear hydraulics lever (outlets, a tipping trailer)", "O / I", "Hold d-pad right + right stick left / right"),
            ("Brake, park brake", "Space", "D-pad left"),
            ("Attachment lever (forks, tines, plow angle)", "E / Q", "D-pad up / down"),
            ("Float (plow), roller vibration on / off", "N", "A"),
            ("Hitch or unhitch a trailer or plow in reach", "T", "B"),
            ("Range / horn / hitch / diff lock / attachment lock", "1-9 / M / K / B / U", "Wheel"),
        ],
        notes: &[],
    },
    Sheet {
        id: "truck",
        title: "Pickups and small trucks",
        covers: "F-350, E-Series, K10, BRM, Mule, mixer truck, hooklift, Bandvagn",
        rows: &[
            ("Drive / brake, then reverse", "W / S", "Left stick up / down"),
            ("Steer", "A / D", "Left stick left / right"),
            ("Bed (tipper) up / down; hooklift arm out / in", "Down / Up", "RT / LT"),
            ("Hooklift bed slide", "Left / Right", "RB / LB"),
            ("Winch in / out", "X / Z", "Hold d-pad right + right stick back / forward"),
            ("Handbrake", "Space", "D-pad left"),
            ("Attachment lever", "E / Q", "D-pad up / down"),
            ("Horn / lift axle", "M / H", "Wheel"),
            ("Lowe boat: launch it off its trailer in the water / winch it back on (near the trailer)", "K", "-"),
        ],
        notes: &["The Lowe boat: tow its trailer with a pickup, back it into the water and press K; drive the boat from its seat; press K by the trailer to winch it back on.", "The mixer truck's drum: not tested which control turns it."],
    },
    Sheet {
        id: "hauler",
        title: "Dump trucks and haulers",
        covers: "Hauler, Cat 637K scraper, TA230, Kenworth T800, Peterbilt 379s",
        rows: &[
            ("Drive forward / reverse", "W / S", "Left stick up / down"),
            ("Steer", "A / D", "Left stick left / right"),
            ("Bed up (dump) / down", "Down / Up", "RT / LT"),
            ("Brake", "Space", "D-pad left"),
            ("Cat 637K: cut (bowl down, drive on) / tip to empty", "Hold Up / Down", "LB + right stick"),
            ("Tarp open / close (T800-body trucks)", "F4", "Hold Y, press B"),
            ("Range / warning light / horn", "1-9 / L / M", "Wheel"),
        ],
        notes: &["Cat 637K: hold Up with the bowl down and drive on to cut; Down empties it out of the back. The box above the hauler's window says what it does (cutting, carrying, FULL: tip to empty, tipping) and how many m3 it holds."],
    },
    Sheet {
        id: "heli",
        title: "Helicopters",
        covers: "Skycrane, MD 500 (mod tools)",
        rows: &[
            ("Fly forward / back", "W / S", "Left stick up / down"),
            ("Turn", "A / D", "Left stick left / right"),
            ("Climb, lift off", "Page Up, or Space", "RT"),
            ("Descend, set down", "Page Down, or Ctrl", "LT"),
            ("Line out / in", "X / Z", "RB / LB"),
            ("Hook the rock under the belly / drop it", "H", "D-pad down"),
            ("MD 500 acro mode (then LB / RB are the pedals)", "F3", "D-pad up"),
        ],
        notes: &["No Y needed on the pad for these."],
    },
    Sheet {
        id: "bike",
        title: "Dirt bike and snowmobile",
        covers: "CRF450R, the game's bike, snowmobile",
        rows: &[
            ("Throttle / brake", "W / S", "Left stick up / down"),
            ("Steer", "A / D", "Left stick left / right"),
            ("Lean forward / back", "Up / Down", "D-pad up / down"),
            ("Brake", "Space", "D-pad left"),
        ],
        notes: &["On foot, Q calls the bike to you."],
    },
    Sheet {
        id: "foot",
        title: "On foot",
        covers: "Walking the site with the tool belt",
        rows: &[
            ("Walk", "W / A / S / D", "Left stick"),
            ("Run (hold)", "Left Shift", "-"),
            ("Jump", "Space", "A"),
            ("Use (get in, pick up)", "F", "X"),
            ("Work the tool in hand", "Left mouse button", "B"),
            ("Swap tool (spray colour, flag colour, ...)", "Tab", "LB"),
            ("Tool belt next / previous; pick a tool", "1-8", "RT / LT"),
            ("Trailer jack leg down / up", "X / Z", "RB / LT"),
            ("Mark height (grade sticks)", "Up / Down", "D-pad up / down"),
            ("Stick mode, or the next thing Use takes", "Left / Right", "D-pad left / right"),
            ("Call the bike", "Q", "Wheel"),
            ("Fire the charges", "G", "Wheel"),
            ("Crew Emotes on foot", "Ctrl+E or click Emotes in Pause", "Back / View + D-pad Down"),
            ("Play / stop / close", "Click a row / Stop / X", "D-pad, A / X / B"),
            ("Switch Emotes and Grading", "Tab or click a tab", "LB or RB"),
            ("Crew Locker in game (supported public builds)", "I", "Hold Back / View, press D-pad Up"),
            ("FPV drone: fly it / back to the player", "B", "Hold Back / View, press X"),
        ],
        notes: &["The game has its own dynamite on the tool belt now (4 on the keyboard); the mods no longer add one."],
    },
    Sheet {
        id: "radio",
        title: "Radio",
        covers: "The portable radio (mods/dt_tools): on foot anywhere on any map, online too",
        rows: &[
            ("Pick up / put down the radio (no radio on the map: bring one)", "P", "Hold Y, press RB"),
            ("Radio on / off", ";", "Hold Y, press LB"),
            ("Volume up / down", "= / -", "Hold Y, press d-pad up / down"),
            ("Tune to the next / previous station", "] / [", "Hold Y, press d-pad right / left"),
            ("Jump to the next / previous genre", "Shift + ] / [", ""),
            ("Flip stations with the wheel (at the radio or carrying it)", "Mouse wheel", ""),
            ("Flip through your starred stations only (on / off)", "Home", ""),
            ("Star / unstar the station on the dial", "End", ""),
            ("Next / previous track (TAPE)", ". / ,", "Hold Y, press A / X"),
            ("Tune to a stream url you copied (kept in your favourites)", "/", ""),
            ("Hearing range: 10, 20, 30, 50, 90 m, whole map", "'", "Hold Y, press B"),
            ("Station browser (near the radio): open / close", "\\", "Hold Y, press the right stick"),
            ("In the browser: play / favourite / back", "Enter / F / Backspace", "A / X / B"),
            ("World map: turn the globe", "Drag with the mouse, or arrows", "Left stick"),
            ("World map: zoom", "Mouse wheel", "Triggers"),
            ("World map: tune a station or fly into a cluster", "Click", "Right stick to point, A"),
            ("World map: random / favourite / one genre alone", "R / F / Tab, Shift + Tab", "Y / X / RB, LB"),
            ("World map: stop or play / mute / back", "Space / M / Backspace", "B (back)"),
        ],
        notes: &[
            "The dial holds 39 stations by genre (country, rock, pop, hip hop and R&B, oldies, blues and jazz, electronic and world, classical), then TAPE, your own music (mp3, ogg, wav or flac files in mods/dt_tools/radio_music). Flip fast: a station connects once the dial rests for a moment, and static plays while it turns.",
            "Your own stations: copy a stream url and press /. The radio tunes to it and keeps it in your favourites (do not edit radio_stations.toml: online play compares it).",
            "The station browser lists the internet radio directory (Radio Browser): pick a station to play it for everybody online, and F keeps it in your favourites.",
            "World map, in the station browser: a globe of about 23,000 stations with genre filters, search, Random and favourites. Online, only the host can tune.",
            "The radio is also in the spawner (MACHINES tab). It gets quieter the further you walk from it and is silent past its hearing range (starts at 70 m; the range key changes it). Volume goes up to 300%. It sounds muffled behind walls and far away, and echoes in big spaces.",
            "Online, only the host controls the radio (guests can still carry it). Only the host streams the station, and everyone hears it in sync.",
            "The controller chords work on foot. The keys are set in mods/dt_tools/dt_radio.toml.",
        ],
    },
    Sheet {
        id: "drone",
        title: "FPV drone",
        covers: "A small quadcopter anyone can fly from where they stand (mods/dt_tools), on any map, online too",
        rows: &[
            ("Launch the drone and look through its camera / back to the player", "B (on foot)", "Hold Back / View, press X (on foot)"),
            ("Throttle: climb / descend (the middle hovers)", "W / S, or Space / Ctrl", "Left stick up / down"),
            ("Turn (yaw)", "A / D", "Left stick left / right"),
            ("Pitch: nose down (fly forward) / nose up", "Up / Down, or move the mouse", "Right stick up / down"),
            ("Roll left / right", "Left / Right, Q / E, or move the mouse", "Right stick left / right"),
            ("Acro or angle mode (angle levels itself)", "R", "A"),
            ("FPV or chase view (see the drone from behind)", "C", "X"),
            ("Back to the player", "B or Esc", "B"),
        ],
        notes: &[
            "Acro (the default) keeps the angle you leave it at, like a racing drone, and the throttle's middle holds it in the air at any tilt. Angle mode tilts as far as you push and levels when you let go: the easy one to start with.",
            "Your body stands where you left it while you fly, and the HUD shows speed, height, the distance home and the battery. The drone stays within its range of you and under its top speed (range and max_speed in mods/dt_tools/dt_drone.toml).",
            "It bounces off the ground, machines, trees and rocks without moving them. Hit something too fast and it crashes, falls, and the view comes back to you.",
            "Online, every player can fly one and everybody sees everyone's drone.",
            "The key, the mouse, the camera tilt, the field of view and the battery are set in mods/dt_tools/dt_drone.toml.",
        ],
    },
];

/// The sheets as Markdown, for docs/CONTROLS.md on GitHub.
pub fn markdown() -> String {
    let mut s = String::from("# Dirt Town controls\n\nOne sheet per kind of machine, keyboard and controller. The controller column is the \"operator\" layout the launcher's mods are tested with (left stick drives, triggers the arm, bed or blade, bumpers the bucket or the blade's tilt, right stick the camera). The keyboard column is the game's own keys plus the mod tools' keys. The launcher shows the same sheets on its Controls page.\n\n");
    for sh in SHEETS {
        s.push_str(&format!("## {}\n\n{}.\n\n| What it does | Keyboard | Controller |\n|---|---|---|\n", sh.title, sh.covers));
        for (what, key, pad) in sh.rows {
            let esc = |t: &str| t.replace('|', "\\|");
            let key = if key.contains('\\') && !key.contains(' ') { format!("`{key}`") } else { esc(key) };
            s.push_str(&format!("| {} | {} | {} |\n", esc(what), key, esc(pad)));
        }
        for n in sh.notes {
            s.push_str(&format!("\n{n}\n"));
        }
        s.push('\n');
    }
    s
}
