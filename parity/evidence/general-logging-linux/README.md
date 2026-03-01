# Native General logging

General retains the original Log level, Enable UI logging and Enable JSON logging controls. They apply immediately and survive restart. The application writes UTC timestamps to the user's XDG state directory and rotates logs on startup and at five MiB. The writer retains ten archives. Diagnostic settings records describe the operation without logging settings values. [Native fixture](../../../tools/gui/smoke_logging_x11.py) · [Rotation and severity tests](reader/rotation-and-severity-tests.log.gz) · [XDG state specification](https://specifications.freedesktop.org/basedir/latest/)

The first build passed the control and persistence checks. An independent malformed-file drop produced an on-screen error while the Error level wrote no diagnostic. The reviewed source and this failure remain available. [First build hashes](first-build/runtime.sha256) · [Independent failure receipt](first-build/independent-missing-error.json)

On exact ELF `262f57f`, a native Xdnd drop logged a single malformed-script error with the path and read failure while UI errors were disabled. Selecting Off stopped subsequent log records and persisted across restart. The same binary passed error notifications and a separate real mpv-to-Serial Xdnd workflow. [Current build hashes](reader/runtime.sha256) · [Native fixture result](reader/logging.txt) · [UTC log](reader/second.txt) · [Error presentation](reader/error.txt) · [mpv and Serial](reader/drop.txt)

Independent testing also verified a successful Trace record, filtering at Info and Off, private permissions, and UTC timestamps with the host set to a non-UTC time zone. A value retained in settings did not appear in diagnostics. [Independent report](independent/report.json) · [Receipt](independent/receipt.json) · [Independent log](independent/application.log.gz)

[Default control state](reader/general-default.png) · [Enabled diagnostic categories](reader/general-enabled.png) · [Authenticated original General](../../../reference/windows-1.32.1/native-initial/settings-general/client.png)

The complete Settings frame still needs visual work. Adapter and plugin diagnostics and installed NixOS coverage of this revision remain open.
