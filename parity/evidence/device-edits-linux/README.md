# Device settings save on edit

The independent reviewer reproduced two settings losses on the first build. Closing Device Settings directly after a precision step or a friendly-name edit left the previous value in the configuration. [Initial report](initial-failure/independent-review.json)

The corrected build passed five native GPUI close and restart cycles. Precision and axis edits were present in the clipboard export and cloned profile without pressing Enter. Closing Device Settings directly saved the text, default and stepper values. Focusing an unchanged one-third default preserved its exact floating-point bits, and the imported padded friendly name also survived unchanged. Clippy and the device catalog tests passed. [Independent report](independent-review.json) · [Application hashes](application.sha256) · [Checks](check.log)

The earlier native Serial proof covers the device profile before this editor fix. Installed NixOS editor testing, physical hardware and matched original Device settings visuals remain open. [Device profile evidence](../device-profiles-linux/README.md)
