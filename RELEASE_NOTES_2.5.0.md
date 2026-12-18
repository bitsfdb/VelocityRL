# VelocityRL 2.5.0 — What's new

+ Linux support: VelocityRL now runs natively on Linux (.AppImage, .deb, .rpm). Rocket League runs under Proton/Wine as usual
+ Works with Steam (Proton), the Epic Games Launcher for Linux, Heroic, Lutris, Bottles and plain Wine prefixes; saves, logs and the game folder are found in all of them
+ One password prompt per session (polkit) for the system changes the proxy needs; /etc/hosts, the certificate and the port setting are put back when VelocityRL closes, crashes or is killed
+ `velocity-rl --recover` puts everything back by hand, `--setup` makes the port and certificate changes permanent, `--kill` stops a running instance
+ Settings and logs live in ~/.config/VelocityRL
+ Copy buttons and diagnostics export work through wl-clipboard or xclip; Spotify overlay uses MPRIS; autostart and AppImage updates are supported
+ Wine/Proton get a proxy setting written into their prefix automatically, so the game uses the local proxy
! Fixed: choosing the game folder for the first time now installs the ProjectX/TAGame API files right away. Before, they were only installed at the next start, so Rocket League could not connect to PsyNet until you restarted the app (Windows and Linux)
! Not tested: Flatpak and Snap builds of Steam (their sandbox may not see /etc/hosts or the certificate store). On Wayland the Spotify overlay may sit behind a fullscreen game; use borderless windowed
! Linux in-app updating only works for the AppImage; install .deb/.rpm updates from the Releases page
