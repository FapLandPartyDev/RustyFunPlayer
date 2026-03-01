# RustyFunPlayer vs. MultiFunPlayer under Wine

The comparison runs MultiFunPlayer 1.32.1 through Wine 11 and Xwayland, and RustyFunPlayer on native Wayland. Both ran on the same Linux laptop. The results describe those two Linux setups.

## Before and after

First, MultiFunPlayer 1.32.1 under Wine; then the same steps in RustyFunPlayer.

![MultiFunPlayer under Wine, then RustyFunPlayer](images/wine-vs-native.gif)

In the recorded Wine session:

- The **source menu** opens as a separate window above the player and covers its title bar.
- A closed menu leaves a **faded copy** behind.
- The **Settings dialog** draws black corners.
- Stray black pixels appear around the toolbar during playback.

RustyFunPlayer opens the menu where you clicked and draws Settings cleanly in its own window.

## Performance on one Linux laptop

<div class="features">
<div class="feature">
<h3>14× faster startup vs. Wine</h3>
<p>0.41 s to the window on native Wayland vs. 5.61 s including Wine startup.</p>
</div>
<div class="feature">
<h3>30× less CPU vs. Wine</h3>
<p>3.7 % of one core on native Wayland vs. 112.9 % under Wine during six-axis playback.</p>
</div>
<div class="feature">
<h3>5.6× less idle memory vs. Wine</h3>
<p>84 MiB on native Wayland vs. 472 MiB including Wine's processes.</p>
</div>
<div class="feature">
<h3>Live values on both setups</h3>
<p>61 fps on native Wayland vs. 55 fps under Wine, with Axis Values open.</p>
</div>
</div>

<div class="compare">

| | MultiFunPlayer 1.32.1 under Wine 11 | RustyFunPlayer on native Wayland |
|---|---:|---:|
| Startup to window | 5.61 s | 0.41 s |
| CPU, idle | 31.7 % | 0.0 % |
| CPU, 6-axis playback | 112.9 % | 3.7 % |
| CPU, playback with Axis Values open | 123.1 % | 26.5 % |
| Memory, idle | 472 MiB | 84 MiB |
| Memory, playback | 494 MiB | 94 MiB |
| Threads / processes | 128 / 11 | 36 / 1 |
| Axis Values frame rate | 55 fps | 61 fps |

</div>

CPU is the share of one core. Memory is proportional set size (PSS). See the [benchmark method and reproduction steps](performance.md).

## Features

RustyFunPlayer covers most Linux-capable sources, outputs and motion features from MultiFunPlayer 1.32.1. PotPlayer is Windows-only, and [C# plugin support](plugins.md) is partial.

**From 1.33** and **from 1.34** refer to features described in the newer releases' public announcements. RustyFunPlayer implemented those features using [public sources](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/PROVENANCE.md#later-features).

### Platform

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| Runs on | Windows; Linux through Wine | Native Linux, x86-64 and ARM64 |
| Display | WPF through Wine and Xwayland | Native Wayland and X11 |
| [NixOS and Home Manager](settings/nix.md) modules with declarative settings and USB serial access | — | ✓ |
| [AppImage](getting-started/install.md#appimage-any-distribution) that updates itself, downloading only what changed | Update notice | ✓ |
| [Doctor](settings/doctor.md): checks device access, portals, ports and detection | — | ✓ |

</div>

### Sources

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| mpv, VLC, MPC-HC/BE, OpenFunScripter, Whirligig | ✓ | ✓ |
| DeoVR, HereSphere, Plex, Jellyfin, Emby | ✓ | ✓ |
| Internal playlist player | ✓ | ✓ |
| PotPlayer | ✓ | — (Windows only) |
| [Web videos](sources/desktop-players.md#web) in a dedicated Chromium window | From 1.33 (Windows WebView2) | ✓ |
| [FapLand](sources/ofs-fapland.md#fapland) | ✓ (requires more setup) | ✓ |
| [EDI games](sources/edi.md), including [CubiLink](sources/edi.md#cubilink-games), under Wine and Proton | — | ✓ |
| [IVE](sources/ive.md) scripts on every axis, not only stroke | — | ✓ |

</div>

### Funlink

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| [Connection offers](settings/funlink.md#offers): detects running players, editors, games, Intiface Central and USB devices and connects in one click | — | ✓ |
| [Detection while the app is closed](settings/funlink.md#detect-while-the-app-is-closed) offers to open it for EDI games and OFS | — | ✓ |
| [Open protocol](settings/funlink.md#for-app-developers) that other apps use to offer a connection | — | ✓ |

</div>

### Outputs

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| Serial, TCP, UDP, WebSocket, pipe and file outputs | ✓ | ✓ |
| Intiface/Buttplug | ✓ | ✓ |
| [The Handy](outputs/handy.md#modes) | HDSP; HSSP and HSP from 1.34 | HSSP, HSP and HDSP |
| [Stop all and Resume](outputs/index.md#stop-everything) for every device at once | — | ✓ |
| [Device limits per source or game](settings/general.md#connections), restored when it connects | — | ✓ |

</div>

### Inputs from other programs

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| [Virtual TCode serial port](sources/inputs.md#virtual-serial-port), also as a real USB serial device | — | ✓ |
| [TCode over UDP, TCP and WebSocket](sources/inputs.md#tcode-network) | — | ✓ |
| [Intiface relay](sources/inputs.md#intiface-relay) for apps that speak Buttplug | — | ✓ |
| [Permission prompts](sources/inputs.md#web-pages) for web pages that want your devices | — | ✓ |

</div>

### Scripts and motion

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| Motion providers, smart limit, speed limit, axis linking | ✓ | ✓ |
| Heatmap, chapters, bookmarks, auto-skip and loops | ✓ | ✓ |
| Local, Stash and XBVR script repositories | ✓ | ✓ |
| [FapTap](scripts.md#faptap) script repository | From 1.33 | ✓ |
| C# plugins | ✓ | Partly ([Plugins](plugins.md)) |

</div>

### Interface and control

<div class="compare">

| | MultiFunPlayer 1.32.1 | RustyFunPlayer |
|---|:---:|:---:|
| Keyboard, mouse, gamepad and TCode shortcuts | ✓ | ✓ |
| [Wayland global shortcuts](settings/shortcuts.md#wayland-global-shortcuts) | — | ✓ |
| [Mixer interface](getting-started/interface.md): channel strips with live limit faders and a 3D device view | — | ✓ |
| [Tray icon](getting-started/interface.md#tray) with playback, axis values and Stop all | — | ✓ |
| Desktop notifications, passwords in the system keyring, [Stylix](settings/interface.md#stylix) theming | — | ✓ |
| [MCP control](settings/general.md#mcp) for scripts and assistants | — | ✓ |
| [Interface languages](settings/general.md#language) | English | English and Simplified Chinese, with regional number and date formats |

</div>

On Windows, use the original [MultiFunPlayer](https://github.com/Yoooi0/MultiFunPlayer) and consider [supporting its author](https://patreon.com/Yoooi).
