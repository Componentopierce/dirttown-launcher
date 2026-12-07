# Making a Dirt Town mod

A mod is a folder. The sideloader lays it over the game's own data as the game starts. The game's files on disk are
never changed.

## The folder

```
my_mod/
  mod.toml              who made it and what it is (required)
  preview.png           a picture for the launcher's Library (optional; 640x360 looks best, PNG only)
  machines/...          files laid out like the game's own data:
  sites/...             a file here replaces the game's file with the same path,
  props.toml            and a new path adds a new file
```

The folder name is the mod's id. Use lowercase letters, digits, `_` and `-` only. Folders starting with `_` or `.`
are ignored. Use that to park a mod without deleting it.

## mod.toml

```toml
id = "my_mod"                 # the same as the folder name
name = "My mod"
version = "1.0"
author = "your name"
description = "What it does, in one or two sentences."

# all of these are optional:
depends = []                  # ids of mods this one needs
conflicts = []                # ids of mods it cannot run with
source = ""                   # credit other people's work it uses (models, sounds)
needs_patches = []            # sideloader code patches it asks for, e.g. ["variants"]
plugins = []                  # DLLs it carries; they run inside the game, so people are asked first
plugin_checks_build = false   # true: the DLLs read the game's build themselves and load on any build
                              # (otherwise a DLL must carry the text dt_build_<Steam build id>)
files_root = ""               # a subfolder whose files are the game files, e.g. "override"; empty: the whole folder
```

A mod made for veilednet's Dirt Town Mod Loader 2.0 (its mod.toml says `loader = "2.0"`) works as it is: the
sideloader (2.2.0 and later) loads the DLLs beside its mod.toml and lays its `override` folder over the game's data.

## Load order

`mods/loadorder.toml` lists the mods that load, from top to bottom. When two mods carry the same file, the one lower
down wins. Change the order under **Library** in the launcher (the up and down buttons). Changes take effect the next
time the game starts.

## Trying it

1. Put your folder in the game's `mods` folder, or use **Add a mod folder ...** in the launcher.
2. Start the game. In the start menu, **MODS** lists what loaded.
3. If something went wrong, the launcher's **Problems** page shows what the sideloader reported at the last start.
   `mods/last_start.toml` and `dirttown_loader.log` next to the game have the details.

## Sharing it

Under **Packs > Export**, tick your mod and save a `.dtpack`. A pack lists every file with its SHA-256 hash, and the
launcher checks each one when someone imports it. Send the file any way you like. The launcher itself never uploads
anything.

A pack only works with the game build it was made for. After a Steam update, export it again from the updated game.

## Starting points

Look at the mods in the release pack (open the game's `mods` folder after setup). Copying one and changing it is the
quickest way to start. Machines, sites and props are TOML files and can be edited in any text editor.
