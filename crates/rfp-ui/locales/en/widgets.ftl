# Shared controls: connection buttons, output timing and output ranges.

widget-auto-connect = Auto-connect

widget-update-rate = Update rate:
# $value (String) - The average update rate, already formatted for the region.
widget-update-rate-average = Average: { $value } Hz
# $value (String) - The update rate jitter, already formatted for the region.
widget-update-rate-jitter = Jitter: { $value } Hz
widget-polled-duration = Additional duration:
widget-polled-duration-accessible = Additional polled duration
widget-precise-sleep = Precise sleep:
widget-precise-sleep-accessible = Precise sleep
widget-precise-sleep-help = Uses more processor time for more consistent updates.
widget-offload-time = Offload elapsed time:
widget-offload-time-serial-help = Let the device calculate elapsed time. When disabled, each command can include elapsed time.
widget-offload-time-network-help = Let the device calculate elapsed time. When disabled, send elapsed time with each command.
widget-dirty-axes = Send dirty axes only:
widget-dirty-axes-help = Send an axis only when its encoded value changes.

widget-output-range = Output Range
# $output (String) - The output's name, such as Serial.
# $axis (String) - The axis ID, such as L0.
widget-output-range-accessible = { $output } { $axis } output range
# $output (String) - The output's name, such as Serial.
# $axis (String) - The axis ID, such as L0.
widget-output-range-enable = Enable { $output } axis { $axis }
# $lower (String) - The lower end, already formatted as a percentage.
# $upper (String) - The upper end, already formatted as a percentage.
widget-range-interval = { $lower } - { $upper }
