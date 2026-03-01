# Per-axis motion settings: bypass, link, motion providers, smart limit,
# speed limit, interpolation and auto-home.

## Settings and their summaries

motion-bypass = Bypass
motion-link-to-axis = Link to axis
motion-without-script = Motion without script
motion-smart-limit = Smart limit
motion-speed-limit = Speed limit
motion-interpolation = Interpolation
motion-auto-home = Auto-home
motion-summary-bypass-script = script
motion-summary-bypass-motion = motion
motion-summary-bypass-transition = transition
# $axis (String) - The linked axis ID, such as L0.
motion-summary-link-priority = { $axis }, priority
# $axis (String) - The input axis ID, such as L0.
motion-summary-smart-limit = From { $axis }
# $speed (String) - The speed limit, already formatted as a percentage.
motion-summary-speed-limit = { $speed }/s
# $delay (String) - The delay in seconds, already formatted for the region.
# $target (String) - The target position, already formatted as a percentage.
motion-summary-auto-home = { $delay } s to { $target }

## Numeric fields

motion-field-speed-limit = Limit:
motion-field-home-delay = Delay:
motion-field-home-duration = Duration:
motion-field-target = Target value:
motion-field-offset = Offset:
motion-field-minimum-gap = Minimum gap duration
motion-field-provider-speed = Speed:
motion-field-octaves = Octaves:
motion-field-persistence = Persistence:
motion-field-lacunarity = Lacunarity:
motion-field-curve-duration = Duration:
motion-unit-units-per-second = units/s
# $field (String) - The field's label, such as "Delay:".
motion-invalid-value = { $field } Enter a finite value in the supported range
motion-increase = Increase
motion-decrease = Decrease
# $label (String) - The field's name.
# $value (String) - The chosen value.
motion-selection-accessible = { $label }, { $value }
# $label (String) - The field's name.
motion-selection-clear = Clear { $label }

## Script file, offset and scale

motion-script-file = File
motion-script-file-label = File:
motion-script-offset = Offset
motion-script-scale = Scale
motion-script-scale-label = Scale:
motion-script-scale-accessible = Script scale
# $percent (String) - 100 percent, already formatted.
motion-script-scale-reset = Double-click to reset to { $percent }

## Speed limit and auto-home

motion-enabled-label = Enabled:
motion-speed-limit-help =
    1 unit is equal to axis value change
    from 0% to 100% or vice versa
# $seconds (String) - Seconds per unit, already formatted for the region, or ∞.
motion-seconds-per-unit = { $seconds } s/unit
motion-home-inside-script-label = Auto-home inside script:
motion-home-inside-script = Auto-home inside script

## Bypass

motion-bypass-all = Bypass all
motion-bypass-disable-all = Disable all
motion-bypass-disable-all-accessible = Disable all bypass
motion-bypass-clear-all = Clear all
motion-bypass-label = Bypass:
motion-bypass-script = Script
motion-bypass-script-label = Script:
motion-bypass-motion-provider = Motion provider
motion-bypass-motion-provider-label = Motion provider:
motion-bypass-transition = Custom transition
motion-bypass-transition-label = Custom transition:

## Link

motion-link-script = Link script
motion-link-target = Target:
motion-link-target-accessible = Link target
motion-link-clear-target = Clear link target
motion-link-priority = Priority
motion-link-priority-help =
    When enabled the link has priority
    over automatically loaded scripts

## Interpolation

motion-interpolation-type = Type:
motion-interpolation-label = Interpolation:
motion-interpolation-linear = Linear
motion-interpolation-pchip = Pchip
motion-interpolation-makima = Makima
motion-interpolation-step = Step
motion-interpolation-smooth-pchip = Smooth (PCHIP)
motion-interpolation-smooth-makima = Smooth (Makima)

## Motion providers

motion-provider = Motion provider
motion-provider-tooltip = Motion
motion-provider-label = Motion provider:
motion-provider-custom-curve = Custom Curve
motion-provider-looping-script = Looping Script
motion-provider-pattern = Pattern
motion-provider-random = Random
motion-provider-common-settings = Common settings
motion-provider-advanced-settings = Advanced settings
motion-provider-input-axis = Input axis
motion-provider-blend = Blend values
motion-provider-blend-help =
    When a script is loaded for this axis
    and motion provider is running
    the output value will be a blend of those two
    based on the slider below
# $percent (String) - The script's share, already formatted as a percentage.
motion-provider-blend-script = Script { $percent }
# $percent (String) - The provider's share, already formatted as a percentage.
motion-provider-blend-provider = Provider { $percent }
# $percent (String) - The script's share, already formatted as a percentage.
motion-provider-blend-script-classic = Script: { $percent }
# $percent (String) - The provider's share, already formatted as a percentage.
motion-provider-blend-provider-classic = Provider: { $percent }
motion-provider-gaps = Gaps
motion-provider-fill-script-gaps = Fill script gaps
motion-provider-minimum-gap = Minimum gap
motion-provider-gap-fill = Gap fill
# Shown before the gap duration field.
motion-provider-fill-at-least = Fill at least
# Shown after the gap duration field.
# $axis (String) - The axis ID, such as L0.
motion-provider-script-gaps = { $axis } script gaps
# $axis (String) - The input axis ID, such as L0.
motion-provider-match-axis-speed = Match { $axis } speed
motion-provider-match-speed = Match speed
motion-provider-update-when = Update when
motion-provider-update-when-classic = Update when...
motion-provider-media-paused = Media is paused
# $axis (String) - The axis ID, such as L0.
motion-provider-axis-without-script = { $axis } has no script
# $axis (String) - The axis ID, such as L0.
motion-provider-axis-has-no-script = { $axis } axis has no script
motion-provider-without-script = Axis has no script
motion-provider-axis-moves = Axis moves
# Shown after the input axis field.
motion-provider-is-moving = is moving
motion-provider-range = Motion provider range
motion-range-label = Range:
# $lower (String) - The lower end, already formatted for the region.
# $upper (String) - The upper end, already formatted for the region.
motion-range-values = { $lower }–{ $upper } %
motion-pattern-label = Pattern:
motion-pattern-triangle = Triangle
motion-pattern-sine = Sine
motion-pattern-double-bounce = DoubleBounce
motion-pattern-sharp-bounce = SharpBounce
motion-pattern-saw = Saw
motion-pattern-square = Square

## Custom curve

motion-curve-restart = Restart curve playback
motion-curve-reset = Reset curve playback
motion-curve-loop = Loop
motion-curve-loop-label = Loop:
motion-curve-sync-on-end = Sync on end
motion-curve-sync-on-end-label = Sync on end:
# $time (String) - Seconds, already formatted for the region.
# $value (String) - The position, already formatted as a percentage.
motion-curve-point = { $time }s, { $value }

## Looping script

motion-looping-script = Script
motion-looping-script-label = Script:
motion-looping-load = Load script
motion-looping-load-accessible = Load looping script
# $error (String) - Why the file picker failed.
motion-looping-picker-failed = Cannot open the script picker: { $error }
motion-looping-no-axes = The funscript contains no axes for this device
motion-looping-no-keyframes = The funscript contains no keyframes
# $path (String) - The script file.
# $error (String) - Why it failed.
motion-looping-load-failed = Cannot load motion script { $path }: { $error }

## Smart limit

motion-smart-limit-input-axis = Input axis:
motion-smart-limit-mode = Mode:
motion-smart-limit-mode-value = Value
motion-smart-limit-mode-speed = Speed
motion-smart-limit-choose-input = Choose an input axis to limit this axis by another one.
motion-smart-limit-when = When...
motion-smart-limit-then = Then...
motion-smart-limit-from-target = from target value
motion-smart-limit-plot-input = Input
# $value (String) - The input value, already formatted as a percentage.
motion-smart-limit-when-axis = The axis value is at { $value }
# $axis (String) - The input axis ID, such as L0.
# $value (String) - The input value, already formatted as a percentage.
motion-smart-limit-when-input = { $axis } axis value is at: { $value }
# $axis (String) - The limited axis ID, such as L0.
# $value (String) - The limit, already formatted as a percentage.
motion-smart-limit-range = Limit { $axis } axis range to:  ±{ $value }
# $axis (String) - The limited axis ID, such as L0.
# $value (String) - The limit, already formatted as a percentage.
motion-smart-limit-speed = Limit { $axis } axis speed to:  { $value }
# $input (String) - The input, already formatted as a percentage.
# $output (String) - The output, already formatted as a percentage.
motion-smart-limit-point = { $input }, { $output }

## Sync settings

motion-sync-settings = Sync settings
motion-sync-settings-title = SYNC SETTINGS
motion-sync-duration = Duration:
motion-sync-duration-accessible = Sync duration
# $seconds (String) - The duration in seconds, already formatted for the region.
motion-sync-duration-value = { $seconds }s
motion-sync-ignored-reasons = IGNORED SYNC REASONS:
motion-sync-warning = Synchronization smooths changes to prevent sudden motion. Change ignored reasons only when needed.
motion-sync-reason-placeholder = custom reason
motion-sync-custom-reason = Custom sync reason
motion-sync-add-reason = Add reason
motion-sync-remove-reason = Remove reason
motion-sync-choose-reason = Choose reason
motion-sync-clipboard = Clipboard
motion-sync-copy-reasons = Copy reasons
motion-sync-paste-reasons = Paste reasons
motion-sync-move-reason-up = Move reason up
motion-sync-move-reason-down = Move reason down
