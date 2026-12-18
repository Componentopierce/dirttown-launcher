# XL Hillside trial for Steam build 27366926

This optional experiment targets the XL dozer's downhill track on a cross slope. It changes the XL's wheel support and initial blade lift. It also increases the bearing strength of **dirt for every machine** while enabled. Manual XL handling can change. It does not replace the blade controller or change the launcher defaults.

On the first 23 cm bump, the soil at three downhill cells was close to the target after the blade passed. It dropped as the front of the tracks reached that row. Reducing blade travel alone would miss that second disturbance. The trial gives the track wheels room to move over the bump and makes dirt resist the tracks more strongly.

## Build locally

Use Python 3.11 or newer from this directory. The builder reads the existing, unmodified XL Six Speed 1.0.2 and AP655F Finish 1.0.0 settings. It checks the game executable and both configuration hashes. It rejects other versions and personal edits. It cannot read encrypted packs.

```powershell
py -3.12 -B .\test_build.py
py -3.12 -B .\build.py "D:\SteamLibrary\steamapps\common\Dirt Town" ".\XL-Hillside.dtpack"
```

Choose a new output file outside the game directory. The builder does not install the mod. Keep the generated pack local. The repository contains the builder and file inventory only. It does not distribute the source mods or their generated configuration files.

## Try and remove

1. Use a separate test save. Close the game, open Launcher 1.5.71, and use **Packs → Import**.
2. Enable XL Hillside after Dozer XL, XL Six Speed and AP655F Finish. Avoid later overrides of `machines/dozer_xl.toml` or `materials/materials.toml`. All players must use the same build, profiles and load order.
3. Use the same hillside and select sixth gear, then engage level and tilt lock before driving. Observe the downhill edge after the tracks pass.
4. Disable XL Hillside on every peer and restart to restore normal settings. A toggle cannot reverse terrain already written to a save.

## Local multiplayer results

The comparison used two separate clients on one PC, a prepared 8.5% cross slope with staggered bumps and sixth gear at roughly 8 m/s. The original figures are retained v1.5.71 measurements. The trial figures are from fresh runs after importing the pack through the launcher. The road was sampled on a 25 cm grid across 5.32 m of the moving blade path over 29 m. No Internet latency was added.

| Driver and profile | Worst new rut | Centre dive | Upward bounce | New loss ≤50 mm | Entire lane within ±50 mm |
|---|---:|---:|---:|---:|---:|
| Host, v1.5.71 | 151.9 mm | 14.2 mm | 17.4 mm | 96.25% | 63.52% |
| Guest, v1.5.71 | 153.7 mm | 12.7 mm | 19.0 mm | 95.89% | 63.14% |
| Host, XL Hillside | 57.8 mm | 10.9 mm | 15.5 mm | 99.96% | 66.31% |
| Guest, XL Hillside | 57.1 mm | 11.2 mm | 15.3 mm | 99.96% | 64.28% |

New loss measures how much deeper a cell ended below grade than it started. A pre-existing hollow can have zero new loss and still need fill. The last column includes these hollows. The paths and the amount cut varied between drives. These short runs do not establish long-session stability, handling on other soils or performance across unrelated equipment. Keep the profile optional.
