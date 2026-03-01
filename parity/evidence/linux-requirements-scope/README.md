# Linux compatibility scope review

The independent review found that the initial policy retired the MPC-HC/BE adapter and its controls even though the original MultiFunPlayer client communicates entirely over HTTP. Both peer projects provide an option to accept remote requests. The corrected gate retains this workflow and its final-version state fix. PotPlayer remains excluded because it relies on a local Windows window handle and Windows messages. [Initial review](review.json) · [Updated scope](../../../docs/PORT-PLAN.md)

The corrected policy retains repeat for focused Wayland input and all Device, Input, Shortcut, General and Theme workflows. The protocol restrictions apply to arbitrary background input and compositor-owned toplevel behavior. The independent recheck passed the scope correction and all 21 gate tests. Implementation and real MPC peer verification remain open. [Independent recheck](recheck.json)
