# Serial discovery without sysfs

The Linux fallback in the pinned Serial library previously panicked if `/sys/class/tty` was absent. The repair returns an empty discovery list for that condition and preserves typed errors for other directory-open failures. Saved and manually entered device paths still use the same Serial open path. [Integrated source](../../../vendor/serialport/src/posix/enumerate.rs#L743) · [Vendor provenance](../../../vendor/serialport.json)

The independent Rust 1.100.0 probe reproduced the previous panic and exercised both exact Serial library versions. The candidate matched the baseline with real sysfs and with a synthetic nonempty Bluetooth entry. Missing sysfs returned an empty list. Invalid path type and permission-denied cases returned their typed errors. A kernel PTY carried exact bytes in both directions with sysfs absent. All 50 files passed the vendor check, and the verifier passed Ruff. [Probe sources, locks, fixtures and outputs](serial-sysfs-probe.tar.gz)

The repair is integrated at `a585610`. The previously reviewed portable binaries and registered NixOS package were built from `e2546df`. [Packaged review](../portable-e2546df-linux/README.md) · [Discovery failure that prompted the repair](../xbvr-e2546df-linux/README.md)
