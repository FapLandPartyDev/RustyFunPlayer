## The settings window: its pages, the General page and the Funlink page.

settings-page-general = General
settings-page-interface = Interface
settings-page-device = Device
settings-page-theme = Theme
settings-page-input = Input
settings-page-shortcut = Shortcut
settings-page-funlink = Funlink
settings-page-doctor = Doctor
settings-page-whats-new = What's New

settings-managed-notice = Nix-managed settings. Changes last for this session only.
settings-close = Close settings

# A caption in front of its field.
# $label (String) - The name of the field.
settings-row-label = { $label }:

## General page

settings-section-window = Window
settings-section-diagnostics = Diagnostics
settings-section-updates = Updates
settings-section-connections = Connections

settings-integration-range = Per integration device range
settings-integration-range-description = Save device ranges and the motion each axis plays without a script separately for each integration, and restore them automatically when connecting
settings-always-on-top = Always on top
settings-always-on-top-description = Keep the main window above other windows
settings-stacking-compositor = The compositor controls window stacking
settings-stacking-desktop = Window stacking is controlled by the desktop
# $error (String) - Why the window manager refused.
settings-always-on-top-error = Cannot change Always on top: { $error }
settings-background-fps = Limit background FPS
settings-background-fps-description = Limit the unfocused main window to 30 FPS to save power. Changes apply immediately.
settings-allow-resize = Allow window resize
settings-resize-compositor = The compositor controls manual window resizing
settings-remember-location = Remember window location
settings-remember-location-description = Restore the last window position at startup
settings-location-compositor = The compositor controls window placement
# $label (String) - The name of the window setting.
settings-compositor-controlled = { $label } (controlled by the compositor)
settings-compositor-badge = Compositor

# The classic interface writes setting names in title case, the mixer
# interface in sentence case.
settings-orientation = App Orientation
settings-orientation-modern = App orientation

settings-show-errors = Show errors as

settings-log-level = Log level
settings-log-trace = Trace
settings-log-debug = Debug
settings-log-info = Info
settings-log-warn = Warn
settings-log-error = Error
settings-log-fatal = Fatal
settings-ui-logging = Enable UI logging
settings-json-logging = Enable JSON logging

settings-check-updates = Check for updates at startup
settings-update-channel = Update channel
settings-update-stable = Stable
settings-update-prerelease = Pre-release

settings-enable-mcp = Enable MCP
# $error (String) - Why the MCP server did not start.
settings-mcp-error = Cannot start MCP: { $error }

## Funlink page

settings-funlink-section-offers = Offers
settings-funlink-enabled = Offer to connect running apps
settings-funlink-detect-games = Detect running EDI games
settings-funlink-detect-ofs = Detect running OpenFunscripter
settings-funlink-detect-mpv = Detect mpv with an IPC socket
settings-funlink-detect-devices = Detect plugged-in USB serial devices
settings-funlink-detect-players = Detect VLC and MPC with their web interface on
settings-funlink-detect-intiface = Detect running Intiface Central
settings-funlink-manual-services = Add new services manually
settings-funlink-section-lan = Local network
settings-funlink-lan = Find apps and devices on the local network
settings-funlink-lan-note = Anyone on your network can announce an app or device. Check the address on the offer before you connect.
settings-funlink-lan-hosts = Also ask these addresses
settings-funlink-lan-hosts-placeholder = 192.168.2.40, 10.0.0.7
settings-funlink-lan-search = Search again
# $name (String) - The application or device.
# $address (String) - The address it announced from on the local network.
settings-funlink-entry-at = { $name } at { $address }
settings-funlink-section-ive = IVE
settings-funlink-ive = Relay IVE to play every axis
settings-funlink-section-announcement = Announcement
settings-funlink-animate = Animate the offer card
settings-funlink-sound = Play a sound
settings-funlink-sound-test = Test
settings-funlink-sound-test-label = Play the offer sound
settings-funlink-notify = Show a desktop notification
settings-funlink-section-always = Always connect
settings-funlink-remember = Connect next time without asking
settings-funlink-no-apps = No applications or games
# $name (String) - The application or game.
settings-funlink-always-entry = Always connect: { $name }
# $name (String) - The application or game.
settings-funlink-always-remove = Ask before connecting { $name }
settings-funlink-section-never = Never ask again
settings-funlink-never = Never ask
# $name (String) - The application or game.
settings-funlink-never-entry = Never ask: { $name }
# $name (String) - The application or game.
settings-funlink-never-remove = Ask again about { $name }
