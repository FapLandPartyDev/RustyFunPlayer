# Resumed numeric editor review

Independent native Linux tests exercised the retained binary identified in precision-result.json after the server restart. They establish basic non-round numeric focus/blur, keyboard/button stepping and normal close/restart persistence. They do not establish a fresh build of the current source. The original build logs and interrupted NixOS output were not recovered.

The independent UI and Rust reports remain FAIL for complete popup workflows: held repeat and focused mouse-wheel stepping are missing, and the subsequent reactive popup focus fix requires native verification. Full workflow, NixOS, plugin and release acceptance remain incomplete. Larger original/reconstructed captures and test drivers remain under .artifacts/review-resumed-ui and .artifacts/review-resumed-rust.
