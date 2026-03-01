# Linux D-Bus dependency maintenance

The migration closes RUSTSEC-2026-0370, RUSTSEC-2026-0371 and RUSTSEC-2026-0372 in the all-target workspace graph. The lockfile resolves zbus 6.3.0 for the application, desktop integrations, keyrings and accessibility. The three standalone wire and name crates have been merged into zbus upstream. The advisory configuration is unchanged. [RustSec zvariant](https://rustsec.org/advisories/RUSTSEC-2026-0370.html), [RustSec zbus_names](https://rustsec.org/advisories/RUSTSEC-2026-0371.html), [RustSec zvariant_derive](https://rustsec.org/advisories/RUSTSEC-2026-0372.html), [zbus migration guide](https://z-galaxy.github.io/zbus/upgrading-to-6.html)

| Caller | Resolved dependencies |
| --- | --- |
| MultiFunPlayer global shortcuts | zbus 6.3.0 and its typed D-Bus errors |
| GPUI appearance, file chooser, URI and suspend portals | ashpd 0.14.0 |
| GPUI notifications and keyring | notify-rust 4.19.0 and oo7 0.7.1 with native crypto. oo7 also uses zgvariant 2.0.0 for its GVariant file format. |
| Application credentials | keyring 4.2.0 and its existing Rust-crypto Secret Service store. The pinned local store port uses secret-service 6.0.0-rc.1. |
| GPUI accessibility | AccessKit Unix 0.22.1, AccessKit AT-SPI common 0.19.1, the AT-SPI 0.29.0 facade and local common/proxy ports at 0.13.0. Lockstep and macros resolve at 0.8.0 and XML at 6.0.0. |

The package ports preserve the pinned AccessKit node schema and use zbus's runtime for bus I/O. The application still owns the AccessKit event loop on a background thread, and registration distinguishes a newly installed interface from a duplicate under the changed object-server API. The portal Registry fallback now recognizes UnknownMethod and UnknownInterface as typed D-Bus errors. Suspend inhibition still sends the u32 flag with value 4.

The keyring port follows the upstream draft changes and pins the release candidate exactly. The Linux credential provider still uses the original credential entry identifiers and a DH-encrypted Secret Service session. The released AccessKit and AT-SPI manifests require zbus 5. Published release archives, revision IDs and local patch hashes are recorded in vendor/linux-dbus-maintenance.json. CI reconstructs the complete local package trees from those inputs. [Keyring store draft](https://github.com/open-source-cooperative/zbus-secret-service-keyring-store/pull/39), [AT-SPI upstream manifest](https://github.com/odilia-app/atspi/blob/main/Cargo.toml)

## Verification

- Cargo 1.100.0 resolved the all-target, all-feature graph. Unchanged cargo-deny 0.21.0 reported bans, licenses and sources OK. The font/SVG and date advisories remain on this worktree's base.
- Native compilation of the production shortcut module passed the independent mock peer with v2 ConfigureShortcuts, immediate request responses, matching and duplicate key edges, session closure and cancellation. The same module passed the real KDE v1 portal with nested KWin, a separate focused Wayland client and one matching activation/deactivation at the backend, public portal and client. This fixture exercised the D-Bus client outside the full app.
- The vendored AT-SPI common library passed 1,141 tests, including byte-level serialization and XML signature checks. Against a real AT-SPI 2.62.0 bus and registry, the original and migrated AccessKit adapters each passed activation from disabled state, tree and cache queries, focus, an invoked click callback, a name update event, deregistration and reactivation, window removal and shutdown. Canonical introspection signatures, the sampled event signature, role and state bits were identical.
- The existing GPUI power-profile lifecycle tests passed against an isolated D-Bus daemon. An unlocked real GNOME Keyring passed create, read, replacement and deletion through the application's keyring dependency.

The full maintenance gate still depends on the separate font, SVG and date changes. The results above do not cover other native architectures, all portal backends, a real accessibility bus crash/restart, or a real keyring prompt being denied.
