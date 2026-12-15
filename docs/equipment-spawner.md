# Equipment Spawner Studio • Beta 1

This optional Windows build pairs the in-game spawner with **Dirt Town 27366926** and the **1.5.48** public installation. The ZIP adds a matching launcher, loader, Tools plugin and seven protected containers. It includes no game executable, base packs, player settings, saves or Workshop map.

## Install on a test copy

1. Start with a separate, working 1.5.48 installation on build 27366926. Use backed-up test saves. A separate game folder may still use the same Steam profile and cloud saves.
2. Enable **dt_tools**, **machine_pbr**, **d8t** and **dozer_d8t_live_screen**. Load the live screen after the base D8T. This supplies the mesh the paint masks fit. Keep the original parent equipment enabled for all other machines you plan to customize.
3. Close the game. Extract the whole ZIP to a short folder outside the game. Keep the files together. In that folder, open PowerShell and set the game path to your test copy.

~~~powershell
$game = 'D:\Games\Dirt Town Test'
.\Install-Spawner.ps1 -Game $game
.\DirtTownLauncher.exe play --game $game
~~~

The installer checks the downloaded files, backs up the loader, Tools DLL, installed-file record and load order, then adds five D8T editions, surface materials and customization data. It refuses to overwrite an earlier custom collection. Use the included launcher every time you play this copy. Automatic setup and updater checks are paused in the beta. Running the stable repair tool against this copy can replace the beta files.

To verify your copy after changing any mods, close it and run the following command from the extracted folder.

~~~powershell
.\DirtTownLauncher.exe setup-verify --game $game
~~~

## Try a machine

Open **Equipment Spawner → Cat D8T → Customize Machine** in a site. Choose a body and skin, adjust paint and wear, then use **Interior** and **Charms** to place up to three cab objects. Check clearance in first person. **Save Preset** stores a recipe locally. **Apply** sets up the next order. **Pick Spot** lets you place it. Existing deliveries keep their own finishes.

**Pin to menu** stores the current look for your title scene. **Esc → Weather & Time → Night mode** sets the local view to 10 PM. Menu lighting is separate. The D8T has no visible white work beam in the tested site. Night mode does not add headlamps.

Wraps and paint regions depend on the parent mesh. The protected-file audit rendered 35 fitted wrap choices and checked paint on 89 model identifiers, including body variants. The stock crawler requires separate local source files. The 6090 FS, AP655F, Huey and mixer lacked compatible sources in this check.

## Multiplayer testing

Use this exact kit on the host and every guest. Match the game build, enabled mods, parent revisions, load order, site physics options and any community accessories. The order carries a short appearance code. It does not transfer model files. If a complex recipe exceeds the in-game label limit, simplify it before delivery. Cab motion and menu pins are local.

Two test processes exchanged orders over localhost and independently built identical meshes for two D8T looks, including a #3 with three cab items. The test also covered a numbered duplicate and a factory order. It exercised the spawner code outside a game session. **Steam invitations, late joining and save reloads in this beta remain unverified.** Avoid mixed-version lobbies and keep this beta away from your main world.

For a first session, deliver one factory D8T and one custom D8T before a guest joins. Have the guest order a different color and a second factory machine. Compare both views, then save a test world, reconnect and check the host's machines again.

## Return to stable

Exit the beta and open the original game folder with the stable launcher. Keep the beta copy and any worlds containing custom setups together. Opening those worlds without their required setups can leave machines unavailable. The original files saved under **Spawner backups** belong to the test copy. That folder does not contain backups of your worlds.
