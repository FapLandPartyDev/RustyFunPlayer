# macOS

> **Experimental and untested.** The macOS build has never been used on a real
> Mac. It builds, its test suite passes, and the app, its menu bar item,
> shortcuts and a USB serial device were checked only in a macOS virtual
> machine. Expect bugs, especially with real hardware, Bluetooth devices,
> gamepads and Apple silicon, and please report them.

RustyFunPlayer targets macOS 11 or later, on Intel and Apple silicon Macs. It
uses the same code as on Linux; this page covers what differs.

## Install

This repository is a [Homebrew](https://brew.sh) tap: its `Casks` folder
holds the cask that installs the app.

1. Install Homebrew if you do not have it yet. Open **Terminal** (in
   Applications → Utilities), run the command below and follow its
   instructions. It may ask for your password and to install the Xcode command
   line tools. At the end it prints a few commands under **Next steps** that put
   `brew` on your PATH; run them, then check with `brew --version`.

   ```sh
   /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
   ```

2. Add this repository as a tap. Homebrew clones the whole repository, so the
   first tap downloads a few hundred MB.

   ```sh
   brew tap faplandpartydev/rustyfunplayer https://github.com/FapLandPartyDev/RustyFunPlayer
   ```

3. Install the app:

   ```sh
   brew install --cask faplandpartydev/rustyfunplayer/rustyfunplayer
   ```

   Homebrew warns that the cask has no checksum: the disk images are built
   after the cask is committed, so the cask relies on the HTTPS download from
   this repository's releases instead.

4. Start **RustyFunPlayer** from Applications or Launchpad.

`brew update && brew upgrade --cask rustyfunplayer` installs new releases, and
`brew uninstall --zap --cask rustyfunplayer` removes the app with its
settings. The app has no Apple Developer ID signature, so the cask lifts the
quarantine mark from the app it installs; otherwise macOS would refuse to open
it. Right after a new release, its disk images may take up to an hour to
appear; if the install fails with a 404, try again later.

Without Homebrew, download `RustyFunPlayer-<arch>.dmg` for your Mac
(`aarch64` for Apple silicon, `x86_64` for Intel) from the
[releases page](https://github.com/FapLandPartyDev/RustyFunPlayer/releases),
open it and drag **RustyFunPlayer** into **Applications**. The first launch
shows a warning; open **System Settings → Privacy & Security**, click **Open
Anyway** next to RustyFunPlayer, and confirm. Run it from Applications, not
from the disk image or Downloads: macOS runs apps there from a temporary copy
and forgets their permissions. The Doctor page reports this under **App
location**.

Settings live in `~/Library/Application Support/RustyFunPlayer`, next to
`Plugins` and `Logs`. The app does not update itself on macOS.

## Permissions

macOS asks once for each of these when the feature first needs it.

| Feature | Permission |
|---|---|
| Keyboard and mouse shortcuts while another app is in front | **Input Monitoring** |
| Funlink offers from apps and devices on the local network | **Local Network** |
| Saved passwords and keys | Keychain access for RustyFunPlayer |

Allow Input Monitoring under **System Settings → Privacy & Security → Input
Monitoring**, then restart the app. Without it, shortcuts work only while a
RustyFunPlayer window is focused. Settings → Doctor shows the current state.

## Devices

- **Serial (TCode) devices** appear as `/dev/cu.*` ports, such as
  `/dev/cu.usbserial-…` or `/dev/cu.usbmodem…`. macOS opens them for every
  user, so no group or password is needed. macOS includes drivers for FTDI,
  CH34x and CDC ACM adapters; some older CP210x boards need the
  manufacturer's driver. macOS cannot use mark or space parity or 1.5 stop
  bits.
- **Bluetooth and other Buttplug devices** connect through
  [Intiface Central](https://intiface.com/central/), which runs on macOS. Add
  an Intiface output as on Linux.
- **Gamepads** work through the system's game controller support, including
  Xbox and DualSense controllers.
- **The virtual serial port** for other programs is a pseudo-terminal, by
  default at `$TMPDIR/rustyfunplayer-<uid>/tcode`. Creating a USB serial
  device needs a Linux USB gadget and is not available on macOS.

## Menu bar and windows

With **Settings → Appearance → Tray icon** on, RustyFunPlayer adds a menu bar
item. Click it for the mixer, or Control-click it for the menu. **Always on
top**, the compact window width and window position restore work as on X11.

## Home Manager

On macOS, the Home Manager module manages settings only. It writes
`programs.rustyfunplayer.settings` to
`~/Library/Application Support/RustyFunPlayer/managed-settings.json`, which
the app reads at startup; `package` defaults to `null`. With
`gameDetection.service.enable`, it runs the detector from
`/Applications/RustyFunPlayer.app` as a launchd agent at login.

## Build from source

On a Mac with the Xcode command line tools (`xcode-select --install`),
[rustup](https://rustup.rs) and Python 3.11 or newer:

```sh
python3 tools/macos/bundle.py
```

It builds `.artifacts/macos/RustyFunPlayer.app` and
`RustyFunPlayer-<arch>.dmg` for this Mac's architecture; pass
`--target aarch64-apple-darwin` or `--target x86_64-apple-darwin` for the
other one. With the .NET 10 SDK installed it also bundles the plugin helper
and its runtime. GPUI compiles its Metal shaders at startup, so the full Xcode
app is not needed.

Sign releases with one persistent identity: set `RFP_CODESIGN_IDENTITY` to
its SHA-1, or pass `--sign`. macOS ties Input Monitoring and Keychain access
to the signature, and an ad hoc signature changes with every build, so users
would have to allow the app again after each update. Without an Apple
Developer ID, `tools/macos/signing_identity.sh DIRECTORY` creates a
self-signed identity (on macOS or Linux) as `macos-codesign.p12` plus its
password; keep both and use them for every release.

## Releases

Publishing a GitHub release starts `.github/workflows/macos.yml`. On GitHub's
Apple Silicon Macs it builds both architectures (Intel as a cross build),
signs them with the release identity, checks that the designated requirement
names the certificate, starts the native build once, and attaches
`RustyFunPlayer-aarch64.dmg` and `RustyFunPlayer-x86_64.dmg` to the release.
Run it by hand (workflow dispatch with the tag) to rebuild a release's disk
images.

It needs these repository secrets:

| Secret | Content |
|---|---|
| `MACOS_CODESIGN_P12` | base64 of `macos-codesign.p12` |
| `MACOS_CODESIGN_PASSWORD` | its password |

`tools/macos/ci_keychain.sh` holds the keychain steps, so they can be tried on
any Mac.

`Casks/rustyfunplayer.rb` names the workspace version and is generated by
`tools/macos/cask.py`. Rerun it whenever the version in `Cargo.toml` changes;
the `homebrew-cask` pre-commit hook fails until the two match. Taps follow the
main branch, so `brew upgrade` offers the new version as soon as the bump is
pushed.

`tools/macos/make_icns.py` renders `assets/icon.svg` into
`assets/macos/RustyFunPlayer.icns`; run it after changing the icon.

## Develop on Linux

Linux checks compile the macOS code paths too:
`cargo clippy --target x86_64-apple-darwin` works from Linux when the macOS
SDK headers are available, for example from Nix:

```sh
nix build --impure --expr '(import (builtins.getFlake "nixpkgs") { system = "aarch64-darwin"; }).apple-sdk_15.src'
```

Point `SDKROOT` and `CFLAGS_x86_64_apple_darwin="-isysroot …"` at the result
and use an unwrapped clang as `CC_x86_64_apple_darwin`. Linking and running
need macOS.

To run the app, an x86_64 macOS virtual machine on QEMU with
[reims-vgpu](https://github.com/steelbrain/reims-vgpu) gives macOS a Metal GPU
on a Linux host with a Vulkan driver, which GPUI needs. QEMU's `usb-serial`
device appears in macOS as an FTDI port, so a TCode device emulator on the
host, such as `rfp-sr6-emu --tcp`, can stand in for hardware:

```sh
-chardev socket,id=sr6,host=127.0.0.1,port=8100,reconnect-ms=1000 \
-device usb-serial,bus=xhci.0,chardev=sr6
```

Apple's license allows macOS only on Apple hardware. A Mac, or a macOS VM on
one, is the supported way to test.
