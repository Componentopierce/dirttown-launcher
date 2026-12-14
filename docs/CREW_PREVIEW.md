# Dirt Town Launcher 1.5.46-preview.3

Keep the preview executable in its own folder. It uses the game and mods selected in the launcher. Setup, repairs and profile changes affect the selected game, including when the stable launcher starts it later. Automatic updates and mod setup follow your existing preferences. Keep your stable download.

## Finding things

| Sidebar | What you can do |
| --- | --- |
| Start | Play when ready. Open Setup and news for the game folder, mod installation and news. |
| Mods | Browse the library, review Steam Workshop content, share packs or open installation details. |
| Garage | Pick equipment for a fleet, try a preview color or place a machine on a map. Featured maps links to Tamarack Ridges and Kingfisher Reach. |
| Crew HQ | Request a mod or upgrade, report a bug or share a setup. Full-game sessions still use Steam Host and Join. |
| More | Find settings, controls, servers, screenshots, repair tools, support and release notes. Stable and beta downloads are under Support. |

Select a highlighted section to return to its menu. With controller navigation enabled in Settings, bumpers move keyboard focus and A selects. Text fields and file pickers may need a keyboard or mouse.

## Playing with friends

1. Update everyone to the same Steam build. Choose the same map and Workshop content.
2. In Garage, select a fleet. In Crew HQ, open Crew setups and give the setup a name. Save and export the JSON file.
3. Share that file with the crew. It lists the intended order, mod IDs and declared versions, loader, Steam build, map label and fleet. It contains no mod binaries. It does not install or distribute missing content.
4. Import the file on each PC. Check what will be enabled or switched off. Only apply setups from people you trust. Use More > Problems to compare reports and verify Workshop content. Identical version strings alone cannot prove identical files.
5. Host or join in Dirt Town through Steam. The host controls guest spawning in the in-game spawner. Check the Guests row before testing equipment.

Mark a setup as working before experimenting. To undo a switch, choose Preview previous setup and apply it. Switching off launcher mods leaves the loader and Workshop content in place.

## Mod wishlist and bug reports

- **Crew HQ > Work orders** opens the wishlist. Choose New mod, Upgrade or Other idea. Give it a title and describe what you want it to do. Requests go to #dt-work-orders.
- **Crew HQ > Report a bug** opens a separate draft for #dt-bug-reports. Describe the problem. You can include steps, the expected result and whether you were hosting or joining. The draft includes launcher and available Steam build numbers.
- Preview the message, select **Copy & open Discord**, paste with Ctrl+V in the channel, attach any pictures and send. The launcher never posts for you. Keep sensitive information out of your message. Drafts stay in memory until you close the launcher.
- Join [Paedros community](https://discord.gg/5VGJ7zu8WS) if needed. Work orders is a private channel available to the Dirt Town Operator role.

## Local settings and save backups

The crew file is stored next to config.toml in the launcher's settings folder. Keep a copy of crew.json if you move to another PC. In the save restoration list, + Photo attaches a local thumbnail to an existing backup. It does not modify the save.

## Before a public release

- On a disposable install, test a clean setup, an update from a previous executable, interrupted transport, insufficient storage, a missing base pack, rollback and cancellation.
- Recheck reports [#1](https://github.com/Componentopierce/dirttown-launcher/issues/1), [#2](https://github.com/Componentopierce/dirttown-launcher/issues/2) and [#3](https://github.com/Componentopierce/dirttown-launcher/issues/3). In a two-player session, test Esc while the spawner is open and closed, guest spawning on and off, and a preplaced truck versus a newly spawned one.
- Confirm controller focus and save recovery on a test installation. Review any support report before sharing it.
- Public Discord release notifications remain separate from branch checks and preview builds.
