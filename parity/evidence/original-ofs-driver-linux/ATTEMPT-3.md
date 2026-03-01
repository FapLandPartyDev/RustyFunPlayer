# Installed attempt 3

The privately isolated retry exited with status 1 before running the OFS
scenario. Its source export came from `50f7b2e`. The driver required the
exact registered package path and used the repaired fixture with SHA-256
`6abf0d40b2d20f046247e8be1568d886ceb2fd9ea28d482bbd680764388cecaf`.
Its Nix registry and cache were copied through read-only SQLite connections
into a private runner directory. The driver and peer have exited.
[Private runner receipt](attempt-3-runner/private-state.json) ·
[Console and driver log](attempt-3-runner/installed-3-peer/installed.log)

The x86-64 QEMU TCG guest booted to stage-2 systemd and finished
`register-nix-paths.service`. At driver time 581.20 seconds the console
predicate returned. At that point the last relevant systemd message was
`Queued start job for default target Multi-User System.` The pinned driver
concatenates console line records. The broad regex matched an earlier
`Reached target` across that queued target name. The guest did not produce
the root shell within the driver's next ten 30-second waits. Cleanup then
terminated the VM. The OFS relay contains zero frames and no guest
application capture exists.

The precise predicate requires `Reached target Multi-User System.` It
rejects attempt 3's captured console and accepts the actual target event in
attempt 2. This change is in a separate driver-only patch. It preserves the
boot, package and UID checks. The failed driver left its temporary state
under `attempt-3-runner/nix-state/builds/nix-395576-1937500050`.
[Console matcher evidence](console-readiness.json) ·
[Driver-only repair](precise-console-ready.patch)

Installed OFS acceptance remains open. The fixture repair passed both
native runs against the exact installed executable, including the
controlled delayed-observation regression. A new booted result is needed
to evaluate the repaired fixture and collect installed timing evidence.
[Prior guest and native evidence](host-and-prior-guests.tar.gz) ·
[AArch64 gate](ARM64.md)
