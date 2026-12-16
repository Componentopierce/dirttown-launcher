# Equipment Spawner for Launcher 1.5.56

## Studio Flight

On Steam build 27366926, select a site and leave the selection in place for a moment. The menu flies through the selected terrain, including downloaded Workshop sites. The list comes from your installation. Press **F10** to show menu FPS, time to first menu frame and time to first flight. Press it again to hide the display.

To use the standard start screen, close the game and create an empty `dt_disable_tour.txt` beside `dirttown.exe`. Remove that file and restart to restore Studio Flight. Neither mode brings back the old equipment showcase. Open Equipment Spawner after entering a site to customize or deliver a machine.

Hosting uses the game's normal data check. It starts while Studio Flight runs. Choosing Host before it finishes opens a preparation card with an elapsed timer. Select **Cancel** to return to the menu. The check can take tens of seconds on a large installation.

## Update

1. Close Dirt Town. Open the regular Windows launcher and let it update. If you used a standalone Studio beta launcher or turned off automatic updates, [download the current launcher](https://github.com/Componentopierce/dirttown-launcher/releases/latest/download/DirtTownLauncher.exe) and run it in place of your older launcher.
2. Select the game on Steam build 27366926. Leave the launcher open until setup finishes. If automatic setup is off, use **Set Up Mods**. A first installation also needs the regular base and Tools packs.
3. Open Equipment Spawner in a site. Choose a supported machine and select **Customize Machine**. No separate ZIP or PowerShell command is needed.

The launcher downloads about 57 MiB of updated Spawner Tools. A first install also needs about 134 MiB of Studio artwork and setup files. The launcher verifies both archives and the installed files. If you already have the artwork, only the new Tools package is needed. Local presets and worlds stay in place. Backups of files replaced by the spawner installer are under **Spawner backups** in the game folder.

For the D8T editions, enable **dt_tools**, **machine_pbr**, **d8t** and **dozer_d8t_live_screen**, with the live screen after the base D8T. Keep the six supplied dtv packages enabled and load the D8T finish after machine_pbr. If setup reports a conflicting custom file, back it up and move it out of the way before retrying. Keep the original parent models installed for every custom machine.

## Startup and preview timing

On Steam build 27366926, the first launch after installation reads each Workshop map. Subsequent launches reuse successful dependency lists for identical documents. If a map changes or its record is damaged, the game reads that document again. Workshop update and save protections still apply. Records are local to the Windows account and game build. To disable persistent caching, close the game and create an empty `dt_disable_workshop_cache.txt` beside `dirttown.exe`. Remove it to reenable caching.

**Surveying Site** means the game is building a live preview. The menu prepares neighboring local and Workshop map data in the background. When memory permits, the menu holds the last view of up to six recent sites for this session. Selecting one of those sites shows its saved frame as the game rebuilds the scene. The moving camera resumes when it is ready. Large maps and first visits can take several seconds. This does not change terrain detail or the time needed to prepare a multiplayer host.

## AP655F paving in 1.5.54

On unstaked roads the paver checks both sides of the lane for a consistent grade. A bounded hole can receive extra fill. For a deep dip, raise the screed, back up past the dip, lower it and pave forward again. With enough surrounding pavement to establish the grade, the paver raises the gravel base and keeps the existing asphalt thickness. At a drop-off or where the sides disagree, it keeps the normal fill limit.

On Steam build 27366926, setup adds **ap655f_finish** when the supported Easy Mode pack, Tools and CAT AP655F are enabled. This changes the appearance of asphalt across the site. Keep it after Easy Mode in the load order. Setup preserves a custom finish or an explicit opt-out. Use identical enabled mods and load order on all PCs. Existing terrain changes only when you pave it.

## Cab accessory fix

Version 1.5.53 corrected the paint data for added cab parts. Affected Dozer XL appearances rebuild from their saved choices when loaded. Leave your saves and presets in place. For an offline upgrade from a complete 1.5.55 install, put **Equipment-Spawner-Tools-1.5.56.zip** beside the new **DirtTownLauncher.exe** and run **Set Up Mods**. Keep the ZIP intact.

## Dozer XL Six Speed

With the official Dozer XL enabled, the launcher installs **Dozer XL | Six Speed** after it. In a site, choose **Equipment Spawner → Dozers → Dozer XL**. The same machine ID keeps existing liveries, cab items and saved XL machines on the same tune. There is no second XL card.

Use range 1 for steady pushing, 2 for faster passes and 4–6 for travel. The six travel targets are 5.8, 10.9, 15.8, 20.2, 24.5 and 28.8 km/h. Full blade travel is restored from −16° to +25°. Full down cuts below grade. Use a shallower setting or grade hold for level pushes.

Clean Grade (Six Speed 1.0.2) reduces compaction, spreads the load over more track contact area and smooths acceleration and braking. New XLs start with the blade at +2°. Setup upgrades the official 1.5.50 and 1.5.51 tunes automatically, preserves local edits and respects disabled mods.

Match both mods and their load order on every PC. Disable **Dozer XL | Six Speed** in the launcher to go back to the original handling. If you disabled Dozer XL before updating, enable it and run **Set Up Mods**. A matching standalone Six Speed installation is reused.

## Set up the lobby

1. Use 1.5.56 on every PC. Match the game build, original equipment, enabled mods, load order and optional physics settings. Have the host allow guest deliveries.
2. Deliver a factory machine and a customized version with three cab items. Have another player join and compare both from the driver view.
3. Have the guest order another color. Save the world, restart, reconnect and inspect the host's deliveries. Temporary guest orders can disappear when the owner leaves.

## Try a machine

Open **Equipment Spawner → Cat D8T → Customize Machine** in a site. Choose a body and skin, adjust paint and wear, then use **Interior** and **Charms** to place up to three cab objects. Check clearance in first person. **Save Preset** stores a recipe locally. **Apply** sets up the next order. **Pick Spot** lets you place it. Existing deliveries keep their own finishes.

**Pin to menu** stores the current look for your title scene. **Esc → Weather & Time → Night mode** sets the local view to 10 PM. Menu lighting is separate. The D8T has no visible white work beam in the tested site. Night mode does not add headlamps.

Wraps and paint regions depend on the parent mesh. The protected-file audit rendered 35 fitted wrap choices and checked paint on 89 model identifiers, including body variants. The stock crawler requires separate local source files. The 6090 FS, AP655F, Huey and mixer lacked compatible sources in this check.

## Appearance codes

The order carries a short appearance code. Each client builds its own mesh using installed files. Everyone needs matching game and parent mod versions, load order, site physics options and any community accessories. Menu pins and cab motion stay local. The same hanging object may swing differently on different PCs.

The launcher uses a shared palette table. In the previous build, 28 of the 35 fitted wrap choices exceeded the 60-character station limit even with no accessories. All 35 fit in the revised format with the three accessories chosen for each test. Some combinations of manual paint changes and detailed accessory positions can still exceed the limit. If you receive a length warning, try the preset colors and default mounts before ordering again.

## What passed

Three copies of Dirt Town ran on one Windows PC using the project's local multiplayer test transport. The host and both guests ran the Tools plugin included with 1.5.49. The second guest joined after delivery. All three recorded the same ten machine slots and names, including a factory D8T. Each client independently generated the same seven custom mesh files, verified by SHA-256.

| Parent | Appearance | Cab objects in the test |
| --- | --- | --- |
| Cat D8T | Black #3 | Mini D8T, coffee, fuzzy dice |
| Cat D8T | Custom blue | Mini D8T, coffee, shop keys |
| Volvo L90 | Gulf No. 6 | Hardhat Hank, fuzzy dice, shop keys |
| Chevrolet K10 | Martini Racing | Fuzzy dice, crew helmet, tool chest |
| Kenworth T800 | Sundown | Mini D8T, coffee, fuzzy dice |
| Komatsu 830E | Iron Peak | Quarry truck, Bandit, Blue collar |
| Kobelco SK480 | Overdrive | Coffee, fuzzy dice, crew helmet |

An instrumented game test also checked guest orders, duplicate deliveries, cab motion and a restart. A separate three-process test checked 718 paint and wrap entries with and without three cab objects. All 35 fitted wraps produced matching mesh fingerprints across the three processes. Those checks covered 20 accessory types across the set.

**Internet Steam matchmaking and separate PCs are still unverified.** Use a backed-up test world until your group has checked the same machines on its own connections.
