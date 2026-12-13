# Dirt Town Launcher

A small launcher that puts mods into **Dirt Town** (Steam) for you. You need the game and this launcher. Nothing else.

![The launcher, then the game starting with the mods](docs/launcher.gif)

## For players: set up in three clicks

1. Download the ZIP for your Steam branch from the [latest release](https://github.com/Componentopierce/dirttown-launcher/releases/latest).
   Use `DirtTown-Mods-1.5.0.zip` on public, or `DirtTown-Mods-Staging-27236198-1.5.0.zip` on staging build 27236198.
   Extract it and keep the included `.dtpack` beside `DirtTownLauncher.exe`.
2. Start `DirtTownLauncher.exe`.
   - **Step 1:** click your game, **Dirt Town** or **Dirt Town Demo**. The launcher finds them through Steam.
     If yours isn't listed, use **Somewhere else ...** and pick the folder that holds `dirttown.exe`.
   - **Step 2:** close the game, then press **SET UP MODS**. This takes a few minutes the first time.
   - When it says "All set", press **PLAY**. Starting the game from Steam works too.
3. Windows or your antivirus may warn you about the launcher or `version.dll`, because they aren't signed.

To play together, everyone needs the same mods. One of you presses **HOST** in the game and the others **Join**.

### What it changes

It adds one file, `version.dll`, next to the game, plus a `mods` folder. It never changes `dirttown.exe` or
`data.pack`. To go back to the plain game, open **Settings** and press **Remove**, or in Steam run **Properties >
Installed Files > Verify integrity of game files**.

After a Steam update, the mods switch themselves off and the game runs without them until a new release comes out.

**Which build do I have?** The Problems page shows your Steam build. The full collection works on
27345207 (the public build since 2026-12-13), 27290801, 27140130, 27184849 and 27212622. Build 27236198 uses its own smaller pack. If you switched to staging
with mods already installed, turn off any mods the launcher lists as incompatible, then press **Set Up Mods**.
For multiplayer, use matching Steam builds, launcher tools and mod order. On build 27345207, joining a host downloads native game mods for that session. Update the launcher on each computer to get the compatible tools.

## What's in the launcher

- **Library:** every mod in load order, switched on and off with a tick. A mod's machine turns in a 3D viewer
  (drag to turn, wheel to zoom), read straight from the mod.
- **Maps:** put any machine on any map. Pick a machine, pick a map, press **ADD TO MAP**. The launcher keeps it in
  its own mod (`mods\my_spawns`), so no other mod's files change.
- **Controls:** the keyboard and controller keys for every kind of machine, the mods' own keys included.
- **In the game:** a **MODS** button on the start screen opens the same mod manager, in the same look.
- **Optional trainer:** [Dirt Town Trainer](https://github.com/veilednet/DirtTownTrainer) by veilednet (MIT), a cheat
  menu that Home opens, comes with the mods but is unticked. Tick **Dirt Town Trainer** in the Library to use it. It's
  for single player: it changes game data, so friends who join you need it ticked too.

![The library with the 3D viewer](docs/library.png)

![Machines on any map](docs/maps.png)

![The controls](docs/controls.png)

![The mod manager in the game](docs/ingame_manager.png)

## Adding your own mods

On the start page, under **3. Your own mods**:

- **Add a mod folder ...**: a folder that holds a `mod.toml`.
- **Add a mod .zip ...**: a zip you downloaded. The launcher finds the mod inside it.
- **Add a pack (.dtpack) ...**: a pack a friend made. You see what's in it and choose whether to install it.
- You can also drag a folder or zip onto the window.

Added mods are switched on. Turn them off or change their order under **Library**, which shows each mod's picture.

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

If you like these mods, you can [buy me a coffee on Ko-fi](https://ko-fi.com/mrniceguy412).
