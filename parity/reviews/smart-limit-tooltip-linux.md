# Final Smart limit tooltip and graph recheck

**Scoped PASS on the corrected candidate.** This closes the avoidable wrapped-tooltip finding and supports the previously reviewed default Smart limit panel plus the concrete graph interactions. Full UI, complete playback workflow, booted NixOS and release acceptance remain incomplete.

The previous report remains FAIL for its tested candidate1017c64… because its hovered point tooltip wrapped onto two lines. This report is a separate follow-up; it does not rewrite that evidence or treat its initial draft as final acceptance.

## Fresh independent execution

Tested binary SHA256: `9836ef6baba280fb53388e8d104aba166f7a3005af1b67f52b0d532ea5418662`. The source module, executable, wrapper and private driver stayed byte-identical across this run; see before/after hash manifests. I ran `native/check-final.py` through the recovered Nix Python/PRoot runtime with this directory's unique output and isolated XDG settings. It owned Xvfb/Openbox and closed the application normally. Production stayed read-only; no commits or delegated work.

The fresh `runtime/hover.png` now visibly renders `25%, 100%` on one line in a white card immediately to the left of the point, including near the plot's left edge. The fixed transparent alignment wrapper gives the card intrinsic width and explicit NoWrap; it no longer wraps or compresses the background. The card's right edge is approximately10px left of the point, consistent with the original Left-placement source. Native antialiasing/shadow differences remain minor in this observed state.

The same fresh run again opened the panel, dragged a point, inserted and deleted a separate point, and closed with settings saved. The final points are exactly `(46.6,80.80000000000001)` and `(90,0)`. This also checks that the wider noninteractive alignment wrapper did not obstruct these graph gestures. The earlier independent1017c64… Escape-during-drag/closed-paint/release/reopen check found no stale keyed drag and remains valid for that code path, which this tooltip-only change does not alter; it is not falsely presented as a new cancellation run on this binary.

## Acceptance boundary

Original matched Smart limit captures recovered from the retained archive, original XAML/code and the prior report remain the visual baseline. The corrected full rotated Output labels, clear-before-arrow control order, original-sized plot, close panel density, preview and numeric controls remain present. The parent's final painted Speed-mode and restored-curve captures address the earlier misleading screenshot of an open Value menu. Parent-produced wire/emulator evidence has its own provenance and is not relabeled as my execution.

This is a scoped review of the default light96DPI panel and recorded interactions. Complete original focused/menu states, other themes/DPI/platforms, all point-order/locale edge cases and the broader feature list remain separate required work. No full release or complete mpv→serial milestone approval is granted.
