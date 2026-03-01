# Close UI requirement revision

The user requires the closest practical reproduction of MFP, with only minor individual and combined visual deviations. All other revised scope and milestone priorities remain unchanged. The two independent review reports are preserved in `parity/reviews/close-ui-policy-*-linux.md`, including their original findings.

The final small fixes use image-content hash pairs to detect copied captures, require an explicit reviewed equivalence for identical states, and install the pinned decoder in every delivery gate job. Root verified 52 parity-tool tests, Ruff, Nix formatting and workflow lint. These checks validate tooling; they do not approve application UI or workflows. No hosted CI run is claimed. The release gate still fails on 2,363 missing or unverified retained requirements.
