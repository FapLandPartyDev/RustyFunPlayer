# Replay serial captures with Tempest TCode v0.4

This Linux-hosted test compiles the original MIT Tempest parser and motion
implementation with a simulated Arduino clock and EEPROM. The verifier checks
the source hashes and the interpreter's D1 reply before evaluating captured
frames. It samples all six axes every simulated millisecond, checks position
and optional instantaneous velocity bounds, and checks final positions after
the firmware's timeout ramp.

```sh
git clone https://github.com/multiaxis/TempestTCode.git /tmp/rfp-tempest-tcode
git -C /tmp/rfp-tempest-tcode checkout --detach 762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1
python3 tools/emulator/tempest/verify.py /tmp/rfp-tempest-tcode \
  .artifacts/gui-cubic-v04-pchip/serial-wire.jsonl --require-gradient
```

`--initial` supplies six positions in L0, L1, L2, R0, R1, R2 order.
`--minimum` and `--maximum` use the firmware's 0–10,000 position units.
`--max-velocity` uses its velocity units of ten position codes per second.
`--samples` preserves the simulated positions and velocities as CSV.

The harness tests the host-compiled firmware algorithm. Device bootloader,
UART timing, microcontroller clock rollover and physical actuation require
separate hardware tests.
