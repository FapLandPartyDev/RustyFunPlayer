# Installed NixOS VLC and indexed Pipe checkpoint

Independent assessment of the AGPL-3.0-or-later `b2aa9cb` package on a stock x86-64 NixOS guest. All 198 package checks passed. The runtime used the installed package as UID 1000. The verifier checked package contents, corresponding license bytes, native helper and dependencies.

- Native VLC restored its credentials from the guest's GNOME Secret Service and drove Serial TCode from a local script. The verified L0 targets were 3200 and 6799, followed by six axes at 5000.
- Two independent Unix Pipe targets exercised playback, removal, index reuse and restart. The surviving peer received 6,671 frames during the removed peer's silent interval. Their exact final L0 targets were 7999 and 6499.
- Indexed File stopped at the test's window-discovery deadline, before the first recording action. The same package passed the Funscript and CSV workflow on host Xvfb. The host run is a diagnostic and installed File remains open for this attempt.

The independent SR6 replay accepted **149,850 timed commands** from the two passing guest workflows with exact six-axis finals. The unsuccessful File case kept the combined guest result unregistered. All 31 guest artifacts were copied before teardown and verified against their source. [Checksummed report, guest data and separate host diagnostic](verification.tar.gz)
