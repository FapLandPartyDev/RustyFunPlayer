These are authenticated reference artifacts from unchanged MFP 1.32.1 running natively on Windows 11 with .NET/WPF 9.0.0 at 96 DPI. All 22 release files remained unchanged. The isolated guest was shut down after capture; the user's personal guest was untouched.

The transferred archive and every member were checked against [transfer-manifest.json](transfer-manifest.json). Its SHA256 is `461f08a11120528e4104910b370dc357ae6f5be30511fd9ae803193136ca4c9c`. This directory contains the complete idle capture/automation evidence, MPV/L0 images, configuration snapshots and the native run summary. It is a subset of the full remote capture bundle.

Natural window sizes differ by state: idle 600×408, expanded MPV 600×545, expanded L0 with collapsed MPV settings 600×538, and horizontal 1200×410. The original clamps the attempted 600×480 idle size. Match the documented state and configuration before comparing screenshots.

[reference-summary.json](reference-summary.json) records the 32 native captures, five Settings tabs, runtime pins, watchdog checks, preserved exploratory failures and incomplete coverage. In particular, the extended L0 interpolation/auto-home states remain unverified, and the live Device view was partly occluded by the guest taskbar. Capture-tool integrity is a scoped PASS. Rust rendering, complete GUI compatibility and the first-commit gate remain FAIL/unapproved.
