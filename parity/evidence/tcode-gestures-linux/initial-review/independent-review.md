# Independent native TCode shortcut review

Frozen Linux ELF SHA-256 `9a80b206db6b662594976071e951c79c8dd0530c3b9af10634f9f920783f19de`. The review used the exact launcher and packaged .NET helper recorded in [inputs.sha256](inputs.sha256). The desktop ran on private Xvfb display 167 and connected to a kernel PTY. The fixture started with a legacy Press binding and no newly configured Shortcuts.

## Native workflow PASS

- Actual GPUI gesture capture took a button and changed axis both named SAME from the same PTY. The menu offered two typed entries. [Captured descriptors](gesture-menu.png)
- The reviewer added Button Release and Axis Threshold through the desktop, selected Falling and Both through the Mode menu, entered 67.5%, stepped to 68.5% and back, and assigned separate fixture C# actions using the Actions listing. The existing Button Press assignment stayed selected by the same inbound name and executed correctly. [Button types](button-types.png) · [Trigger mode menu](mode-open-final.png) · [Threshold step](threshold-step-up.png) · [Assigned Release](release-action-assigned.png)
- The first process executed Press, Both and Release in the actual order of separate matching frames. The second process executed Both from a changed sample below 67.5% before the Press and Release sequence. Both processes exited normally through the desktop close control and closed their PTY descriptors. The reopened Settings panel showed the exact threshold and mode, and the persisted binding array matched after the second close. [First process](app-first.log) · [Restarted process](app-second.log) · [Observed actions](ui-observed-actions.json) · [Saved settings](ui-saved-settings.json) · [Restored panel](restored-settings.png)
- The partner's first passing Serial capture contained 464 frames and 27,828 raw bytes, reconstructed byte for byte from the original JSONL. The pinned EroScripts SR6 emulator replayed those frames at recorded timing and accepted 2,784 commands with exact final targets on all six axes. The independent UI process wire also matches its JSONL. [Capture receipts](wire-integrity.json) · [Emulator log](parent-serial-sr6.log)

## UI acceptance HOLD on this ELF

Entering 101% and moving focus to another field leaves 101% visibly displayed while the implementation silently keeps the previous valid value. The original threshold control declares a maximum of 100%. The issue creates a persistent discrepancy between displayed and active threshold. [Observed invalid state](threshold-invalid-blurred.png)

Pinned TCode clamps normalized deltas into [0, 1]. Decreasing unsigned samples therefore reach Both, with zero delta, and never meet the original Falling predicate. The report covers this exact Linux desktop milestone. Final-original paint, current installed NixOS, global input, and the other gesture families remain open.
