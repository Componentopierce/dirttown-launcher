## Boneyard XL preview

Boneyard XL adds a separate weathered dozer with a 6.12 m angle blade and six travel speeds. The existing Dozer XL and D8T remain available.

**[Download the offline Boneyard XL builder](https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL.html)** · [Review the source](https://github.com/Componentopierce/dirttown-launcher/tree/boneyard-xl-0.1.1/scripts/spawner)

![Blender render of the exported Boneyard XL mesh](https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL.png)

*Blender render of the game mesh. The package passed offline model checks and a launcher import test. In-game operation and multiplayer visibility still need testing.*

### Install with launcher 1.5.57

1. Close Dirt Town. Use the full game on Steam build 27366926. Run **Set Up Mods** with the official **Dozer XL**, **Dozer XL | Six Speed** and Equipment Spawner Tools enabled.
2. Open **Boneyard-XL.html** in Edge or Chrome. Select the game's **mods** folder or choose the three files listed on the page. The page runs offline and reads only those files.
3. Select **Download mod ZIP** and drag the generated **dozer_boneyardxl.zip** into the launcher. Back up any custom Boneyard XL folder before replacing it.
4. In **Library**, place **Boneyard XL** directly after **Dozer XL | Six Speed**. Start a test site, open Equipment Spawner and search for **Boneyard XL**.

### Multiplayer

The host and every guest should install the same preview, use matching Steam and launcher builds, and match the enabled mods and their order. A host's launcher add-on does not automatically install on a guest's PC. Test on a new site before using an existing save. Put away the dozer before disabling it.

The download contains original geometry, a walk surface, a thumbnail and a local builder. Each installation supplies its own XL node table, rig and tune. Share the GitHub link instead of the generated folder.

### Alternate download for PowerShell

The [source art ZIP](https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL-0.1.1.zip) requires a local build before import. Extract it to a new folder outside the game, run **Build-BoneyardXL.ps1** with PowerShell 7 and select the folder containing **dirttown.exe**. Use **Add a mod folder** on the generated **dozer_boneyardxl** folder. If scripts are disabled, use the offline HTML builder above.

**Source ZIP SHA-256** `4c46056ce844fa1d8a39963de0a97f576ce26d057e6ff070681027bb148abf81`
