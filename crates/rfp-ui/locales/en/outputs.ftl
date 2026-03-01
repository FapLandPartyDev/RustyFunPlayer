# Outputs: serial, network, file, Buttplug and The Handy outputs, their
# panels, update settings, ranges and the connected TCode device.

## Output kinds. Product and protocol names (UDP, TCP, WebSocket,
## Buttplug.io, The Handy) stay as they are.

output-kind-serial = Serial
output-kind-file = File
output-kind-pipe = Pipe

## The connected TCode device.

output-device-not-identified = Not identified
output-device-not-connected = Not connected
# $description (String) - The device's name and TCode version, or its state.
output-device-description = Device: { $description }
output-device-identify = Identify
output-device-identify-tooltip = Ask the device for its name, TCode version and saved ranges
output-device-use-ranges = Use device ranges
output-device-use-ranges-tooltip = Apply the range preferences saved on the device
output-device-save-ranges = Save ranges to device
output-device-save-ranges-tooltip = Store these output ranges as the device's preferences
# $ranges (String) - The saved ranges, such as "L0 0–9999, R0 500–9500".
output-device-saved-ranges = Saved: { $ranges }

## Update settings shared by the outputs.

output-additional-elapsed-label = Additional elapsed time:
output-additional-elapsed = Additional elapsed time
output-additional-elapsed-help =
    Stretch each command duration by this amount.
    This can smooth stutter caused by jitter.
    Available when elapsed time is sent with each command.
output-update-settings = Update settings

## Output tabs and the add-output menu.

# $name (String) - The output kind, such as "Serial" or "TCP".
# $index (String) - The output's number.
output-tab = { $name } { $index }
output-remove = Remove output
# $output (String) - The output's name and number, such as "Serial 0".
output-remove-accessible = Remove { $output } output
output-add = Add output
output-add-new = Add new
output-common-settings = Common settings
output-target-settings = Output target settings
output-update-type = Update type:
# $name (String) - The output kind, such as "Serial" or "TCP".
output-update-rate-accessible = { $name } update rate
output-polled-error-label = Error:
# $error (String) - The polling error with its unit, such as "0.25 ms".
output-polled-error = Error: { $error }
output-stop-on-pause = Stop device on pause (DSTOP)
output-stop-on-pause-tooltip = Freeze every axis at once when playback pauses or stops, or the output disconnects

## Serial output.

output-serial-choose-port = Choose port
output-serial-port-placeholder = serial port
output-serial-select-port = Select a serial port
output-serial-cubic-moves = Cubic moves (TCode 0.4)
output-serial-cubic-moves-tooltip = Cubic moves require a bounded device arrival time. Serial flow control can indefinitely delay a frame.
output-serial-settings = Serial settings
output-serial-port = Serial port
output-serial-select-port-tooltip = Select port
output-serial-refresh-ports = Refresh ports

## Serial line settings. Parity, stop bit and handshake names follow the
## upstream names.

output-serial-line-settings = Serial line settings
output-serial-advanced-settings = Advanced settings
output-serial-line-unsupported = Unsupported serial line settings
output-serial-baud-rate-label = Baud rate:
output-serial-baud-rate = Baud rate
output-serial-standard-baud-rates = Standard baud rates
output-serial-parity-label = Parity:
output-serial-parity-none = None
output-serial-parity-odd = Odd
output-serial-parity-even = Even
output-serial-parity-mark = Mark
output-serial-parity-space = Space
output-serial-stop-bits-label = Stop bits:
output-serial-stop-bits-one = One
output-serial-stop-bits-two = Two
output-serial-stop-bits-one-point-five = OnePointFive
output-serial-data-bits-label = Data bits:
output-serial-data-bits = Data bits
output-serial-handshake-label = Handshake:
output-serial-handshake-none = None
output-serial-handshake-xon-xoff = XOnXOff
output-serial-handshake-rts = RequestToSend
output-serial-handshake-rts-xon-xoff = RequestToSendXOnXOff
output-serial-enable-dtr-label = Enable DTR:
output-serial-enable-dtr = Enable DTR
output-serial-enable-rts-label = Enable RTS:
output-serial-enable-rts = Enable RTS
output-serial-read-timeout-label = Read timeout:
output-serial-read-timeout = Read timeout
output-serial-write-timeout-label = Write timeout:
output-serial-write-timeout = Write timeout
output-serial-preserve-pins = Preserve DTR/RTS
output-serial-refresh-cancelled = Serial port refresh cancelled
output-serial-refresh-timed-out = Serial port refresh timed out
# $status (String) - How the port listing process exited.
# $diagnostic (String) - What the port listing process reported.
output-serial-refresh-failed = Serial port refresh exited with { $status }. { $diagnostic }

## Network outputs.

output-network-invalid-endpoint = Enter an output host and port between 1 and 65535
output-network-invalid-port = Enter an output port between 1 and 65535
output-network-invalid-websocket-host = Enter a WebSocket host
output-network-invalid-websocket-port = Enter a WebSocket port between 1 and 65535
output-network-host-placeholder = ip/host
output-network-port-placeholder = port
output-network-path-placeholder = path
output-network-pipe-placeholder = pipe name
output-network-smooth-moves = Smooth moves (TCode 0.4)
output-network-smooth-moves-tooltip = Ask the device for its TCode version and ease into and out of script reversals
output-network-smooth-moves-pipe = A pipe cannot read the device's TCode version
output-network-pipe-name-label = Pipe name:
output-network-endpoint-label = Endpoint:
output-network-pipe-name = Pipe name
# $name (String) - The output kind, such as "TCP".
output-network-host-accessible = { $name } host
# $name (String) - The output kind, such as "TCP".
output-network-port-accessible = { $name } port
output-network-websocket-scheme = WebSocket scheme
output-network-websocket-host = WebSocket host
output-network-websocket-port = WebSocket port
output-network-websocket-path = WebSocket path and query

## Output toolbars.

# $name (String) - The output kind, such as "TCP".
output-connect-accessible = Connect { $name }
# $name (String) - The output kind, such as "TCP".
output-disconnect-accessible = Disconnect { $name }
# $name (String) - The output kind, such as "TCP".
output-settings-accessible = { $name } settings

## File output.

output-file-set-directory = Set output directory
output-file-directory-not-utf8 = The folder path cannot be saved as UTF-8
output-file-folder-path = Folder path
output-file-select-folder = Select folder
output-file-settings = File settings
output-file-fixed-update = Fixed Update
output-file-format-label = Output format:
output-file-format = Output format
output-file-directory-label = Output directory:
output-file-directory = Output directory
output-file-clear-directory = Clear output directory
output-collapse = Collapse
output-expand = Expand

## Buttplug output. Actuator types such as "Vibrate" come from the Buttplug
## protocol and stay as they are.

output-buttplug-toggle-scan = Toggle Scan
# $rate (String) - The average update rate with its unit, such as "60 Hz".
output-buttplug-average = Average: { $rate }
# $rate (String) - The update rate jitter with its unit, such as "2 Hz".
output-buttplug-jitter = Jitter: { $rate }
output-buttplug-polled-update = Polled Update
output-buttplug-fixed-update-mode = FixedUpdate
output-buttplug-polled-update-mode = PolledUpdate
output-buttplug-endpoint = Buttplug endpoint
output-buttplug-device-map = Device map
output-buttplug-axes = Axes
output-buttplug-connected-devices = Connected devices
output-buttplug-actuator-types = Actuator types
output-buttplug-indices = Indices
output-buttplug-device-label = Device:
output-buttplug-actuator-label = Actuator:
output-buttplug-update-label = Update:
output-buttplug-update-mode = Update mode
output-buttplug-clear = Clear

## The Handy output. HDSP, HSP and HSSP are protocol names.

output-handy-builtin-application-id = Built-in application ID
output-handy-application-id = Application ID
output-handy-connection-key = Connection key
output-handy-credentials-unreadable = Could not read Handy credentials from the credential store
output-handy-credentials-invalid = Invalid saved Handy credentials
output-handy-credential-reader-failed = Could not start the Handy credential reader
output-handy-credential-store-timed-out = Handy credential store timed out
output-handy-credential-reader-stopped = Handy credential reader stopped
# $axis (String) - The source axis ID, such as "L0".
output-handy-source-axis-detail = Source axis { $axis }
output-handy-connection-key-accessible = Handy connection key
output-handy-application-id-accessible = Handy application ID
output-handy-custom-application = Use a custom application ID
output-handy-custom-application-tooltip = Without one, the built-in application ID is used
output-handy-builtin-application-hint = Optional. Leave empty to use the built-in application ID.
output-handy-source-axis = Source axis
output-handy-source-axis-label = Source axis:
output-handy-mode = Mode
output-handy-mode-label = Mode:
output-handy-hssp-upload = HSSP temporarily uploads the selected script to Handy Hosting. For EDI games, it uploads every scene of the selected variant at once, so scenes start without waiting for an upload.
output-handy-hsp-hint = HSP reads scripts ahead so motion stays in step with the video. Live inputs, motion providers and smart limits reach the device about a second late. Seeking or pausing restarts the stream.
output-handy-hdsp-hint = HDSP sends each move as it happens, so motion can stutter when the connection to the Handy servers is slow. HSP is smoother.
output-handy-script-synchronization = Script Synchronization
# $count (String) - How many requests were sent, already formatted.
output-handy-requests = Requests: { $count }
output-handy-select = Select

## Output workers and device input.

# $axis (String) - The axis ID, such as "L0".
output-unknown-playback-axis = Unknown playback axis { $axis }
output-playback-stopped = Playback worker stopped; TCode output was stopped
# $name (String) - The device button's name.
output-input-pressed = { $name }: pressed
# $name (String) - The device button's name.
output-input-released = { $name }: released
# $name (String) - The device input axis's name.
# $value (String) - The input value, already formatted.
output-input-axis = { $name }: { $value }

## Settings of the output shortcut actions. "Maximium" keeps the upstream
## spelling.

output-shortcut-value = Value
output-shortcut-value-offset = Value offset
output-shortcut-value-limit = Value limit
output-shortcut-minimum-limit = Minimum limit
output-shortcut-maximum-limit = Maximium limit

## Axis tabs and axis values.

axis-values = Axis values
axis-values-close = Close axis values
axis-values-open = Open axis values
axis-status-link-axis = Link axis:
axis-status-motion-provider = Motion provider:
axis-status-speed-limit = Speed limit:
axis-status-smart-limit = Smart limit:
axis-status-override = Override
axis-status-bypass = Bypass
axis-status-active = Active
