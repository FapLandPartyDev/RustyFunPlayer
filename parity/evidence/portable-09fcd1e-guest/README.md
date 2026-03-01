# Ubuntu guest runs of the sealed Linux archives

Both archives were built from `09fcd1efa2125a25b7064088e55c9f0d8f02e08d`, with source subject `f4f60bc1b24e4cf8bdfeedcdd9c113acd2bbb3c422739ec62e7e93d08e050688`. Offline Ubuntu 24.04.5 guests ran as UID 1000 on their target instruction sets under QEMU software emulation. The guests verified the extracted files, modes, corresponding source and bundled .NET 10.0.15. The x86-64 guest also verified the candidate Ed25519 seal. Both guests shut down normally. [Checksums](SHA256SUMS)

| Architecture | Archive SHA-256 | Executable SHA-256 | Cargo BOM |
| --- | --- | --- | --- |
| x86-64 | `0147d90357240d5b88a04e0eecb859585824587ce838fef94fd351adaeb92968` | `8d5f825964bb551c36699240c06a0ca038c72df64b897a503ef3d154703fc92a` | 569 packages, all notices included |
| ARM64 | `f83cbe7bcd97782acdae8f85c105cd9f94542369875e1ca6616adb61d68c8601` | `76ca40baa4022292d166eb246cd61a35f451cc39c64c82b3c55f8eab30128455` | 566 packages, all notices included |

## x86-64

Information, original General profile migration with a private exact backup, source tabs, native media shortcuts and the C# helper protocol passed. The media test observed two fresh exact `6.2500` seek commands, separate `6.250000` mpv reports and fresh `L03200` Serial output before the relative offset checks. Its 202,470 commands matched the raw PTY capture and passed the independent SR6 replay at recorded cadence. The external C# test allowed longer emulation waits and retained the JSON, callback ordering and exact numeric assertions. Cold plugin load took 39.97 s and the first awaited axis call took 28.60 s. [Independent receipt](x86_64-review.json) · [Guest results](x86_64-results.tar.gz) · [Console](x86_64-console.log)

The second MPV failure was logged 12.499 s after the disconnected Internal tab painted. The scan fixture allows up to nine seconds for this interval. Internal reconnected and produced the expected motion. The unchanged fixture passed with the same executable on the x86-64 Linux host in 6.444 s. A separate host-side socket trace observed the first retry at 5.966 s and roughly 0.500 s of attach attempts. The guest's Serial activity ruled out a whole-guest pause during its longer interval. Application and socket timings inside the guest remain unresolved, and the guest scan retains its failing result. [Scan timing review](X86-64-SCAN-REVIEW.md)

The quiet guest retry still exceeded both original timing limits. Its traced counterpart measured a 0.501 s socket retry window, followed by 2.014 s before the desktop failure log. Serial reached the exact Internal target 2.982 s after the first MPV failure, and the connected indicator painted at 5.261 s. [Quiet guest review](X86-64-QUIET-REVIEW.md) · [Quiet guest raw evidence](x86_64-quiet-review.tar.gz)

The fixture now polls only the status pixels it uses and retains both timing bounds. It passed on native x86-64. The same sealed archive in an offline Noble guest still missed both bounds, with fallback paint at 5.459 s and the retry failure log at 10.801 s. Its 22,170 bounded commands exactly reconstruct the raw PTY stream. Both the fixture overlay and the failing guest verdict are preserved. [Native region-check timings](x86_64-native-region-timing.json) · [Guest region-check evidence](x86_64-region-review.tar.gz)

## ARM64

Information and source tabs passed. The source scan took 6.318 s from the MPV failure log to the first Internal Connected paint, beyond the fixture's 4.2-second limit. The independent Serial trace first left its default 12.384 s after the log. The separate rescan interval stayed within its limit. The headless helper timed out waiting for its first awaited axis call. The desktop ran the valid plugin, then logged a helper shutdown timeout and failed to save the expected setting during recompile. [Guest results](aarch64-results.tar.gz) · [Driver and fixture evidence](aarch64-driver.tar.gz) · [Console](aarch64-console.log)

The ARM64 media run verified the exact seeks, offset, loop, speed and earlier Auto Skip checks. The manual Auto Skip step produced `8.0000` instead of `5.7000`, and its screenshot still displayed the old value. The capture leaves the text input's focus and commit unverified. Its failing result is preserved, and the maintained fixture now waits for the field's focus before typing. [Fixture correction](../../../tools/gui/smoke_media_shortcuts_x11.py)

The independent SR6 replay accepted 18,336 commands from the ARM64 source scan and 278,202 from the ARM64 media run at original cadence. Both streams reconstructed the raw PTY bytes and moved all six axes to exact final targets. The original guest workflow failures remain in the runtime receipt. [Independent ARM64 review](aarch64-review.json) · [Replay evidence](aarch64-sr6.tar.gz)

### Focused ARM64 retry

A second offline ARM64 Ubuntu guest ran the unchanged archive as UID 1000. The maintained media fixture waited for the manual Auto Skip input to take focus. The app and real mpv exchanged exact `5.7000` and `5.700000` values, then saved the tested settings on exit. The packaged helper passed the ordered headless protocol, with longer external waits for software emulation. The independent reviewer matched every executed fixture to the recorded overlay. All 198,360 Serial commands matched the raw capture and passed SR6 at the original cadence. The first guest's strict scan timing and desktop plugin recompile remain open. [Focused receipt](aarch64-focused-verification.json) · [Independent focused evidence](aarch64-focused-review.tar.gz)

Release promotion remains blocked. The initial guest records and focused retries retain separate results.
