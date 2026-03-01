# What's New

## v0.1.4

### Fixed

- **PlayHound** — Live motion, including Intense, continues without resyncing between updates over plain or extended OFS.

## v0.1.3

### Fixed

- **Settings** — In Classic and Mixer, the title bar stays compact when you resize the window, leaving more room for settings.

## v0.1.2

### New

- **Motion without a script per source** — with **Per integration device range** on, each source and EDI game also remembers what every axis does without a script, such as **No motion** or **Random**, and restores it when it connects.
- **IVE script source** — while IVE is connected, its source shows where the loaded script came from, for example **Script from discuss.eroscripts.com**.

### Fixed

- **FapTap scripts** — FapTap videos in the Web source load their script again. FapTap now hands scripts only to visitors of its watch pages.

## v0.1.1

### New

- **macOS (experimental, untested)** — disk images for Apple silicon and Intel Macs, installable through Homebrew with this repository as a tap. The app has a menu bar item, uses macOS permissions for shortcuts and the local network, and drives USB serial devices. It has only been checked in a macOS virtual machine, never on a real Mac, so expect bugs. See the [macOS guide](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/docs/MACOS.md).
- **Choose your layout** — the first start asks whether you want the Classic or the Mixer interface, with a preview of each. You can switch later in the settings. The NixOS and Home Manager package keeps starting in Classic.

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
