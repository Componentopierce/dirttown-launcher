# Dirt Town controls

One sheet per kind of machine, keyboard and controller. The controller column is the "operator" layout the launcher's mods are tested with (left stick drives, triggers the arm, bed or blade, bumpers the bucket or the blade's tilt, right stick the camera). The keyboard column is the game's own keys plus the mod tools' keys. The launcher shows the same sheets on its Controls page.

## Everywhere

In every seat and on foot.

| What it does | Keyboard | Controller |
|---|---|---|
| Get in, get out (use) | F | X |
| Look around | Mouse (arrow keys on foot only) | Right stick |
| Chase or cab view | C | Right stick click |
| Cab view: seat up / down | = / - | - |
| Cab view: seat forward / back | Shift + = / - | - |
| Cab view: seat back to standard | End | - |
| Look behind (hold) | V | Left stick click |
| Respawn (the recovery costs $100) | Backspace | Back |
| Menu | Esc | Start |
| Stuck: lift your machine, and set it upright if it lies over (not helicopters or the mech) | Home | Hold Y, pull LT |
| The Y wheel: everything with no button of its own | - | Press Y, point with the right stick, A picks, B closes |
| Show or hide the height lines on the ground | G | In the Y wheel |
| Backup beepers on / off (one chirp on, two off) | F5 | Hold Y, press Back |
| Spawner: open / close | ` (the key left of 1) | Left stick click + right stick click together |
| Spawner: move over the cards and buttons | Arrow keys | D-pad |
| Spawner: spawn the picked machine | Enter | A |
| Spawner: change tab / page | Click a tab / Page Up, Page Down | LB, RB / LT, RT |
| Spawner: search | Just type its name | - |
| Spawner: beside you, at the station or a spot you pick | Tab | D-pad to the three buttons, then A |
| Spawner: customize and paint | Ctrl + C | Right stick click |
| Spawner: favorite | Ctrl + F | Y |
| Spawner: put away the machine near you | Delete | X |
| Spawner: teleport to the picked player | Ctrl + T | D-pad to Teleport, then A |
| Spawner: close | Esc | B |
| Debug dump / record take | F8 / F9 | - |

The spawner brings any machine, attachment, trailer or tool free. It comes beside you, to the station on maps with a Forward Station, or to a spot you pick.

On site in the spawner lists every machine on the map with its distance: bring it to you, or put it away.

The Y wheel on the controller: press Y, point with the right stick at what you want, press A.

## Rigging (tow chains between machines)

Any machine with tow eyes to any other: dozers, excavators, loaders, trucks, haulers, graders, the crusher, helicopters.

| What it does | Keyboard | Controller |
|---|---|---|
| Rig the nearest machine (chain eye to eye), or take your rig off | Insert | Hold Y, press right stick click |
| Chain shorter (takes up slack; taut, it tensions) | Numpad - | Hold Y, press Start |
| Chain longer | Numpad + | - |
| On foot: the game's own tow chain from the belt / put it away | 2 / T | Tool belt / Back |

Sit in the machine that pulls (or stand by it) and press Insert: a chain goes from its nearest tow eye to the nearest eye of the closest other machine within 15 m, a little slack in it. Drive off and the chain pulls: a dozer drags a stuck truck out of a ditch with what its own tracks grip, and a chain pulled past the game's limit breaks. Press Insert again in the same machine to take the chain off.

It is the game's own tow chain, so everyone online sees the same chain and the host decides it. Settings: mods/dt_tools/dt_rigging.toml (keys, reach_m, slack_m, step_m). Dirt bikes and the snowmobile have no tow eyes yet. The rollers have five: both drum corners and three on the rear frame.

## Excavators

Every excavator: the game's own, Kubota KX080 family, SK480 family, R924, JCB 220X, Cat M314.

| What it does | Keyboard | Controller |
|---|---|---|
| Arm (stick) out / in | W / S | Left stick up / down |
| Boom | Up / Down | Right stick up / down |
| Curl / dump | Left / Right, or left / right mouse button | Right stick left / right |
| Swing | A / D | Left stick left / right |
| Tracks | Left Shift + W / S / A / D | RT / LT forward, RB / LB back (right / left) |
| Simple: bucket out / in, in a straight line | X / Z | Left stick up / down |
| Simple: bucket up / down, in a straight line | Up / Down | Right stick up / down |
| Simple: drive forward / back; A / D steer while driving | W / S | RT / LT |
| Simple: tiltrotator tilt | Q / E | Hold LB + right stick |
| Simple: tiltrotator turn | [ / ] | Hold LB + right stick |
| Simple: tiltrotator straight again | `\` | LB + A |
| Kubota rotor bucket: turn | Left Shift + Left / Right | B + left stick left / right |
| Kubota rotor bucket: tilt | Left Shift + Up / Down | B + left stick up / down |
| Kubota rotor bucket: straight again | `\` | Hold Y, press A |
| Logging head: grip / saw (hold) / let go | F6 / F10 / F11 | Hold Y, then RB / RT / LB |
| Thumb (and the game's tiltrotator, when fitted) | Left Shift + Up / Down | B + left stick |
| Tiltrotator tongs close / open | Left Alt + Up / Down | B + RT / LT |
| Swap the tool (quick coupler) | T, or F7 | Hold Y, press B |
| Grade hold (auto blade) on / off | / | A |
| Simple controls on / off | Shift + F2 | Hold Y, left stick click |
| Range / warning light / horn / attachment lock | 1-9 / B / M / U | In the Y wheel |
| Fit the bucket that came with a delivered excavator again | Raise the boom, hold Shift + R | - |

These are the old excavator keys, and they are on from the start. F2 switches to the game's own keys and back: with those the arrows drive the tracks, K and I move the boom, J and L curl, O and U work the thumb. The switch Old excavator keys here in the launcher does the same from the next start.

The simple controls (the rows marked Simple) are off until you switch them on with Shift + F2.

Logging head: F6 grips the nearest tree or log, hold F10 to saw, F11 lets go. Only the host can cut trees with it. While a stem is in the head, F11 does not open the smoke panel.

With the logging head F6 is the grip, so the machine tuner opens with Back + right stick click there.

The game's own tiltrotator uses Left Shift + arrow keys with the old excavator keys, or O / U and E / Q with the game's own. The Kubota rotor buckets use the same controls, whatever you set them to.

## Dozers and graders

D4, D6N, D7, D8T, D355A, compact, all eight snowcats, both graders, the track loader.

| What it does | Keyboard | Controller |
|---|---|---|
| Forward / reverse | W / S | Left stick up / down |
| Turn | A / D | Left stick left / right |
| Blade up / down | Down / Up | LT / RT |
| Blade tilt left / right | Left / Right, or left / right mouse button | LB / RB |
| Cat 259D3 bucket curl / dump | Z / X (blade pitch) | D-pad down / up |
| Blade angle: left end back / right end back | Q / E | D-pad left / right |
| Blade pitch back / forward | Z / X | D-pad down / up |
| Grade hold (auto blade) on / off | / | A |
| Blade float | N | B |
| Range / horn / attachment | 1-6 / M / T | In the Y wheel |
| Ripper up / down, hold (D6N, D7, D8T, D355A) | I / O | Hold Y, d-pad up / down |
| Snowcat tiller up / down | 7 / 8 | Hold Y, D-pad up / down |
| Fold / fan the selected wings | 9 / 0 | Hold Y, LB / RB |
| Select both, left or right wing | Shift + 7 | Hold Y, click left stick |
| Trailer mode / snow spray | Shift + 8 / Shift + 9 | Hold Y, D-pad left / right |
| Snow feedback | Shift + 0 | Hold Y, click right stick |

On all eight snowcats use the number row above the letters. Lowering arms automatic lift in reverse and on tight turns.

The Steam Workshop mod Alpine Snowcats has other keys and no blade tilt: see its own sheet.

With Num Lock on, keypad 8 / 2 raises or lowers the tiller. Keypad 5 chooses the wings and 4 / 6 folds or fans them. Keypad 7 toggles trailer mode, 9 toggles spray and 0 toggles rumble.

Ripper: hold O to lower it, I to raise it; down and driving forward, it loosens the ground behind the shanks. The box above the dozer's window says UP, DOWN and how far. Other players online see it raised.

## Alpine Snowcats (Workshop)

The eight snowcats of the Steam Workshop mod Alpine Snowcats.

| What it does | Keyboard | Controller |
|---|---|---|
| Drive forward / reverse | W / S | RT / LT |
| Turn | A / D | Left stick left / right |
| Blade up / down | Up / Down | D-pad up / down |
| Blade angle right / left (there is no blade tilt) | Right / Left | D-pad right / left |
| Left wing fold / open | E / Q | - |
| Right wing fold / open | T / R | - |
| Both wings fold / open | 9 / 0 | Hold B, D-pad up / down |
| Pick which wing 9 / 0 moves | U | Hold B, D-pad right |
| Tiller trailer mode on / off | J | Hold B, D-pad left |
| Tiller up / down | I / K, or 7 / 8 | RB / LB |

Alpine Snowcats is a separate mod from the Steam Workshop, not the eight snowcats on the Dozers and graders sheet. Q and E move the left wing here, not the blade angle.

The blade goes up, down, left and right. It has no tilt and no pitch.

## Wheel loaders and skid steers

Medium, large and compact loaders, Volvo L90s, L580, Bobcat S590, 863.

| What it does | Keyboard | Controller |
|---|---|---|
| Drive forward / reverse | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Arm up / down | Down / Up | RT / LT |
| Bucket curl / dump | Left / Right, or left / right mouse button | RB / LB |
| Attachment lever (forks, tines) | E / Q | D-pad up / down |
| Brake | Space | D-pad left |
| Grade hold on / off (the arm keeps its height) | / | A |
| Couple or set down the bucket or forks | T | B |
| Quick coupler tool step | F7 | Hold Y, press B |
| Screening bucket (Bobcat S590): hold everything / let the fine soil fall | F10 | Hold Y, press X |
| Range / switch attachment / warning light / horn / attachment lock | 1-9 / R / B / M / U | In the Y wheel |

The steering stays where you leave it at low speed, as the game's own steering does.

## Tractors and rollers

Tractors, and the tandem, padfoot, monodrum and Terror rollers (compactors to the game).

| What it does | Keyboard | Controller |
|---|---|---|
| Drive forward / reverse | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Rear hitch up / down | Down / Up | RT / LT |
| Front loader bucket curl / dump | Left / Right | RB / LB |
| Work the front loader instead of the hitch (hold) | Left Alt | D-pad right |
| Rear hydraulics lever (outlets, a tipping trailer) | O / I | Hold d-pad right + right stick left / right |
| Brake, park brake | Space | D-pad left |
| Attachment lever (forks, tines, plow angle) | E / Q | D-pad up / down |
| Float (plow), roller vibration on / off | N | A |
| Hitch or unhitch a trailer or plow in reach | T | B |
| Range / horn / hitch / diff lock / attachment lock | 1-9 / M / K / B / U | In the Y wheel |

## Pickups and small trucks

F-350, E-Series, K10, BRM, Mule, mixer truck, hooklift, Bandvagn.

| What it does | Keyboard | Controller |
|---|---|---|
| Drive / brake, then reverse | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Bed (tipper) up / down; hooklift arm out / in | Up / Down, or I / K | RT / LT |
| Hooklift bed slide | Left / Right | RB / LB |
| Winch in / out | X / Z | Hold d-pad right + right stick back / forward |
| Handbrake | Space | D-pad left |
| Attachment lever | E / Q | D-pad up / down |
| Horn / lift axle | M / H | In the Y wheel |
| Lowe boat: launch it off its trailer in the water / winch it back on (near the trailer) | K | Hold Y, press A (from a seat by the boat) |

The Lowe boat: tow its trailer with a pickup, back it into the water and press K; drive the boat from its seat; press K by the trailer to winch it back on.

The mixer truck's drum: not tested which control turns it.

## Dump trucks and haulers

Hauler, Cat 637K scraper, TA230, Kenworth T800, Peterbilt 379s.

| What it does | Keyboard | Controller |
|---|---|---|
| Drive forward / reverse | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Bed up (dump) / down | Up / Down, or I / K | RT / LT |
| Brake | Space | D-pad left |
| Cat 637K: bowl down (cut) / up (tip) | Down / Up, or K / I | LT / RT |
| Tarp open / close (T800-body trucks) | F4 | Hold Y, press B |
| Range / warning light / horn | 1-9 / B / M | In the Y wheel |

Cat 637K: bowl down and drive on to cut, bowl up to tip. A line on the screen shows how full it is.

## Helicopters

Skycrane, MD 500 (mod tools).

| What it does | Keyboard | Controller |
|---|---|---|
| Fly forward / back | W / S | Left stick up / down |
| Turn | A / D | Left stick left / right |
| Climb, lift off | Page Up, or Space | RT |
| Descend, set down | Page Down, or Ctrl | LT |
| Line out / in | X / Z | RB / LB |
| Hook the rock under the belly / drop it | H | D-pad down |
| MD 500 acro mode (then LB / RB are the pedals) | F3 | D-pad up |

No Y needed on the pad for these.

## Dirt bike and snowmobile

CRF450R, the game's bike, snowmobile.

| What it does | Keyboard | Controller |
|---|---|---|
| Throttle / brake | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Lean forward / back | Up / Down | D-pad up / down |
| Brake | Space | D-pad left |

On foot, Q calls the bike to you.

## On foot

Walking the site with the tool belt.

| What it does | Keyboard | Controller |
|---|---|---|
| Walk | W / A / S / D | Left stick |
| Run (hold) | Left Shift | - |
| Jump | Space | A |
| Use (get in, pick up) | F | X |
| Work the tool in hand | Left mouse button | B |
| Swap tool (spray colour, flag colour, ...) | Tab | LB |
| Tool belt next / previous; pick a tool | 1-8 | RT / LT |
| Trailer jack leg down / up | X / Z | RB / LT |
| Mark height (grade sticks) | Up / Down | D-pad up / down |
| Stick mode, or the next thing Use takes | Left / Right | D-pad left / right |
| Call the bike | Q | In the Y wheel |
| Fire the charges, once placed (the game's own key, also the grade grid) | G | In the Y wheel |
| Crew Emotes on foot | Ctrl+E or click Emotes in Pause | Back / View + D-pad Down |
| Play / stop / close | Click a row / Stop / X | D-pad, A / X / B |
| Switch Emotes and Grading | Tab or click a tab | LB or RB |
| Crew Locker (wardrobe) | Ctrl+U or click Crew Locker in Pause | Hold Back / View, press D-pad Up |
| FPV drone: fly it / back to the player | B | Hold Back / View, press X |
| Chainsaw: take it / put it back | 9 | Hold Y, pull LT |
| Laser blaster: take it / put it back (host only) | 0 | LB + RB |
| Laser blaster: fire (hold) | Left mouse button | RT |
| Laser blaster: aim without firing | - | LT |

To turn Crew Locker on or off, open Settings in the launcher.

For road sticks, see the C.A.E.G. Smooth Grading tab.

At a road stick G belongs to grading, and Shift+G on foot always does: neither fires charges there.

The game has its own dynamite on the tool belt now (4 on the keyboard); the mods no longer add one.

## Weather and road work

Open **Pause → Weather & Time**. Choose **No rain** to stop new rainfall, then **Done** and resume. The host controls rain, snow and temperature for the site. The time setting changes your own lighting. **Reset to site** clears the overrides.

On the XL dozer, tap a steering key for a small correction or hold it for full steering. To loosen exposed asphalt, move forward with the blade lowered or hold the rock breaker against the surface while it runs. The AP655F uses the game's grade grid and respects the game's grid setting.

## Asphalt paver

Cat AP655F (from the spawner).

| What it does | Keyboard | Controller |
|---|---|---|
| Paving on / off (it starts by itself when you sit in) | Delete | Hold Y, pull RT |
| Drive forward / reverse | W / S | Left stick up / down |
| Steer | A / D | Left stick left / right |
| Screed raise / lower | Up / Down | RT / LT |
| Screed width out / in | Right / Left | RB / LB |

It paves while you drive forward with the screed down: a flat mat with a gravel bed, as wide as the screed.

A card on the screen says Paving, Off or Screed up, and how wide the mat is.

## Mech and special trucks

Walking Mech, 8x8 Rocket Launcher, Monster Truck.

| What it does | Keyboard | Controller |
|---|---|---|
| Mech: walk where you look / run | W A S D / Left Shift | Left stick / RB |
| Mech: aim, cut, zoom | Mouse, left button, right button | Right stick, RT, LT |
| Mech: lights / horn | L / H | D-pad up / LB |
| Rocket truck: turn and tilt the launcher | Arrow keys | LB + right stick |
| Rocket truck: aiming view / fire | Z / X | D-pad up / RB |
| Monster truck: rear steering / its mode | Q / E / H | LB / RB / D-pad up |
| Monster truck: boost / wheelie | Left Shift / Left Ctrl + W | RT / LT |
| Monster truck: hop / spin on the spot | J / K + A or D | A / LB + RB with the stick |
| Monster truck: back on its wheels (hold) | U | D-pad down |

Get them from the spawner. The 80s Off-Road Wagon drives like the pickups.

Monster truck: a card on the screen shows how the rear wheels steer, the speed and the boost. When the truck lies on its side, a large line says how to get back up.

Online, only the host can use the weapons and special moves.

## C.A.E.G. Smooth Grading

Use three or more ROAD sticks. The grid and blade follow the same curve. The host and guests can use every grading action.

| What it does | Keyboard | Controller |
|---|---|---|
| Open Grading on foot | Pause > Grading or Ctrl+E then Tab | Back / View + D-pad Down, then RB |
| Choose a row | Click it or use arrows then Enter | D-pad then A |
| 1. Toggle smoothing | F7 on foot or Ctrl+G | Smoothing |
| 2. Cycle strength (25%, 50%, 75%, 100%) | Ctrl+Shift+G | Strength |
| 3. Level or release a road stick | L or Ctrl+L | Level / release stick |
| 4. Snap the mark to ground | F at stick, then G | Open stick panel, then Snap to grade |
| 5. Cut & Fill: plan a ramp, next layer | F at the cliff stick, then Shift+G | Open stick panel, then Cut & Fill |
| 6. Show or hide the game's grade lines | Shift+F8 | Grade lines |
| Stall test: measure your dozer's push | Shift+K in the dozer, push until it stalls, Shift+K | - |
| Switch Grading and Emotes | Tab or click a tab | LB or RB |
| Close the menu | Esc or click X | B |

In Grading, press 1 to 6 to run the matching action. Changing strength also turns smoothing on.

To level a stick, show the grid and stand within 4 m. A gold anchor flattens the curve there. Repeat to release.

For Snap to grade, keep the stick panel open. Leave Up and Down bound to mark height. A teal anchor lets the slope continue through the mark.

Cut & Fill needs three road sticks: the start on high ground, the cliff edge and the bottom. Drive the dozer you will use first.

Cut & Fill sets the cliff stick itself. Press G at each flashing orange stick, push the layer out, then Shift+G at the cliff stick again. A blue marker asks for one more stick.

Keys and Cut & Fill settings are in mod_configs/caeg_smooth_grading.ini in the game folder.

Update the full crew to 1.5.44 or later. Guests edit their own selected stick. The host shares the curve and anchors.

F7 keeps its attachment function in a machine. Pads use the standard grade rules.

C.A.E.G. Smooth Grading 1.4.3 by Ctrl Alt Elite Gamers (C.A.E.G.) / ErrandBoy.

## Radio

The portable radio (mods/dt_tools): on foot anywhere on any map, online too.

| What it does | Keyboard | Controller |
|---|---|---|
| Pick up / put down the radio (no radio on the map: bring one) | P | Hold Y, press RB |
| Radio on / off | ; | Hold Y, press LB |
| Volume up / down | = / - | Hold Y, press d-pad up / down |
| Tune to the next / previous station | ] / [ | Hold Y, press d-pad right / left |
| Jump to the next / previous genre | Shift + ] / [ |  |
| Flip through your starred stations only (on / off) | Home |  |
| Star / unstar the station on the dial | End |  |
| Next / previous track (TAPE) | . / , | Hold Y, press A / X |
| Tune to a stream url you copied (kept in your favourites) | / |  |
| Hearing range: 10, 20, 30, 50, 90 m, whole map | ' | Hold Y, press B |
| Sound panel (at the radio): open / close | O | Hold Y, press left stick click |
| Station browser (near the radio): open / close | `\` | Hold Y, press the right stick |
| In the browser: play / favourite / back | Enter / F / Backspace | A / X / B |
| World map: turn the globe | Drag with the mouse, or arrows | Left stick |
| World map: zoom | Mouse wheel | Triggers |
| World map: tune a station or fly into a cluster | Click | Right stick to point, A |
| World map: random / favourite / one genre alone | R / F / Tab, Shift + Tab | Y / X / RB, LB |
| World map: stop or play / mute / back | Space / M / Backspace | B (back) |

The dial holds 39 stations by genre (country, rock, pop, hip hop and R&B, oldies, blues and jazz, electronic and world, classical), then TAPE, your own music (mp3, ogg, wav or flac files in mods/dt_tools/radio_music). Flip fast: a station connects once the dial rests for a moment, and static plays while it turns.

Your own stations: copy a stream url and press /. The radio tunes to it and keeps it in your favourites (do not edit radio_stations.toml: online play compares it).

The station browser lists the internet radio directory (Radio Browser): pick a station to play it for everybody online, and F keeps it in your favourites.

World map, in the station browser: a globe of about 23,000 stations with genre filters, search, Random and favourites. Online, only the host can tune.

The radio is also in the spawner, under Machines. It gets quieter the further you walk from it and is silent past its hearing range (starts at 70 m; the range key changes it). Volume goes up to 300%. It sounds muffled behind walls and far away, and echoes in big spaces.

Online, only the host controls the radio (guests can still carry it). Only the host streams the station, and everyone hears it in sync.

The controller chords work on foot. The mouse wheel works as usual near a radio. To disable the radio on this PC, uncheck Enable portable radio in launcher Settings and restart the game.

## FPV drone

A small quadcopter anyone can fly from where they stand (mods/dt_tools), on any map, online too.

| What it does | Keyboard | Controller |
|---|---|---|
| Launch the drone and look through its camera / back to the player | B (on foot) | Hold Back / View, press X (on foot) |
| Throttle: climb / descend (the middle hovers) | W / S, or Space / Ctrl | Left stick up / down |
| Turn (yaw) | A / D | Left stick left / right |
| Pitch: nose down (fly forward) / nose up | Up / Down, or move the mouse | Right stick up / down |
| Roll left / right | Left / Right, Q / E, or move the mouse | Right stick left / right |
| Acro or angle mode (angle levels itself) | R | A |
| FPV or chase view (see the drone from behind) | C | X |
| Back to the player | B or Esc | B |

Acro (the default) keeps the angle you leave it at, like a racing drone, and the throttle's middle holds it in the air at any tilt. Angle mode tilts as far as you push and levels when you let go: the easy one to start with.

Your body stands where you left it while you fly, and the HUD shows speed, height, the distance home and the battery. The drone stays within its range of you and under its top speed (range and max_speed in mods/dt_tools/dt_drone.toml).

It bounces off the ground, machines, trees and rocks without moving them. Hit something too fast and it crashes, falls, and the view comes back to you.

Online, every player can fly one and everybody sees everyone's drone.

The key, the mouse, the camera tilt, the field of view and the battery are set in mods/dt_tools/dt_drone.toml.

