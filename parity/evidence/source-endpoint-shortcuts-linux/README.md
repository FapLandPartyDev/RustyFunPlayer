# Native media endpoint shortcuts

VLC, MPC-HC, and Whirligig expose the original Endpoint Set actions. A valid explicit host and port update the editable endpoint and its next connection. The action accepts the original DNS endpoint prefix syntax and the original bare IPv6 host form. The native resolver selects the DNS address family. A malformed address leaves the previous one intact.

The paused and playing connections stayed active while the shortcut changed the pending peer. Disconnect and restart opened the changed peer where requested. With native VLC 3.0.24, the same operation immediately cleared the old password from the new endpoint. Returning to the original endpoint restored its own password through GNOME Secret Service and authenticated again. The renewed connection and each peer switch were verified in the GPUI window. The MPC and Whirligig tests used local protocol counterparts.

Corrected the VLC shortcut fixture to connect its input while the playback strips were empty and to wait for the source button to paint before pressing it. Earlier runs preserved VLC playback and restart but did not complete the shortcut round trip. The final run also observed the original peer stay connected after its future password was cleared.

Three native runs used the same sealed ELF and a Linux kernel Serial PTY. The independent SR6 emulator accepted all 11,718 commands at their recorded timing. The captured totals were 4,134 for VLC, 4,374 for MPC-HC, and 3,210 for Whirligig. Strict Clippy and the focused endpoint parser test passed. [Validation archive](validation.tar.gz)

Installed NixOS tests, real MPC-HC and Whirligig clients, and original matched configuration visuals remain open.
