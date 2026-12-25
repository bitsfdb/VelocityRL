# VelocityRL 2.5.1 — What's new?

```diff
+ Smoother gameplay: VelocityRL no longer re-reads its settings and inventory files every few seconds while you play. This cuts down the microstutters that started in 2.4.0
+ Lighter in the background: the app stops its animations while it is minimized or in the tray, so it uses far less CPU while you play
+ In-app updates work again: VelocityRL checks for a new version when it starts and can install it for you, with a progress bar
+ Custom avatar: paste a file path from your PC, like C:\Pictures\me.png, file:///C:/Pictures/me.png or /home/me/me.png. Quotes, spaces and both kinds of slashes work
+ Custom avatar: the preview now shows exactly what gets applied, cropped to a square
+ Weather changer rebuilt: the arena keeps its own field, boost pads and sounds, and only the scenery changes. This is meant to fix broken boosts, demos, sounds and replays
+ Weather that isn't supported for an arena is greyed out
! Fixed: clicking the avatar icon to pick a picture could do nothing. It now opens the normal file window
! Fixed: large pictures could show an error after being applied as an avatar
! Changed: weather and arena merges now apply after you close Rocket League
! Known issue: some weathers can look off, because lighting, fog and sky still come from the original arena. Set the arena to "Game's choice" to turn it off
! Known issue: small stutters can still happen for some players
```
