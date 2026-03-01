# Adjacent script groups on native Linux

The compact File selector shows adjacent candidates with their directory and filename. It uses group color strips for groups with multiple entries. Choosing a second script in a group changes only the selected axis. Crossing groups applies the other axes' defaults, including clearing an axis absent from the new group. The playback owner preserves script locks and refreshes eligible links. Reload reuses the selected candidate's identity and reads its current contents.

The local grouping policy treats matched basename variants as packs. A loose singleton joins the conventional directory group when one exists. Otherwise the singleton remains selectable on its own. Multi-axis files have their own groups. Repository settings, indexed libraries, global shortcuts, wheel selection and additional sources still require their own implementation and tests. [Public 1.34.6 description](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)

The native GPUI regression exercised real mpv, left-right selection, clear and restore by mouse and keyboard, configured limits, disconnect and reconnect, and settings restoration after restart. The captured 3,859 Linux PTY frames contain 23,089 commands. Recorded JSONL frames reconstruct the raw wire exactly. The independent SR6 emulator replayed all commands at the recorded timing and reached the exact final values on all six axes. The [wire audit](wire-audit.json) identifies a fresh matching frame for every script-group transition.

| Transition | L0 | L1 | L2 |
| --- | ---: | ---: | ---: |
| Conventional group | 3400 | 2840 | 3200 |
| Independent alternate L0 | 4200 | 2840 | 3200 |
| Reload the edited alternate | 4600 | 2840 | 3200 |
| Switch group with L1 absent | 6199 | 5000 | 6499 |
| Switch back from L2 | 3400 | 2840 | 3200 |
| Clear L0 | 5000 | 2840 | 3200 |
| Restore L0 by keyboard and mouse | 3400 | 2840 | 3200 |

The Rust workspace passed 140 tests. Six tests that require peer-specific environments were ignored in that invocation. Clippy passed for all targets. [Source checksums](source-sha256.txt) · [Independent review](../../reviews/adjacent-script-groups-linux.md)
