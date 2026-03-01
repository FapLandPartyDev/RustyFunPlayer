# Resizable shortcut action lists

The expanded Actions tab shares a fixed space between assigned actions and search results. Drag the divider or focus it and use Up and Down. Home restores equal heights. Both limits leave a complete row and its controls visible in each list. The search filter and configured shortcut remain available during the resize.

The independent native X11 run used the exact ELF `d649a6fc0b51d15d99e1aecb4cbe5c1d1f23b334a9c18d421c6b16f81ec75b6a`. It exercised both pointer limits, keyboard adjustment, gesture replacement, the unchanged author’s numeric C# action with real mpv and Serial, and disabling and restoring that action across restart. The independently replayed SR6 trace accepted all 27,906 commands. [Maximum](reviewed/actions-divider-maximum.png) · [Minimum](reviewed/actions-divider-minimum.png) · [Configured action](reviewed/shortcut-configured.png) · [Replay](reviewed/replay.json) · [Runtime and source binding](reviewed/binding.json) · [Independent report](reviewed/report.json)

The first build passed shortcut dispatch and was held because the first search row was clipped at maximum split. The corrected build also fixes the splitter semantics. An intermediate test-only color enumeration used Pillow’s default maximum color count and failed on an antialiased crop. Its result is preserved. [Initial review](initial/report.json) · [Clipping capture](initial/clipped-maximum.png) · [Intermediate fixture log](initial/fixture-palette-limit.log.gz)

The authenticated 1.32.1 Shortcut view predates the final split. Full Settings visual acceptance, matched final-version splitter geometry, runtime accessibility inspection and installed NixOS for this revision remain open.
