# Dependency licenses

The port and its native plugin host are AGPL-3.0-or-later. The upstream MultiFunPlayer reference snapshot remains MIT, and distributions preserve [Yoooi’s MIT notice](../licenses/MultiFunPlayer-Upstream-MIT.txt). The workspace lockfiles pin the actual dependency closure.

`cargo deny --locked check` audits the workspace with all features for the Linux,
Windows and macOS targets in [deny.toml](../deny.toml), including build and test
dependencies. The license check uses the project's SPDX allowlist and
version-specific exceptions. Known RustSec vulnerabilities and unsoundness in
direct or transitive dependencies fail the check.

The Quality workflow runs the audit on pushes, pull requests and release
promotion. The Nix development shell includes `cargo-deny` for local checks.

The original toolbar icon geometries are Apache-2.0 artwork from Material Design
Icons, distributed through the MIT-licensed MaterialDesignInXaml toolkit.
[Icon provenance and conversion notices](../assets/icons/README.md), author
metadata, the artwork license and toolkit notice are retained separately.

The application icon is derived from Yoooi’s MIT-licensed MultiFunPlayer icon.
[Application icon provenance](../assets/README.md) records the changes. The
desktop entry, AppStream metadata, scalable, fixed-size and symbolic icons are
installed under the application ID `io.github.faplandpartydev.RustyFunPlayer`.

`serialport` 4.10.1 is MPL-2.0. A documented readiness correction preserves
buffered input and ready writes when the peer also reports hangup. Its
explicit nonblocking-mode support lets the connection owner bound a whole write,
including its native syscalls. A native RTS query supports constructor pin
initialization. Original source, modification notices and complete corresponding source are retained
under `vendor/serialport`; the Nix package installs that source and its license.
The MPL requirements for those files still apply when distributing the application. The
version-specific allowance in `deny.toml` applies to this dependency only;
changing its version requires a fresh review of its source and notices.

Native TLS uses a single stack: rustls 0.23 with the `ring` provider for HTTPS (`hyper-rustls`) and
secure WebSocket (`tokio-rustls`, `tokio-tungstenite`) clients. Root certificates come from the
platform store through `rustls-native-certs`. `native-tls`, OpenSSL and `tokio-serial` are no longer
part of the application graph.

Interface text is compiled from Fluent files with `fluent-typed` 0.10.1 (MIT), which builds on `fluent-bundle` and `unic-langid` (Apache-2.0 OR MIT). Numbers, dates and lists are formatted with ICU4X 2.4 (`icu_decimal`, `icu_datetime`, `icu_list` and their compiled CLDR data, Unicode-3.0); the data for every locale adds about 1.5 MB to the release binary. `sys-locale` 0.3.2 (MIT OR Apache-2.0) reads the platform language where the POSIX locale variables are unset.

AppImage updates use the same HTTPS client. A built-in zsync client rebuilds the image with `md4`
and `sha1` (MIT OR Apache-2.0), and `minisign-verify` (MIT) checks the release signature. The
`minisign` crate (MIT) signs test fixtures only.

Parity deviation, pending user approval (not approved): the original's .NET clients on Linux
and the earlier port both used OpenSSL, which accepts some legacy server certificates that rustls
(with webpki) rejects. Secure WebSocket outputs (`wss://`, including Buttplug), the OFS source and
HTTPS clients now reject:

- a server that offers only TLS 1.0 or 1.1;
- a certificate whose host name or IP address appears only in the subject common name, without a
  subjectAltName;
- X.509 v1 certificates;
- SHA-1 signatures.

A trusted self-signed certificate presented directly as the server certificate still works. The
default `openssl req -x509` output marks such a certificate CA:TRUE, which webpki rejects as a CA
used as an end entity. `crates/rfp-adapters/src/tls.rs` accepts exactly that case when the presented
certificate is byte-identical to a loaded trust anchor; the validity period, the server name and the
handshake signature are still verified. The shared verifier reloads the root store when a server
certificate has no trusted issuer, so a certificate or CA installed while the application runs is
trusted from the next handshake on.

Supported self-signed setups are a private CA that issues a server certificate, or a self-signed
server certificate, with subjectAltName entries for every DNS name and IP literal clients use, and
with the CA or certificate trusted by the platform store or through `SSL_CERT_FILE` or
`SSL_CERT_DIR`. `crates/rfp-adapters/tests/native_tls.rs` connects both clients to a CA-issued
server by DNS name, IPv4 literal and `[::1]`; verifies that the common-name-only certificate is
rejected; and checks that a CA:TRUE self-signed certificate is rejected while untrusted, accepted
after it is added to `SSL_CERT_FILE` without a restart, and still rejected for a name it does not
contain. Its throwaway fixtures are regenerated with `tests/fixtures/tls/regenerate.sh`.

The streaming funscript tokenizer follows the shipped Newtonsoft.Json 13.0.4,
including its empty-constructor rejection; historical 13.0.3 comparisons retain
their original scope. Invariant number parsing follows the .NET 9 runtime grammar.
Both are MIT. Their attribution and license texts are retained under `licenses/`.
A JSON5 dependency was removed because its grammar changed observable script behavior.

The native plugin helper pins Roslyn CSharp and Common 5.0.0 (MIT),
Newtonsoft.Json 13.0.4 (MIT), and NLog 5.5.1 (BSD-3-Clause). Its NuGet lockfile
also pins the build-only Roslyn analyzers. The Roslyn license and package
third-party notices, the NLog license, and the Newtonsoft.Json license are
retained under `licenses/`.

The ordinal case table derives from pinned Unicode 15.0.0 data. Its source checksum and regeneration tool are recorded in the generated table; the Unicode data notice is retained in `licenses/Unicode-Data.txt`. The table adds no runtime dependency. It is separate from locale-sensitive collation, which still needs native integration.

GPUI and compatible GPUI components use Apache-2.0. Preserve their licenses and notices when adding them to delivery artifacts.

The current GPUI closure also uses unmodified MPL-2.0 `dwrote` 0.11.5 for Windows font access, `cbindgen` 0.28.0 as a build tool, and `option-ext` 0.2.0 through platform directory discovery. These have individual version-specific allowances and the same notice/source requirements. Permissive dependency licenses include BSD, ISC, Apache, Unicode, Zlib and CC0. Dual-license expressions are satisfied through their permitted alternatives.

For binary delivery, make the corresponding source for the exact shipped revision available under the AGPL distribution terms, including the required build and installation scripts. Preserve the third-party licenses and source obligations for the actual package contents. Review the redistribution permissions of community plugin fixtures and reference artifacts before including them in a source release.

The UI uses community-packaged `gpui-pre` and `gpui-pre-platform` 0.3.12 from
Zed commit `d2a4fb6`, with `gpui-component` and `gpui-kit-assets` 0.10.0.
The composed Linux graph passed the advisory, ban, license and source checks
with the existing policy. CI checks vendored bytes against their original
packages and the documented patches. The passing reviews cover the retained
SVG assets, text rendering, D-Bus and credential protocols, and native shortcut
workflows. The final package must rerun those checks against its exact lockfile.
[Vendor provenance](../vendor/README.md) · [SVG and text review](../parity/reviews/font-svg-maintenance-linux.md) · [D-Bus review](../parity/reviews/dependency-maintenance-dbus-linux.md)

GPUI Kit’s embedded Lucide control icons retain their ISC/Feather notices in `licenses/GPUI-Lucide-Icons-ISC.txt`, copied unchanged from pinned gpui-kit-assets 0.10.0. The serial refresh control uses its built-in `icons/refresh-cw.svg`.

## Native Cargo notices and BOM

Run this from the repository root after building the native release and before packaging `dist`.
Use the same Cargo target triple as the build and a fresh output directory.

```sh
python3 tools/parity/cargo_notices.py --target "$RFP_TARGET" --output dist/licenses/cargo
```

The generator matches locked, target-filtered Cargo metadata with the normal and build dependency
tree for `rfp-ui` using default features. `bom.json` records the lockfile digest, target and
build host, exact crate versions and crates.io source checksums, and repository-relative manifests
for workspace and patched packages.
It retains SPDX expressions, translating Cargo's legacy slash-separated alternatives to `OR` and
recording the original declaration when it differs.

The `notices/` tree contains original package files and their byte checksums are listed in the BOM.
File origins are relative to the published crate for registry packages and to the repository for local
packages. The workspace license and the separately retained GPUI Kit Assets Apache license are also
included. `license_notice_status` records packages with a top-level or declared license file
(`included`), packages with licenses found only in subdirectories (`nested-only`), and packages with
no license file found (`missing`). Other notices, such as copyright statements, are included when
present. Review these statuses and the collected files when assessing redistribution obligations.

The [reviewed upstream notice index](../vendor/cargo-notices/index.json) covers the 24 gaps in the
initial x86_64 release BOM. It links each crate version, crates.io archive checksum and license
expression to its published commit and the exact upstream files. Monorepo files that match across
multiple crate revisions are shipped once, with a revision-specific URL in each crate's BOM row.
The generator verifies the retained file checksums and published crate identity offline. A
supplemental license file counts as `included`; the Cargo expression still records all declared
alternatives. The embedded SDL controller database notice remains in the `gilrs` package entry.

The three remaining crates in the initial audit are covered by supplemental files whose origins
are distinct from the published crates:

- **`pathfinder_geometry` 0.5.1** retains the literal published VCS identity. The manifest and all
  nine Rust source files match the official `geometry` snapshot at `1cd5966`, including the
  source headers. Both root licenses are byte-identical to the `pathfinder_simd` copies.
- **`seahash` 4.1.0** retains the MIT text added by the immediate child of its published commit.
  That commit adds only the license file. The predecessor TFS notice is retained separately.
  The nine files of the TFS `seahash` subtree match the standalone repository's initial import,
  and the MIT declaration and original author persist through the published 4.1.0 revision.
- **`mac` 0.1.1** retains its original README and the ASF's canonical Apache-2.0 text for the
  explicitly granted Apache alternative. The ASF text is pinned to the foundation's website
  source revision and matches the public canonical bytes. The verified tag contains no
  standalone license or NOTICE file.

All 24 audited crates are reachable via normal Cargo edges. `profiling-procmacros` and
`rust-i18n-macro` are host procedural macro crates that run during compilation.
`rust-i18n-support` is used by both the macro and the target library.

Use `--offline` when the Cargo sources are already available locally. Nix installs the same outputs
under `share/doc/rustyfunplayer/licenses/cargo`, using its vendored
Cargo sources. This BOM covers the Cargo graph. Asset notices, NuGet and the .NET runtime,
native system packages, and exact binary build receipts are tracked through their existing
distribution inputs and records.

## In-app licenses

The Information dialog's **Licenses** button lists every license the application carries: its own
AGPL license, the component licenses in [`licenses`](../licenses) with the Roboto font license, and the
license and notice files of each Rust crate in the binary. The `rfp-ui` build script collects them
when it builds, so the list follows the lockfile without manual updates. It selects crates from the
same locked metadata and `rfp-ui` dependency tree as the notice generator above, finds their files
with the same name rules and adds the reviewed upstream notices. It reruns Cargo offline only when
the lockfile or target changes. If Cargo cannot be queried, the build still succeeds with a warning,
and the dialog says that the crate licenses were not collected.
