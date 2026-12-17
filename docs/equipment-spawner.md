# Equipment Spawner for Launcher 1.5.69

## Forward Station delivery

Open **Delivery Settings** at the Forward Station. For long tool lists, point at the work order and use the mouse wheel, or drag the orange scrollbar. The numbers above the list show the visible range and total. Choose a tool and use **Spawn** or **Respawn** below the list.

## Smooth Stride

Equipment Spawner setup adds **Smooth Stride** on Steam build 27366926. Full forward speed increases about 3%. The character blends sooner between gaits and settles sooner after landing. On flat dirt the extra speed added about 8 cm of stopping distance.

Disable Smooth Stride in Mods for the previous movement. Setup respects disabled profiles and detects loose avatar.toml overrides. Use only one avatar profile at a time, including custom packs. Match movement settings on all computers in a multiplayer session.

## Loose Soil

On Steam build 27366926, Equipment Spawner setup adds **Loose Soil** for players with Tools enabled. Loose dirt can settle sooner once it stops moving. The original solver, blade dimensions and material yield are unchanged. Piles can form differently, including around other machines.

To keep the original soil behavior, switch **Loose Soil** off in Mods before starting the game. The CPU changes to blade processing and XL rock checks remain active. Setup respects that choice and skips the new profile if **Site Performance**, the earlier Valley trial, or a detected grain override is active. Choose just one soil profile. For a custom pack that supplies its own soil settings, turn Loose Soil off.

Use matching versions, mod order and soil settings on every PC in a multiplayer session. Back up important worlds before playing. Switching the profile off does not undo terrain edits already saved. The update leaves graphics and frame generation settings alone.

## Clearing trees with the Dozer XL

On Steam build 27366926, drive forward with the blade close to the ground. The XL uses the ground beside the tracks to follow the slope and damp sudden movement. Steering becomes gentler at speed. Use a lower gear for tight turns or precise grading.

The blade loosens trees at the roots and pushes fallen timber outward. The tracks can crush sections of long logs. Short pieces remain on the ground. In multiplayer, the driver controls the machine and the host handles wood breaks. Use matching versions on all PCs.

## Chainsaw

On Steam build 27366926, press **9** on foot to equip or stow the saw. Face a tree within 0.5 m of the bark. The motor changes pitch and wood chips fly while you cut. Turn away or step back to cancel. No mouse click is needed.

Once a tree falls and stops moving, stop beside it and let the saw lower automatically. Stand clear of the ends and move at least 0.55 m along the log for another cut. The saw skips pieces shorter than 1.4 m. Tree changes persist when you save. Back up your save and use matching versions and mod order on every PC.

## Title screen

On Steam build 27366926, Dirt Town chooses the equipment and renders its original field scene. Browse local and Workshop sites in the paper Site Register without changing the background. Click the animated title to replay it. The operator panel, **MODS** and normal controls stay available. Press **F10** to toggle menu FPS and time to the first menu frame.

The game checks local data in the background. If you choose Host while the check runs, the preparation card shows elapsed time. Choose **Cancel** to return to the menu. The check continues so you can try again later.

No menu flag is needed. Equipment Spawner is available once you enter a site.

## Update

1. Close Dirt Town. Open the regular Windows launcher and let it update. If you used a standalone Studio beta launcher or turned off automatic updates, [download the current launcher](https://github.com/Componentopierce/dirttown-launcher/releases/latest/download/DirtTownLauncher.exe) and run it in place of your older launcher.
2. Select the game on Steam build 27366926. Leave the launcher open until setup finishes. If automatic setup is off, use **Set Up Mods**. A first installation also needs the regular base and Tools packs.
3. Open Equipment Spawner in a site. Choose a supported machine and select **Customize Machine**. No separate ZIP or PowerShell command is needed.

The launcher downloads about 57 MiB of updated Spawner Tools. A first install also needs about 134 MiB of Studio artwork and setup files. The launcher verifies both archives and the installed files. If you already have the artwork, only the new Tools package is needed. Local presets and worlds stay in place. Backups of files replaced by the spawner installer are under **Spawner backups** in the game folder.

For the D8T editions, enable **dt_tools**, **machine_pbr**, **d8t** and **dozer_d8t_live_screen**, with the live screen after the base D8T. Keep the six supplied dtv packages enabled and load the D8T finish after machine_pbr. If setup reports a conflicting custom file, back it up and move it out of the way before retrying. Keep the original parent models installed for every custom machine.

## Workshop startup

On Steam build 27366926, the first launch after installation reads each Workshop map. Subsequent launches reuse successful dependency lists for identical documents. If a map changes or its record is damaged, the game reads that document again. Workshop update and save protections still apply. Records are local to the Windows account and game build. To disable persistent caching, close the game and create an empty `dt_disable_workshop_cache.txt` beside `dirttown.exe`. Remove it to reenable caching.

Press **F10** on the title screen to check menu timing. The background data check can continue after the menu appears.

## AP655F paving in 1.5.54

On unstaked roads the paver checks both sides of the lane for a consistent grade. A bounded hole can receive extra fill. For a deep dip, raise the screed, back up past the dip, lower it and pave forward again. With enough surrounding pavement to establish the grade, the paver raises the gravel base and keeps the existing asphalt thickness. At a drop-off or where the sides disagree, it keeps the normal fill limit.

On Steam build 27366926, setup adds **ap655f_finish** when the supported Easy Mode pack, Tools and CAT AP655F are enabled. This changes the appearance of asphalt across the site. Keep it after Easy Mode in the load order. Setup preserves a custom finish or an explicit opt-out. Use identical enabled mods and load order on all PCs. Existing terrain changes only when you pave it.

## Cab accessory fix

Version 1.5.53 corrected the paint data for added cab parts. Affected Dozer XL appearances rebuild from their saved choices when loaded. Leave your saves and presets in place. For an offline upgrade from a complete 1.5.55 install, put **Equipment-Spawner-Tools-1.5.69.zip** beside the new **DirtTownLauncher.exe** and run **Set Up Mods**. Keep the ZIP intact.

## Holding grade over bumps

With **Hold grade** active, the XL and other machines using the shared dozer blade controls compensate as the tracks rise and fall. If the nose drops quickly, Auto can raise the blade faster to catch it. **Tilt lock** adds roll correction. Keep tilt unlocked for manual control of the blade angle across the slope.

The selected grade and offset stay in effect. Manual lift and float still release hold. Look for **Held** on the display to confirm Auto is engaged. A sharp drop can still put the cutting edge below grade. Slow down for a finish pass on very uneven ground.

## Dozer XL Six Speed

Launcher 1.5.69 includes **Boneyard XL** in Equipment Spawner setup. With the official **Dozer XL**, **Dozer XL | Six Speed** and **Equipment Spawner Tools** enabled, run **Set Up Mods** and open **Machines → Crawler Dozer → Boneyard XL**. The launcher builds the machine locally. Version 1.1 bakes wear directly into the mesh and adds a matching Customize Machine preview. No ReShade or extra texture pack is required. Setup preserves manually edited XL files. Each player needs matching versions and mod order. Disabling Boneyard XL leaves the original XL available.

### Crushing rocks with either XL

Drive forward into a rock with the blade or tracks. When backing up, only the tracks crush rocks. Rocks up to 0.30 cubic metres become loose material. Larger rocks split into chunks, so keep pushing to break them down further. Parked machines leave rocks alone. The host handles impacts for guest drivers. Changes to rocks and loose material persist when you save the world.

With the official Dozer XL enabled, the launcher installs **Dozer XL | Six Speed** after it. In a site, choose **Equipment Spawner → Dozers → Dozer XL**. The same machine ID keeps existing liveries, cab items and saved XL machines on the same tune. There is no second XL card.

Use range 1 for steady pushing, 2 for faster passes and 4–6 for travel. The six travel targets are 5.8, 10.9, 15.8, 20.2, 24.5 and 28.8 km/h. Full blade travel is restored from −16° to +25°. Full down cuts below grade. Use a shallower setting or grade hold for level pushes.

Clean Grade (Six Speed 1.0.2) reduces compaction, spreads the load over more track contact area and smooths acceleration and braking. New XLs start with the blade at +2°. Setup upgrades the official 1.5.50 and 1.5.51 tunes automatically, preserves local edits and respects disabled mods.

Match both mods and their load order on every PC. Disable **Dozer XL | Six Speed** in the launcher to go back to the original handling. If you disabled Dozer XL before updating, enable it and run **Set Up Mods**. A matching standalone Six Speed installation is reused.

## Set up the lobby

1. Use 1.5.56 on every PC. Match the game build, original equipment, enabled mods, load order and optional physics settings. Have the host allow guest deliveries.
2. Deliver a factory machine and a customized version with three cab items. Have another player join and compare both from the driver view.
3. Have the guest order another color. Save the world, restart, reconnect and inspect the host's deliveries. Temporary guest orders can disappear when the owner leaves.

## Choose a preset

Open **Equipment Spawner → Machines → Crawler Dozer** and pick an installed D8T edition. Use **Customize Machine → Presets** to browse matching looks. Select a thumbnail to change the preview, drag to turn the machine and scroll over the preview to zoom. Choose **Cab** or **Charms** for supported interiors and mounts. **Saved** holds your fleet library. **Apply** changes the next order. **Pick Spot** lets you place it. Existing deliveries keep their finishes.

## Import a preset

Copy a skin TSV or a file from **Saved → Export fleet** into the game's `dt_custom/skins` folder. Choose **Reload presets** on the matching machine. A folder containing `skins.tsv` works too. Give new presets distinct display names. A preset uses the installed machine. To add a model, install its complete mod package and restart.

The 6090 FS and AP655F may prompt you to **Build Skin**. Restart the game and keep the generated item installed for saves. Use matching packages on all multiplayer PCs.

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
