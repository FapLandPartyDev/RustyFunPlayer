# Internal duplicate selection and pending disconnect

The reviewed Linux build selected both duplicate playlist rows by index and returned to the original first basename on 24 shuffled Next operations. The reviewer held an accepted playlist replacement in the filesystem, disconnected the source, then closed GPUI before releasing the read. The app waited for the worker and saved both the replacement playlist and later mode changes.

The maintained ordinary and shortcut workflows passed with native Serial. The pinned SR6 emulator replayed 2,550 and 3,366 commands respectively. All 312 active workspace tests and strict Clippy passed. Installed NixOS and paired original Windows visuals remain open. [Independent report](../file-profile-import-linux/INDEPENDENT.md) · [Independent raw evidence](../file-profile-import-linux/independent.tar.gz) · [Maintained fixtures and validation](validation.tar.gz)
