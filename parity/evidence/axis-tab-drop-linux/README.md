# Native script drops onto axis tabs

A single file dropped onto an axis tab uses the target tab and leaves the current selection alone. The common script area still uses the selected axis. Both paths share script loading, revision checks and the playback owner's lock handling.

The native desktop test dropped a script onto L1 with L0 selected and unlocked. L1 changed from 5000 to 7399 on the serial wire while L0 stayed at 6199. Dropping a different script onto locked L0 with L1 selected left both outputs and the selected tab unchanged. The app also rejected a late read after a media change. The reviewer independently confirmed the wire frames and approved the scoped workflow. The SR6 emulator replayed all 32,028 commands. [Native tab capture](repository-tab-drop.png) · [Wire audit](wire-audit.json)

This component covers single-file targeting and retains the existing file extension policy. Multiple-file drops and registration in the candidate menu remain open. [Upstream 1.33 release notes](https://www.patreon.com/yoooi/posts/multifunplayer-122740969)
