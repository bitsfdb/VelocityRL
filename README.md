# VelocityRL

The all-in-one customization app for Rocket League (Windows). Spawn items, run in-game presets, swap your look for the server, show ranks and MMR, change names, paints, maps and more. Most changes are client-side; your spoofed name and loadout are what others see.

![Downloads](https://img.shields.io/github/downloads/bitsfdb/velocityrl/total?style=for-the-badge&color=5865F2&labelColor=111111)
![Release](https://img.shields.io/github/v/release/bitsfdb/velocityrl?style=for-the-badge&color=e0e0e0&labelColor=111111)
![Platform](https://img.shields.io/badge/Platform-Windows-111111?style=for-the-badge&logo=windows&logoColor=00d9ff)

## A Thank you to the following users & translators

| Role / Language | Contributor / Member |
|-----------------|----------------------|
| **Committers & Approvers** | [@bitsfdb](https://github.com/bitsfdb), [@oypi](https://github.com/oypi) |
| **Spanish** (`es` / Español) | [@oypi](https://github.com/oypi) |
| **French** (`fr` / Français) | [prcokamii](https://discord.com/users/1144707742456619048) |
| **Portuguese** (`pt` / Português) | [killot.](https://discord.com/users/786719947036164127) |
| **Italian** (`it` / Italiano) | [doktor_fdr](https://discord.com/users/930479487953539082) |
| **Dutch** (`nl` / Nederlands) | [kweizii](https://discord.com/users/1030728163615064097) |
| **Turkish** (`tr` / Türkçe) | [Deniz](https://discord.com/users/521513972646543413) |
| **Russian** (`ru` / Русский) | [individualist](https://discord.com/users/659669003278614558) |

## Features

### Item Spawner
Spawn any item without replacing what you own: bodies, decals, wheels, boosts, toppers, antennas, trails, goal explosions, titles, drops and crates. Filter by category, series or rarity, and pick any paint, including Titanium White, Gold and the Glow paints.

- **Loadouts:** in-game presets, import a loadout code as a preset, export your current loadout as a code, import preset `.data` files, and spawn items you don't own.
- **Restore:** put any item back to normal, or everything at once, with dated save backups.
- **Drops & Crates:** open spawned drops and crates in game, with real contents.

### Garage & loadouts
- **BakkesMod presets tab:** save, share and apply presets directly in the garage.
- **Separate server loadout:** CLIENT look for yourself, SERVER look sent to the server; switch tabs with L3/R3 on controller.
- **Online hitbox:** a spawned body is sent as a car with the same hitbox, using your own copy if you have it.
- **Custom decals and balls:** apply your own artwork from `.zip` packs.
- **Custom colours** for body, wheels and boost, plus **animated paint** for body and wheels (rainbow or up to six colours).

### Fake Ranks
Show any competitive rank and reward level on your profile, for as many playlists as you want.

### Titles
Equip any title in the game or make your own with custom colours. Spawned titles show in game and in the garage.

### Customization
- **Names:** change the name other players see (Epic only; Steam already allows name changes).
- **Status:** set your own rich-presence text or hide your game activity.
- **Fake friends:** add anyone by Epic ID and set their status, "in a match" and activity.
- **Avatar:** inject your own profile picture into menus and scoreboards; render Steam avatars for other players.
- **Palette:** unlock the full car colour palette.
- **Title Screen:** change the season logo and the text on the main menu, with a picture background selector.
- **Credits:** change the Credits shown in the Item Shop and Tournaments.
- **MMR:** every player's MMR on the scoreboard, like `[1254] Name` during the match and `[1254 + 4] Name` when it ends. Shows everyone's MMR or only yours or only others', your real MMR or your Fake Ranks MMR. Refreshed when the server sends it and after the match. Not shown in private matches, LAN or offline. **MMR tags do not work with anonymized names.**
- **HUD:** the game's own FPS counter on every screen, ball speed in matches (km/h or mph), custom clock, flip-reset colour and your own bump, demo and crossbar sounds.
- **Ping display** override, shown only to you.
- **In-game banners**, including picture banners, applied only to your own player.
- **Anonymize:** hide teammates', opponents' or everyone's cars and names, with a custom look per item slot. Only you see it.
- **After match:** automatic chat messages and replay/leave behaviour.

### Camera
Unlock the camera settings the game normally limits: field of view, height, distance and more.

### Maps & Workshop
Browse, download and play community maps without leaving the app, or bring your own map files. Save favorites as presets and launch Rocket League offline with one click.

- **Weather:** override the weather in any arena, with picture cards to pick from.
- **Map Merge:** put another arena's scenery around a map's field.
- **Vanilla mode:** Rocket League started without VelocityRL runs as the normal game.

### Other
- **Spotify player** overlay with adjustable size and opacity.
- **Leaderboard spoofing** on the skill leaderboard RPC schema.
- **Bot detector** with local checks and warnings; no player data is sent to our servers.
- **Export Diagnostics** copies the diagnostics zip to your clipboard.

### Supported Languages
VelocityRL is available in 9 languages:
- **English** (`en`)
- **Türkçe** (`tr`)
- **Русский** (`ru`)
- **Español** (`es`)
- **Português** (`pt`)
- **Italiano** (`it`)
- **Nederlands** (`nl`)
- **Deutsch** (`de`)
- **Français** (`fr`)

## Installation

1. Download the latest installer from the [Releases](https://github.com/bitsfdb/VelocityRL/releases) page.
2. Run it, open VelocityRL, and pick your Rocket League folder if it isn't found automatically.
3. VelocityRL downloads the game files it needs and keeps itself up to date.

> **Note:** old VelocityRL preset codes from before 2.4.0 no longer import. Presets now live in the game.

## Credits

Massive credits to [dank/rlapi](https://github.com/dank/rlapi) and [CodeRedModding/UnrealEngine3](https://github.com/CodeRedModding/UnrealEngine3)

## Support

Contact me on Discord: **@sfdb**
Or join the support server: https://discord.gg/2HhBNbrGMj

## Privacy Policy

VelocityRL downloads item data, thumbnails, game files and updates from velocityrl.tech and GitHub. To show Steam profile pictures, it looks up those players' Steam IDs through velocityrl.tech. Rocket League's own traffic goes through VelocityRL's local proxy on your PC so it can apply your changes, and is then sent on to Psyonix and Epic as usual. VelocityRL does not send matched-player data to our servers. Export Diagnostics creates a file on your PC; it is only shared if you send it to someone.
