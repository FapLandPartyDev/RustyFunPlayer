# Current media and script in the compact toolbar

The native GPUI toolbar keeps its 36px height while showing the current media and selected script. The independent reviewer replayed real mpv, Serial and disconnect. A new clip changed the script and moved L0 from 3200 to 6799. Disconnect cleared both labels. The unchanged SR6 emulator accepted all 3,336 commands at recorded timing. [Independent report](independent-review.json) · [Replay log](replay.log)

A first run found that a long tooltip extended past the edge of the client. The revised build wrapped a 160-character unbroken name inside the 600px window, including both filename suffixes. The toolbar still elides long text. [First finding](initial-failure/independent-review.json) · [Media tooltip](native/media-tooltip.png) · [Script tooltip](native/script-tooltip.png)

Matched original final-version visuals, assistive technology, selected-axis changes, installed NixOS and physical hardware remain open. [Application hashes](application.sha256) · [Source checks](check.log)
