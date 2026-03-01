# What's New

## v0.1.0

The first public release of RustyFunPlayer: a native Linux desktop app that syncs multi-axis funscripts with videos and games. It is an independent rewrite of MultiFunPlayer, built with Rust and GPUI.

### Supported

- **Playback** — multi-axis funscripts with per-axis adjustments, motion providers, device ranges, smart limits and shortcuts, including Wayland global shortcuts.
- **Sources** — mpv, VLC, MPC-HC, MPC-BE, OpenFunscripter, DeoVR, HereSphere, Whirligig, Plex, Jellyfin, Emby, web videos in a dedicated Chromium window, FapLand, EDI games (also under Wine and Proton) and IVE.
- **Scripts** — local script libraries and online repositories, including FapTap.
- **Outputs** — serial TCode, TCode over UDP, TCP and WebSocket, Intiface/Buttplug, The Handy (HSSP, HSP and HDSP) and recording to file.
- **Inputs for other apps** — a virtual TCode serial port (also as a USB device), TCode over UDP, TCP and WebSocket, and an Intiface relay.
- **Funlink** — one-click connection offers from running apps, including VLC, MPC-HC, MPC-BE and Intiface Central, and, when turned on, from apps and Wi-Fi TCode devices on the local network.
- **Stop all and Resume** — pause playback and send every reachable device its stop command, from the window, the tray or a shortcut.
- **Interface** — mixer view with live limit faders and a 3D device view, tray icon, desktop notifications, Doctor for setup problems, MCP control, and English and Simplified Chinese.
- **Install** — NixOS and Home Manager modules with declarative settings, and a self-updating AppImage for x86_64.

### Tested

- OSR devices played over serial TCode with FapLand, EDI games, IVE and web videos. These workflows have had the most real-world use.
- OpenFunscripter 3.2.0 and mpv as sources, including a booted NixOS install.
- FunSync Player 0.11.0 through the virtual serial port, the USB serial device and the Intiface relay.
- Intiface Engine 5.0.4 with emulated devices.
- The AppImage on Ubuntu 24.04, Linux Mint 22, Debian 13, Fedora 41 and 43, openSUSE Tumbleweed and Arch Linux.

Everything else is covered by automated tests but has had little real-world use, so bugs may remain. Set your device's travel limits before playback and keep **Stop all** within reach; you use the app at your own risk.
