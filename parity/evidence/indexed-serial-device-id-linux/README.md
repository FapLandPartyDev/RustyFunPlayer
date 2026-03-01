# Indexed Serial Device ID shortcut

The shortcut selects the requested Serial card by its stable output instance. It resolves exact platform device IDs or an unambiguous native by-id basename through the existing bounded discovery worker. An absent device remains pending. A later connection cannot reuse the previous path while that identity is pending. Editing the manual path clears a stored identity. An existing live Serial session keeps its open connection until stopped.

Native X11 verification used real mpv and three kernel PTYs with a private USB discovery fixture. It verified an indexed live session surviving the edit, a missing identity across restart, the matching device appearing on a fresh PTY, by-id lookup, manual override and persistence. Maintained discovery and refresh tests passed on the same frozen-dependency ELF. Independent SR6 replay accepted all 3,042 captured commands at their original timing. [Validation archive](validation.tar.gz)

Integrated registration retains all eight targets' range actions alongside the Serial-specific Device ID command. Integrated and installed NixOS tests, physical USB devices, and Windows visual review remain open.
