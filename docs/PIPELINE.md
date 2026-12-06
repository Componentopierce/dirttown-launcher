# How it's made: the pipeline

Notes on how these mods get built. Almost all of the work is done by [Claude Code](https://claude.com/claude-code)
sessions, with me steering, all headless: no clicking around in GUIs, and the game never runs on my screen during
testing.

## Reverse engineering

- **[redec](https://github.com/Componentopierce/redec)** is my own decompiler: a fast multithreaded x86/x64 decompiler
  in Rust with a headless CLI and an MCP server. It loads a binary in seconds, so it's the first stop for any question
  about the game's exe: imports, strings, cross references, callers and callees, then decompiled functions.
- **Headless IDA and Ghidra** (through MCP servers) are for the deep work redec narrows down: types, struct layouts,
  checking offsets. Anything load-bearing gets confirmed there before it's used.
- **What we found:** the game's data pack format (an XOR-encrypted archive), the mesh format, the machine and site
  config formats, and the functions the mods hook.
- **Surviving updates:** each game build is identified by the SHA-256 of its exe and data pack. Hook addresses are
  found again by byte signature, so a Steam update means a quick re-scan instead of starting over.

## How the mods load

- **The sideloader** is a `version.dll` proxy next to the game. When the game starts, it lays the mods folder over the
  game's own data in memory, applies small patches in memory and loads the plug-in. The game's files on disk are never
  changed.
- **The plug-in** (`dt_breaker.dll`, Rust) adds the features the config files can't do: helicopters, the tarp, the
  scenery carriers, controller layouts, simple excavator controls.
- **This launcher** installs the sideloader, checks every file of a mod pack against its SHA-256 list, and manages the
  load order.

## Importing models

- **Importers** read other games' formats and write the game's own mesh format: Farming Simulator (`.i3d`), RoadCraft,
  BeamNG (`.dae`), MudRunner, and plain `.dae`/`.dts`. Each part keeps its role (body, glass, mirrors, the paintable
  material slots).
- **Rigging** is done in code: the importers map the source model's moving parts (arms, buckets, blades, steering,
  hoses) onto the game's machine rigs. Hoses get real bend points, so they flex with the arm.
- **Some machines are built entirely in code:** the screening bucket, the bobbleheads, the V-ditch bucket.
- **Every model gets checked:** offline renders from several sides, then a picture of it standing on a real site in
  the game.

## Testing in hidden copies

- **Separate copies.** Tests never run in the real install. Each test gets its own copy of the game on another drive,
  with the mods under test.
- **Off-screen.** A test copy runs off-screen and is driven by scripts: a virtual controller presses buttons, cameras
  move to set spots, and the game's own debug dump and log are read back to check what happened.
- **Proof is pictures and logs.** "It works" means a screenshot or a log line from a test copy, never a guess. The
  previews in the [mods gallery](MODS.md) and the GIF on the front page came from those runs.
- **Clean up.** Every test closes its game when it's done.

## Putting it into the real game

- **One install at a time.** Installs follow a lock file, so two sessions never write at once. The game must be
  closed, and saves are backed up first.
- **Packs.** A release pack is exported from the live mods, scanned for personal data, then test-imported into a stock
  copy before it's uploaded.

## Credits

The converted machines are other modders' work, credited in [CREDITS.md](../CREDITS.md).
