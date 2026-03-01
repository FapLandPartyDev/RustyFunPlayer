## The compatibility checks: what the system lets RustyFunPlayer do, and how
## to allow what it blocks.

compat-state-ready = Ready
compat-state-limited = Limited
compat-state-blocked = Setup required
compat-state-idle = Not in use
compat-status-connecting = Connecting
compat-status-disconnecting = Disconnecting
compat-status-no-device = No device
compat-status-read-only = Read-only
compat-status-not-in-menu = Not in menu

compat-section-session = Current session
compat-section-devices = Devices
compat-section-games = Games and apps
compat-section-desktop = Desktop
compat-section-storage = Storage

## Current session

compat-source-title = Game / media source
compat-source-step = Choose a game or media source on the Source page and connect it. Virtual serial and Intiface clients are listed separately below.
compat-outputs-title = Output connections
# $connected (String) - How many outputs are connected, formatted.
# $configured (String) - How many outputs are configured, formatted.
compat-outputs-detail = { $connected } connected; { $configured } configured
compat-outputs-step = Add or connect an output on the Output page. Inputs receive motion; outputs send it to your device.
compat-output-title = Output
compat-output-no-target = No target selected
# $output (String) - The output's kind.
# $target (String) - What it sends to.
compat-output-detail = { $output }: { $target }
# $output (String) - The output's kind.
# $target (String) - What it sends to.
# $rate (String) - Updates per second, formatted.
compat-output-detail-rate = { $output }: { $target }; { $rate } updates/s
compat-scripts-title = Scripts
# $loaded (String) - How many axes have a script, formatted.
# $total (String) - How many axes there are, formatted.
compat-scripts-detail = { $loaded } of { $total } axes have a script
compat-scripts-step = Load scripts for media playback. Games and live inputs can provide motion without scripts.
compat-playback-title = Media playback
# $speed (String) - The playback speed, formatted.
# $offset (String) - The global offset in seconds, formatted.
compat-playback-paused = Paused; speed { $speed }×; global offset { $offset } s
# $speed (String) - The playback speed, formatted.
# $offset (String) - The global offset in seconds, formatted.
compat-playback-playing = Playing; speed { $speed }×; global offset { $offset } s
compat-device-config-title = Device configuration
compat-device-config-detail = The saved device configuration could not be used.
compat-device-config-step = Select a valid device configuration in settings.
compat-errors-title = Recent errors
compat-errors-none = No errors reported this session
compat-errors-step = These are historical errors and may already be resolved. Open the debug log folder for details.
compat-logging-title = Debug logging
# $level (String) - The log level, such as Info.
# $ui (String) - Whether UI events are logged: On or Off.
# $json (String) - Whether JSON events are logged: On or Off.
# $folder (String) - The log folder.
compat-logging-detail = Level: { $level }; UI events: { $ui }; JSON events: { $json }; folder: { $folder }
compat-logging-unavailable = Unavailable
compat-logging-step = Set the log level in General settings before reproducing a problem. Open debug log opens the folder containing application.log and rotated logs.

## Device access

# $group (String) - The Unix group that grants access.
compat-relogin-step = Your account is already in the { $group } group, but this session started before it was added. Log out and back in, or restart the computer.
# $group (String) - The Unix group that grants access.
compat-join-group-nixos = Add your account to the { $group } group in your NixOS configuration, run nixos-rebuild switch, then log out and back in:
# $group (String) - The Unix group that grants access.
compat-join-group = Add your account to the { $group } group, then log out and back in:
compat-serial-title = Serial port access
compat-serial-none = No USB serial device is connected
compat-serial-impact = Serial outputs cannot connect to this device.
compat-serial-seat-step = With the RustyFunPlayer NixOS module, give the user of the active desktop session access to USB serial devices. No group or new login is needed after nixos-rebuild switch:
# $group (String) - The Unix group that grants access.
compat-serial-group-step = Or add your account to the { $group } group, then log out and back in:
compat-serial-grant-step = Or allow access right away. Your system asks for an administrator password, and the access lasts until the device is unplugged or the computer restarts.
compat-serial-ask-admin = Ask your administrator for read and write access to this device, or install polkit and acl so RustyFunPlayer can ask for it.
compat-gamepad-title = Gamepads
compat-gamepad-none = No gamepad is connected
compat-gamepad-impact = Gamepad shortcuts do not react to these controllers.
compat-gamepad-session-step = A desktop session gives its user access to controllers. Start RustyFunPlayer from a local graphical login, not over SSH or a remote desktop.
# $group (String) - The Unix group that grants access.
compat-gamepad-group-step = If it already runs there, joining the { $group } group also works. Every program you start can then read all keyboards and mice.

## Desktop

compat-shortcuts-title = Global shortcuts
compat-shortcuts-xorg = X11 keyboard and mouse
compat-shortcuts-portal = Keyboard through the desktop portal, mouse only in app windows
compat-shortcuts-no-portal = No desktop portal for global shortcuts
compat-shortcuts-impact = Keyboard shortcuts only work while a RustyFunPlayer window has focus.
compat-shortcuts-backend-step = Your desktop needs an xdg-desktop-portal backend with global shortcuts. KDE Plasma, GNOME 48 or later, and Hyprland offer one.
# $package (String) - The portal backend package.
compat-shortcuts-nixos-step = Enable { $package } in your NixOS configuration, rebuild, then log in again:
# $package (String) - The portal backend package.
compat-shortcuts-install-step = Install { $package } from your distribution, then log in again.
compat-window-title = Window placement
compat-window-xorg = Always on top and window position
compat-window-wayland = The Wayland compositor places windows
compat-window-impact = Always on top and restoring the window position are unavailable.
compat-window-step = Use a window rule of your compositor to keep RustyFunPlayer on top or in place. Match this app ID:
compat-menu-title = Application menu
compat-menu-ready = The menu lists this AppImage
compat-menu-missing = No menu entry starts this AppImage
compat-menu-moved = The menu entry starts an AppImage that moved
compat-menu-impact = RustyFunPlayer is missing from the application menu, and Wayland global shortcuts are not remembered.
compat-menu-step = Add a menu entry and icon for this AppImage to your user account. Move the AppImage first if you want to keep it elsewhere.
compat-menu-bad-path = The AppImage path cannot be written to a menu entry.
compat-menu-no-data-home = Neither XDG_DATA_HOME nor HOME names a folder for the menu entry.
compat-tray-title = Tray icon
compat-tray-off = Turned off in the interface settings
compat-tray-shown = Your panel shows it
compat-tray-no-host = No tray host is running
compat-tray-impact = The tray icon does not appear.
compat-tray-step = Your panel needs a StatusNotifierItem tray, such as the tray module of Waybar, the system tray of KDE Plasma, or the AppIndicator extension on GNOME.
compat-notify-title = Desktop notifications
compat-notify-running = A notification service runs
compat-notify-none = No notification service is running
compat-notify-impact = Notifications about Funlink offers and detected games do not appear.
compat-notify-step = Start a notification daemon with your session, such as mako, dunst or SwayNC, or the one of your desktop.
compat-bus-timeout = the session bus did not answer
compat-bus-unavailable = The D-Bus session bus is unavailable
# $error (String) - What D-Bus reported.
compat-bus-step = D-Bus said: { $error }. Start RustyFunPlayer from your desktop session, which provides the session bus.

## Storage

compat-password-title = Password storage
compat-password-running = Secret Service
compat-password-activatable = Secret Service, started when needed
compat-password-none = No Secret Service is running
compat-password-impact = Passwords and keys for VLC, media servers, The Handy and shortcut actions cannot be saved.
compat-password-step = Install a Secret Service provider, such as GNOME Keyring or KeePassXC with its Secret Service integration, and start it with your session.
compat-settings-title = Settings storage
compat-settings-managed = Managed by your Nix configuration
compat-settings-managed-impact = Changes made in the app last until it closes.
compat-settings-managed-step = Change settings in programs.rustyfunplayer.settings of your NixOS or Home Manager configuration, then rebuild.
compat-settings-not-saved = Settings are not saved
compat-settings-lost-impact = Settings changes are lost when RustyFunPlayer closes.
compat-settings-chown-step = Give your account back ownership of the settings folder:

## Games and apps

compat-sandbox-flatpak = Flatpak sandbox
compat-sandbox-snap = Snap sandbox
compat-sandbox-container = container
# $sandbox (String) - The kind of sandbox, such as Flatpak sandbox.
compat-detector-outside-step = A { $sandbox } cannot see programs started outside it. Run the game detector outside it, started with your session:
# $sandbox (String) - The kind of sandbox, such as Flatpak sandbox.
compat-detector-native-step = Or install RustyFunPlayer as a native package instead of in a { $sandbox }.
compat-detection-title = Game, app and device detection
compat-detection-impact = Running EDI games, apps such as OpenFunscripter and mpv, and USB devices are not found, so RustyFunPlayer cannot offer them.
compat-detection-off = Turned off in the Funlink settings
# $sandbox (String) - The kind of sandbox, such as Flatpak sandbox.
compat-detection-sandboxed = The { $sandbox } hides programs outside it
compat-detector-child = detector started by RustyFunPlayer
compat-detector-running = detector already runs for your account
compat-detector-missing = The game detector is not running
compat-detector-install-step = RustyFunPlayer starts rustyfunplayer-detect from its own folder or from PATH. Install it together with RustyFunPlayer, or set RFP_DETECTOR to its path, then restart RustyFunPlayer.
compat-detector-log-step = The program log names the reason when it cannot be started.
# $readable (String) - How many processes the detector can read, formatted.
# $visible (String) - How many processes /proc lists, formatted.
# $detector (String) - Which detector runs.
compat-detection-partial = Reads only { $readable } of your { $visible } processes, { $detector }
compat-detection-namespace-impact = Games outside RustyFunPlayer's user namespace may not be found.
compat-detection-namespace-step = RustyFunPlayer runs in its own user namespace, as a sandbox or container starts it. Start it directly from your desktop session, or run the game detector there.
# $detector (String) - Which detector runs.
compat-detection-ready = Reads your programs in /proc, { $detector }
compat-proc-none = /proc lists none of your other programs
# $options (String) - The mount options of /proc.
compat-proc-mount-step = /proc is mounted with { $options }. Mount it so that it lists your own processes.
compat-proc-hidden = /proc hides the details of your programs
compat-proc-policy-step = A security policy such as AppArmor or SELinux, or a hardened service, keeps RustyFunPlayer from reading exe, cwd and environ of your programs in /proc. Look for its denials:
compat-proc-ptrace-step = Allow ptrace read access for RustyFunPlayer and rustyfunplayer-detect, which is what reading those files needs.
compat-funlink-title = Funlink connections
compat-funlink-off = Funlink is turned off
compat-funlink-not-listening = Funlink does not listen
compat-funlink-announce-impact = Apps and EDI games cannot announce themselves to RustyFunPlayer.
# $first (String) - The first port Funlink tries.
# $last (String) - The last port Funlink tries.
# $variable (String) - The environment variable that names a port.
compat-funlink-ports-step = Funlink listens on the first free port from { $first } to { $last }. Other programs use all of them. Close one, or name a free port in the { $variable } environment variable, then restart RustyFunPlayer.
# $port (String) - The port Funlink listens on.
compat-funlink-listening-private = Listening on localhost:{ $port }, for your own programs only
compat-funlink-subset-pid = /proc is mounted with subset=pid, which hides /proc/net. Mount it without that option.
compat-funlink-hidden-tcp = A sandbox or security policy hides /proc/net/tcp. Let RustyFunPlayer read it.
# $port (String) - The port Funlink listens on.
compat-funlink-listening = Listening on localhost:{ $port }
compat-funlink-others-impact = RustyFunPlayer cannot tell who connects, so programs of other users on this computer can announce themselves too.
compat-funlink-lan-title = Funlink on the local network
compat-funlink-lan-off = Apps and devices on other computers are not looked for
compat-funlink-lan-enable-step = To find them, turn on Find apps and devices on the local network in the Funlink settings.
# $beacon (String) - The beacon port.
# $mdns (String) - The DNS-SD port.
# $peers (String) - How many apps and devices on the network are heard now.
# $hosts (String) - How many addresses the settings ask directly.
compat-funlink-lan-listening = Listening on UDP ports { $beacon } and { $mdns }. Apps and devices heard: { $peers }. Addresses asked directly: { $hosts }.
# $error (String) - Why listening failed.
compat-funlink-lan-failed = Cannot listen on the local network: { $error }
compat-funlink-lan-impact = Apps and devices on other computers cannot be found.
# $port (String) - The beacon port.
# $variable (String) - The environment variable that names another port.
compat-funlink-lan-port-step = Another program may use UDP port { $port }. Close it, or name another port in the { $variable } environment variable, then turn the setting off and on.
# $beacon (String) - The beacon port.
# $mdns (String) - The DNS-SD port.
compat-funlink-lan-firewall-step = If nothing is found, let your firewall accept UDP ports { $beacon } and { $mdns }. On NixOS, set programs.rustyfunplayer.funlinkLan.openFirewall.
compat-edi-title = EDI game port
compat-edi-impact = EDI cannot start on this port, so games cannot reach RustyFunPlayer.
# $port (String) - The EDI port.
compat-edi-listening = Games reach RustyFunPlayer on localhost:{ $port }
# $from (String) - The lowest port an unprivileged program can use.
compat-edi-choose-step = Choose a port from { $from } up, such as 5000, in the EDI source settings or in programs.rustyfunplayer.settings.edi.port.
# $port (String) - The EDI port.
compat-edi-privileged = Port { $port } needs administrator rights
# $port (String) - The EDI port.
compat-edi-free = localhost:{ $port } is free for games
# $port (String) - The EDI port.
compat-edi-in-use = Another program uses port { $port }
compat-edi-find-step = Find the program that uses it:
compat-edi-close-step = Close it, or choose another port in the EDI source settings. Games that call EDI on a fixed port need that one.
# $port (String) - The EDI port.
# $error (String) - Why the port cannot be opened.
compat-edi-error = Port { $port }: { $error }
compat-update-title = Application version
compat-update-unavailable = This build has no update repository configured; the latest version cannot be checked.
compat-update-invalid-version = This build's version cannot be compared with published releases.
# $current (String) - Installed semantic version.
# $latest (String) - Newest available semantic version.
compat-update-newer = Installed: { $current }. A newer release is available: { $latest }.
compat-update-upgrade = Update through your package manager or the release page below. This check uses your selected update channel.
# $current (String) - Installed semantic version.
compat-update-current = Version { $current } is up to date for your selected update channel.
compat-update-failed = Could not check published releases. Check your internet connection and refresh to try again.
compat-macos-serial-step = macOS opens USB serial devices for every user. Unplug the device and plug it in again, then check that no other app holds it open.
compat-macos-input-ready = Keyboard and mouse through Input Monitoring
compat-macos-input-blocked = Input Monitoring is not allowed
compat-macos-location-title = App location
compat-macos-location-impact = macOS runs the app from a temporary read-only copy and forgets its permissions after it quits.
compat-macos-location-step = Drag RustyFunPlayer into the Applications folder and open it from there.
compat-macos-location-unbundled = Not in an app bundle
