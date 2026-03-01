## Shortcuts: the Shortcut and Input pages of the settings window, gestures,
## triggers and the values of assigned actions. Action names such as
## Axis::Value::Drive are identifiers and stay untranslated.

shortcut-gesture = Gesture
shortcut-shortcut = Shortcut
shortcut-add = Add shortcut
shortcut-clear-gesture = Clear gesture
shortcut-clear-type = Clear shortcut type
shortcut-start-capture = Start capturing
shortcut-replace = Replace selected
shortcut-replace-label = Replace selected shortcut
shortcut-copy = Copy shortcut
shortcut-paste = Paste shortcut
shortcut-remove = Remove shortcut
shortcut-enable = Enable shortcut
shortcut-name = Name
# A shortcut in the list that has a name.
# $trigger (String) - The kind of trigger, such as Button Press.
# $name (String) - The name the user gave the shortcut.
shortcut-named-entry = { $trigger }: { $name }
# $count (Number) - How many actions the shortcut has.
shortcut-action-count = Actions: { $count }
shortcut-clipboard-invalid-shortcut = The clipboard does not contain a valid shortcut
shortcut-clipboard-invalid-actions = The clipboard does not contain valid shortcut actions
shortcut-tab-actions = Actions
shortcut-details = Actions and settings

## Captured gestures

# $keys (String) - The pressed keys, such as Left Ctrl + A.
shortcut-gesture-keyboard = [Keyboard: { $keys }]
# $name (String) - The trigger assigned by the desktop.
shortcut-gesture-wayland = [Wayland Global: { $name }]
# $name (String) - The mouse axis.
shortcut-gesture-mouse-axis = [Mouse Axis: { $name }]
# $name (String) - The mouse button.
shortcut-gesture-mouse-button = [Mouse Button: { $name }]
# $name (String) - The TCode axis.
shortcut-gesture-tcode-axis = [TCode Axis: { $name }]
# $name (String) - The TCode button.
shortcut-gesture-tcode-button = [TCode Button: { $name }]
# $slot (String) - The number of the gamepad.
# $axis (String) - The gamepad axis, such as LeftThumbX.
shortcut-gesture-gamepad-axis = User: { $slot }  Axis: { $axis }
# $slot (String) - The number of the gamepad.
# $buttons (String) - The pressed buttons.
shortcut-gesture-gamepad-buttons = User: { $slot }  Buttons: { $buttons }

shortcut-key-left-ctrl = Left Ctrl
shortcut-key-right-ctrl = Right Ctrl
shortcut-key-left-shift = Left Shift
shortcut-key-right-shift = Right Shift
shortcut-key-left-alt = Left Alt
shortcut-key-right-alt = Right Alt
shortcut-key-left-super = Left Super
shortcut-key-right-super = Right Super

shortcut-pad-left-thumb = Left Thumb
shortcut-pad-right-thumb = Right Thumb
# $stick (String) - The thumb stick.
shortcut-pad-up = { $stick } Up
# $stick (String) - The thumb stick.
shortcut-pad-down = { $stick } Down
# $stick (String) - The thumb stick.
shortcut-pad-left = { $stick } Left
# $stick (String) - The thumb stick.
shortcut-pad-right = { $stick } Right
# $stick (String) - The thumb stick.
shortcut-pad-up-left = { $stick } Up-Left
# $stick (String) - The thumb stick.
shortcut-pad-up-right = { $stick } Up-Right
# $stick (String) - The thumb stick.
shortcut-pad-down-left = { $stick } Down-Left
# $stick (String) - The thumb stick.
shortcut-pad-down-right = { $stick } Down-Right
shortcut-pad-left-bumper = Left Bumper
shortcut-pad-right-bumper = Right Bumper
shortcut-pad-left-trigger = Left Trigger
shortcut-pad-right-trigger = Right Trigger
shortcut-pad-dpad-up = D-Pad Up
shortcut-pad-dpad-down = D-Pad Down
shortcut-pad-dpad-left = D-Pad Left
shortcut-pad-dpad-right = D-Pad Right

## Wayland global shortcuts

shortcut-wayland-native-required = Wayland global shortcuts require a native Wayland session
shortcut-wayland-ready = Global shortcuts are ready to apply
shortcut-wayland-waiting = Waiting for the desktop to assign global shortcuts…
# $error (String) - Why the desktop offers no global shortcuts.
shortcut-wayland-unavailable = Global shortcuts unavailable. { $error }
shortcut-wayland-disabled = Global shortcut is disabled
shortcut-wayland-assign-hyprland = Assign this shortcut in Hyprland. Check hyprctl globalshortcuts.
# $id (String) - The shortcut ID registered with the desktop.
shortcut-wayland-registered = Registered as { $id }. Assign its key in your compositor.
# $key (String) - The key the desktop assigned.
shortcut-wayland-assignment = Desktop assignment: { $key }
shortcut-wayland-unassigned = The desktop has no assignment for this shortcut
# $count (Number) - How many global shortcuts the desktop registered.
shortcut-wayland-count =
    { $count ->
        [one] { $count } global shortcut registered with the desktop
       *[other] { $count } global shortcuts registered with the desktop
    }
shortcut-wayland-apply = Apply global shortcuts
shortcut-wayland-copy-id = Copy shortcut ID
shortcut-wayland-configure = Configure in desktop settings
shortcut-wayland-session-closed = The desktop closed the shortcut session
# $error (String) - The error of the desktop portal.
shortcut-wayland-portal-unavailable = GlobalShortcuts portal unavailable ({ $error })
# $error (String) - The error of the desktop portal.
shortcut-wayland-register-failed = Cannot register the RustyFunPlayer desktop ID ({ $error })
shortcut-wayland-session-denied = The desktop denied the global shortcut session
shortcut-wayland-missing-session = Missing shortcut session handle
shortcut-wayland-unexpected-session = Unexpected global shortcut session handle
# The description of a shortcut in the desktop's shortcut settings.
# $trigger (String) - The preferred key combination.
shortcut-wayland-description = RustyFunPlayer shortcut ({ $trigger })
shortcut-wayland-denied = Global shortcut assignment was canceled or denied
shortcut-wayland-failed = The desktop could not assign global shortcuts
shortcut-wayland-missing-assignments = Missing shortcut assignments
# $error (String) - The error of the desktop portal.
shortcut-wayland-open-failed = Cannot open desktop shortcuts ({ $error })
shortcut-wayland-stopped = The global shortcut portal stopped responding
shortcut-wayland-request-closed = The desktop closed the global shortcut request
shortcut-wayland-unexpected-request = Unexpected global shortcut request handle

## Triggers. The mode names match the original settings.

shortcut-trigger-button-press = Button Press
shortcut-trigger-button-release = Button Release
shortcut-trigger-button-click = Button Click
shortcut-trigger-button-hold = Button Hold
shortcut-trigger-axis-threshold = Axis Threshold
shortcut-trigger-axis-drive = Axis Drive
shortcut-trigger-axis-offset = Axis Offset
shortcut-drive-absolute = Absolute
shortcut-drive-relative = Relative
shortcut-drive-positive = RelativePositiveOnly
shortcut-drive-negative = RelativeNegativeOnly
shortcut-drive-joystick = RelativeJoystick
shortcut-threshold-rising = Rising
shortcut-threshold-falling = Falling
shortcut-threshold-both = Both
shortcut-offset-absolute = Absolute
shortcut-offset-joystick = AbsoluteJoystick
shortcut-hold-on-release = OnRelease
shortcut-hold-while-holding = WhileHolding
shortcut-invert = Invert
shortcut-trigger-value = Trigger value
shortcut-mode = Mode
shortcut-speed = Speed
shortcut-invoke-type = Invoke type
shortcut-click-count = Click count
shortcut-max-click-interval = Maximum click interval
shortcut-min-duration = Minimum duration
shortcut-max-duration = Maximum duration

## Assigned and available actions

shortcut-filter-actions = Filter actions
shortcut-enable-action = Enable action
shortcut-configure = Configure
shortcut-configure-action = Configure action
shortcut-move-up = Move up
shortcut-move-down = Move down
shortcut-remove-action = Remove action
shortcut-resize-actions = Resize assigned actions and action search
shortcut-copy-actions = Copy actions
shortcut-paste-actions = Paste actions
shortcut-assign-action = Assign action
# A configured true value in the summary of an action.
shortcut-summary-true = true
# A configured false value in the summary of an action.
shortcut-summary-false = false
# $count (Number) - How many points the curve or limit has.
shortcut-summary-points = Points({ $count })
shortcut-runner-stopped = Shortcut action runner stopped
shortcut-absolute-path-required = Set an absolute script file path in the shortcut

## Values of actions

shortcut-value = Value
shortcut-value-offset = Value offset
shortcut-duration = Duration
shortcut-position = Position
shortcut-offset = Offset
shortcut-index = Index
shortcut-chapter-index = Chapter index
shortcut-bookmark-index = Bookmark index
shortcut-minimum-skip = Minimum skip
shortcut-octaves = Octaves
shortcut-persistence = Persistence
shortcut-lacunarity = Lacunarity
shortcut-auto-skip-hint = Offset from script start
shortcut-target = Target
shortcut-target-axis = Target axis
shortcut-source-axis = Source axis
shortcut-input-axis = Input axis
shortcut-skip-gap-hint =
    Target axis script to check for gaps
    Empty to check all scripts
shortcut-link-priority-hint =
    When enabled the link has priority
    over automatically loaded scripts
shortcut-select = Select
shortcut-select-axis = Select axis
shortcut-clear = Clear
shortcut-clear-target-axis = Clear target axis
# $label (String) - The name of the field to clear.
shortcut-clear-field = Clear { $label }
shortcut-loop-start-offset = Start offset
shortcut-loop-end-offset = End offset
shortcut-loop-start-position = Start position
shortcut-loop-end-position = End position
shortcut-loop-start-hint = Seconds before current media position
shortcut-loop-end-hint = Seconds after current media position
shortcut-message = Message
shortcut-target-shortcut-name = Target shortcut name
shortcut-increase = Increase
shortcut-decrease = Decrease

shortcut-device-id = Device ID
shortcut-absolute-script-path = Absolute script path
shortcut-script-path-hint = Single-axis scripts load onto the selected axis.
shortcut-script-path = Script path
shortcut-media-path = Media path
shortcut-arguments = Arguments
shortcut-uri = Uri
shortcut-uri-hint = ofs websocket uri
shortcut-endpoint = Endpoint
shortcut-endpoint-hint = ipOrHost:port
shortcut-server-endpoint-hint = scheme://ipOrHost:port
shortcut-account-name = Account name
shortcut-file-name-path = File name/path
shortcut-chapter-name = Chapter name
shortcut-bookmark-name = Bookmark name

shortcut-connection-key = Connection key
shortcut-token = Token
shortcut-api-key = Api key
shortcut-key-handy-reference-failed = Could not allocate a Handy key reference
shortcut-key-server-reference-failed = Could not allocate a media server shortcut key reference
shortcut-key-save-handy-failed = Could not save a Handy shortcut key in the credential store
shortcut-key-save-failed = Could not save a shortcut key in the credential store

shortcut-enable-auto-connect = Enable auto connect
shortcut-auto-skip-enabled = Auto-skip to script start enabled
shortcut-enable-shuffle = Enable shuffle
shortcut-enable-looping = Enable looping
shortcut-enable-load-additional-scripts = Enable load additional scripts
shortcut-flag-request-sync = Request sync
shortcut-flag-bypass-all = Bypass all
shortcut-flag-bypass-script = Bypass script
shortcut-flag-bypass-motion-provider = Bypass motion provider
shortcut-flag-bypass-transition = Bypass custom transition
shortcut-flag-lock-axis = Lock axis
shortcut-flag-invert-script = Invert script
shortcut-flag-link-priority = Link has priority
shortcut-flag-speed-limit-enabled = Speed limit enabled
shortcut-flag-auto-home-enabled = Auto home enabled
shortcut-flag-auto-home-inside-script = Auto home inside script
shortcut-flag-fill-gaps = Fill gaps
shortcut-flag-update-when-paused = Update motion providers when paused
shortcut-flag-update-without-script = Update motion providers without script
shortcut-flag-lock-axes = Lock axes
shortcut-flag-sync-media-resource = Sync on media resource changed enabled
shortcut-flag-sync-script-resource = Sync on script resource changed enabled
shortcut-flag-sync-play-pause = Sync on media play/pause enabled
shortcut-flag-sync-seek = Sync on media seek enabled
shortcut-flag-sync-auto-home = Sync on auto-home start/end enabled

## Choices of actions. The saved values keep their original names.

shortcut-interpolation = Interpolation
shortcut-interpolation-type = Interpolation type
shortcut-pattern = Pattern
shortcut-smart-limit-mode = Smart limit mode
shortcut-motion-provider = Motion provider
shortcut-choice-triangle = Triangle
shortcut-choice-sine = Sine
shortcut-choice-double-bounce = DoubleBounce
shortcut-choice-sharp-bounce = SharpBounce
shortcut-choice-saw = Saw
shortcut-choice-square = Square
shortcut-provider-custom-curve = Custom Curve
shortcut-provider-looping-script = Looping Script
shortcut-provider-random = Random

## Input page

shortcut-input-mouse = Mouse
shortcut-input-gamepad = Gamepad
shortcut-input-logging = Logging
shortcut-input-enable-logging = Enable logging
shortcut-mouse-zone-width = Mouse zone width
shortcut-mouse-zone-height = Mouse zone height
shortcut-mouse-wheel-width = Wheel zone width
shortcut-mouse-wheel-height = Wheel zone height
shortcut-mouse-update-rate = Mouse axis update rate
shortcut-unit-steps = steps
shortcut-gamepad-right-dead-zone = RightThumb dead zone
shortcut-gamepad-left-dead-zone = LeftThumb dead zone
shortcut-gamepad-trigger-dead-zone = Trigger dead zone
# $label (String) - The name of the number field.
shortcut-increase-field = Increase { $label }
# $label (String) - The name of the number field.
shortcut-decrease-field = Decrease { $label }
