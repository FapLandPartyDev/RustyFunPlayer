# Installed NixOS Auto-skip and AB playback

The independent review passed the Auto-skip and AB workflow in booted NixOS
using the installed application as UID 1000. The package was built from
`f1f1bf6921dab353089fdcfa704ed15f6140d40a` with only the two fixture changes
included here. The installed ELF SHA-256 was
`a1f060b3ee5808dfefc18ac3cd70ee056928d797ceaedba53a2282982f9694ec`.

The complete [mpv IPC trace](gui-wire.jsonl) contains 13 commands. It covers the
Auto-skip and Set End seeks to 6 seconds, two playing-loop returns, pause, the
boundary return already pending at pause, and one Repeat chapter seek to 7
seconds. The fixture saw no more seeks after Clear. The
[independent report](ab-report.json) records the exact timing limits of that
observation. The previous guest attempt failed while selecting Repeat chapter
after the app had already cleared the loop outside its bounds. The updated
fixture selects Repeat chapter using the actual enabled menu state.

The same guest run reached the required compact window sizes, but three saved
growth frames have black regions below the previous surface. The
[paint audit](compact-report.json) fails complete visual evidence for these
[captures](incomplete-compact-paint). The compact smoke now waits for a painted
output-panel footer and retries an X11 capture raced by a resize. This guest
receipt predates those checks. The known 36-pixel vertical MPV difference and
remaining visual differences stay open.
