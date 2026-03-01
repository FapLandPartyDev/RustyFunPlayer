<div class="hero">
<img src="images/icon.svg" alt="" width="88" height="88">
<h1>RustyFunPlayer</h1>
<p class="tagline">Make your device move in sync with videos and games, on Linux, and experimentally on macOS.</p>
<p class="cta">
<a class="button primary" href="getting-started/install.html">Install</a>
<a class="button" href="getting-started/first-playback.html">First playback</a>
<a class="button" href="https://github.com/FapLandPartyDev/RustyFunPlayer/releases">Releases</a>
</p>
</div>

## Install

**Recommended:** follow the [step-by-step install guide](getting-started/install.md), or use the [NixOS / Home Manager modules](getting-started/install.md#nixos-flake) for a declarative install.

Want a quick install instead? These commands install the latest stable release for your user, including a desktop menu entry and icon.

**Linux** (Bash, curl; x86_64 or aarch64):

Download the installer, then run it. The temporary file is removed automatically.

```sh
(
  set -eu
  installer=$(mktemp)
  trap 'rm -f -- "$installer"' EXIT
  curl --fail --location --retry 3 --connect-timeout 20 --max-time 120 \
    --proto '=https' --proto-redir '=https' \
    https://faplandpartydev.github.io/RustyFunPlayer/install/install.sh \
    --output "$installer"
  bash "$installer" linux
)
```

[Prefer a one-liner?](getting-started/install.md#one-line-installers)

**NixOS** (Bash, curl, Nix; may build from source):

```sh
{{#include install/nixos.txt}}
```

The commands download and execute [this installer](install/install.sh). See [requirements, install paths, and update behavior](getting-started/install.md#one-line-installers) before running.

**macOS** (experimental, untested on real Macs; needs [Homebrew](https://brew.sh)):

```sh
brew tap faplandpartydev/rustyfunplayer https://github.com/FapLandPartyDev/RustyFunPlayer
brew install --cask faplandpartydev/rustyfunplayer/rustyfunplayer
```

No Homebrew yet, or never used Terminal? Follow the [macOS steps](getting-started/install.md#macos-experimental-untested). macOS support has only been checked in a virtual machine, so expect bugs.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![The mixer interface with a script playing](images/mixer-overview.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![The classic interface with a script playing](images/mixer-overview-classic.png)

</div>
</div>

Two layouts, same features: the modern **Mixer** and the **Classic** layout of the original. Where the steps or screenshots differ, choose **Mixer** or **Classic**. The guide remembers your choice.

A <strong>funscript</strong> is a file that describes how a device moves over time, matched to a video. Devices with several <strong>axes</strong> move in several ways at once, such as stroking and twisting. RustyFunPlayer follows your video player or game, loads the matching funscripts and drives your devices on every axis.

RustyFunPlayer is an independent, unofficial Linux rewrite of [MultiFunPlayer](https://github.com/Yoooi0/MultiFunPlayer). It is not affiliated with Yoooi, the author of MultiFunPlayer. On Windows, use the original and consider [supporting its author](https://patreon.com/Yoooi).

See the [FAQ](faq.md) for platform support and how the project uses AI tools.

## Linux benchmark with MultiFunPlayer under Wine

One Linux laptop ran MultiFunPlayer 1.32.1 under Wine 11 and RustyFunPlayer on native Wayland. The startup time for MultiFunPlayer includes starting Wine.

<div class="features">
<a class="feature" href="comparison.html">
<h3>14× faster startup vs. Wine</h3>
<p>0.41 s on native Wayland vs. 5.61 s under Wine.</p>
</a>
<a class="feature" href="comparison.html">
<h3>30× less CPU vs. Wine</h3>
<p>3.7 % of one core on native Wayland vs. 112.9 % under Wine during six-axis playback.</p>
</a>
<a class="feature" href="comparison.html">
<h3>5.6× less idle memory vs. Wine</h3>
<p>84 MiB on native Wayland vs. 472 MiB including Wine's processes.</p>
</a>
<a class="feature" href="comparison.html">
<h3>Menus and dialogs on Linux</h3>
<p>See how the same menus and settings appear under Wine and on native Wayland.</p>
</a>
</div>

[See the comparison](comparison.md) or [reproduce the benchmark](performance.md).

## What the Linux port adds

<div class="features">
<a class="feature" href="getting-started/install.html">
<h3>Native Linux app</h3>
<p>Rust and GPUI, no Wine or .NET runtime. Runs on Wayland and X11, on x86_64 and ARM.</p>
</a>
<a class="feature" href="settings/nix.html">
<h3>NixOS and Home Manager</h3>
<p>Install and configure the app through NixOS or Home Manager. The NixOS module can also grant USB serial access.</p>
</a>
<a class="feature" href="getting-started/install.html#appimage-any-distribution">
<h3>AppImage with updates</h3>
<p>One file for any distribution. Updates download only the changed parts and check a signature.</p>
</a>
<a class="feature" href="sources/edi.html">
<h3>EDI games under Proton</h3>
<p>Stands in for the EDI server. Windows games under Proton or Wine reach it directly.</p>
</a>
<a class="feature" href="settings/funlink.html">
<h3>Connection offers</h3>
<p>Detects running players, editors, games, Intiface and USB devices, and optionally apps and Wi-Fi TCode devices on the local network, and offers to connect in one click.</p>
</a>
<a class="feature" href="sources/ive.html">
<h3>IVE on every axis</h3>
<p>Relays the IVE browser extension so the scripts it finds play on all axes, not only stroke.</p>
</a>
<a class="feature" href="sources/inputs.html">
<h3>Inputs for other programs</h3>
<p>A virtual serial port, TCode over UDP, TCP and WebSocket, and an Intiface relay route other apps through your device settings.</p>
</a>
<a class="feature" href="getting-started/interface.html">
<h3>Mixer interface</h3>
<p>Channel strips with live limit faders, a 3D device view, a tray popover, and the classic layout if you prefer it.</p>
</a>
<a class="feature" href="settings/shortcuts.html#wayland-global-shortcuts">
<h3>Desktop integration</h3>
<p>Wayland global shortcuts, gamepads, desktop notifications, Secret Service passwords and Stylix theming.</p>
</a>
<a class="feature" href="settings/doctor.html">
<h3>Doctor</h3>
<p>Checks device access, portals, ports and detection, and tells you the exact fix.</p>
</a>
<a class="feature" href="settings/general.html#mcp">
<h3>Automation</h3>
<p>MCP control lets scripts and assistants read state and operate the app.</p>
</a>
<a class="feature" href="settings/general.html#language">
<h3>Two languages</h3>
<p>English and Simplified Chinese, with numbers and dates in your regional format.</p>
</a>
</div>

## Supported out of the box

| | |
| --- | --- |
| [**Video players**](sources/desktop-players.md) | mpv, VLC, MPC-HC, MPC-BE, built-in player, web pages in Chromium |
| [**VR players**](sources/vr-players.md) | DeoVR, HereSphere, Whirligig |
| [**Editors and games**](sources/ofs-fapland.md) | OpenFunscripter, FapLand, EDI games, IVE |
| [**Media servers**](sources/media-servers.md) | Plex, Jellyfin, Emby |
| [**Devices**](outputs/index.md) | Serial TCode (OSR2, SR6, …), UDP, TCP, WebSocket, Intiface/Buttplug, The Handy |
| [**Script sources**](scripts.md#script-repositories) | Local folders, Stash, XBVR, FapTap |

## Testing status

Bugs may remain. I have mostly verified OSR device playback connected to FapLand, EDI, IVE and the web. These workflows are the most likely to work in practice. The rest has local tests, but has not had extensive real-world usage testing.

The documentation was generated with AI assistance and has been thoroughly proofread, but errors or omissions may remain.

## Safety and disclaimer

RustyFunPlayer moves physical devices. Read this before you connect one.

- **Set limits before you start.** Before your first session, set each axis's [output range, speed limit and auto-home position](axes.md) to values you are comfortable with, then begin with gentle scripts.
- **Stop as soon as anything feels wrong.** You can pause playback, disconnect the output or close RustyFunPlayer at any moment. Do not count on a script, plugin or remote control to stop the device for you.
- **Use it at your own risk.** By using RustyFunPlayer, you accept sole responsibility for your own safety and for how every connected device behaves. Its author is not liable for any injury, damage or other harm of any kind that results from using or misusing it.
- **No warranty.** RustyFunPlayer is provided as is, without any warranty, as stated in its [AGPL-3.0 license](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/LICENSE.md).
