# FAQ

## Platforms

### Is there a macOS build?

Yes, but it is experimental and untested on real Macs. I do not own a Mac: the build has only been checked in a macOS virtual machine. Install it with Homebrew as described under [Install → macOS](getting-started/install.md#macos-experimental-untested). If you have a Mac and run into problems, please report them; see [Contributing](contributing.md).

### Is there a Windows build?

No, and please do not publish one. On Windows, use the original [MultiFunPlayer](https://github.com/Yoooi0/MultiFunPlayer) and consider [supporting its author](https://patreon.com/Yoooi). A Windows build would be possible code-wise, but it would only draw users away from the original.

### Android or iOS?

There are no Android or iOS builds. A mobile port could reuse the motion engine, script parser and TCode code in `rfp-core`. It would need a mobile interface, platform-specific device connections and testing on real devices. See [Contributing](contributing.md) if you want to help.

### Steam Deck, Flatpak, Snap?

There is no Flatpak or Snap package. Use the [AppImage](getting-started/install.md#appimage-any-distribution) or [Nix](getting-started/install.md#nixos-flake). A Flatpak sandbox would also block game and app detection.

### Wayland or X11?

Both, natively. Wayland compositors decide window placement; see [Troubleshooting](troubleshooting.md#window-placement-on-wayland).

## The project

### Is this the official MultiFunPlayer?

No. RustyFunPlayer is an independent, unofficial rewrite for Linux, with experimental macOS support. Yoooi, the author of MultiFunPlayer, is not involved. Report RustyFunPlayer bugs [here](https://github.com/FapLandPartyDev/RustyFunPlayer/issues), never to the original project.

### Was it made with AI?

Yes. AI tools were used extensively during development. For behavior inherited from MultiFunPlayer, the project uses tests that compare against the public 1.32.1 reference. See the [provenance notes](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/PROVENANCE.md).

The documentation was also generated with AI assistance and has been thoroughly proofread, but errors or omissions may remain.

### Is it free?

Yes. It is open source under [AGPL-3.0-or-later](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/LICENSE.md).

## Using it

### How thoroughly has it been tested?

Bugs may remain. I have mostly verified OSR device playback connected to FapLand, EDI, IVE and the web. These workflows are the most likely to work in practice. Other features have local tests, but have not had extensive real-world usage testing. A listed feature or passing test does not guarantee that every setup works.

### Can I bring my Windows settings?

Yes, a MultiFunPlayer 1.32.1 profile can be imported once. See [Import a Windows profile](settings/index.md#import-a-windows-profile).

### Do MultiFunPlayer C# plugins work?

Some do through the bundled .NET plugin host. Compatibility depends on the APIs, dependencies and controls the plugin uses. See [Plugins](plugins.md) for what has been tested.

### Which devices work?

Serial and Wi-Fi TCode devices (OSR2, SR6, SSR1, …), everything Intiface Central supports, and The Handy. See [Outputs](outputs/index.md).

### My Bluetooth toy is not found.

RustyFunPlayer reaches Bluetooth toys through [Intiface Central](outputs/intiface.md), which handles Bluetooth itself.

### The window only updates at 30 FPS when it is not focused.

That is on purpose. While RustyFunPlayer is in the background, its window redraws at most 30 times a second to save CPU, GPU and battery; you rarely watch it closely then. Only the drawing is slowed: devices still receive every update at their output's full rate, so motion is not affected.

To turn it off, untick **Settings → General → Limit background FPS**. It applies at once. In Nix: `programs.rustyfunplayer.settings.throttle_background_fps = false;`.

### Does it update itself?

The AppImage does, when you agree. The Nix package never does; update it through Nix.

### Does it send data anywhere?

- **Updates.** The AppImage checks GitHub at startup by default. Turn this off in [Settings → Updates](settings/general.md#updates).
- **Integrations.** Media and device connections contact the sites, servers and devices you use. [Handy HSSP](outputs/handy.md#modes) uploads scripts to Handy Hosting.
- **Local access.** Listeners stay local. Websites can [ask to control devices](sources/inputs.md#web-pages) through your browser. [Launching VLC](sources/desktop-players.md#vlc) can expose its password to other local users.

### Where are my settings and logs?

See [Where settings are stored](settings/index.md#where-settings-are-stored).

### Something does not work.

Open [Settings → Doctor](settings/doctor.md), then [Troubleshooting](troubleshooting.md).
