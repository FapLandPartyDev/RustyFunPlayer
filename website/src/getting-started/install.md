# Install

RustyFunPlayer needs a Linux desktop (Wayland or X11) with a working **Vulkan** driver, or macOS 11 or later. macOS support is experimental and untested on real Macs; on a Mac, skip to [macOS](#macos-experimental-untested).

## Minimum requirements

| | Needed |
| --- | --- |
| CPU | x86_64 |
| Desktop | Wayland or X11 |
| C library (AppImage) | glibc 2.35 or newer; check with `ldd --version` |
| Graphics | A Vulkan driver: `mesa-vulkan-drivers` on Ubuntu, Mint, Debian and Fedora, `vulkan-radeon` or `vulkan-intel` on Arch, or the NVIDIA driver |

The AppImage was tested on Ubuntu 24.04, Linux Mint 22, Debian 13, Fedora 41 and 43, openSUSE Tumbleweed and Arch Linux. Releases with an older glibc, such as Ubuntu 20.04 or Debian 11, are not supported.

## Recommended: step-by-step installation

Follow the steps below for an AppImage, or use the [NixOS](#nixos-flake) / [Home Manager](#home-manager-flake) modules for a declarative install. These are the recommended installation methods: they let you review each step and configure device access.

For a quick alternative, see the [one-line installers](#one-line-installers).

## AppImage (any distribution)

1. Download the AppImage for your CPU from the [releases page](https://github.com/FapLandPartyDev/RustyFunPlayer/releases).
2. Give it a fixed place and name, make it executable and run it:

   ```sh
   mkdir -p ~/Applications
   mv ~/Downloads/RustyFunPlayer-*.AppImage ~/Applications/RustyFunPlayer.AppImage
   chmod +x ~/Applications/RustyFunPlayer.AppImage
   ~/Applications/RustyFunPlayer.AppImage
   ```

At startup it checks for a newer release. **Update now** downloads only what changed, verifies the signature, replaces the file and restarts. Turn this off or switch to pre-releases in [Settings → General → Updates](../settings/general.md#updates).

### Menu entry and icon

Needed for a launcher entry and for [Wayland global shortcuts](../settings/shortcuts.md#wayland-global-shortcuts) to remember their keys.

The easy way: start the AppImage from its final place, open [Settings → Doctor](../settings/doctor.md#application-menu-appimage), and press **Add to menu** under **Application menu**. It writes the entry to `applications/` and the icons to `icons/` under `$XDG_DATA_HOME` (default `~/.local/share`). If you move the AppImage later, press it again; if the button does not show but the menu entry is broken, delete the old entry and press **Refresh**.

Or by hand, run once:

```sh
id=io.github.faplandpartydev.RustyFunPlayer
app="$HOME/Applications/RustyFunPlayer.AppImage"
tmp=$(mktemp -d) && cd "$tmp"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icons="$data/icons/hicolor/scalable/apps"
mkdir -p "$data/applications" "$icons"
"$app" --appimage-extract "$id.desktop"
"$app" --appimage-extract "$id.svg"
sed -e "s|^Exec=.*|Exec=\"$app\"|" -e "/^Exec=/a TryExec=$app" squashfs-root/$id.desktop > "$data/applications/$id.desktop"
cp squashfs-root/$id.svg "$icons/"
cd - && rm -r "$tmp"
```

## macOS (experimental, untested)

> **Untested on real Macs.** I do not own a Mac. The macOS build has only been checked in a macOS virtual machine, so expect bugs, especially with real hardware, and please report them.

The repository is a [Homebrew](https://brew.sh) tap, so Homebrew installs RustyFunPlayer straight from it.

1. Install Homebrew if you do not have it yet. Open **Terminal** (Applications → Utilities), run this command and follow its instructions:

   ```sh
   /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
   ```

   It may ask for your password and install the Xcode command line tools. At the end it prints commands under **Next steps** that put `brew` on your PATH; run them, then check with `brew --version`.

2. Add the tap and install the app:

   ```sh
   brew tap faplandpartydev/rustyfunplayer https://github.com/FapLandPartyDev/RustyFunPlayer
   brew install --cask faplandpartydev/rustyfunplayer/rustyfunplayer
   ```

   The tap clones the whole repository, a few hundred MB. Homebrew warns that the cask has no checksum; that is expected.

3. Start **RustyFunPlayer** from Applications or Launchpad.

Update with `brew update && brew upgrade --cask rustyfunplayer`; `brew uninstall --zap --cask rustyfunplayer` also removes the settings in `~/Library/Application Support/RustyFunPlayer`.

Without Homebrew, download `RustyFunPlayer-aarch64.dmg` (Apple silicon) or `RustyFunPlayer-x86_64.dmg` (Intel) from the [releases page](https://github.com/FapLandPartyDev/RustyFunPlayer/releases), drag the app into **Applications**, and on the first launch allow it under **System Settings → Privacy & Security → Open Anyway**, because it has no Apple Developer ID.

macOS asks for **Input Monitoring** when you first capture a keyboard or mouse shortcut, and for **Local Network** access when Funlink looks for apps and devices on your network. USB serial devices appear as `/dev/cu.*` and need no extra permission. The [macOS guide](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/docs/MACOS.md) covers devices, the menu bar item and Home Manager on macOS.

## NixOS (flake)

Add the flake input and the module in `flake.nix`:

```nix
{
  inputs.rustyfunplayer.url = "github:FapLandPartyDev/RustyFunPlayer";

  outputs = { nixpkgs, rustyfunplayer, ... }: {
    nixosConfigurations.my-pc = nixpkgs.lib.nixosSystem {
      modules = [
        rustyfunplayer.nixosModules.default
        ./configuration.nix
      ];
    };
  };
}
```

Then enable it in `configuration.nix`:

```nix
{
  programs.rustyfunplayer = {
    enable = true;
    serialSeatAccess = true;   # USB serial devices for the desktop user, see below
  };
}
```

From the folder with `flake.nix`, run `sudo nixos-rebuild switch --flake .#my-pc` (use your configuration's name instead of `my-pc`).

## Home Manager (flake)

Add `rustyfunplayer.homeManagerModules.default` to the `modules` of your `homeManagerConfiguration` (or to `home-manager.sharedModules` on NixOS), then:

```nix
{ programs.rustyfunplayer.enable = true; }
```

Activate with `home-manager switch --flake .#<configuration>` (standalone), or rebuild NixOS if you use Home Manager as a NixOS module. Both modules accept a `settings` block for [declarative configuration](../settings/nix.md). The Nix package never updates itself.

## One-line installers

Prefer the step-by-step installation above, especially the declarative modules on NixOS. These optional shortcuts install for the current user without root access.

### Linux

Requires Bash, curl, standard Linux utilities, and an x86_64 or aarch64 Linux desktop with Vulkan. Downloads the latest stable AppImage to `~/Applications/RustyFunPlayer.AppImage` and adds an icon and desktop menu entry under `$XDG_DATA_HOME` (default `~/.local/share`). Creates missing directories and replaces a previous quick install at those paths. AppImage runtime requirements still apply.

```sh
{{#include ../install/linux.txt}}
```

### NixOS

Requires Bash, curl, and Nix. Resolves the latest stable release tag, then installs that tag's flake into your user profile. Nix supplies the desktop entry and icon; no AppImage compatibility setup is needed. The first install may build from source. Use the modules above for managed updates, settings, and serial access.

```sh
{{#include ../install/nixos.txt}}
```

Both commands download the [installer script](../install/install.sh) completely before executing it. Downloads use HTTPS, timeouts, and retries; a failed download stops installation. The Linux installer stages downloads before replacing installed files and cleans temporary files on exit. This initial AppImage download relies on HTTPS; it does not verify a release signature. In-app updates verify signatures as described above. If the launcher does not appear immediately, log out and back in.

## Try without installing

```sh
nix run github:FapLandPartyDev/RustyFunPlayer
```

## Serial device access

USB TCode devices (OSR2, SR6, …) appear as `/dev/ttyACM*` or `/dev/ttyUSB*`, and your user needs permission to open them. Pick one:

| Option | How |
| --- | --- |
| Ask when needed | Do nothing. On first connect, the system asks for an administrator password. Access lasts until unplug or reboot. Needs `pkexec`, `setfacl` and a running polkit agent; without them use a group below. |
| Desktop user (NixOS) | `programs.rustyfunplayer.serialSeatAccess = true;` |
| Group (NixOS) | `programs.rustyfunplayer.serialUsers = [ "you" ];`, then log out and in. |
| Group (other distros) | `sudo usermod -aG dialout $USER` (Arch: `uucp`), then log out and in. |

[Settings → Doctor](../settings/doctor.md) shows which applies to your system and can grant access with one click.

## Next

[First playback](first-playback.md)
