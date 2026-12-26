<p align="center"><img src="launcher/icons/launcher_256.png" width="96" alt="DT"></p>
<h1 align="center">Dirt Town Launcher</h1>
<p align="center">Install mods, pick your machines and build roads with friends in Dirt Town on Steam.</p>
<p align="center">
  <strong><a href="https://github.com/Componentopierce/dirttown-launcher/releases/latest/download/DirtTownLauncher.exe">Download for Windows</a></strong> ·
  <a href="https://github.com/Componentopierce/dirttown-launcher/releases/latest">Release notes</a> ·
  <strong><a href="https://discord.gg/5VGJ7zu8WS">Join the Dirt Town Discord</a></strong>
</p>

> **New in 1.5.87** · The normal and the bigger wheeled crusher in one game, each with its own card in the spawner. Rain, snow and temperature buttons work again.

> **New in 1.5.86** · A new look for more than 100 machines, inside and outside, an adjustable seat, tools that work again, and a tidier spawner and launcher. [Keys](docs/CONTROLS.md)

> **New in 1.5.84** · A walking mech, a rocket truck, a monster truck, an off-road wagon and a laser blaster, stronger machines, and a simpler launcher. [Keys](docs/CONTROLS.md#mech-and-special-trucks)

> **New in 1.5.56** · Dirt Town's original field scene is back behind the animated title and Site Register. Unchanged Workshop maps load faster on repeat launches. [Menu and installation guide](docs/equipment-spawner.md#title-screen)

> **New in 1.5.54** · AP655F paving improvements for slopes, holes and curves. Update every PC before joining a multiplayer site. [Setup and multiplayer guide](docs/equipment-spawner.md)

> **Fixed in 1.5.53** · Customized Dozer XL models with cab accessories display correctly on Steam build 27366926. [Setup and multiplayer guide](docs/equipment-spawner.md)

![The Cat AP655F laying a strip of asphalt on Kingfisher Reach](docs/gameplay/kingfisher-paver.jpg)

*Kingfisher Reach with the optional Cat AP655F paver mod.* [See the spawner and overlays](#in-game-gallery)

## Installing and updating

1. Download [DirtTownLauncher.exe](https://github.com/Componentopierce/dirttown-launcher/releases/latest/download/DirtTownLauncher.exe) into its own folder. If you already have the launcher, close Dirt Town and choose **Update**.
2. Start `DirtTownLauncher.exe`.
   - It finds the game through Steam. If it doesn't, press **Choose a folder...** and pick the one that holds `dirttown.exe`.
   - Close the game, then press the yellow button. The first time takes a few minutes.
   - Press **Play**. Starting the game from Steam works too.
3. Windows or your antivirus may warn you about the launcher or `version.dll`, because they aren't signed.

To play together, everyone needs the same mods. One of you presses **Host** in the game and the others **Join**.

### What it changes

It adds one file, `version.dll`, next to the game, plus a `mods` folder. It never changes `dirttown.exe` or
`data.pack`. To go back to the plain game, open **More > Settings > Loader** and press **Remove**, or in Steam run **Properties >
Installed Files > Verify integrity of game files**.

After a Steam update, the mods switch themselves off and the game runs without them until a new release comes out.

**Which build do I have?** **More > Installation** shows your Steam build. The full collection works on
27535554, 27366926, 27345207, 27290801, 27140130, 27184849 and 27212622. Build 27236198 uses its own smaller pack. If you switched to staging
with mods already installed, turn off any mods the launcher lists as incompatible, then press **Set up mods**.
For multiplayer, use matching Steam builds, launcher tools and mod order. On builds 27345207, 27366926 and 27535554, joining a host downloads native game mods for that session. Update the launcher on each computer to get the compatible tools.

## In-game gallery

### Pick a machine

Open **Spawner** to search stock and modded equipment together. Select a machine, choose a setup and use **Bring to me** or **Pick spot** to place it. The setups you see depend on your installed packs.

| Kubota KX080-4 | Cat D8T |
| --- | --- |
| [![Excavator setup picker with a tilt bucket, drill and hammer](docs/gameplay/spawner-kubota.jpg)](docs/gameplay/spawner-kubota.jpg) | [![D8T setup picker with Heavy Weathering selected](docs/gameplay/spawner-d8t.jpg)](docs/gameplay/spawner-d8t.jpg) |
| Change attachments before delivery. | Choose a finish and preview the machine. |

### From the spawner to the job site

| Five D8T finishes | Heavy Weathering in use |
| --- | --- |
| ![Five dozers parked side by side, from Factory Yellow to Boneyard Edition](docs/gameplay/d8t-lineup.jpg) | ![Close view of the weathered D8T cutting into the soil](docs/gameplay/d8t-weathering.jpg) |

### In-game overlays

| Weather & Time | Smooth Grading |
| --- | --- |
| [![Weather controls with rain off and time held at noon](docs/gameplay/weather-time.jpg)](docs/gameplay/weather-time.jpg) | [![C.A.E.G. Smooth Grading settings with strength at 25 percent](docs/gameplay/smooth-grading.jpg)](docs/gameplay/smooth-grading.jpg) |
| The host controls weather. Changing the hour only affects your view. | Adjust smoothing strength or snap to grade with the grading mod. |

### World Radio

Walking near a radio or carrying it leaves the mouse wheel free for gameplay. Tune with `[` and `]`.
To disable the radio on this PC, open **More > Settings**, switch off **Radio in the game** and restart Dirt Town.

Drag the globe and scroll to zoom in on a cluster of stations. Press **S** to search, **F** to save a favourite and **L** to find it again.

![World Radio showing station clusters across North America and the live player](docs/gameplay/world-radio.jpg)

## What's in the launcher

Three places: **Play**, **Mods** and **More**. [The launcher guide](docs/CREW.md) covers shared setups and Discord help.

![The Play page](docs/start_page.png)

- **More > Request a mod** opens the mod wishlist. Suggest a new mod, upgrade or other idea.
- **More > Report a bug** prepares a separate message for the bug channel. Select **Copy & open Discord**, paste with Ctrl+V, review and send.
- **More > Play with friends** lets friends compare saved mod lists and load order. Loading a file shows a preview before you apply it.

- **Mods** shows every mod with its picture and a switch. A mod's machine turns in a 3D viewer
  (drag to turn, wheel to zoom), read straight from the mod.
- **More > Maps** lets you put any machine on any map. Pick a machine, pick a map, press **Add to map**. The launcher keeps it in
  its own mod (`mods\my_spawns`), so no other mod's files change.
- **More > Controls** lists the keyboard and controller keys for every kind of machine, the mods' own keys included.
- **In the game:** a **MODS** button on the start screen opens the same mod manager, in the same look.
- **Optional trainer:** [Dirt Town Trainer](https://github.com/veilednet/DirtTownTrainer) by veilednet (MIT), a cheat
  menu that Home opens, comes with the mods but is switched off. Switch **Dirt Town Trainer** on in Mods to use it. It's
  for single player: it changes game data, so friends who join you need it on too.

<details>
<summary>More pictures: mods, maps and controls</summary>

![The mods with the 3D viewer](docs/library.png)

![Machines on any map](docs/maps.png)

![The controls](docs/controls.png)

![The mod manager in the game](docs/ingame_manager.png)

</details>

## Adding your own mods

Open **More > Game folder and own mods**.

- **Mod folder...**: a folder that holds a `mod.toml`.
- **Mod .zip...**: a zip you downloaded. The launcher finds the mod inside it.
- **Mod pack...**: a pack a friend made. You see what's in it and choose whether to install it.
- You can also drag a folder or zip onto the window.

Added mods are switched on. Switch them off or change their order in **Mods**.

**See every map, feature and machine in the pack: [the mods gallery](docs/MODS.md).**


The launcher borrows the game's own look: its fonts (Roboto, Courier Prime) and logo are read from your copy of the
game when the launcher starts. The launcher doesn't include any of the game's files.

Only add mods from people you trust. A mod can carry code that runs inside your game.

Want to make one? See [MODDING.md](MODDING.md).

## How it's made

Reverse engineered and built with Claude Code, all headless, with my decompiler [redec](https://github.com/Componentopierce/redec) and test runs in hidden copies of the game. Notes: [docs/PIPELINE.md](docs/PIPELINE.md).

## Building from source

You need Rust (stable, MSVC toolchain) on Windows.

```powershell
.\scripts\build.ps1
```

This builds the sideloader (`loader/`, which also reads `breaker/src`) and then the launcher (`launcher/`), which
carries that `version.dll` inside it. The output goes to `dist/`.

| Folder | What it is |
|---|---|
| `launcher/` | The window and command line: finds the game, installs the sideloader, manages mods and packs. |
| `loader/` | `version.dll`, the sideloader. It loads the mods into memory as the game starts. |
| `breaker/src/` | Two files from the plug-in that the sideloader's build reads (the hydraulic hammer and scraper). |

The launcher also has a command line. Run `DirtTownLauncher.exe status`, `setup`, `add-own <folder or zip>`,
`list`, `enable <id>`, `disable <id>`, `import <pack>` or `export <pack>`, each with `--game <folder>` if needed.

## Mod packs are not in this repository

Release packs (`.dtpack`) are attached to releases, not committed. Some mods in them use other people's models, so
they're shared with friends only.

## Licence, and locked packs

The code here is open source under the MIT licence (see `LICENSE`). The mods are not: the packs and everything in
them are all rights reserved. Play them through the launcher, but don't extract them or re-upload them to the Steam
Workshop or anywhere else.

Official packs are locked: each mod's files are encrypted in one `mod.dtenc` container and only the official launcher
can open them. The key isn't in this repository. A launcher you build from this source runs the game and plain mods,
and tells you that a locked pack needs the official launcher.

## Support

[Join the Dirt Town crew in Paedros community](https://discord.gg/5VGJ7zu8WS) to find a multiplayer crew in **#dt-general**, check **#dt-updates** or suggest a mod in **#dt-work-orders**. Open **Channels & Roles → Customize** to opt into beta testing or mod announcements.

If you like these mods, you can [buy me a coffee on Ko-fi](https://ko-fi.com/mrniceguy412).
