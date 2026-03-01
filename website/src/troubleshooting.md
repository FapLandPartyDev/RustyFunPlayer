# Troubleshooting

First open **[Settings → Doctor](settings/doctor.md)**. It checks most of the problems below and shows the exact fix for your system.

## The app does not start or the window is black

RustyFunPlayer draws with Vulkan.

- Check that `vulkaninfo --summary` lists your GPU. Install your distribution's Vulkan driver (`mesa-vulkan-drivers`, `vulkan-radeon`, `vulkan-intel`, or the NVIDIA driver).
- On non-NixOS systems running the Nix package, use [nixGL](https://github.com/nix-community/nixGL) or the AppImage.
- Run from a terminal to see the error: `rustyfunplayer` or `~/Applications/RustyFunPlayer.AppImage`.
- ``version `GLIBC_2.35' not found``: your distribution is older than the [minimum requirements](getting-started/install.md#minimum-requirements). Upgrade to a newer release of your distribution.

## The device does not move

Check in this order:

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

1. **Source connected?** The source in the top bar has a green dot. If not, see [Sources](sources/index.md).
2. **Script loaded?** The dropdown under each strip's name shows the script, not **No script**. If not, check the file names ([Scripts](scripts.md)) or load one by hand.
3. **Output connected?** The top bar shows *1 output active* or more.
4. **Axis sent?** **Send to outputs** under the strip is on, and the fader band allows enough travel for your device.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

1. **Source connected?** The source tab shows **Connected**. If not, see [Sources](sources/index.md).
2. **Script loaded?** The axis tab's details (chevron at the right of the axis toolbar) show a **File**. If not, check the file names ([Scripts](scripts.md)) or load one by hand.
3. **Output connected?** The output tab shows **Connected**.
4. **Axis sent?** The axis badge under **Output range** is on, and its range allows enough travel for your device.

</div>
</div>

5. **Right profile?** **Settings → Device** has the axis enabled.
6. **Using Intiface?** Scan for your toy and check that the axis playing the script is mapped to an actuator under **Device map**.

## Permission denied on a serial port

Your user may not open `/dev/ttyACM0` / `/dev/ttyUSB0`.

- Click **Allow access now** in Doctor (asks for an admin password; lasts until unplug).
- Or permanently: NixOS `programs.rustyfunplayer.serialSeatAccess = true;`, other distros `sudo usermod -aG dialout $USER` (Arch: `uucp`), then log out and in.
- Already in the group but still denied? Your session started before you joined: log out and in.
- On a minimal Wayland session (Hyprland, Sway) the password prompt needs a polkit agent, for example `hyprpolkitagent`.

## Serial device not listed

- Click **Refresh ports**.
- Run `ls /dev | grep -E "ttyACM|ttyUSB"` before and after plugging in. Nothing new there: try another cable (some are charge-only) or USB port.

## Serial port listed but does not open

- Another program (Arduino IDE, another player, a second RustyFunPlayer) may hold the port. Close it.
- Permission error: see [Permission denied on a serial port](#permission-denied-on-a-serial-port).

## Device stutters

- Lower the output's **Update rate**, or for network outputs use a wired connection or better Wi-Fi.
- Set a small **Additional elapsed time** (output settings).
- The Handy: use **HSSP** mode, see [The Handy](outputs/handy.md).

## VLC does not connect

- VLC's web interface must be on with a password. Mixer's **Launch** sets this up; otherwise enable it in VLC, see [VLC](sources/desktop-players.md#vlc).
- The password must match. Without a Secret Service (GNOME Keyring, KeePassXC), it must be entered again each session.
- Port 8080 also used by FapLand or another app? Change one of them.

## Scripts are not found

- The script must have the video's exact base name: `Movie.mp4` → `Movie.funscript`.
- Scripts in another folder: add the folder as a [local library](scripts.md#local-libraries) with **Recurse subdirectories**.
- Media servers and VR players report their own paths. Add a **Media path modifier** in the source settings to map them.
- Static index? **Rebuild static index** after adding files.

## EDI game does not react

- Status line must show **Listening on localhost:5000**. If the port is taken, Doctor names the program using it.
- Check the game's **Variant** is not **None**.
- Proton games: launch through RustyFunPlayer or Steam; both reach the server.
- On NixOS, Proton games outside Steam need `steam-run`, which RustyFunPlayer uses automatically.

## Running apps are not offered

- **Settings → Funlink → Offer to connect running apps** and the matching **Detect …** option must be on.
- Check you did not answer **Never for this app**; remove it under **Never ask again**.
- Flatpak or container installs cannot see programs outside the sandbox. Run the detector outside, or install natively. Doctor shows the command.

## Devices on the network are not offered

- **Settings → Funlink → Find apps and devices on the local network** must be on. **Settings → Doctor → Funlink on the local network** shows whether RustyFunPlayer listens and how many apps and devices it hears.
- The firewall must accept UDP ports 37420 and 5353. On NixOS, set `programs.rustyfunplayer.funlinkLan.openFirewall = true`.
- Guest networks and access points with client isolation drop multicast. Enter the device's address under **Also ask these addresses**.
- The device must announce itself with Funlink, for example with the [Funlink C library](https://github.com/FapLandPartyDev/funlink/tree/main/c). Otherwise add a [network output](outputs/network.md) by hand.

## Window placement on Wayland

Wayland compositors decide placement, stacking and resizing, so **Always on top** and **Remember window location** have no effect there. Use a window rule. Hyprland example:

```lua
hl.window_rule({
  match = { class = [[io\.github\.faplandpartydev\.RustyFunPlayer]], initial_title = "RustyFunPlayer" },
  float = true,
  pin = true,
})
```

## Global shortcuts do nothing

- Install a portal backend with global shortcuts: KDE Plasma, GNOME 48+, or `xdg-desktop-portal-hyprland`. Log in again afterwards.
- Click **Apply global shortcuts**. On Hyprland, bind the copied ID (see [Shortcuts](settings/shortcuts.md#wayland-global-shortcuts)).
- AppImage: add the menu entry with **Add to menu** in [Doctor](settings/doctor.md#application-menu-appimage) or by hand ([Install](getting-started/install.md#menu-entry-and-icon)).

## No tray icon

Your panel needs a StatusNotifierItem tray: Waybar's `tray` module, KDE Plasma, or the AppIndicator extension on GNOME.

## Passwords are not remembered

Install and start a Secret Service provider: GNOME Keyring, or KeePassXC with Secret Service integration enabled.

## Settings do not stick

Settings shows **Nix-managed settings**: your profile comes from Nix. Change `programs.rustyfunplayer.settings` and rebuild. See [NixOS and Home Manager](settings/nix.md).

## IVE Companion lost its port

The IVE relay moves the Companion to port 47279. To give it back, turn off **Settings → Funlink → Relay IVE to play every axis**. Already uninstalled RustyFunPlayer? See [IVE](sources/ive.md#turn-it-off).

## Reporting a bug

1. Set **Settings → General → Log level** to **Debug**.
2. Reproduce the problem.
3. **Doctor → Open debug log** and attach `application.log` (check it for personal paths first).
4. [Open an issue](https://github.com/FapLandPartyDev/RustyFunPlayer/issues) with your distribution, desktop, version, source and output.

Report RustyFunPlayer problems here, not to the original MultiFunPlayer project.
