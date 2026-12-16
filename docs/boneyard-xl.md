## Boneyard XL preview

Boneyard XL adds a separate weathered dozer with a 6.12 m angle blade and six travel speeds. The existing Dozer XL and D8T remain available.

[Download Boneyard XL 0.1.1](https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL-0.1.1.zip) · [Review the builder](https://github.com/Componentopierce/dirttown-launcher/blob/boneyard-xl-0.1.1/scripts/spawner/Build-BoneyardXL.ps1)

![Blender render of the exported Boneyard XL mesh](https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL.png)

*Blender render of the game mesh. The package passed offline model checks and a launcher import test. In-game operation and multiplayer visibility still need testing.*

### Install with launcher 1.5.57

1. Close Dirt Town. Use the full game on Steam build 27366926. Run **Set Up Mods** with the official **Dozer XL**, **Dozer XL | Six Speed** and Equipment Spawner Tools enabled.
2. Extract the preview ZIP into a new folder outside the game. Run **Build-BoneyardXL.ps1** in PowerShell and paste the folder that contains **dirttown.exe** when prompted. The builder reads the installed XL files and creates a new **dozer_boneyardxl** folder beside the script.
3. In the launcher, use **Add a mod folder** and choose **dozer_boneyardxl**. If you have a customized version of that folder, back it up first. Import replaces the matching folder.
4. In **Library**, place **Boneyard XL** directly after **Dozer XL | Six Speed**. Start a test site, open Equipment Spawner and search for **Boneyard XL**.

### Multiplayer

The host and every guest should install the same preview, use matching Steam and launcher builds, and match the enabled mods and their order. A host's launcher add-on does not automatically install on a guest's PC. Test on a new site before using an existing save. Put away the dozer before disabling it.

The download contains original geometry, a walk surface, a thumbnail and a local builder. Each installation supplies its own XL node table, rig and tune. Share the GitHub link instead of the generated folder.

**ZIP SHA-256** `4c46056ce844fa1d8a39963de0a97f576ce26d057e6ff070681027bb148abf81`
