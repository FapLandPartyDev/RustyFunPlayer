<img src="assets/icon.svg" width="64" height="64" alt="">

# RustyFunPlayer

A native Linux desktop app, with experimental and untested macOS support, for synchronizing multi-axis funscripts with videos and games. Built with Rust and GPUI, with NixOS and Home Manager support.

This is an independent, unofficial rewrite of [MultiFunPlayer](https://github.com/Yoooi0/MultiFunPlayer). It is not affiliated with or supported by its author, Yoooi. Please report RustyFunPlayer issues in this repository. On Windows, use the original MultiFunPlayer and consider [supporting its author](https://patreon.com/Yoooi).

**[User guide](https://faplandpartydev.github.io/RustyFunPlayer/)**: install, sources, outputs, settings and troubleshooting.

## Testing status

Bugs may remain. I have mostly verified OSR device playback connected to FapLand, EDI, IVE and the web. These workflows are the most likely to work in practice. The rest has local tests, but has not had extensive real-world usage testing.

macOS support is untested on real Macs. It builds, and its test suite passes in a macOS virtual machine, but nobody has used it on Mac hardware yet.

The documentation was generated with AI assistance and has been thoroughly proofread, but errors or omissions may remain.

## Features

- Multi-axis script playback with per-axis adjustments, motion providers, device ranges, and shortcuts.
- Media sources including mpv, VLC, DeoVR, HereSphere, Plex, Jellyfin, and Emby.
- Device outputs through serial TCode, network transports, Intiface/Buttplug, and The Handy.
- [Inputs for other programs](docs/INPUTS.md): a virtual TCode serial port, TCode over UDP, TCP and WebSocket, and an Intiface relay route their motion through RustyFunPlayer.
- Local script libraries and online repositories, including [FapTap](docs/FAPTAP.md).
- [EDI game integration](docs/EDI.md), including Wine and Proton games, and [IVE multi-axis playback](docs/IVE.md).
- [Funlink connection offers](docs/FUNLINK.md) from running apps, including detected VLC, MPC-HC, MPC-BE and Intiface Central, and, when turned on, from apps and Wi-Fi TCode devices on the local network; [MCP control](docs/MCP.md) for automation.

## Get started

With [Nix](https://nixos.org/download/) and flakes enabled, run from the repository root:

```sh
nix run
```

The desktop needs a working Vulkan driver. For installation, serial device permissions, and Wayland/Hyprland setup, see the [NixOS and Home Manager guide](docs/NIXOS.md).

### macOS (experimental, untested)

macOS support is **experimental and untested on real Macs**. I do not own a Mac: the macOS build has only been checked in a macOS virtual machine, so expect bugs and please report them. It targets macOS 11 or later, on Apple silicon and Intel Macs.

1. Install [Homebrew](https://brew.sh) if you do not have it yet. Open **Terminal**, run the command below and follow its instructions. At the end it prints two or three commands that put `brew` on your PATH; run them too.

   ```sh
   /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
   ```

2. Add this repository as a Homebrew tap and install the app from its cask:

   ```sh
   brew tap faplandpartydev/rustyfunplayer https://github.com/FapLandPartyDev/RustyFunPlayer
   brew install --cask faplandpartydev/rustyfunplayer/rustyfunplayer
   ```

3. Start **RustyFunPlayer** from Applications or Launchpad.

Update with `brew update && brew upgrade --cask rustyfunplayer`. See the [macOS guide](docs/MACOS.md) for permissions, devices, uninstalling and building from source.

### AppImage

On other distributions, download the AppImage for your architecture from the [releases page](https://github.com/FapLandPartyDev/RustyFunPlayer/releases), make it executable with `chmod +x`, and run it. It also needs a working Vulkan driver.

#### Minimum requirements

- An x86_64 Linux desktop with Wayland or X11.
- glibc 2.35 or newer; check yours with `ldd --version`. The AppImage was tested on Ubuntu 24.04, Linux Mint 22, Debian 13, Fedora 41 and 43, openSUSE Tumbleweed and Arch Linux.
- A Vulkan driver for your GPU: `mesa-vulkan-drivers` on Ubuntu, Mint, Debian and Fedora, `vulkan-radeon` or `vulkan-intel` on Arch, or the NVIDIA driver.

By default, the AppImage contacts GitHub at startup to check for a newer release. **Settings → Updates** can turn off the startup check or switch to pre-releases. **Update now** downloads only the changed parts when it can, checks the release's signature, replaces the AppImage and restarts it. The Nix package never updates itself.

Connect a media source and a device output in the app, then load the matching funscripts. Configure your device's travel limits before playback. Integration-specific setup lives in the guides linked above.

Both NixOS and Home Manager provide modules for installation and declarative configuration through `programs.rustyfunplayer.settings`. See the [configuration examples](docs/NIXOS.md#declarative-settings). Settings can also be changed in the app; a managed Nix profile makes most changes temporary for that session.

The interface is available in English and Simplified Chinese. It follows the system language unless **Settings → General → Language** picks one, and numbers and dates follow the system's regional format unless **Regional format** overrides it. Translations are Fluent files in [`crates/rfp-ui/locales`](crates/rfp-ui/locales), one folder per language.

## Development

```sh
nix develop
cargo run --locked --bin rustyfunplayer
```

The development shell supplies the pinned Rust toolchain and native dependencies. With direnv, run `direnv allow` once to load it automatically.

See the [engineering guide](docs/ENGINEERING.md) for checks and test prerequisites, the [port plan](docs/PORT-PLAN.md) for scope, and the [plugin compatibility matrix](docs/PLUGIN-COMPATIBILITY.md) before using C# plugins.

## Linux comparison with MultiFunPlayer under Wine

The clip shows MultiFunPlayer 1.32.1 under Wine 11 on Linux and then the same steps in native RustyFunPlayer. In the Wine session, the source menu opens as a detached window and leaves a faded copy when closed. The Settings dialog shows black corners.

![MultiFunPlayer under Wine, then RustyFunPlayer](docs/media/wine-vs-native.gif)

### Performance on one Linux laptop

| | MultiFunPlayer 1.32.1 under Wine 11 | RustyFunPlayer on native Wayland | Difference vs. Wine setup |
|---|---:|---:|---|
| Startup to window | 5.61 s | 0.41 s | 14× faster |
| CPU, idle | 31.7 % | 0.0 % | |
| CPU, 6-axis playback | 112.9 % | 3.7 % | 30× less |
| CPU, playback with Axis Values open | 123.1 % | 26.5 % | 4.6× less |
| Memory, idle (PSS) | 472 MiB | 84 MiB | 5.6× less |
| Memory, playback (PSS) | 494 MiB | 94 MiB | 5.3× less |
| Threads / processes | 128 / 11 | 36 / 1 | |
| Axis Values frame rate | 55 fps | 61 fps | 11 % higher |

Measured on 2026-12-03 in the `balanced` power profile. Startup includes starting Wine, and the Wine column includes its processes. CPU is the share of one core. Memory is proportional set size (PSS). Run `nix run .#bench-wine` to reproduce the measurements. The [performance guide](website/src/performance.md) describes the setup and [docs/benchmarks](docs/benchmarks) contains the raw results. Separate [engine microbenchmarks](docs/PERFORMANCE.md) compare specific Rust and .NET routines.

### Features

RustyFunPlayer covers most Linux-capable sources, outputs and motion features from MultiFunPlayer 1.32.1. PotPlayer is Windows-only, and [C# plugin support](docs/PLUGIN-COMPATIBILITY.md) is partial. **From 1.33** and **from 1.34** refer to features described in the newer releases' public announcements. RustyFunPlayer implemented those features using [public sources](PROVENANCE.md#later-features).

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| Runs on | Windows; Linux through Wine | Native Linux, x86-64 and ARM64; macOS experimental and untested |
| Display | WPF through Wine and Xwayland | Native Wayland and X11 |
| [NixOS and Home Manager modules](docs/NIXOS.md) with declarative settings | — | ✓ |
| AppImage that updates itself, downloading only what changed | Update notice | ✓ |
| Doctor for device access, portals, ports and detection | — | ✓ |
| Web videos in a dedicated Chromium window | From 1.33 (Windows WebView2) | ✓ |
| FapLand | ✓ (requires more setup) | ✓ |
| [EDI games](docs/EDI.md), including CubiLink, under Wine and Proton | — | ✓ |
| [IVE](docs/IVE.md) scripts on every axis | — | ✓ |
| [Funlink](docs/FUNLINK.md) connection offers for running players, editors, games, Intiface Central and USB devices | — | ✓ |
| Funlink offers from apps and TCode devices on the local network (DNS-SD and beacon) | — | ✓ |
| Funlink detection while the app is closed, and an open protocol for other apps | — | ✓ |
| The Handy | HDSP; HSSP and HSP from 1.34 | HSSP, HSP and HDSP |
| Stop all and Resume for every device | — | ✓ |
| Device limits per source or game | — | ✓ |
| [Inputs](docs/INPUTS.md): virtual TCode serial port (also as a USB device), TCode over UDP, TCP and WebSocket, Intiface relay | — | ✓ |
| [FapTap](docs/FAPTAP.md) script repository | From 1.33 | ✓ |
| Wayland global shortcuts | — | ✓ |
| Mixer interface with live limit faders and a 3D device view | — | ✓ |
| Tray icon with playback, axis values and Stop all | — | ✓ |
| Desktop notifications, passwords in the system keyring, Stylix theming | — | ✓ |
| [MCP control](docs/MCP.md) for automation | — | ✓ |
| Interface languages | English | English and Simplified Chinese |

## License

RustyFunPlayer and its native plugin host use [AGPL-3.0-or-later](LICENSE.md). Original MultiFunPlayer code retains [Yoooi's MIT notice](licenses/MultiFunPlayer-Upstream-MIT.txt). Dependencies and assets retain their own licenses; see [provenance](PROVENANCE.md) and [dependency notices](docs/DEPENDENCIES.md).

AI tools were used extensively during development.
