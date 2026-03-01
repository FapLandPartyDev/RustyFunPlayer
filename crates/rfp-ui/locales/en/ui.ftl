# The main window: the Material and classic interfaces, the mixer, the
# sources, outputs and plugins pages, the side sheets, the tray and themes.

## Source page

ui-source-page-title = Sources
ui-source-settings = Source settings
ui-source-page-help = Launch an app or game to connect it right away. Double-click a tile to launch it, use its pen to rename or set it up, right-click it for more, or drop a game folder here to add the game.
ui-source-apps = Apps
ui-source-games = Games
ui-source-add = Add source
ui-source-add-detail = Players, editors and servers
# $kind (String) - The source kind, such as Plex.
ui-source-add-another = Another { $kind }
ui-source-add-none-left = Every media source is added
ui-source-add-edi-game = EDI game…
# $name (String) - The source or output name.
ui-remove-title = Remove { $name }?
ui-source-remove-body = The source disconnects and its settings are deleted.

ui-source-role-video-player = Video player
ui-source-role-vr-player = VR player
ui-source-role-script-editor = Script editor
ui-source-role-game = Game
ui-source-role-browser-sync = Browser sync
ui-source-role-built-in-player = Built-in player
ui-source-role-media-server = Media server
ui-source-role-web-browser = Web browser
ui-source-role-game-server = Game server
ui-source-role-motion-input = Motion input

ui-tile-launch = Launch
ui-tile-launch-again = Launch again
ui-tile-set-up = Set up
ui-tile-disconnecting = Disconnecting…
ui-tile-starting = Starting…
ui-tile-needs-setup = Needs setup
ui-tile-ready-to-launch = Ready to launch
ui-tile-not-connected = Not connected
ui-tile-edit-settings = Edit settings…
ui-tile-rename = Rename…
ui-tile-change-icon = Change icon
ui-tile-change-icon-ellipsis = Change icon…
ui-tile-choose-icon = Choose icon
ui-tile-default-icon = Use default icon
ui-tile-connect-automatically = Connect automatically
ui-tile-remove-ellipsis = Remove…
ui-tile-remove-from-sources = Remove from sources
ui-tile-remove-from-library = Remove from library
ui-tile-remove-from-library-ellipsis = Remove from library…
ui-tile-name = Name
ui-tile-game-name-placeholder = Game name
ui-tile-wait-for-connection = Wait until the current source has connected
# $path (String) - The chosen file.
ui-tile-icon-unreadable = { $path } is not an image that can be shown
# $name (String) - The app or game name.
# $status (String) - Its state, such as Connected.
ui-tile-aria = { $name }, { $status }
# $name (String) - The app or game name.
ui-tile-edit = Edit { $name }
# $name (String) - The app or game name.
ui-tile-more = More actions for { $name }
# $action (String) - The button's action, such as Launch.
# $name (String) - The app or game name.
ui-tile-action-label = { $action } { $name }
# $error (String) - Why the file picker failed.
ui-file-picker-failed = Cannot open file picker: { $error }

ui-game-add = Add game
ui-game-add-detail = Choose or drop its folder
ui-game-add-searching = Looking for its EDI gallery…
# $name (String) - The game name.
ui-game-remove-title = Remove { $name } from the library?
ui-game-remove-body = The game stays installed. Its launch settings are deleted.
ui-game-edi-port = EDI port
ui-game-edi-port-shared = Shared by every game
ui-game-edi-auto-start = Start EDI automatically
ui-game-edi-auto-connect = Connect EDI automatically

ui-launch-start-app = Start the app when launching
ui-launch-command = Launch command
ui-launch-command-placeholder = Command that starts the app
# $page (String) - The page or link opened.
ui-launch-opens-page = Opens { $page }
ui-launch-hint-placeholders = %host%, %port%, %password% and %url% stand for this source's address and password.
ui-launch-hint-page = Opens the page with your default browser or app. Enter a command to start something else.
ui-launch-hint-command = Starts the app found on this computer when its address is local. Enter a command to start it differently.
ui-launch-hint-missing = No installed app was found. Enter the command that starts it, or leave this empty to only connect.


## Navigation and top bar

ui-page-mixer = Mixer
ui-page-source = Source
ui-page-outputs = Outputs
ui-page-plugins = Plugins
ui-timeline-empty = Play a video with a script to see its heatmap
# $count (Number) - How many outputs are connected.
ui-top-bar-outputs-active = { $count ->
    [0] No outputs active
    [one] 1 output active
   *[other] { $count } outputs active
}
ui-top-bar-resume = Resume
ui-top-bar-resume-tooltip = Reconnect the outputs and resume the playback Stop ended
ui-top-bar-stop-tooltip = Pause playback and disconnect every output
ui-top-bar-information = Information
ui-top-bar-cancel-connection = Cancel connection
ui-top-bar-connecting = Connecting
ui-top-bar-disconnecting = Disconnecting
ui-top-bar-choose-source = Choose source
# $source (String) - The selected source.
ui-top-bar-media-source = Media source, { $source }
ui-top-bar-no-sources = No sources shown
ui-top-bar-manage-sources = Manage sources…
ui-top-bar-source-hidden = Show this source on the Source page to connect
ui-top-bar-source-incomplete = Complete this source's settings on the Source page

## Outputs page

ui-output-add = Add output
ui-output-add-first = No outputs yet. Add one to drive a device.
ui-output-add-detail = Serial, network, Intiface, The Handy or a recording
ui-output-settings = Output settings
ui-output-page-help = Outputs send the scripts to your devices. Turn one on to connect it, set it up below its name, drag it by its name to reorder, and right-click it for more.
# $name (String) - The output name.
ui-output-connect = Connect { $name }
ui-output-remove-body = The output disconnects and its settings, including its axis limits, are deleted.
ui-output-role-serial = Serial device
ui-output-role-network = Network device
ui-output-role-pipe = Named pipe
ui-output-role-recorder = Script recorder
ui-output-role-intiface = Intiface devices

## Side sheets

ui-sheet-media = Media
ui-sheet-resize = Resize the side sheet
ui-sheet-scan-delay = Scan delay
ui-sheet-scan-delay-detail = Before the first scan; needs a restart
ui-sheet-scan-interval = Scan interval
ui-sheet-scan-interval-detail = Between scans for running apps
# $seconds (Number) - How far ahead the preview reaches.
ui-sheet-next-seconds = Next { $seconds ->
    [one] second
   *[other] { $seconds } seconds
}
ui-sheet-invert = Invert
ui-sheet-lock-script = Lock script
ui-sheet-lock-script-detail = Keep this script when the media changes
ui-sheet-advanced = Advanced
ui-sheet-script = Script
ui-sheet-no-script-ahead = No script ahead

ui-axis-no-script = No script
ui-axis-no-motion = No motion
ui-axis-load-script = Load script…
ui-axis-clear-script = Clear script
ui-axis-without-script = Without script
# $label (String) - The script or motion provider of the axis.
ui-axis-source-tooltip = Script and motion: { $label }
# $axis (String) - The axis, such as L0.
# $label (String) - The script or motion provider of the axis.
ui-axis-source-label = Script and motion for { $axis }, { $label }

## Mixer

ui-mixer-all-outputs = All outputs
# $target (String) - The outputs the limits apply to.
ui-mixer-limits-of = Limits of { $target }
ui-mixer-limits = Limits
ui-mixer-limits-hint = Drag a handle or the band. Wheel moves the band, Shift+wheel resizes it.
ui-mixer-add-output = Add an output to set limits
# $output (String) - The output whose limits are copied.
# $minimum (String) - Its lower limit in percent, formatted.
# $maximum (String) - Its upper limit in percent, formatted.
ui-mixer-match-hint = Give every output { $output }'s { $minimum }–{ $maximum }
# $hint (String) - What matching does, such as "Give every output Serial's 0–100".
ui-mixer-mixed-tooltip = Mixed limits. { $hint }
ui-mixer-mixed-label = Mixed limits, match
ui-mixer-match = Match
ui-mixer-axis-settings = Axis settings
# $axis (String) - The axis, such as L0.
# $name (String) - The axis's friendly name, such as Stroke.
ui-mixer-axis-settings-label = { $axis } { $name } settings
ui-mixer-speed = Speed
# $axis (String) - The axis, such as L0.
ui-mixer-speed-label = { $axis } speed
ui-mixer-no-output = No output
ui-mixer-stop-sending = Stop sending to outputs
ui-mixer-send = Send to outputs
ui-mixer-send-to-all = Sent to some outputs. Send to all
ui-mixer-invert-script = Invert script
# $axis (String) - The axis, such as L0.
# $minimum (String) - The lower limit in percent, formatted.
# $maximum (String) - The upper limit in percent, formatted.
ui-mixer-fader-label = { $axis } limits, { $minimum } to { $maximum } percent
ui-mixer-fader-description = Up and Down move the upper limit, with Shift the lower limit. Page Up and Page Down take larger steps.
ui-mixer-idle = Idle
# $name (String) - The source that was started.
ui-launch-timeout = { $name } did not answer within a minute of starting. Check that it accepts connections at the address in its settings.
# $name (String) - The source whose app failed to start.
# $error (String) - Why it failed.
ui-launch-failed = Cannot start { $name }: { $error }

## Transport and device view

ui-transport-no-media = No media
ui-transport-offset = Offset
ui-transport-open-location = Open media location
ui-transport-media-file = Media file
ui-device-caption = Script motion before output limits
ui-device-reset-view = Reset view

## Appearance settings

ui-appearance-style-classic = Classic
ui-appearance-style-mixer = Mixer
ui-appearance-interface = Interface
ui-appearance-interface-label = Interface:
ui-appearance-style = Style
ui-appearance-style-detail = Classic keeps the original layout; Mixer is this design.
ui-appearance-tray = Tray icon
ui-appearance-tray-label = Tray icon:
ui-appearance-tray-detail = Shows the mixer from the system tray
ui-appearance-color-and-type = Color and type
ui-appearance-seed = Seed color
ui-appearance-seed-label = Seed color:
ui-appearance-seed-detail = Every color is generated from this one
ui-appearance-seed-invalid = Enter a color as #rrggbb
ui-appearance-choose-seed = Choose seed color
ui-appearance-dark = Dark theme
ui-appearance-dark-label = Dark theme:
ui-appearance-font = Font
ui-appearance-font-label = Font:
ui-appearance-font-detail = Applies when you leave the field
ui-appearance-font-placeholder = Roboto (bundled)
ui-appearance-advanced-colors = Advanced colors
ui-appearance-hide-roles = Hide roles
ui-appearance-edit-roles = Edit roles
ui-appearance-roles-hint = Leave a role empty to use the generated color.
ui-appearance-role-placeholder = Generated
ui-appearance-not-a-color = Not a color
ui-appearance-reset-colors = Reset colors
ui-appearance-classic-note = The classic interface uses the Theme page. The mixer theme below also colors the tray popover.
ui-appearance-mixer-theme = Mixer theme
ui-appearance-color-roles = Color roles
ui-appearance-classic-roles-hint = Leave a role empty to use the color generated from the seed. Use #rrggbb or #rrggbbaa.
ui-appearance-managed-unnamed = A theme file
# $source (String) - The program or file that supplies the theme.
# $path (String) - The theme file.
ui-appearance-managed-colors-and-font = { $source } supplies the colors, the font through { $path }. Change them there; they are not saved here.
# $source (String) - The program or file that supplies the theme.
# $path (String) - The theme file.
ui-appearance-managed-colors = { $source } supplies the colors through { $path }. Change them there; they are not saved here.
# $source (String) - The program or file that supplies the theme.
# $path (String) - The theme file.
ui-appearance-managed-font = { $source } supplies the font through { $path }. Change them there; they are not saved here.
# $source (String) - The program or file that supplies the theme.
# $path (String) - The theme file.
ui-appearance-managed-nothing = { $source } supplies the theme through { $path }. Change them there; they are not saved here.

## Doctor

ui-doctor-title = Doctor
ui-doctor-intro = Connections, inputs, outputs, settings, and permissions. Refresh to update the snapshot.
ui-doctor-refresh = Refresh
ui-doctor-check-again = Check again
ui-doctor-open-log = Open debug log
# $error (String) - Why the folder cannot be opened.
ui-doctor-open-log-failed = Cannot open log folder: { $error }
# $path (String) - The serial port.
ui-doctor-access-granted = Access to { $path } granted.
# $path (String) - The device file.
ui-doctor-not-a-serial-port = { $path } is no serial port RustyFunPlayer can request.
ui-doctor-waiting-for-approval = Waiting for approval…
ui-doctor-allow-access = Allow access now
# $path (String) - The serial port.
ui-doctor-allow-access-to = Allow access to { $path }
ui-doctor-add-menu-entry = Add to menu
ui-doctor-menu-entry-added = Added RustyFunPlayer to the application menu: { $path }
ui-doctor-menu-entry-failed = Could not add the menu entry: { $error }
ui-doctor-checking = Checking your system…
ui-doctor-nothing-to-check = There is nothing to check on this system.
ui-doctor-summary-fine = No problems found in the checked items. Unused connections are shown above.
ui-doctor-summary-limited = Some items have limits or need attention. Review the details above.
# $count (Number) - How many items need setup.
ui-doctor-summary-blocked = { $count ->
    [one] 1 item needs setup. Follow its steps, then press Refresh.
   *[other] { $count } items need setup. Follow their steps, then press Refresh.
}

## Settings window

ui-settings-appearance = Appearance
ui-settings-managed = Nix-managed: changes last for this session
ui-settings-close = Close settings

## Tray

ui-tray-tooltip = Click for the mixer, playback and outputs
ui-tray-show-mixer = Show mixer
ui-tray-open-window = Open window
ui-tray-stop-all = Stop all axes
ui-tray-mixed = Mixed

## Plugins and information dialogs

ui-plugins-compile = Compile
ui-plugins-none = No plugins found. Plugins load from the Plugins folder and recompile when they change.
ui-plugins-hint = Plugins load from the Plugins folder and recompile when they change.
ui-about-licenses = Licenses
# $link (String) - The link, such as Wiki or Discord.
ui-about-link-label = { $link } of the original MultiFunPlayer

## Main window

# $error (String) - Why the window manager refused.
ui-window-resize-failed = Cannot apply Allow window resize: { $error }
# $error (String) - Why the window manager refused.
ui-window-resize-release-failed = Cannot allow window resize: { $error }
ui-axis-settings-open = Open axis settings
ui-axis-settings-close = Close axis settings

## Classic theme

ui-theme-contrast-low = Low
ui-theme-contrast-medium = Medium
ui-theme-contrast-high = High
ui-theme-spectrum = Saturation and brightness. Use the arrow keys to adjust.
ui-theme-hue = Hue
ui-theme-light = Light
ui-theme-mid = Mid
ui-theme-dark = Dark
ui-theme-dark-mode = Dark mode
ui-theme-dark-mode-label = Dark mode:
ui-theme-adjustments = Color adjustments
ui-theme-adjustments-label = Color adjustments:
ui-theme-contrast-label = Contrast:
ui-theme-contrast-ratio = Contrast ratio
ui-theme-contrast-ratio-label = Contrast ratio:

## First start page

ui-welcome-kicker = Welcome
ui-welcome-heading = Choose your layout
ui-welcome-intro = Both layouts offer the same features. You can switch at any time in the settings.
ui-welcome-preview-vertical = Vertical
ui-welcome-preview-horizontal = Horizontal
ui-welcome-classic-tagline = The original MultiFunPlayer layout
ui-welcome-classic-point-panels = Stacked panels for source, media, axes and outputs
ui-welcome-classic-point-window = Compact window that fits its content, vertical or horizontal
ui-welcome-classic-point-axes = Axes as tabs with a toolbar each; values in a collapsible list
ui-welcome-classic-point-settings = Settings expand inside each panel
ui-welcome-classic-point-theme = Light theme with one accent color
ui-welcome-use-classic = Use Classic
ui-welcome-mixer-tagline = A console built around your axes
ui-welcome-mixer-point-window = Wide window that resizes freely
ui-welcome-mixer-point-transport = Transport and heatmap always visible at the top
ui-welcome-mixer-point-strips = One channel strip per axis with range fader, live position and speed
ui-welcome-mixer-point-device = 3D view of the device's motion
ui-welcome-mixer-point-pages = Side navigation for the Mixer, Source and Outputs pages; settings open in a side sheet
ui-welcome-mixer-point-theme = Material You colors from one seed color, dark by default
ui-welcome-use-mixer = Use Mixer
