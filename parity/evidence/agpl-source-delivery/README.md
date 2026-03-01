# Source archive for native delivery

The portable delivery workflow includes `multifunplayer-source.tar.gz` in the mode-preserving runtime bundle. The verifier compares it to the same manifest used to identify the reviewed build and binds the full bundle to its execution and independent review. The archive retains source for the Rust application and native .NET helper, Nix and CI recipes, pinned plugin fixture metadata, vendored modifications, and the AGPL and upstream MIT notices. [License identifier and text](https://spdx.org/licenses/AGPL-3.0-or-later.html) · [Delivery procedure](../../../docs/ENGINEERING.md)

The local and independent runs matched all 1,737 source inputs and reproduced SHA-256 `6de25ba88727928e9c952c08b0cefd0c0568f47a8713212f0ec337939ac4195b` after adding excluded review evidence. All 62 Python parity tests passed. Ruff, actionlint and nixfmt passed. The independent tests exercised missing, changed and untracked files, unsafe archive entries, executable modes, source aliases and the source snapshot used in the CLI release path. [Independent evidence](independent.tar.gz)

The full release and publication gates remain open.
