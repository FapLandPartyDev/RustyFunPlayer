# Independent indexed Handy review

**Scoped pass for ELF `eaa4474f6ea916b56f572469a81c4ac84633d4efc571a9d81a9cb5cafb16f88e`.** Both executable and launcher hashes matched. I reconstructed and verified the eight updated source files from the frozen `d20862d` base and corrected patch. The initial `a2820977` source receipt was independently reconstructed from its own frozen patch. The active draft had moved after the first freeze, which explains the two mismatched live-draft files recorded separately.

The independent native checks used Xvfb/Openbox at 96 DPI, a private profile, two private D-Bus sessions and real GNOME Secret Service. A test relay withheld the app's `OpenSession` until an explicit marker. All credentials were synthetic. These checks issued no Handy network requests.

| Check | Initial candidate | Corrected candidate |
|---|---|---|
| Legacy hidden primary with valid stored keys | Add revealed the retained tab with blank credentials and disabled Connect | Both tab addresses loaded from their own accounts. Add revealed the retained primary with Connect ready |
| Two edited slots while the vault response is withheld | Exit took 20.070 s and mislabeled the timeout as a VLC error | Exit took 10.071 s with one shared wait window, generic system credential error and failure status |
| Old account lookup returns after removal and reuse | Early process-suspension diagnostic could not establish ordering | Relay held `OpenSession` for 0.973 s through removal and re-add. Both original `GetSecret` calls completed after reuse |

In the decisive stale-load run, the new primary's complete screenshot matched byte for byte before and after the actual vault replies. The sibling became Connect-ready. On close the vault deleted only the old slot 0 account. The sibling's credential and saved bit stayed intact. The profile preserved order `[1, 0]`, selected fresh index 0, unset its axis and stored no credentials in JSON. The stalled-save cases left both vault items absent and both saved flags clear. Credential values were absent from the application's error output.

The source keys durable credential identity by profile and output index. Index zero retains its prior account key. The restore callback checks the current connection field entity and removal status, then yields to manually edited credentials. View callbacks require the current visible owner. Removal advances the worker generation, cancels the session and prevents slot reuse until retirement completes. Desktop exit drains output handles before writing credentials. The corrected save code starts the Handy writes together and bounds their wait without serial timeouts.

Prior diagnostics remain available. Proot swallowed an attempted process-level stop, so those traces cannot establish an actual delayed reply. An earlier relay run sampled an unpainted region during GPUI's window resize. The final stale case waited for settled card paint and recorded the actual held, forwarded and returned bus calls.

This review covers indexed ownership and credential lifecycle. The parent separately exercised two loopback HTTPS devices with real mpv. Matched Windows visuals, physical equipment and full release acceptance remain outside the scope of this evidence.
