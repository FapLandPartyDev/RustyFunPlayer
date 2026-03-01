# Native device profiles and output recovery

The frozen Linux GPUI executable loaded a saved one-axis profile with a custom `.fixture.funscript` alias and three-digit output precision. After two seeks in real mpv, the kernel Serial PTY received exact `L0320` and `L0679` plateaus. All 127 recorded commands used only L0 and stayed inside its configured range of 200–799. Normal application exit released the port. [Wire audit](wire-audit.json) · [Playback](precision/playing.png) · [Profile editor](precision/device.png)

An axisless selection showed a recovery message and allowed local preview. A manual Serial connection attempt produced zero bytes, and a configured TCP listener received no automatic connection. The selection survived exit. Model tests cover preset enabled-axis persistence, profile order after cloning and renaming, and preservation of rejected profiles without activating them. [Recovery screen](axisless/playing.png) · [Catalog tests and Clippy](check.log)

Both desktop runs focused and left a field displaying the default `0.3333333333333333`, then verified the exact saved value. The valid profile also accepted and saved a changed friendly name. The recovery test preserved an imported friendly name with surrounding spaces when the user left it unedited. [Edited profile](precision/device-after-fields.png) · [Workflow driver](desktop.py)

The frozen input hashes bind the application and the two driver files. Earlier fixture failures are retained. The native capture verifies the PTY wire format, profile persistence and disarmed recovery. Clipboard and broader editor controls, matching Windows visuals, installed NixOS and physical hardware with three-digit precision remain open. [Hashes](frozen-inputs.sha256) · [Prior attempts](initial-failures)

Independent review replayed all 127 commands in the pinned unchanged SR6 emulator at their original capture times. Its L0 target finished at 0.679. The scoped review accepted startup and recovery, alias selection, precision, and the tested editor fields. [Independent review](independent-review.json)
