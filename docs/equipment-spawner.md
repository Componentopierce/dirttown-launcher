# Equipment Spawner Studio | MP Test 2

This optional Windows build pairs the in-game spawner with **Dirt Town 27366926** and the **1.5.48** public installation. The ZIP adds a matching launcher, loader, Tools plugin and seven protected containers. It includes no game executable, base packs, player settings, saves or Workshop map.

## Before you join

Use **MP Test 2 on the host and every guest**. The earlier GitHub Studio Beta 1 uses a different Tools plugin. Do not mix the two in a lobby. The bundled palette tables are part of the plugin. Older clients cannot display the new palette references. Existing literal recipes are still readable. The revised installer also accepts an exact Studio Beta 1 copy. It checks the installed assets and only updates the Tools plugin and its installed-file record in that case. Keep the new launcher together with its kit.

## Set up the lobby

1. Use the multiplayer test ZIP on each PC. Keep the original game build, parent packs, load order and optional mod settings identical. Have the host allow guest deliveries.
2. Check each installation with **setup-verify** before loading the test world. Use a factory machine as a control and order the same model with a skin and three cab objects.
3. Check the cab from nearby. Accessories are small and move locally. Different swing angles are expected. Match each piece by its shape, color and attachment point.
4. On the guest, order a second color and ask the host to inspect it. Save the test world and check the persistent machines again after a cold join. Guest-owned temporary deliveries may despawn when their owner leaves.

## Install on a test copy

1. Start with an existing Beta 1 test copy or a separate, working 1.5.48 installation on build 27366926. Use backed-up test saves. A separate game folder may still use the same Steam profile and cloud saves.
2. Enable **dt_tools**, **machine_pbr**, **d8t** and **dozer_d8t_live_screen**. Load the live screen after the base D8T. This supplies the mesh the paint masks fit. Keep the original parent equipment enabled for all other machines you plan to customize.
3. Close the game. Extract the whole ZIP to a short folder outside the game. Keep the files together. In that folder, open PowerShell 7 and set the game path to your test copy.

~~~powershell
$game = 'D:\Games\Dirt Town Test'
.\Install-Spawner.ps1 -Game $game
.\DirtTownLauncher.exe play --game $game
~~~

For a fresh installation the installer checks the downloaded files, backs up the loader, Tools DLL, installed-file record and load order, then adds five D8T editions, surface materials and customization data. It refuses to overwrite an earlier custom collection. Use the included launcher every time you play this copy. Automatic setup and updater checks are paused in this test build. Running the stable repair tool against this copy can replace the test files.

To verify your copy after changing any mods, close it and run the following command from the extracted folder.

~~~powershell
.\DirtTownLauncher.exe setup-verify --game $game
~~~

## Try a machine

Open **Equipment Spawner → Cat D8T → Customize Machine** in a site. Choose a body and skin, adjust paint and wear, then use **Interior** and **Charms** to place up to three cab objects. Check clearance in first person. **Save Preset** stores a recipe locally. **Apply** sets up the next order. **Pick Spot** lets you place it. Existing deliveries keep their own finishes.

**Pin to menu** stores the current look for your title scene. **Esc → Weather & Time → Night mode** sets the local view to 10 PM. Menu lighting is separate. The D8T has no visible white work beam in the tested site. Night mode does not add headlamps.

Wraps and paint regions depend on the parent mesh. The protected-file audit rendered 35 fitted wrap choices and checked paint on 89 model identifiers, including body variants. The stock crawler requires separate local source files. The 6090 FS, AP655F, Huey and mixer lacked compatible sources in this check.

## Appearance codes

The order carries a short appearance code. Each client builds its own mesh using installed files. Everyone needs matching game and parent mod versions, load order, site physics options and any community accessories. Menu pins and cab motion stay local. The same hanging object may swing differently on different PCs.

MP Test 2 uses a shared palette table. In the previous build, 28 of the 35 fitted wrap choices exceeded the 60-character station limit even with no accessories. All 35 fit in the revised format with the three accessories chosen for each test. Some combinations of manual paint changes and detailed accessory positions can still exceed the limit. If you receive a length warning, try the preset colors and default mounts before ordering again.

## What passed

Three copies of Dirt Town ran on one Windows PC using the project's local multiplayer test transport. The host and both guests ran the Tools plugin included here. The second guest joined after delivery. All three recorded the same ten machine slots and names, including a factory D8T. Each client independently generated the same seven custom mesh files, verified by SHA-256.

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

## Return to stable

Exit the test copy and open the original game folder with the stable launcher. Keep the test copy and any worlds containing custom setups together. Opening those worlds without their required setups can leave machines unavailable. The original files saved under **Spawner backups** belong to the test copy. That folder does not contain backups of your worlds.
