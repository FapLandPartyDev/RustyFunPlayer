# Independent indexed output Middle and Size Set review

**Scoped PASS** for exact native GPUI ELF `5ea6424ecf9ef696b0825ec9e4c6f6073a666dc44bae2dd3862404453d7d7f4d`, launcher `2622bc6458f0de74c7a5de7cf96cf038b57250c9aad950d151fb18269136673f`, base `ab88416466f5dbc27c23fc8444e7d0673ab87d44`. The five changed source hashes and both runtime hashes matched. This review made only scratch edits.

## Original numeric rules

The public `AbstractOutputTarget.cs:225–251,303–325` shifts Middle by the requested value minus half the existing width. It reduces the shift against the crossed rail without recentering. Size evaluates the requested increment against a 1–100% width bound, expands or contracts around the original center, then repositions the new interval against the crossed rail. The candidate uses those calculations in the original order. The original Set editors use a nullable Target axis and a 0–100% Value, with one-percentage-point steps and percent display. Native Settings exposed both unique indexed names with their matching two fields, accepted target L0 and the entered 38% and 25%, and saved those exact shortcut settings.

## Native mpv and indexed output

In one native 96 DPI X11 session with real paused mpv IPC, two independent kernel UDP sockets and a kernel Serial PTY, the test drove the authored 20% and 80% script plateaus after each action. The narrowed or moved intervals below applied only to UDP/1 unless indicated.

| Action | UDP/1 interval | UDP/1 L0 low / high |
| --- | --- | --- |
| Initial | [0.25, 0.75] | 3500 / 6499 |
| Middle 38% | [0.38, 0.88] | 4800 / 7799 |
| Middle 100%, right clip | [0.50, 1.00] | 5999 / 8999 |
| Size 0%, width floor | [0.745, 0.755] | 7469 / 7529 |
| Size 100%, expansion from right | [0, 1] | 2000 / 7999 |
| Size 25%, centered shrink | [0.375, 0.625] | 4250 / 5749 |
| First Middle 0% | [0.25, 0.50] | 3000 / 4500 |
| Second Middle 0% | [0.125, 0.375] | 1750 / 3250 |
| Third and repeated Middle 0%, left clip | [0, 0.25] | 500 / 2000 |
| Size 87.5%, expansion from left | [0, 0.875] | 1750 / 6999 |

Typed null and unavailable axes left output unchanged, with an MPV speed action proving the rest of their shortcut chain executed. The selected Serial tab and unedited UDP/0 stayed independent throughout. Serial Size 25% then changed only Serial to [0.375, 0.625], with L0 4250 / 5749. Stored intervals and actions matched on normal close, then fresh real playback after cold restart hit the same UDP/0, UDP/1 and Serial plateaus.

The independent decimal audit paired exact observed frames with expected targets at 28 checkpoints on all three outputs. It also verified valid six-axis data and that only L0 departed neutral. An exploratory audit assumption that every unchanged sibling frame had to be at a settled plateau was corrected to permit timed intermediate samples within the sibling bounds. The original audit is retained. Strict SR6 emulator replays accepted 3,126 Serial, 2,784 UDP/0 and 2,778 UDP/1 commands. The UDP/1 scratch verifier resolves the same pinned EroScripts package and uses a 0–100% bound for the deliberate full Width case. Its two-line adaptation is archived. Exact stage-specific limits are verified by the separate native wire audit.

This checks the standard Fixed path on UDP and Serial and the native logical editor. I cover TCP separately. Offset/Drive, WebSocket/Pipe/File runtime validation for these actions, Buttplug and Handy, physical peripherals, installed NixOS, and paired original Windows captures remain outside this review.
