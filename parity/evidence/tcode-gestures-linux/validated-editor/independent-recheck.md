# Threshold validation recheck

**PASS on native Linux for the focused threshold validation.** The application and launcher checksums matched [the frozen manifest](../application.sha256). This run used an isolated Xvfb/Openbox session and the unmodified product. Seven desktop processes closed through the normal window controls and returned status zero.

- Typing 101% and moving focus out of the field painted 100% and saved exactly 1.0.
- Typing −3% and pressing Enter painted 0% and saved exactly 0.0. Clearing the field and pressing Enter restored and saved 0%.
- Entering 67.55% retained the exact double value 0.6755. An ordinary restart reopened with 67.55% and Both selected.
- The field visibly admitted a lone minus sign. Moving focus restored 67.55% and left the persisted value at 0.6755.
- The frozen source explicitly gives the selector the accessible label Mode. This claim is source-verified.

[Terminal transcript](replay.log) · [Values read from each saved configuration](observations.json) · [Upper clamp](101-blur-accepted.png) · [Lower clamp](minimum-enter-accepted.png) · [Empty draft](empty-enter-typed.png) · [Empty restoration](empty-enter-accepted.png) · [Restart](decimal-restart-opened.png) · [Invalid draft](lone-minus-blur-typed.png) · [Invalid restoration](lone-minus-blur-accepted.png)

The previous validation attempt sent 88x as keystrokes. The field filtered the x, leaving the valid input 88. That test's assertion expected an invalid draft and did not apply. Both the original 101% discrepancy and this exploratory attempt remain preserved. Earlier transport and complete shortcut workflow proofs target their recorded predecessor and are outside this focused rerun.
