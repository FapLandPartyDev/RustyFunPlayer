# NixOS packaging status

The locked flake evaluates for x86_64-linux and aarch64-linux. An x86_64 package checkpoint built successfully with its configured core, adapter, IPC and script-file tests and rendered its native GPUI window using Nix Mesa 26.3.0. A booted NixOS guest also installed that checkpoint through the module, verified selective serial-group membership, and exercised the real GPUI connect, play, pause and seek controls against native mpv. This is scoped runtime evidence; outgoing mpv command formatting and device definitions have continued changing since that package checkpoint.

The core test suite also passed in a separate ARM GNU/glibc build executed under QEMU, including exact provider and media-time fixtures. Direct Rust math probes matched all 153,098 original x64 calls against the flake's pinned ARM glibc. The earlier ARM musl probe failed finite comparisons and does not establish support for musl. Neither cross-evaluation nor core emulation establishes a complete ARM application or NixOS runtime pass; native desktop and integration checks remain required. The quality workflow includes a native ARM Linux runner for those checks.

The package uses the Rust toolchain pinned in `rust-toolchain.toml`, the Cargo lockfile, native X11/Wayland libraries and the system Vulkan driver. HTTPS and secure WebSocket clients use rustls with the platform root certificates (`SSL_CERT_FILE` and `SSL_CERT_DIR` are honored); the application no longer links OpenSSL. It contains no Wine or WindowsDesktop runtime. The application font is embedded; installation paths do not need to be writable.

Development commands (the application is still incomplete):

```sh
nix develop
nix build
nix run
```

The optional NixOS module adds the application and grants serial access only to explicitly listed users:

```nix
{
  imports = [ inputs.rustyfunplayer.nixosModules.default ];
  programs.rustyfunplayer = {
    enable = true;
    serialUsers = [ "your-user" ];
  };
}
```

New group membership takes effect after signing out and back in. Prefer the stable `/dev/serial/by-id/` path when available. Device permissions stay under NixOS/udev ownership; the application does not make device nodes globally writable.

Set `serialSeatAccess = true;` to give USB serial devices to whoever is signed in at the local desktop instead. logind adds an ACL for that session's user when it starts and moves it on a user switch, so it needs no group, no re-login and no password. Remote sessions and other users get nothing.

Without either option, opening a port the user cannot access asks for an administrator password through polkit and grants that user an ACL on the device node until it is unplugged or the system restarts. This needs `security.polkit.enable` and a running polkit authentication agent. Full desktop environments start one; window managers such as Hyprland or Sway need one started, for example `services.hyprpolkitagent.enable` in Home Manager. Home Manager cannot grant device access itself, so Home Manager-only setups use the polkit prompt or a system-level option above.

[`serial_polkit_access.py`](../tools/gui/serial_polkit_access.py) tests this prompt against an emulated USB serial port. `dummy_hcd` and `g_serial` provide `/dev/ttyACM0`, and `socat` connects it to the SR6 emulator. It covers a wrong password, a cancelled prompt, a granted ACL, reuse of that ACL and its removal on replug. A test-only `pkttyagent` answers each prompt, so no dialog reaches the desktop. The script needs sudo and must run outside any no-new-privileges sandbox.

No other feature needs elevated rights. Every listener binds loopback only, except Funlink discovery on the local network while `settings.funlink.lan` is on (see [Connection offers and game detection](#connection-offers-and-game-detection)), so the firewall needs no opening otherwise, and the default EDI port 5000 is unprivileged; ports below 1024 are refused with a message instead of elevating the application. Gamepads use the uaccess ACLs that logind already grants for joysticks. Bluetooth devices are reached through Intiface, which handles its own access.

## Declarative settings

Set `programs.rustyfunplayer.settings` in NixOS for a system-wide profile.
For a per-user profile, import the Home Manager module in that user's configuration.

```nix
{
  imports = [ inputs.rustyfunplayer.homeManagerModules.default ];
  programs.rustyfunplayer = {
    enable = true;
    settings = {
      language = "zh-Hans";
      regional_format = "system";
      orientation = "horizontal";
      allow_window_resize = true;
      mpv_auto_connect = true;
      logging = {
        level = "info";
        json = false;
      };
    };
  };
}
```

With the NixOS module, use the same `settings` block under `programs.rustyfunplayer`.
Set `package = null;` in Home Manager if the app is already installed through NixOS or a Linux archive.
Rebuild with `nixos-rebuild switch` or activate with `home-manager switch`, then restart RustyFunPlayer.
Standalone Home Manager can also manage settings on other Linux distributions.

The settings attribute set uses the same keys, nested objects and values as the native `settings.json`.
Convert an existing profile with `builtins.removeAttrs (builtins.fromJSON (builtins.readFile ./settings.json)) [ "schema" ]`,
or copy individual fields into Nix. Removing `schema` lets the app use its current native schema version.
New JSON settings fields work without changes to either module.
`language` is `system` or a translated language (`en`, `zh-Hans`); the app refuses to start with any other value.
`regional_format` sets how numbers and dates are written: `system` follows `LC_NUMERIC` and `LC_TIME`, any BCP 47 locale such as `fr-FR` overrides both.
Keep credentials out of this attribute set because the Nix store is readable by local users.
Enter credentials through the app's existing credential-store workflows.

RustyFunPlayer looks for `rustyfunplayer/managed-settings.json` under `$XDG_CONFIG_HOME` first
(default `$HOME/.config`), then in `$XDG_CONFIG_DIRS` (default `/etc/xdg`).
If you set `XDG_CONFIG_DIRS`, include `/etc/xdg` to load the NixOS module's profile.
The first managed file supplies the whole profile. Omitted fields use application defaults.
Changes made in the app last for the session while a managed profile is active, except the never-ask and always-connect answers described under [Connection offers and game detection](#connection-offers-and-game-detection).
Set `settings = null;` to remove a module's managed profile on the next activation.
With no managed profile, the app resumes reading and writing its usual `settings.json`.
The `--portable` flag uses the writable profile beside the executable.

### Media sources

Each kind's own settings, such as `vlc` or `fapland`, hold its first source; `visible = true` lists it. Further sources of a kind, which accepted Funlink offers add for services on other addresses, go under `source_instances`, keyed by a number from 1. Name sources in `source_names`, where a source is written as its kind, followed by `:` and the number of an added source. Sources are listed in the order of `source_order`, which dragging tiles on the mixer interface's Source page also sets; sources it leaves out follow by kind, each kind's first source before the ones added to it:

```nix
programs.rustyfunplayer.settings = {
  fapland = { visible = true; endpoint = "ws://127.0.0.1:8080/ofs"; auto_connect = true; };
  vlc = { visible = true; endpoint = "127.0.0.1:8080"; };
  source_instances.vlc."1".endpoint = "192.168.1.20:8080";
  source_names = { vlc = "Desktop VLC"; "vlc:1" = "Living room VLC"; };
  source_order = [ "vlc:1" "fapland" ];
};
```

DeoVR and HereSphere use their remote control port, `23554` by default. Point them at a headset by its address:

```nix
programs.rustyfunplayer.settings = {
  deovr = { visible = true; endpoint = "192.168.1.20:23554"; auto_connect = true; };
  heresphere = { visible = true; endpoint = "192.168.1.20:23554"; };
};
```

`source_instances` accepts `ofs`, `fapland`, `vlc`, `mpc`, `whirligig`, `deovr`, `heresphere`, `emby`, `jellyfin` and `plex`. Set `funlink.manual_services = true` to also add them in the app with **Add another**. Shortcuts that name a kind act on its connected source, else the selected one, else its first listed one.

**Launch** on the mixer interface's Source page starts a source's app, then connects the source as soon as the app answers, without asking.

The default VLC launch command and custom commands that use `%password%` pass the password on the command line, where other local users may be able to read it. On a shared computer, set `source_launch.vlc.enabled = false;` and [configure VLC in its own preferences](../website/src/sources/desktop-players.md#vlc) before starting it yourself.

A source without a `source_launch` entry uses the default below if its address is local.

| Source | Default |
| --- | --- |
| VLC | `vlc`, else the `org.videolan.VLC` Flatpak, with `--extraintf=http --http-host=%host% --http-port=%port% --http-password=%password%` |
| OFS | `OpenFunscripter` on `PATH`, its menu entry, else the newest `OFS-*.AppImage` in `~/Applications`, `~/AppImages`, `~/.local/bin` or `~/Downloads` |
| FapLand | Its **Fap Land** menu entry, else the newest `Fap Land-*.AppImage` in the same folders |
| IVE | `ive-companion` on `PATH`, else the `io.iveplay.companion` Flatpak |
| Whirligig | `steam://rungameid/451650` when it is installed through Steam |
| Emby, Jellyfin, Plex | Their web app at the server address, in the default browser |

MPC-HC runs only on Windows and has no default. DeoVR and HereSphere usually run on a standalone headset and have none either. Key `source_launch` like `source_names`. `command` is a shell command; `%host%`, `%port%`, `%password%` and `%url%` stand for the source's address and VLC password, each passed as one word. `enabled = false` makes **Launch** only connect:

```nix
programs.rustyfunplayer.settings.source_launch = {
  vlc.command = "flatpak run org.videolan.VLC --extraintf=http --http-port=%port% --http-password=%password%";
  fapland.command = "'/opt/Fap Land.AppImage'";
  "vlc:1".enabled = false; # a VLC on another computer: only connect
};
```

The **Change icon…** item of a tile's menu, or a click on the icon in its settings, shows a PNG, JPEG, BMP or ICO file in place of the source's icon. `source_icons` holds them, keyed like `source_names`. A game's icon is the `icon` of its entry in `edi.games`:

```nix
programs.rustyfunplayer.settings.source_icons = {
  vlc = "/home/me/Pictures/vlc.png";
  "vlc:1" = "/home/me/Pictures/living-room.png";
};
```

### Outputs

Outputs are listed in the order of `output_order`, which dragging cards by their name on the mixer interface's Outputs page also sets. Each entry names an output by its `kind` and the `index` of an added output, from 0; listed outputs it leaves out follow by kind:

```nix
programs.rustyfunplayer.settings.output_order = [
  { kind = "tcp"; index = 1; }
  { kind = "serial"; index = 0; }
];
```

### Connection offers and game detection

RustyFunPlayer listens for applications that announce themselves over [Funlink](FUNLINK.md), such as FapLand, and for running EDI games, OpenFunscripter, mpv, VLC, MPC-HC or MPC-BE, Intiface Central and USB serial devices found by its detector. It offers each one in a card. All are on by default:

```nix
programs.rustyfunplayer = {
  settings.funlink = {
    enabled = false; # no connection offers, no Funlink port
    detect_games = false; # no EDI game cards
    detect_ofs = false; # no card for a running OpenFunscripter
    detect_mpv = false; # no card for an mpv with an IPC socket
    detect_devices = false; # no card for a plugged-in USB serial device
    detect_players = false; # no card for a VLC or MPC with its web interface on
    detect_intiface = false; # no card for a running Intiface Central
    manual_services = true; # offer "Add another" for further sources of a kind
    never_ask = [ { id = "edi-0123456789abcdef"; name = "Castle of Temptation"; } ];
    # connect these apps and games without asking; while another source plays, ask to switch
    always_connect = [ { id = "iveplay-bridge"; name = "IVE"; } { id = "edi-fedcba9876543210"; name = "Another EDI game"; } ];
    remember = false; # Connect or Play asks again next time (default true)
    sound = true; # chime when an app or game is offered (default false)
    notify = true; # also offer it in a desktop notification (default false)
    animate = false; # show the card without its entrance animation (default true)
    lan = true; # also offer apps and devices that announce themselves on the local network (default false)
    lan_hosts = [ "192.168.2.40" "10.0.0.7:37421" ]; # also ask these addresses, an IP or IP:port, every 5 seconds
  };
  # Detects EDI games and OpenFunscripter while the app is closed and offers to open it.
  gameDetection.service.enable = true;
};
```

With `lan = true`, the app also listens for peers on other machines of the local network, such as a TCode device with Wi-Fi, over DNS-SD on UDP port 5353 and the Funlink beacon on UDP port 37420, IPv4 only. Anyone on the network can announce, so it is off by default, and the card shows the peer's address. The NixOS firewall drops these packets unless you open the ports:

```nix
programs.rustyfunplayer.funlinkLan.openFirewall = true; # opens UDP 5353 and 37420
```

Home Manager cannot open firewall ports, since the firewall is system configuration. On a Home Manager-only setup, open UDP 5353 and 37420 in the system configuration, for example with `networking.firewall.allowedUDPPorts = [ 5353 37420 ];`, or enter the devices in `lan_hosts`: the app queries those addresses directly, and the firewall lets their answers back in as replies.

While the [IVE](IVE.md) Companion is installed, the detector also relays IVE's browser extension to it, so RustyFunPlayer plays every axis of the scripts IVE loads. It moves the Companion to `companion_port` by itself. With the service, the service relays; without it, the detector starts at login through an XDG autostart entry. To keep IVE as it is:

```nix
programs.rustyfunplayer = {
  settings.ive = {
    enabled = false; # on by default
    companion_port = 47279; # where the bridge moves the IVE Companion (default)
    feed_port = 47278; # where the bridge offers its feed (default)
  };
  # The IVE source that plays the feed, listed in the Sources list.
  settings.ive_source = { visible = true; endpoint = "ws://127.0.0.1:47278/ofs"; };
};
```

The service is a systemd user unit, `rustyfunplayer-detect.service`, in the graphical session. The **Never for this app** and **Remove** choices made in the app are kept in `rustyfunplayer/never-ask.json` beside the usual `settings.json` and applied over the `never_ask` list of the profile, managed or not. **Connect** or **Play** on a card and its **Remove** under **Always connect** are kept the same way in `rustyfunplayer/always-connect.json` over `always_connect`, so neither a managed profile nor a second instance saving its settings loses them. Removing an entry the profile supplies keeps it removed; removing one added in the app lets the profile supply it again.

### Inputs from other programs

A virtual TCode serial port, UDP, TCP and WebSocket TCode listeners and an Intiface relay let programs that drive only their own device play through RustyFunPlayer. See [Inputs](INPUTS.md):

```nix
programs.rustyfunplayer.settings.inputs = {
  virtual_serial.enabled = true; # $XDG_RUNTIME_DIR/rustyfunplayer/tcode, or set `path`
  # virtual_serial.mode = "usb_gadget"; # a real /dev/ttyACM*, with usbSerialGadget = true below
  intiface_relay = { enabled = true; port = 12345; axes = [ "L0" "R0" ]; };
  tcode_network = { enabled = true; udp_port = 8000; tcp_port = 8000; };
};
# programs.rustyfunplayer.usbSerialGadget = true; # creates that device at boot, no password prompt
```

## Optional runtime companions

By default the package wrapper puts mpv and Chromium on the application's search path and points the plugin loader at the bundled .NET helper and runtime. Together they account for most of the closure. Each can be left out in both the NixOS and the Home Manager module:

```nix
programs.rustyfunplayer = {
  enable = true;
  withMpv = false;        # use mpv from PATH or settings.mpv_executable
  withChromium = false;   # use a browser from PATH or settings.web.executable
  withPluginHost = false; # no C# plugins unless RFP_DOTNET and RFP_PLUGIN_HOST_DLL are set
  settings = {
    mpv_executable = "/run/current-system/sw/bin/mpv";
    web.executable = "/run/current-system/sw/bin/chromium";
  };
};
```

Without the bundled mpv or Chromium, RustyFunPlayer looks for `mpv` and `chromium` on the session's `PATH`, or uses the executables configured in its settings (`mpv_executable` and `web.executable`, also available through `programs.rustyfunplayer.settings`). Without the plugin helper the application still runs, but loading a C# plugin fails unless `RFP_DOTNET` and `RFP_PLUGIN_HOST_DLL` point to a separately installed helper. The installed package is exposed read-only as `programs.rustyfunplayer.finalPackage`. Outside the modules, use `rustyfunplayer.override { withMpv = false; withChromium = false; withPluginHost = false; }`. These options only change a small wrapper around the Rust build, which is shared by every combination and available as `rustyfunplayer.unwrapped`.

The modules override the package only for options changed from their defaults. With all defaults, any `package`, including one from another flake revision, an overlay or a wrapper, is installed unchanged. Disabling a companion needs a package built from this flake's `nix/package.nix`; a custom `package` that does not accept the corresponding override argument fails the module assertion.

### Interface and theme

`interface.style` selects the `classic` layout or the `modern` mixer. Both offer the same features. The Nix package defaults to `classic`, so it skips the first start page that other installs show to choose a layout; set `RFP_DEFAULT_INTERFACE_STYLE` to change that default. The mixer shows each axis as a channel strip: a two-handle fader sets the axis's output limits live, the level inside it shows the current position, and a meter shows the speed. A 3D view of the device moves with the axes. `interface.tray` adds a status notifier icon whose popover shows playback, axis values and outputs, with a stop action that pauses playback and disconnects every output.

The mixer follows Material 3. A `seed` color generates every color role, and `dark` selects the dark or light scheme. Any role in `colors` overrides the generated color with `#rrggbb` or `#rrggbbaa`: `primary`, `on_primary`, `primary_container`, `on_primary_container`, `secondary`, `on_secondary`, `secondary_container`, `on_secondary_container`, `tertiary`, `on_tertiary`, `tertiary_container`, `on_tertiary_container`, `error`, `on_error`, `error_container`, `on_error_container`, `surface`, `surface_dim`, `surface_bright`, `surface_container_lowest`, `surface_container_low`, `surface_container`, `surface_container_high`, `surface_container_highest`, `on_surface`, `on_surface_variant`, `outline`, `outline_variant`, `inverse_surface`, `inverse_on_surface`, `inverse_primary`, `success` and `warning`. The same options are under **Settings → Appearance** in the mixer.

```nix
programs.rustyfunplayer.settings.interface = {
  style = "modern";
  tray = true;
  modern = {
    seed = "#0061a4";
    dark = true;
    colors.primary = "#9ecaff";
  };
};
```

`modern.font` selects an installed font family instead of the bundled Roboto, and `modern.base16` takes a base16 palette (`base00` to `base0F`) instead of a seed. Background shades become the surfaces, `base0D` the primary accent, `base0C` and `base0E` the secondary and tertiary accents, `base08` errors, and the accents color the mixer strips.

### Stylix

When [Stylix](https://github.com/danth/stylix) is enabled with its default `autoEnable`, the NixOS and Home Manager modules color the mixer and tray with the Stylix palette and polarity, and use the Stylix sans-serif font. Set `programs.rustyfunplayer.stylix.enable = false;` to opt out.

The modules write these values to `rustyfunplayer/theme.json` rather than the managed profile, so settings changed in the app are still saved. The file takes precedence over the colors and font in **Settings → Appearance** in the mixer, which names its source and disables the controls it supplies. The running app applies a changed file at once, so `home-manager switch` recolors it without a restart. Any program can write the same file with the keys `source`, `base16`, `seed`, `dark`, `colors` and `font`.

## Importing a Windows profile

To import a Windows 1.32.1 profile on first launch, put `MultiFunPlayer.config.json` beside the Linux `settings.json` location. The import runs when the native settings file is absent. It saves a private copy and preserves the original file. Device definitions and supported Serial, TCP, UDP, Pipe, WebSocket, File, The Handy and Buttplug.io settings carry over. Choose a Linux recording folder for any imported File target that used a Windows path. File retains its Auto-connect preference and records only after a manual Connect. Select the native Serial port and review device and motion settings before enabling automatic connection for a device output. [Device migration](../parity/evidence/original-profile-import-linux/README.md) · [File migration](../parity/evidence/file-profile-import-linux/README.md)

Imported Handy targets use HDSP and require re-entry of authorized credentials in the native settings. Review their axis ranges before connecting because native HDSP applies the imported bounds. Recreate ambiguous Buttplug mappings such as Rotate and Position using the native actuator list after verifying which device and actuator they should control.

VLC uses the desktop session's Secret Service to restore its Lua HTTP password. A shell, window manager or minimal desktop session without Secret Service can still connect when you enter the password for that session. Enable and unlock your desktop's credential store for automatic connection after a restart. The endpoint is saved in the application settings. The password is stored in the desktop vault.

## Native Wayland and Hyprland

Launch RustyFunPlayer from the Wayland session. MPV IPC, script matching, Serial and the other output adapters work independently of the display server. Focused keyboard and mouse gestures work directly on Wayland. Mouse shortcuts receive buttons, motion and scrolling while the app is active. Background mouse monitoring is available on X11.

On NixOS with the flake's pinned nixpkgs, `programs.hyprland.enable = true;` enables the Hyprland and GTK portals. On other installations, ensure the session has `xdg-desktop-portal-hyprland` for background shortcuts and a file chooser backend such as `xdg-desktop-portal-gtk`. Hyprland's default portal configuration uses GTK for the file chooser. [NixOS Hyprland module](https://github.com/NixOS/nixpkgs/blob/d5cc6833999746cffdfe0598f7bc801a57b887a9/nixos/modules/programs/wayland/hyprland.nix#L86) · [Hyprland portal setup](https://wiki.hypr.land/hypr-ecosystem/user/xdg-desktop-portal-hyprland/)

For background actions, capture a key with optional Ctrl, Alt, Shift or Super in **Settings → Shortcuts**. Select **Wayland Global**, then add a button trigger and actions. **Apply global shortcuts** registers the enabled shortcuts. The app also applies changes when Settings closes and restores the registrations on launch. The portal reports an assignment when the desktop supplies one. **Configure in desktop settings** opens desktop configuration on GlobalShortcuts portal version 2. [GlobalShortcuts portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html)

On Hyprland, select the registered shortcut and click **Copy shortcut ID**. Run `hyprctl globalshortcuts` to confirm the identifier, especially with an older portal version. If it lists `io.github.faplandpartydev.RustyFunPlayer:key-CTRL-F9`, add this binding to `hyprland.lua`.

```lua
hl.bind("CTRL + F9", hl.dsp.global("io.github.faplandpartydev.RustyFunPlayer:key-CTRL-F9"))
```

For `hyprland.conf`, use the equivalent binding.

```ini
bind = CTRL, F9, global, io.github.faplandpartydev.RustyFunPlayer:key-CTRL-F9
```

The ordinary global binding forwards press and release. You can assign a different physical key in Hyprland while retaining the registered ID in RustyFunPlayer. [Hyprland global binds](https://wiki.hypr.land/configuring/core/binds/globals/) · [Hyprland legacy bind syntax](https://wiki.hypr.land/0.54.0/configuring/binds/#global-keybinds)

The Nix package installs `io.github.faplandpartydev.RustyFunPlayer.desktop` so the portal can identify the app and restore its assignments. Each distinct suggested key has a stable shortcut ID and can drive multiple RustyFunPlayer button triggers. To change the physical key while retaining the same ID, use the desktop's configuration. **Keyboard** gestures still use the focused keyboard on Wayland. Portal actions receive activation and deactivation edges, with no synthesized physical key repeat.

For a manual installation from a Linux archive, place the bundled `io.github.faplandpartydev.RustyFunPlayer.desktop` in `${XDG_DATA_HOME:-$HOME/.local/share}/applications/`. Set its `Exec` to the installed binary path if `rustyfunplayer` is outside the desktop session's command search path. Put `io.github.faplandpartydev.RustyFunPlayer.svg` in `icons/hicolor/scalable/apps/` and `io.github.faplandpartydev.RustyFunPlayer-symbolic.svg` in `icons/hicolor/symbolic/apps/` under the same data directory, so menus, docks and notifications show the app's icon.

Hyprland controls window placement, manual resizing and stacking. To keep the compact main window floating, add this rule to `hyprland.lua`. Add `pin = true` if you also want it visible across workspaces. Settings has the same application class and its own initial title.

```lua
hl.window_rule({
    match = { class = [[io\.github\.faplandpartydev\.RustyFunPlayer]], initial_title = "RustyFunPlayer" },
    float = true,
})
```

For `hyprland.conf`, use `windowrule = float on, match:class io\.github\.faplandpartydev\.RustyFunPlayer, match:initial_title RustyFunPlayer`. [Hyprland window rules](https://wiki.hypr.land/configuring/core/rules/window-rules/) · [Hyprland 0.54 window rules](https://wiki.hypr.land/0.54.0/configuring/window-rules/)

The [GlobalShortcuts smoke test](../tools/gui/smoke_wayland_global_shortcuts.py) uses nested Weston and an independent Python D-Bus peer. The app runs with `DISPLAY` unset. The test covers focus, restart, portal registration without an assigned key, and exact TCode after real mpv seeks. Run it with mpv, `dbus-next`, Pillow and python-xlib under a private `dbus-run-session` and an X11 display for Weston. The [focused input smoke test](../tools/gui/smoke_keyboard_wayland.py) covers keyboard capture and dispatch, mouse press and release, motion, and both scroll axes.

To verify a live Hyprland session, check that `hyprctl -j clients` lists RustyFunPlayer with `xwayland: false`. After binding a global shortcut, trigger both a press and a release action while another window has focus. Use a file picker in RustyFunPlayer to verify the session's file chooser backend.

Packaging acceptance still requires dependency notices and corresponding MPL library source, actual immutable-installation persistence, native GUI rendering, X11/Wayland interactions and the complete adapter/plugin workflow checks. The release gate continues to reject the package until those requirements pass.

## Review and promote Linux archives

The Native delivery workflow has two manual operations. A private repository administrator can opt into staging by setting the repository variable `RFP_ENABLE_REVIEW_CANDIDATES=true`. Dispatch `stage` at the candidate revision. The workflow builds x86-64 and ARM64 on their respective runners and stores both archives as review candidates within that private repository. Keep the successful run ID.

Reviewers run each exact archive on its target architecture and record execution and an independent verdict in `parity/artifact-acceptance.json` and its linked evidence. Complete the separate Linux baseline review. Acceptance records and evidence are kept outside the source digest, so adding those records preserves the candidate's source identity. Changes to the build inputs require fresh candidates.

Dispatch `promote` at the revision containing the acceptance records and supply the staging run ID. Quality CI and all retained baseline requirements must pass. The workflow verifies the native executable's architecture, exact archive and payload hashes, complete corresponding source, execution evidence and separate independent review for both targets. One delivery artifact contains the two original archives and an AppImage packed from each verified archive by [`tools/parity/appimage.py`](../tools/parity/appimage.py). The AppImage stores the payload unchanged under `usr/lib/rustyfunplayer` and uses pinned `appimagetool` and type 2 runtime downloads. Each AppImage also gets update information, a `.zsync` file and a `.minisig` signature, as the [README](../README.md#appimage) describes. Builds default to the `FapLandPartyDev/RustyFunPlayer` releases and the project's update key; the repository variables `RFP_UPDATE_REPOSITORY` and `RFP_UPDATE_PUBLIC_KEY` override them. Promotion signs with the `RFP_UPDATE_SIGNING_KEY` secret, which must hold the unencrypted minisign secret key matching the public key, and fails without it. The Nix package never updates itself. Keep the reviewed staging run available until promotion completes.

For local review, follow the [candidate build steps](../.github/workflows/delivery.yml) in a clean checkout on each target architecture and keep the archives private. Place them under `.artifacts/delivery/` in a fresh checkout containing the reviews. The same checks can run without GitHub or a rebuild.

```bash
set -e
for target in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do
  python tools/parity/check.py --linux-baseline --staged \
    --artifact dist/rustyfunplayer --artifact-target "$target" \
    --archive ".artifacts/delivery/rustyfunplayer-$target.tar.gz"
done
```

## Installed runtime test groups

Each group boots its own NixOS guest, checks that only the configured test user has
the module's `dialout` grant, and exercises the installed app as that user.

| Check | Workflows |
| --- | --- |
| `native-runtime-desktop-playback` | Desktop controls and settings, mpv and Serial playback, script loading and navigation |
| `native-runtime-sources-credentials` | MPV attachment and configuration, Internal playlists, script library and media paths, VLC, Web, Plex, MPC and Whirligig |
| `native-runtime-output-transports` | Output connection and range shortcuts, indexed output settings, File recording, Serial, TCP, UDP, Pipe and WebSocket |
| `native-runtime-input-actions` | Clipboard, action catalog, X11 and Wayland input, gamepad, incoming TCode and motion shortcuts |
| `native-runtime-managed-plugins` | Plugin manager, C# editor, companion view and checkbox, awaited axis actions and ManagerBridge |

```sh
nix flake check --all-systems --no-build --no-update-lock-file
nix build --no-update-lock-file -L .#checks.x86_64-linux.native-runtime-output-transports
nix build --no-update-lock-file -L --keep-going --max-jobs 2 .#checks.x86_64-linux.native-runtime
```

Use `aarch64-linux` in the check path on an ARM64 builder. An individual
group's output contains its existing `native-*` artifact directories.
The `native-runtime` aggregate builds every group and links each result as
`result/<group>/`, for example `result/output-transports/native-output-axis-range/`.
The separate `native-plugin-host` check still exercises the managed helper directly.
Quality CI evaluates both systems and runs the x86_64 checks with up to two
concurrent builds in one Nix store. Release delivery still requires separate
independent reviews of the exact x86_64 and ARM64 packaged binaries.

## Current build evidence

The guest-tested package checkpoint is `/nix/store/6p3nwx17bhp03ik7jz9pjjif1kk84799-rustyfunplayer-0.1.0`. Its successful booted test output is `/nix/store/6y4jkj0z670g341vnjz79b9bmxmcqdqw-vm-test-run-rustyfunplayer-native`, with native logs and screenshots. Build tooling checks also pass through the locked flake. These identify local development checkpoints, not a release or current full acceptance subject.

The VM check runs with software CPU and Vulkan rendering when hardware acceleration is unavailable. Its longer observation timeout allows those slow builders; every GUI state and command is still required. The test waits for the rendered play/pause control after the independent mpv acknowledgement, so event-delivery latency cannot turn two clicks into the same command.

This container initially failed in source unpacking because nix-portable's old PRoot did not translate `fchmodat2`. Building current upstream PRoot outside the repository and selecting it through `NP_PROOT` resolved that host tooling failure. No application packaging workaround or source-algorithm change was needed. Ordinary NixOS builds do not use this rootless helper.

## Later scoped checkpoints

The updated finite-serial/TCode component package `8zlw2l5j73qxipwjmc0fz781vv73i48v` passed the booted native GUI/mpv smoke test in `3yff6mbwlcg6v1q2vn3f0cjz3dfmqnq8`. Its recorded run took 730.74 seconds with software CPU/Vulkan rendering. It includes the full 50-file modified MPL serial source and dependency notices. The script test now checks live inversion during slow playback so the original paused auto-home behavior cannot invalidate a transient visual assertion.

A newer serial-desktop/persistence package checkpoint `6w0sm6x2iwc633b8dw6w2bzwq097ajq5` built with all configured package tests and the Lucide icon notices. Its native executable SHA-256 is `68c2a405af368e85d4b07eae2a7fd1bbcd2aadd559f2762bc3dc7c87307747e3`. This checkpoint predates the one-percent configuration-validation correction and has not yet passed the new booted serial workflow test. These scoped package results are retained as historical evidence, not current full release acceptance.

## First committed native serial prototype

Commit `6b03410` matches all 832 included source files of the tested package `/nix/store/hv52z7qbm72qw9hy5jpgr1203avxdkqv-rustyfunplayer-0.1.0`. Its booted NixOS test completed in 1,195.02 seconds under software CPU/Vulkan rendering, exercising actual GPUI, mpv, script drop and kernel PTY output, inversion, configured ranges, disconnect/reconnect, normal shutdown and settings restoration after restart. All 3,208 recorded TCode commands passed the independently sourced SR6 emulator. The [independent supplement](../parity/reviews/nixos-first-commit-prototype.json) records source/binary bindings and limitations; [retained artifacts](../parity/evidence/foundation-6b03410-nixos/checksums.json) preserve the logs, wire capture, settings and screenshots.

This passes the platform receipt for that prototype only. The workflow ran as root with owned PTYs; it does not prove physical serial hardware or unprivileged device access. Close visual parity and the complete playback workflow remain unaccepted. Application changes after that commit need new native validation.

## OFS playback checkpoint

The installed `ab7c7f3` package completed the desktop OFS and serial workflow in a booted NixOS guest. A real OFS 3.2.0 peer ran on the host. The reviewer matched all 877 package sources to Git and replayed 56,154 guest serial commands in the independent SR6 emulator. The package's separate full mpv test reached serial motion and exact auto-home before hitting the 1,800-second limit. Guest root and PTYs establish native runtime behavior. Ordinary-user device access, physical serial timing and later code revisions need separate evidence. [Guest evidence](../parity/evidence/ofs-ab7c7f3-nixos/README.md)

## Ordinary-user mpv checkpoint

The installed `e330f1d` package completed the mpv and serial regression inside a booted NixOS guest using real UID 1000 and a kernel PTY. The independent SR6 replay accepted 263,382 commands at the recorded timing. The flake uses the tested ordinary guest user and gives the software-emulated VM three CPU cores. The test still checks `dialout` membership for both configured and unrelated users. Physical serial access and normal-latency motion remain open. [Guest evidence](../parity/evidence/mpv-e330f1d-nixos/README.md)

The newer `b45e405` package built, passed its configured tests and ran the local X11 mpv and serial workflow. The installed wrapper also submitted native Wayland buffers under Weston. The current booted guest, interactive Wayland and native AArch64 checks remain open. [Package evidence](../parity/evidence/package-b45e405-linux/README.md)

## Adjacent script groups in a booted guest

The installed `c301967` package completed native GPUI, mpv and serial/TCode as UID 1000 in a booted x86-64 NixOS guest. The independent reviewer matched every package source, checked the selective dialout grant and decoded the complete capture. The independent emulator accepted all 333,162 commands at their recorded timing. The result covers that source revision and the X11/PTY workflow. Later library settings, script locking, physical serial timing and interactive Wayland validation remain open. [Native guest evidence](../parity/evidence/adjacent-groups-c301967-nixos/README.md)

The focused `9a80973` guest build also passed installed C# shortcuts and the unchanged companion XAML workflow as UID 1000. The managed compile deadline was increased to allow cold compiler startup in a software-emulated guest. Steady-state control, exact TCode, disconnect and reload passed. Two brief status transitions were unobserved in the guest. [Installed plugin evidence](../parity/evidence/plugin-view-shortcut-nixos/README.md)

## VLC playback and credentials

The installed `f2f4ecc` package passed the focused real VLC 3.0.24 playback, seek and serial workflow as UID 1000. The guest's Secret Service restored the saved password in a fresh GPUI process, and endpoint changes isolated password state. Independent review bound the logs to the installed package and replayed all 23,112 captured TCode commands. [Native guest evidence](../parity/evidence/vlc-f2f4ecc-nixos/README.md)

## File recording

The installed `3b90154` package passed native File output as UID 1000. Real mpv seeks drove exact serial output while GPUI recorded and finalized Funscript and CSV files. The independent review validated the recordings and replayed all 70,416 TCode commands. [Native guest evidence](../parity/evidence/file-3b90154-nixos/README.md)

## Network outputs

The installed `01ce3cf` package passed TCP and UDP FixedUpdate as UID 1000. Both ran real mpv and kernel socket peers. TCP reconnected after peer EOF, and UDP changed update timing and disabled an axis. Independent SR6 replays accepted 34,567 captured commands. [Native guest evidence](../parity/evidence/network-01ce3cf-nixos/README.md)

## MPV, Internal and managed view checkpoint

The installed `86b259d` package passed automatic MPV attach and launch, compact MPV settings, Internal playlist and Serial seeking, and managed nullable checkboxes as UID 1000. Independent review verified the registered package, 200 package checks and 237,792 exact timed commands. The paired MPV window measured 600 × 545 at 96 DPI. The Internal capture shows the painted four-second midpoint after the script duration changed. [Installed checkpoints and evidence](../parity/evidence/installed-86b259d/README.md)
