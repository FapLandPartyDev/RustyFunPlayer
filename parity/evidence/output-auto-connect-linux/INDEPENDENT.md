# Independent indexed Auto-connect and UDP review

**Scoped pass on ELF `70656f49b328943c0261728a5570462f25e42879b7284a3ee9829bc93c834f08`.** The launcher and executable hashes verified. I reconstructed all 14 changed source files from the frozen patch against `c20d683` and matched their pinned hashes. The two final checks used native X11/Openbox at 96 DPI, private application profiles, real mpv and only owned loopback peers.

## Native actions and persistence

On display `:461` the Settings editor added the exact original name `UDP/0::AutoConnectEnabled::Set`, displayed its default Boolean `[false]` and opened the original `Enable auto connect` caption. Clicking the checkbox persisted a Boolean `true`. Real Serial input then invoked Set and Toggle. UDP/0 and UDP/1 emitted exact low/high TCode pairs of 3200/6799 and 3500/6499 at their distinct configured ranges.

Setting false and disconnecting UDP/0 kept it idle across multiple scans, while UDP/1 continued writing from the same UDP source socket. The parameterless Toggle resumed UDP/0. After the final disable and normal restart, only saved-true UDP/1 restored its connection and emitted the exact paired low and high values. The File/0 Auto-connect flag also stayed true across restart and created no file in the accessible recording directory. Original File's automatic path returns before recording.

## Resolver retry and owner reuse

On display `:459` an independent scratch interposer held an actual `getaddrinfo` invocation for one synthetic hostname and diverted all fixture lookup results to loopback. It issued no DNS requests. A second named sibling resolved during that hold and sent exact `L03500`. The first invocation remained the sole pending lookup for 8.121 seconds through scanner retries, removal and re-add of the same UDP output index. After release, the replacement began a new lookup 104 ms after the old call returned. The retired listener remained empty. A real mpv seek produced exact `L07999` at the replacement and `L06499` at the unaffected sibling. The desktop shut down normally and stored the correct new tab order and endpoint.

The source keeps the semaphore permit with the native call after its caller times out or cancels. Each transport owns a resolver per output. Removing and reusing the index carries the existing connector forward, so a replacement cannot admit overlapping lookups. Numeric sockets bypass resolution. The selected action instance guard keeps native input settings and flags scoped throughout the scan lifecycle.

The initial `b1d5a5db` passed the same typed and two-output restart workflow but reproduced overlapping blocked lookups 5.055 seconds apart. The older `7fe9c785` negative showed a valid saved-true UDP tab remained idle. The archive keeps both negatives and initial fixture diagnostics. Early Settings captures sampled the animation or sent the filter before focus settled. The passing fixture verifies the exact one-row filter and native Boolean state before invoking the action.

Independent review found no scoped blocker. Physical equipment, installed NixOS acceptance and matched Windows visual review are separate checks.
