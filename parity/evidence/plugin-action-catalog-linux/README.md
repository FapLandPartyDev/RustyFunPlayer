# Live native C# shortcut actions

The native helper now reports registrations and removals to the desktop. An open Settings window refreshes its shortcut actions and revalidates saved bindings immediately. The application requests the current catalog when notified. A lost callback connection clears the active catalog, retires the helper and surfaces the fault in Plugins.

Independent review verified live registration, removal, re-registration and an actual Serial invocation on the same Settings window. A separate controlled callback failure verified immediate invalidation, normal helper shutdown, a visible fault, zero stale invocations and intact saved bindings. The earlier build kept advertising a removed action after callback loss. [Independent review](reviewed/review.md) · [Earlier stale action](initial/stale-after-callback-loss.png) · [Earlier failure log](initial/callback-loss.log.gz)

The maintained GPUI smoke passed. The direct helper tests passed for the dynamic catalog and the unchanged author sample. Installed NixOS for this revision and the other Settings changes in the 1.34.6 checklist remain open. [GPUI smoke](reviewed/maintained-gui-test.txt) · [Native helper tests](reviewed/native-helper-tests.log.gz)
