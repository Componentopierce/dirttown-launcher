# What's new

## 1.5.21
- New: a News box on the Start page, under the Play ticket. It shows short news about the launcher and the mods, read from GitHub when the launcher starts and every few minutes while it is open. It is text only, and it is hidden when there is no news or you are offline. Turning off update checks in Settings turns it off too.
- The Mod Library, the sidebar and the Maps page fit small windows again: nothing overlaps or is cut off on the right.
- New radio look: a small now-playing card in the World map's blue that every player who can hear the radio sees (guests too). Whoever controls the radio can open a list of its keys at the radio (K, or pad Y + Back); it is closed at first and the radio remembers whether you left it open. Pause/Break hides or shows the card, anywhere, for each player on their own; a short tip says so the first time it shows. To use another key, set key_hide in dt_radio_card.txt (in dt_tools); it is your own file, kept across updates with the SOUND panel's choice, and it does not affect online play. \ opens the World map straight away (Search and Favourites are buttons on it). Picking a station is easier: dots stacked on one spot play and step through them. The radio's keys work only at the radio, and next, previous and paste are off the . , / keys the game uses to hold the blade. While the map is open the game's keys and the pad are held back.
- Online, only the host can bring, move or operate the radio, its World map and SOUND panel; guests hear it and see the small card.
- Radio: a SOUND panel (0 at the radio, pad Y + left stick click, or O / SOUND on the World map) sets how much the world changes the radio's sound: behind things, distance and echo, with the presets Clean, Light, Realistic (as before, the default) and Heavy. It is your own setting and does not change online play. The range key is now R instead of '.
- New: diesel smoke from the exhausts (build 27290801), with a black cough when you open the throttle and more smoke when the engine is cold. Modded diesels get exhaust stacks too. F11 opens a panel to set its look, amount, colour, size and how long it lingers, for all machines or per machine model. Your settings are your own and do not affect online play.
- Spawner: the game's own machines, attachments and trailers come first on each tab, always open, with the mods' models after them.
- Spawner: pictures for every entry that had none: the Lowe boat and its trailers, the Hitachi ZX870LC and its buckets, the Cat 6090, the culverts, pipes, curb, guard rail and barriers, and the game's own wheel loader and front loader buckets, forks, flipper and plow.
- New map: Las Medulas, a 1 km gold-claim site modelled on the Roman gold mines of El Bierzo, Spain (real elevation from AWS Terrain Tiles): red dirt pinnacles, three claims, a lake, reservoirs, a quarry and a truck load-out, with 11 jobs. Its farm buildings come in a later update.
- New: a giant 4.4 m bucket for the Hitachi ZX870LC: gabri's 870xl rock bucket at twice the size (shared with permission). It holds 12 m3, so the ZX870LC can still lift it full. It is in the spawner and the shop beside the standard buckets, which are unchanged.
- New: the 2022 Can-Am Outlander 1000 ATV, by MT_Militia and Canada FS, shared with permission (converted from their Farming Simulator 25 mod). It is in the spawner, and the driver rides it with an ATV pose.
- Helicopters (MD 500E, Skycrane, Huey) and the Leitwolf snow groomer no longer sound the reverse beeper. Dozers, graders, loaders and haulers still do.

## 1.5.20
- New: the Cat 6090 FS mining excavator, by blake, shared with permission (build 27290801). It is a game mod, so the launcher puts it in your game data folder (%APPDATA%\Dirt Town\<your number>\mods); if you already had your own copy there, it is moved to mods_backup beside it, not deleted. It is in the spawner too.
- Fixed: the SK480 and R924 buckets sit right on the quick coupler again (build 27290801): they release and lock on the ground, dig, swing loaded without tipping, and unlock in the air.

## 1.5.19
- Fixed: the game's black creek pipes could freeze the graphics card and crash the game, and saves with them crashed on load. Those saves load again (build 27290801). Pipes work as before, water in them too; only the ground cut drawn at their mouths is gone for now.
- Fixed: excavators spawn on the starter map again.
- Fixed: on foot, the radio's \ menu and World map open again on build 27290801 (the spawner, helicopter, drone and rigging read the same thing). Staging 27267753 has the same fix (checked after the release: the \ menu and World map open there too).
- Fixed: the SK480 and KX080 control ramp, compact dozer curl, skid-steer turn, boat controls and helicopter hauler hold act on the machine you are sitting in, whichever it is.
- The MD 500E and Skycrane now have pictures in the spawner.
- New: the Hitachi ZX870LC excavator (about 85 t) with its two buckets, by gabri, shared with permission. It comes from the spawner bare; couple a bucket with the quick coupler.
- Fixed: the KX080's thumb no longer sits inside the curled bucket (build 27290801); the bucket now stops against the thumb.
- Game mods (the game's own format 2, like Workshop mods) on build 27290801: the game now loads these only from its data folder (%APPDATA%\Dirt Town\<your number>\mods), not from the game's mods folder.
- A mod .zip holding a game mod puts it in the data folder on that build. Our own mods still go in the game's mods folder. On older builds nothing changes.
- FIX MY INSTALL lists game mods left in the game's mods folder and moves the ones you tick to the data folder. Nothing is deleted, and a mod whose name is already there is left where it is.
- Ready for online and the stamp count the data folder's game mods too, and COMPARE names the game mods only one of you has (the game's own join check compares them).
- Mod Library: the data folder's game mods are listed with a GAME MOD tag. A game mod still in the game's mods folder is marked to move with FIX MY INSTALL.
- Controls and Settings pages: Old excavator keys (before the Dec 10 update), on by default: the game's Controls page shows the excavator keys from before the December 10 Dirt Town update as the defaults: Shift + W A S D drives, the arrows lift and curl, Shift + arrows work the thumb or rotator, Alt + arrows the gripper. You can still change any key there. Turn it off for the update's new keys. In the game, F2 flips between old and new keys at once (the flip was tested, the F2 key itself not yet). Friends online can have it either way.

## 1.5.18
- Fixed a crash when the radio powered on, on the new Dirt Town update (build 27290801).

## 1.5.17
- Works on the new Dirt Town update (build 27290801). The launcher updates the sideloader (2.2.7) and the mods on its own.
- Excavators on 27290801 use the configs staging players already have (the new build reads tiltrotator boxes more strictly), and mod haulers get the game's new hauler rig.
- Fixed a crash when spawning a machine while seated (27290801 and staging 27267753).

## 1.5.16
- World Radio: press \ at a radio and pick World map. A globe of about 23,000 stations, with genre filters, search, Random and favourites. Online, only the host can tune.
- Smoother play with many machines: removed per-tick disk checks and per-machine work that caused frame hitches (frames over 20 ms down 75 to 99% in tests).
- The Ko-fi link is gone from the sidebar.

## 1.5.15
- Radio: 39 stations by genre. Flip through them quickly (a station connects once the dial rests), jump a genre with Shift + ] / [, use the mouse wheel at the radio, star a station with End and flip through only your stars with Home.
- Radio: changing stations is fixed.
- Online radio: only the host streams it and everyone hears it in sync.
- Only the host controls the radio (guests can still carry it).
- The radio sets down gently.
- Pasted stations go to Favourites.
- Helicopter: other players now see the cable, hook and straps under your helicopter, and you see theirs.
- Helicopter: the hook picks up rocks on big maps again (Emberfall, Valley).
- Standing trees can't be hooked by the Skycrane on build 27184849 (it crashed); fell them first.
- Player names with emoji or letters the game's font lacks now show readable text instead of ??.
- Spawner: the host now allows guest spawning with guests = true in their own dt_spawner_user.toml (beside settings.machine.toml), so updates and FIX MY INSTALL no longer reset it. The old line in dt_spawner.toml is gone.
- Spawner: a loader is no longer delivered without its bucket when the map is at its bucket limit; you get a message instead.

## 1.5.14
- Fixed a crash when spawning a second machine of a kind the map already has (e.g. an L90 high-tip on Emberfall).
- Radio stations swapped to ad-free streams (no more repeating commercial); ad-playing stations are listed last in the browser.
- Spawner: only the host can spawn online. Allowing guests needs guests = true in mods/dt_tools/dt_spawner.toml on every player's game (an update resets it).
- Radio: updating keeps your favourite stations and hearing range. Stations you pasted in move to Favourites in the station browser. (A pasted station stops you joining online games; if you paste one again, press FIX MY INSTALL before joining.)

## 1.5.13
- FIX MY INSTALL (Start and Problems): one button sets a game to the release. It lists what changes first: leftover mods from old versions out, missing or damaged release mods put back from the release packs (only those), the launcher's own version.dll, every release mod on in the release's order. Your own mods are kept and switched off unless you tick "Keep my own mods on". Saves are not touched.
- Ready for online: after a fix (or MAKE MY STAMP) the launcher shows the release, how many mods are on, and a stamp. COPY MY STAMP, then your friend pastes it and presses COMPARE to see which mods differ.
- Updating removes mods from older releases that the new one no longer has, also ones installed before the launcher kept a record of them. Mods you added yourself are never touched.
- Problems: REMOVE LEFTOVER MODS FROM OLD VERSIONS lists any such mods and asks before removing them.
- Mods shared as a plain .zip (like D11.zip) open from Packs, ADD A MOD .ZIP, or a drop on the window. The launcher lists what the zip adds first (name, size, source), asks before replacing a mod you have, then switches the new mods on at the end of the load order. A zip with program files (.exe, .dll, scripts) or paths outside the mods folder is refused.
- New dozer: Cat D11 (model by PeteyJ / Roughneck Modding Crew, Dirt Town conversion by a community modder).
- Sideloader 2.2.6: mods in the game's own format (Workshop-style mod.toml) load without a problem report.

## 1.5.12
- Radio: it spawns on every map now, also on maps already at the game's limit for buckets and beds (Flower Hill Quarries, Emberfall). Radios in older saves still work.

## 1.5.11
- Radio: a station browser (press \ at the radio; pad: hold Y, press the right stick) lists internet radio stations to play for everybody online, with favourites (F). The radio now sounds muffled behind walls and far away, and echoes in big spaces.
- Rigging: chain any machine to any other (Insert at the machine that pulls; numpad + / - for slack).
- Killdozer: armoured Komatsu D355A, own spawner card.
- Road pieces in the spawner: concrete pipes, a box culvert, a manhole ring, Jersey and water barriers, guard rail and curb, to lift on a chain. On a busy map they count toward the game's limit for buckets and beds, so many of them can block other spawns.
- FPV drone: press B on foot to fly it, B again to come back.
- Lowe FM-1775 boat and trailer (model by Hashy): back the trailer into the water and press K to launch; K by the trailer winches it back on.
- Kenworth T800: the front rear axle is a lift axle (H).
- Helicopters online: the blades and a carried load are in sync for every player.
- Granite Bend and Pinecrest Rally: sign texts fixed.
- The launcher has its own icon, a DT badge in Dirt Town's colours, in Explorer, the taskbar and the title bar.

## 1.5.10
- Online: joining a game (or being joined) no longer crashes the game. The radio asked Steam for its networking before Steam was ready.

## 1.5.9
- Komatsu D355A top speed set to 1.5x stock; push power unchanged.

## 1.5.8
- Radio range: press ' (pad: hold Y, press B). It cycles 10, 20, 30, 50, 90 m and the whole map, starting at 70 m.
- Radio volume goes up to 300%.
- The radio stands upright when placed.
- New stations: Golden Classic Country, Grateful Dead, Metal.
- Komatsu D355A: top speed lowered to 2x stock; it is still the strongest pusher.
- Online: everyone should update. An older guest ignores the range and caps volume at 100%.

## 1.5.7
- Download DirtTownLauncher.exe and open it: it sets everything up. An existing launcher updates itself when Dirt Town is closed and now installs the new mod packs on its own too.
- Mod packs leave out log files and crash dumps.
- New map: Emberfall Valley, with two new missions (light version: one machine per crew bay, far fewer props). Public builds and the 27267753 staging build.
- Komatsu D355A: now the strongest dozer: more power and pushing force, faster, wider tracks for soft ground.
- Bigger wheeled crusher: a new card in the spawner. The stock wheeled crusher is unchanged.
- Spawner: online, every player can spawn and put away now; machines spawn in front of you; teleport to another player from the spawner (pick with [ ], press T, on foot).
- Portable radio: carry it, play your own music from mods/dt_tools/radio_music, synced online. Keys are on the Controls page.
- The D8T cab screens are live: grade, speed and rpm (with the bobblehead models on, public builds).
- Dozer blades follow the drawn blade face on the D4, D6N, D7, D8T and D355A, with the bobblehead models on or off.
- Komatsu D375A blade tip fix, Komatsu 830E rig fix, faster Kobelco SK480 arm and swing.
- The Deere grader pivots correctly (27184849).
- The snowcat tiller makes no sound of its own.

## 1.5.6
- The 27267753 staging port can reuse your existing models and maps pack.

## 1.5.5
- Restores protected models and maps that the 1.5.4 sideloader skipped. Your installed packs and saves carry over.

## 1.5.4
- The launcher sets up a fresh install automatically and restores missing models and maps on a public Tools-only install. You can turn off automatic setup in Settings or retry from Start.
- Set Up Mods reads downloaded .dtpublic files directly.
- Update adds the Komatsu D375A dozer and Komatsu 830E AC haul truck on public build 27184849 and staging build 27267753. Both appear in Maps and Machine Shop.
- The 830E is a preview. Gravel can spill while it is parked with a full load, and some gravel may stay in the bed after a dump.
- The 27267753 staging pack includes Tools and the two Komatsus. Rippers, roller grading, and the grade display still need porting for this build.

## 1.5.3
- The launcher now installs future launcher updates automatically when Dirt Town is closed. You can turn this off in Settings.
- Automatic updates download only the launcher. Use Update on the Start page to install mod pack updates.
- The Start page shows the new version's notes after updating. Open Release Notes any time to read earlier changes, including 1.5.2.
- This release uses the same unencrypted 1.5.2 Tools packs.

## 1.5.2
- The launcher imports unencrypted Tools packs and keeps an existing compatible sideloader.
- On Valley, putting away the stock dozer leaves the Komatsu and Impreza in place. The Komatsu can respawn after Continue.
- Guests can see the MD 500E rotors turn and hear it fly. The rotor mix respects the game's master volume. The MD 500E and Skycrane can lift, carry and drop loads with the winch.
- The Bobcat 863 turns more responsively under power. Use Z and X to curl and dump the Cat 259D3 bucket, or D-pad down and up.
- The wheeled crusher has a card in Machine Shop.
- Known issue. Some dirt can still cling to the SK480 bucket after dumping.

## 1.5.1
- Softens the MD 500E and Skycrane audio, smooths rotor loops, and fades the sound on shutdown and when leaving the map.

## 1.5.0
- Adds Alder Run Valley and Wilson Creek Gorge. Wilson Creek charges $10,000 for each marked tree you cut.
- The Cat D4 cab displays live grading against placed grade sticks. Rollers fill shallow ruts, and working dozer rippers cut the ground.
- Adds a build-specific mod selection for Steam staging 27236198. The public Steam build keeps the full mod collection and reuses the 1.4.5 base.
- The launcher checks the selected game folder before reporting it is running. Disabled mod choices carry over through setup.

## 1.4.8
- The sidebar links to Ko-fi, the Dirt Town Discord, and the game's Steam store page.
- The update card lists the models and maps pack and its download size when it is needed.
- Problems can compare a host's report with your build, launcher version and enabled mod order.
- The stock compactor, Monodrum, Padfoot and Terror level shallow ruts as they roll.
- On Steam build 27212622, custom ground-machine gauges use live RPM and speed. The Bobcat S590 HD and Screen also have working engine temperature needles.

## 1.4.6
- The Bobcat S590 screening-bucket and HD variants keep their rear wheels aligned in turns. All four wheels roll correctly in both directions.
- The standard Grader's rear ripper lowers into the ground and rips with all three shanks. Hold O to lower it and I to raise it with the default controls.
- The optional Trainer now opens with Home. Use Insert to restore normal game speed. The Machine Shop still opens with the backtick key below Esc.
- The updater reuses the 1.4.5 models and maps pack. The update carries the launcher and tools pack.

## 1.4.5
- Added the Cherrier Vivace WRC and the timed Rally Forest stage.
- Ford Focus RS and Subaru Impreza cockpits have moving gauges, bobbleheads and shift sounds.
- The Mason Mule GX12 has working grader controls. Fixed the Honda CRF450R crash when a map already has one.
- The spawner reports when the map is at its bucket and bed limit.
- Soil Rest starts disabled on a fresh setup. Updates keep your enabled and disabled mod choices.
- Problems has a reset button that backs up extra nested mod folders which can cause multiplayer mismatches.

## 1.4.4
- Supports Steam build 27212622 alongside 27140130 and 27184849. Each build loads its matching mod data.
- On 27212622, the D7 ripper works the ground, the Cat 637K scraper card displays, and F7 switches between bucket and hammer.
- The spawner restores mod machine models on Continue. Guests can see the host's spawned machines, including when joining later.
- Use 27212622 to continue saves made on 27212622.

## 1.4.3
- Spawner: every machine and attachment card has a picture.
- Spawner: the rollers that compact the ground are listed once (the old tractor-roller copies are gone).
- Loaders arrive with their bucket on (the Bobcat S590 HD, the L90 HD and the large loader included). The ATTACHMENTS tab marks what fits your machine. When a map already has as many buckets and beds as the game allows (16), the spawner says so clearly instead of doing nothing.
- The compact track loader is now the Cat 259D3.
- Padfoot, smooth drum and Terror rollers: frames and drivers fixed.
- Granite Bend: its rollers compact the ground.
- Working rippers on the D6N, D7, D8T and D355A: hold O to lower, I to raise; pad: hold Y, d-pad down / up.
- Optional: veilednet's Dirt Town Trainer, a cheat menu (Insert opens it), comes with the mods but stays unticked. Tick it in the Library to use it; an UPDATE leaves it as you set it. It is for single player: it changes game data, so friends who join need it ticked too. Its keys (Delete, End, F2 to F6, Page Up, Page Down, Home) are also used by some of our mods; change them in its Game tab, Keys.
- Sideloader 2.2.0 (put in by itself after an UPDATE; it has 2.1.0's tiller fix) loads mods made for the Dirt Town Mod Loader 2.0 (a DLL beside mod.toml, game files in override\), so the trainer runs without a second version.dll.
## 1.4.2
- The mods come in two packs from now on: a big base pack (models, maps, sounds) that changes rarely, and a small tools pack. UPDATE downloads only the one that changed, and SET UP MODS fetches the base pack itself the first time.
- Coming from 1.4.1 or older: the old launcher's UPDATE brings only the small tools pack, so the new launcher's first start downloads the new base pack and sets it up by itself (if that fails, SET UP MODS stays there to try again).
- Maps page: the game's own snowmobile and dirt bike can be added to any map. The game keeps one of each per map, so the page says so instead of adding a second where a map has its own.
- UPDATE and DOWNLOAD THE MODS find the mods pack in the newest release that has one, so a release with only a new launcher downloads quickly.
- After an UPDATE the launcher puts its own, newer sideloader in by itself (no more "another version.dll" and PLAY WITHOUT MODS until you install it).
- Maps page and Help: machines you add stop friends without the same ones from joining you online, and now they say so.
- Controls: the Cat 637K scraper's own keys (Up cuts, Down tips; pad LB + right stick).
- Playing online: after SET UP MODS or UPDATE the mods are in the release's own order, so friends with the same release no longer get "game data differs". Library: RESET ORDER puts them back in that order (your own mods stay where they are). Importing the base and tools packs by hand on the Packs page, in either order, gives the same order too.
- The snowcat's tiller no longer whirs when it is parked or standing still: it is heard only while it is down and the snowcat moves (sideloader 2.1.0, put in by itself after an UPDATE).

## 1.4.1
- Fixes a crash when hosting and opening the ESC menu with the spawner on (Steam build 27184849).

## 1.4.0
- Controls and Help: the in-game spawner (` or both stick clicks) that brings any machine, attachment or trailer free, and puts away the one near you.

## 1.3.9
- Maps page: machines you added now show when you continue a save on that map, not only on a new game. The game plays a saved game on the copy of the map it was started on, and the launcher now adds your machines to those copies too (written again the first time this launcher starts).
- A RELEASE NOTES page: every version's notes, newest first.

## 1.3.8
- The mixer truck is gone: the Mixer mod and the mixer on Feature Yard, Flower Works, Granite Bend and Ironwood Valley.
- Saves keep loading on Steam's current build when a map's machines change (the game used to start the map fresh).
- Cat D4, D6N, D7 and D8T push with their real weight and power; the D7 and D8T no longer bury their blades and stall.
- Parked rollers draw as themselves, and the cab view of the rollers sits in the cab, not on the roof.
- The quick coupler stays on the excavator when you let a bucket go (new: tell us if it still comes off).
- A DIRT FUEL can in the wheel loader cabs.
- Invisible machines: some mods draw their machines from another mod (Easy Mode and Hotrod Tractor from Demo Machine Meshes, Driver Clips from the hauler mods). Switching one on now switches on what it needs, switching off a needed mod asks first, and the Problems page names any mod left without what it needs.
- Settings: RESTORE A SAVE lists the saves the game set aside and puts the one you pick back (the one in its place is kept).
- Settings: backup beepers on or off and their volume.
- Maps page: the machines you added follow a map that an update changed (the launcher's copy of the map is written again after every update).
- UPDATE and SET UP MODS take away the mods the new release no longer has (Mixer goes in this one). Your own mods, mods from other packs and the machines you added on the Maps page stay.

## 1.3.7
- Forward Station: DESPAWN and RESPAWN reach machines that mods or the Maps page add, and a machine you put away comes back as its own model with SPAWN, also after a reload (the last one put away first).
- Reverse beepers on dozers, loaders and haulers; F5 (pad: Y + Back) mutes them.
- Your saves are backed up before SET UP MODS and before the launcher first starts the game (in saves_backups next to them).
- Problems page: if the game refused a save because its map had changed, it says where the save is and how to get it back.

## 1.3.6
- Library: ticking a single mod works again (the click went to the row).
- A Help page: how to get machines into the game, playing with friends, what PROTECTED means, the staging branch, where to ask.
- Problems page: COPY REPORT puts a short report on the clipboard (no user name or Steam id) to paste in Discord.
- Maps page: PLAY THIS MAP starts the game straight on that map (it continues your save there if you have one).
- Maps page: a mod excavator added to Flower Hill (or a map made from it) now stands as itself, not as the game's own.

## 1.3.5
- The Library's LOCKED tag now reads PROTECTED: the mods are encrypted so they can't be re-uploaded, and they work normally.

## 1.3.4
- Maps page: your own maps (made in the editor, or from the Workshop) are listed as "custom".

## 1.3.3
- Maps page: the Cat 637K, Kenworth T800, Peterbilt 379 and Liebherr TA230 can be added again.

## 1.3.2
- Knows the Steam staging build 27184849.

## 1.3.1
- The launcher updates itself and the mods from GitHub (only when you press UPDATE).
- A plain message when the game is on Steam's staging or a beta branch.
- Maps page: added machines stand near where you start, with their own model and paint.
