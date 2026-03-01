# Native axis script lock

The original axis Script menu sequence now includes Lock and Unlock. A locked axis keeps its current script during clear, reload or group replacement. An empty locked axis can accept a first script. The serialized playback owner resolves the toggle and saves each axis flag after its shutdown barrier.

The native mpv and GPUI test changed groups from L2 while L0 was locked. The PTY showed L0 holding 3400 while L2 reached 6499 and L1 homed to 5000. After unlocking and choosing the L0 candidate, L0 reached 6199. The independent SR6 emulator replayed all 32,904 captured commands at their recorded timing. The application saved only L0 as locked, then reopened and displayed the red Unlock item. The stored PackIcon provenance and license checks cover the registered reload and lock glyphs. [Wire audit](wire-audit.json) · [Restored menu](script-lock-restored.png)

Independent review passed this Linux workflow and checked the current menu against the upstream view and setter. The published source supplies the menu reference. A matched native Windows capture of this open menu, lock shortcuts and native NixOS testing at this revision remain open.
