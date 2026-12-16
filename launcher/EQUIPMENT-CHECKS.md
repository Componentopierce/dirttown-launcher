# Equipment release checks

Run `python launcher/release_guard.py` with Python 3.11 or newer. Launcher checks run this on each launcher change. The version, installer, upgrade list, archive metadata and machine manifests must agree with the reviewed baseline.

Before publishing, run `python launcher/release_guard.py --build BUILD_DIR --evidence LOG_DIR` from the checkout. Keep the private source, test builds and logs outside the public repository. The build directory contains the private tools source, production DLL, loader and both release ZIPs. The logs must come from the candidate build.

1. Build the shipping plugin for the supported Steam build. Run equipment tests, including the truck frame, wheel hubs and handheld tests, and launcher tests.
2. Compare the candidate against the last published installation and test upgrades twice. Preserve existing presets, machine art, load order and disabled mods. Verify the installed DLL and installation record.
3. Use an isolated game copy. Seat the driver in the T800, steer in both directions, and inspect the front wheels and cab. Deliver a radio, chainsaw and standard flatrack together. Confirm each loads its own mesh. Exercise Customize and compare catalog coverage with the previous release.
4. Review changed hashes individually. Retain earlier entries in the upgrade list. Update equipment-baseline.json only after verifying intentional changes. Keep the tests and prior coverage when replacing a protected module.
5. Run the private check, verify the draft asset digests, and check a real updater download on an isolated copy after publishing.

The public check validates the recorded package identities and upgrade policy. It cannot run the game or validate private code by itself.
