# The device profile editor in Settings. Built-in device names such as
# "TCode-0.3" are product names and are not translated.

device-recovery = Device missing or has no enabled axes. Select a device with enabled axes to enable outputs.
device-reset-notice = Changing device and removing or disabling axes will reset certain settings.
device-apply-notice = Changes apply immediately. Outputs disconnect; reconnect to resume.
device-clone-notice = Clone this device to customize all settings.
device-unavailable-profiles = Some device profiles could not be loaded. Their definitions are preserved in settings.

## Device profiles.

device-selected-label = Selected device:
device-selected = Selected device
# $name (String) - The device profile's name.
device-default-profile = { $name } (default)
# $name (String) - The name of the device being cloned.
device-clone-name = { $name } (custom)
device-add = Add device
device-clone-title = Clone device
device-rename-title = Rename device
device-name = Device name
device-clone-selected = Clone selected
device-create-from-clipboard = Create from clipboard
device-export-selected = Export selected to clipboard
device-rename-selected = Rename selected
device-remove-selected = Remove selected
device-output-precision-label = Output precision:
device-output-precision = Output precision

## The axis table.

device-column-name = Name
device-axis-name = Axis name
device-friendly-name = Friendly name
device-funscript-names = Funscript names
device-funscript-names-help = Name files <video name>.<funscript name>.funscript. Use * for files without an axis name. Names match from left to right.
device-funscript-name = Funscript name
device-add-funscript-name = Add funscript name
device-remove-funscript-name = Remove funscript name
device-default-value = Default value
device-enable-axis = Enable axis
device-remove-axis = Remove axis
device-add-axis = Add axis

## Errors of a device edit.

device-error-name-missing = Enter a device name
device-error-name-taken = A device with that name already exists
device-error-precision-range = Output precision must be between 1 and 10
device-error-precision-invalid = Enter an output precision from 1 to 10
device-error-no-axis-list = The device has no axis list
device-error-empty-axis = The device has an empty axis entry
device-error-axis-id = Enter an axis from A0 to Z9
device-error-axis-duplicate = Axis identifiers must be unique
device-error-axis-default-range = Axis defaults must be between 0% and 100%
device-error-default-invalid = Enter a default from 0% to 100%
device-error-no-funscript-names = The axis has no funscript name list
device-error-funscript-names-missing = Missing funscript names
device-error-funscript-name-exists = Enter a new funscript name
device-error-clone-failed = Cannot clone this device
device-error-clone-to-customize = Clone this device to customize it
device-error-axis-unavailable = This axis is unavailable
device-error-axes-exhausted = The device uses every available axis
device-error-clipboard-invalid = The clipboard does not contain a valid device
