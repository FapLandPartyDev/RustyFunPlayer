# Installed UDP FixedUpdate on NixOS

The independent review passed manual UDP FixedUpdate at `1dd4cd1` in a booted x86-64 NixOS guest. The app ran as UID 1000 through `/run/current-system/sw/bin/multifunplayer`. The reviewer matched 905 production source files and their modes to the commit and verified the installed binary SHA-256 `9a0d132b6329c5f96acfa882c60d921e4dc4adda77df1c5b0f7cb39f3240827e`. The UDP fixture and its used helpers match the tested revision.

Real mpv played a local script and the installed app sent 1,849 complete kernel UDP datagrams. L0 reached exactly `3200` and `6799`. The first 1,625 packets carried six axes. The final 224 omitted R1 after disabling it, while L0 remained at `6799`. The independent SR6 emulator accepted all 10,870 commands and verified six targets. Trace SHA-256 `cb597f143a7e460215703ecc0f2b324b959760642d2c28822591b398176bb5ce`.

The workflow entered and saved `localhost`, the peer port and the disabled axis. A 250 ms observation after disconnect saw no more output. The app closed normally. The test used a loopback peer under Xvfb and QEMU software CPU emulation. The recorded timestamps measure reception by the fixture. Firmware timing, remote devices, and the later duration-control revision remain outside this checkpoint.

The preceding mpv/serial workflow reached script-group switching and hit the guest driver's command timeout. The UDP subtest ran and passed independently of that result. Full installed Linux and release acceptance remain open.
