# Matched Axis Values and motion panel extents

The 96-DPI native GPUI build matches the original Axis Values and loaded
script window extents at 600×601. The first and second 10-pixel bars start
at y490 and y506 in both applications. The previous native display used
17-pixel rows and painted the lower bars at y507, which made the whole
window two pixels taller. The maintained compact smoke checks the two
bar positions as well as the natural outer size.

The original Speed Limit places a five-pixel gap before the reciprocal
readout. Matching that internal gap yields a 220×113 opaque panel. The
Smart Limit description's last line now has a 19-pixel line box. This
yields a 215×413 panel and keeps the numeric inputs and graph geometry.
Auto Home remains 220×176. The archived crops use actual surface edges,
and raw images remain available. No image was scaled or padded.

The loaded script uses the exact original Funscript, delivered through
normal Linux XDND. The selected script remains visible in the original
file row. Its existing extra toolbar label truncates inside the free
space and leaves the toolbar controls in place in this comparison.

## Verification

The pinned developer executable is
`0d9a4489c0c8763f24c713180bc4cce68c93a9959390b0c99a84ad873124e1fd`.
The comparator and maintained compact test passed using native
X11/Openbox. The preserved predecessor fails at the Smart Limit
215×412 surface and the 600×603 Axis Values expansion. An early combined
positive attempt timed out at startup while other tests launched.
The same pinned build passed on a settled retry. Smart Limit previews
are animated. The recorded body has the original settings, with its
percentage readout captured at a nearby animation phase.

The full native X11 regression also passed after the maintained test
opened the new MPV IPC dialog. It used real mpv, a kernel PTY, motion
edits, interpolation, script loading, live output and normal restart.
The pinned SR6 emulator accepted 39,564 timed commands and reached
the exact targets on all six axes.

The original Windows manifest, captured content, source patch,
reproduction scripts, native measurements and hashes are included.
These checks establish the scoped geometry and local workflow.
Installed NixOS and complete visual review remain separate.
