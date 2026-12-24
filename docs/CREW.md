# Dirt Town Launcher

Close Dirt Town and choose **Update** in the launcher. For a first install, [download the Windows launcher](https://github.com/Componentopierce/dirttown-launcher/releases/latest/download/DirtTownLauncher.exe) into its own folder.

### Multiplayer performance
- Adaptive mode reuses unchanged equipment and terrain data and reduces distant detail under load. Open **More > Settings > Graphics and performance** to turn it off or record local diagnostics.
- **Site Performance** is a separate mod for Steam build 27366926. It speeds up loose soil settling and reduces scenery and weather detail. It starts off. Match this setting across the lobby.
### Graphics and optional frame generation
- Open **More > Settings > Graphics and performance** to check your PC. Review the GPU, display and recommended graphics preset before applying it. The launcher backs up your original graphics settings.
- Each player can set up their own copy of **Lossless Scaling**. Frame generation and automatic activation start off. The pause menu also has a shortcut. Generated frames can make motion look smoother but do not speed up physics or networking.

## Finding things

| Place | What you can do |
| --- | --- |
| Play | Start the game with your mods. The first time, one button gets the mods and sets them up. |
| Mods | Switch mods on and off, look at them in 3D, and see your Steam Workshop mods. |
| More | Everything else, in four groups: Help, Play together, Machines and maps, and Setup. |

The button at the top left leads back to More. With controller navigation on in Settings, bumpers move keyboard focus and A selects. Text fields and file pickers may need a keyboard or mouse.

## Playing with friends

1. Update everyone to the same Steam build. Choose the same map and Workshop content.
2. Open More > Match a friend's mods and give the setup a name. Save it and export the file.
3. Share that file with the crew. It lists the intended order, mod IDs and declared versions, loader, Steam build, map label and fleet. It contains no mod binaries. It does not install or distribute missing content.
4. Import the file on each PC. Check what will be enabled or switched off. Only apply setups from people you trust. Use More > Fix a problem to compare with a friend. Identical version strings alone cannot prove identical files.
5. Host or join in Dirt Town through Steam. The host controls guest spawning in the in-game spawner. Check the Guests row before testing equipment.

Mark a setup as working before experimenting. To undo a switch, choose Go back to the one before. Switching off launcher mods leaves the loader and Workshop content in place.

## Mod wishlist and bug reports

- **More > Request a mod** opens the wishlist. Choose New mod, Upgrade or Other idea. Give it a title and describe what you want it to do. Requests go to #dt-work-orders.
- **More > Report a bug** opens a separate draft for #dt-bug-reports. Describe the problem. You can include steps, the expected result and whether you were hosting or joining. The draft includes launcher and available Steam build numbers.
- Preview the message, select **Copy & open Discord**, paste with Ctrl+V in the channel, attach any pictures and send. The launcher never posts for you. Keep sensitive information out of your message. Drafts stay in memory until you close the launcher.
- Join [Paedros community](https://discord.gg/5VGJ7zu8WS) if needed. Work orders is a private channel available to the Dirt Town Operator role.

## Local settings and save backups

The crew file is stored next to config.toml in the launcher's settings folder. Keep a copy of crew.json if you move to another PC. In the save restoration list, + Photo attaches a local thumbnail to an existing backup. It does not modify the save.
