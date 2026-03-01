# Shared native output expansion

Independent scoped review passed on native ELF SHA-256 `949bdae9d56130d8a0f989b1920b8bc65073f6c4f15c2f1066eab13ac9c150bd`. The original binds the output expanders to a single parent `ContentVisible` value. The native port now shares that state across all eight targets. [Independent review and 33 captures](review.tar.gz) · [Maintained TCP playback](maintained.tar.gz)

- Expanding or collapsing one output changed the state inherited by the other types. New outputs inherited the current state and removal kept it. Separate restarts restored both expanded and collapsed states.
- Old profiles obtained the value from their selected visible output, including a nonzero Serial index. When the saved output was invisible, the active fallback supplied its old value. An explicit shared value took precedence over legacy values.
- The previous executable failed the same native inheritance test. The corrected maintained fixture waited for the actual selected close control after switching tabs, then exercised real mpv and TCP, exact TCode, reconnection and saved endpoint values.

The evidence archives retain both the native negative control and the earlier fixture paint failure. Paired Windows mixed-target captures, duplicate targets beyond Serial and an installed run for this revision remain open. [Checksums](SHA256SUMS)
