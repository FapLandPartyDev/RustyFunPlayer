# Manual source admission during Auto-connect

Exact sealed f2ee6eb0984eaaab93ff709dc1fc574a4fc0cde7 passed on native X11 at 96 DPI with isolated X594. The independently checked sealed ELF and launcher hashes are in runtime.sha256. The fixture used a real Serial PTY, a held loopback Zoom Player greeting, a separate Whirligig TCP protocol peer, the native Internal playlist, and actual Funscript files.

| Observed event | Manual gesture | No-gesture control |
| --- | ---: | ---: |
| Zoom greeting to explicit failure reply | 224.658 ms | 206.023 ms |
| Shortcut chain began before Zoom reply | 125.761 ms | |
| Zoom reply to manual Whirligig TCP accept | 3.880 ms | |
| Zoom EOF to manual Whirligig TCP accept | 3.804 ms | |
| Manual Whirligig retirement to Internal painted Connected | 1,838.006 ms | |
| Zoom reply to Internal painted Connected | | 84.194 ms |
| Timed commands accepted by the independent SR6 emulator | 4,812 | 2,190 |

During the held automatic attempt the actual PTY sent the native MANUAL gesture. The running shortcut logged its first action before the fixture released an explicit Zoom 0201 rejection. Zoom closed its socket after receiving that rejection. Whirligig accepted exactly one connection after that EOF, and the shortcut logged its final action after acceptance. The GUI showed Whirligig Connected and the loaded sidecar, with exact L03200 on Serial. Internal remained disconnected across 45 samples over the 1.8-second scan interval and emitted no L06799 in that ownership window. Internal took ownership only after Whirligig was manually disconnected and the next scan ran. It then loaded the intended playlist item and emitted exact L06799. With the same executable and profile, the control omitted the gesture and the ready Internal playlist won the first pass. It emitted L06799 and the Whirligig peer accepted zero connections.

The independent audit checked the two receipts against the actual capture timestamps and newline-delimited TCode frames, which reconstruct the raw PTY bytes. Each frame contained the six expected axes in order, with all commands inside configured limits. The application and Serial session closed normally in both runs. The Whirligig socket closed after the deliberate operator disconnect. The X594 socket and lock disappeared after teardown.

The first diagnostic incorrectly left the MPV tab visible. The second isolated the correct tabs but captured before the Connecting paint. Both assertions and raw files are preserved. The final fixture waits for the painted Connecting state before injecting the button. No application source or sealed runtime files were changed. Scope is this exact development runtime and native X11/TCP/PTY workflow. Installed NixOS and a physical device are outside these receipts.

To replay, use the sealed launcher, an available X11 display and the checked-in Python helper stack. The activity used the following invocations from repository root.

```sh
proof="$PWD/.artifacts/source-scan-manual-f2ee6eb"
launcher="$PWD/.artifacts/combined-f2ee6eb0/launcher"
PYTHONPATH="$PWD/tools/gui" bash .artifacts/recovery-tools/gui-x11-run.sh \
    594 "$proof/manual.py" --binary "$launcher" --output "$proof/retest-manual"
PYTHONPATH="$PWD/tools/gui" bash .artifacts/recovery-tools/gui-x11-run.sh \
    594 "$proof/manual.py" --binary "$launcher" --output "$proof/retest-control" --control
```
