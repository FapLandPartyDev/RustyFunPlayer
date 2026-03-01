# Stock x86_64 NixOS package at d42f786

A booted NixOS guest installed the stock release-built package and ran real mpv media shortcuts through native Serial, exact private profile migration, and virtual kernel controllers through the packaged C# helper. All three focused subtests passed. Independent review matched 1,019 build-source files and all 39 guest fixtures to `d42f786bb23e72d0ddf6f94392a92d9507186037`. The focused fixture changed only which subtests the guest ran. [Independent report](report.json)

Independent replay fed 81,750 captured Serial commands to the pinned SR6 emulator at the original timing. All 13,625 frames used six axes and respected the configured motion limits. NixOS verified thumb directions, overlapping controller input and repeat, signed analog values, trace logging on and off across restart, and hot unplug before the eight-second Hold deadline.

The stock package's executable SHA256 is `3091a07f0139b33c6abc860d4689252c5d08f2bf1a1535ccef49b8071161fa0e`. Nix registered the guest result at `/nix/store/nppalynd7nw04xwfhzw7bfkmy5vykb6m-vm-test-run-multifunplayer-native` after the subtests and guest cleanup finished. The tool session reported exit 143 after the result was printed. The independent review verified the registered result bytes and confirmed the guest process exited. [Complete test evidence](stock.tar.gz)

The package predates shortcut clipboard and script-loading changes. Physical hardware, final-version visual parity, ARM64 and the full native release suite remain open.
