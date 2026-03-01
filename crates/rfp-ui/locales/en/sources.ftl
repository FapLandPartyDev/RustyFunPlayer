# Media sources: the source tabs, their menus and each source's settings.

## Source kinds without a product name

source-kind-internal = Internal
source-kind-web = Web
source-kind-intiface-relay = Intiface relay

## Scan settings dialog, shared by sources and outputs

source-scan-delay-label = Scan delay:
source-scan-delay = Scan delay
source-scan-delay-help =
    Initial scan delay after application start.
    Requires application restart.
source-scan-interval-label = Scan interval:
source-scan-interval = Scan interval

## Source card and menus

source-toggle-tooltip = Toggle media source
source-common-settings = Common settings
source-settings-title = Media source settings
source-details-open = Open media source details
source-details-close = Close media source details
source-menu-label = Media sources
source-add-another = Add another
# $name (String) - The source name.
source-rename-menu = Rename { $name }…
source-cancel-connection = Cancel connection
# $name (String) - The source name.
source-cancel-connection-to = Cancel connection to { $name }
# $name (String) - The source name.
source-disconnect-named = Disconnect { $name }
# $name (String) - The source name.
source-connect-named = Connect { $name }
source-endpoint-label = Endpoint:
source-host = Host
source-port = Port

## mpv

source-mpv-auto-start = Auto-start
source-mpv-executable-label = Executable:
source-mpv-executable = MPV executable
source-mpv-set-endpoint = Set IPC endpoint
source-mpv-set-path = Set path
source-mpv-arguments-label = Arguments:
source-mpv-arguments = MPV arguments
source-mpv-endpoint-title = MPV IPC endpoint
source-mpv-endpoint = IPC endpoint

## OFS, FapLand and IVE

# $application (String) - The linked application, such as FapLand.
source-ofs-linked = Linked to { $application }
# $application (String) - The linked application, such as FapLand.
# $version (String) - Its version.
source-ofs-linked-version = Linked to { $application } { $version }
# $site (String) - Where the script IVE loaded came from: a website such as
# discuss.eroscripts.com, or a file name.
source-ive-script-from = Script from { $site }
source-ofs-force-seek-label = Force seek:
source-ofs-force-seek = Force seek
source-ofs-force-seek-help =
    Forces each media position change to be applied immediately.
    Useful when doing a lot of small time skips in OFS.
    If enabled requires "Sync when Seek" option to be disabled.

## Source names

# $kind (String) - The source kind, such as VLC.
# $number (String) - The number of this source of its kind, from 2.
source-numbered = { $kind } { $number }
# $name (String) - The current source name.
source-rename-title = Rename { $name }
source-name = Source name
source-rename-hint = Leave empty to use the default name.

## Connecting

source-mpv-path-prompt = Set path to mpv
# $error (String) - Why the file picker failed.
source-file-picker-error = Cannot open file picker: { $error }
source-window-closed = Desktop window closed

## Web

source-web-start-page = Start page
source-web-start-page-label = Web start page
source-web-browser = Browser
source-web-browser-label = Chromium executable
source-web-private = Private mode
source-web-rate = Playback rate
source-web-rate-label = Web playback rate
source-web-rate-set = Set

## Network players

# $source (String) - The player, such as VLC or DeoVR.
source-endpoint-host = { $source } host
# $source (String) - The player, such as VLC or DeoVR.
source-endpoint-port = { $source } port
source-invalid-endpoint = Enter a valid host and port
source-vlc-password-label = Password:
source-vlc-password = VLC password
# $error (String) - Why the lookup did not start.
source-vlc-credential-start-error = Cannot start VLC credential lookup: { $error }
# $error (String) - Why the password could not be read.
source-vlc-credential-read-error = Cannot read the VLC password from the system credential store: { $error }

## Media servers (Emby, Jellyfin, Plex)

source-server-plex-token = Plex token
source-server-api-key-placeholder = api key
# $server (String) - The media server, such as Jellyfin.
source-server-api-key = { $server } API key
# $server (String) - The media server, such as Jellyfin.
source-server-endpoint = { $server } endpoint
source-server-account = Account
source-server-client = Client
source-server-select-account = Select account
source-server-clear-account = Clear account
source-server-clear-client = Clear client
source-server-refreshing-accounts = Refreshing accounts
source-server-refresh-accounts = Refresh accounts
source-server-refreshing-clients = Refreshing clients
source-server-refresh = Refresh
source-server-shortcut-no-credential = Configure the media server shortcut credential
source-server-shortcut-no-source = Add the media server source first
source-server-shortcut-no-endpoint = Enter a media server endpoint before setting its credential
source-server-shortcut-changed = Media server settings changed during the shortcut
source-server-shortcut-closed = The media server shortcut window closed
source-server-credential-start-error = Could not start the media server credential reader
source-server-credential-read-error = Could not read the media server credential
source-server-credential-stopped = The media server credential reader stopped
source-server-credential-timed-out = The media server credential store timed out
source-server-credential-changed = Media server settings changed during credential lookup
source-server-credential-closed = The media server credential window closed
source-server-refresh-changed = Media server settings changed during refresh
source-server-removed = The media server source was removed
source-server-plex-ambiguous = Multiple Plex accounts have that name. Select the account in the Plex panel.

## Internal player

source-internal-additional-scripts = Load additional scripts
source-internal-loop = Loop
source-internal-shuffle = Shuffle
source-internal-previous = Previous
source-internal-refresh = Refresh playlist
source-internal-cleanup = Remove missing items
source-internal-clear = Clear playlist
source-internal-drop = Drop scripts here
source-internal-playlist = Playlist
# $current (String) - The number of the playing item, 0 when none plays.
# $total (String) - How many items the playlist has.
source-internal-position = { $current } / { $total }
source-internal-remove = Remove from playlist

## Inputs: the virtual serial port and the Intiface relay

input-serial-check = Virtual TCode serial input
input-serial-mode-pseudo-terminal = Pseudo-terminal
input-serial-mode-usb = USB serial device
# $mode (String) - The requested kind of port.
# $status (String) - The port's state.
input-serial-detail = Requested: { $mode }; { $status }
# $status (String) - The port's state.
# $device (String) - The device path.
input-serial-status-device = { $status }; device { $device }
# $status (String) - The port's state.
# $device (String) - The device path.
input-serial-status-fallback = { $status }; device { $device }; USB unavailable, using pseudo-terminal fallback
input-serial-steps = Enable virtual serial in Inputs settings. Point the game's serial connection at the displayed path. USB mode needs kernel support and device access.
input-relay-check = Intiface adapter
# $status (String) - The relay's state.
# $port (String) - The configured port.
input-relay-detail = { $status }; configured port { $port }
input-relay-steps = Add the Intiface relay source, connect it, then point the game at its local WebSocket port.
input-clients-check = Intiface clients
input-clients-none = No game or application connected
# $path (String) - The port's path.
input-serial-open = Open at { $path }
input-serial-creating = Creating the USB serial device…
input-serial-closed = Not open
# $port (String) - The port number.
input-relay-listening = Listening on port { $port }
# $port (String) - The port number.
# $clients (String) - The connected programs, as a list.
input-relay-connected = Port { $port }: { $clients } connected
input-relay-not-listening = Not listening
# $error (String) - Why the device did not open.
input-usb-error = Cannot open the USB serial device: { $error }. Using a virtual path instead
# $path (String) - The port's path.
# $error (String) - Why it did not open.
input-serial-error = Cannot open the virtual serial port { $path }: { $error }
# $error (String) - Why the relay did not start.
input-relay-error = Intiface relay: { $error }

# Network ports are identifiers; keep digits ungrouped for editing.
input-relay-port-value = { $port }

source-kind-virtual-serial = Virtual serial / USB

source-kind-tcode-network = TCode network
input-network-check = TCode network input
# $status (String) - The input's state.
input-network-detail = { $status }
input-network-steps = Add the TCode network source, then point the program's UDP, TCP or WebSocket TCode device at 127.0.0.1 and the port shown. A WebSocket device uses the TCP port, as in ws://127.0.0.1:8000/ws.
# $port (String) - The port number.
input-network-udp = UDP { $port }
# $port (String) - The port number.
input-network-tcp = TCP and WebSocket { $port }
# $ports (String) - The listening ports, as a list.
input-network-listening = Listening on { $ports }
# $ports (String) - The listening ports, as a list.
# $count (String) - How many programs are connected over TCP or WebSocket.
input-network-connected = Listening on { $ports }; { $count } connected over TCP or WebSocket
input-network-not-listening = Not listening
# $error (String) - Why the input did not start.
input-network-error = TCode network input: { $error }
input-network-udp-port = UDP port
input-network-tcp-port = TCP and WebSocket port

## A web page that asks to move the devices through the TCode network input
## or the Intiface relay, and the pages answered for good.

# $site: the page's address without its scheme, such as example.com.
web-page-title = { $site } wants to control your devices
web-page-detail = The web page asks to move your devices through the TCode network input or the Intiface relay.
web-page-allow = Allow
web-page-not-now = Not now
web-page-block = Block this site
web-page-allowed = Allowed web pages
web-page-blocked = Blocked web pages
web-page-none = None
# $site: the page's address without its scheme.
web-page-forget = Forget { $site }
