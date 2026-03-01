# Reviewed dependency patches

These packages retain their upstream licenses. Original registry archives and
checksums are recorded alongside each patch. CI verifies every vendored file
against those archives.

- `gpui-pre-linux` 0.3.12 corrects XInput 16.16 pointer-coordinate divisors.
  It exposes the application's focused Wayland key observations, side-specific
  modifiers and compositor repeat through its existing keyboard stream.
  See `gpui-pre-linux.json` and `tools/parity/check_vendor.py`.
- `gpui-pre`, `gpui-pre-linux` and `gpui-pre-wgpu` 0.3.12 expose window
  inspection and GPU snapshots for MCP. The source archives and patch
  checksums are pinned in `gpui-mcp.json` and `gpui-pre-linux.json`.
- `gpui-pre-linux` 0.3.12 also passes the application ID to desktop
  notifications as their icon name and `desktop-entry` hint, so notification
  servers show the installed application icon. See `gpui-pre-linux.json`.
- `gpui-base` and `gpui-component` 0.10.0 replace abandoned `instant` with actual
  maintained `web-time` 1.1.0, and `paste` with `pastey` 0.2.3. Existing web-time
  usage in the base package is shared. Source imports name the new libraries;
  the replacements are not renamed copies of abandoned implementations.
  Each clock or macro change carries a modification notice. See
  `gpui-kit-maintenance.json` and `tools/parity/check_ui_vendor.py`.
  The recorded component menu patch preserves focus and accessible item names
  for asynchronous script-group menu updates. Dashboard popover triggers
  dispatch the existing confirmation action for assistive clicks, and a
  closed dropdown discards its cached menu. Styled dialogs can name their
  existing accessibility node without changing the visible title.
- `gpui-kit-assets` 0.10.0 drops the native Rustls roots feature from its
  WebAssembly-only HTTP dependency. The existing asset loader uses browser
  Fetch, which handles TLS. Native asset embedding and the bundled SVGs are
  byte-identical to the published crate. The archive contains the Lucide
  license, and the kit's Apache-2.0 license is copied from the exact
  source revision recorded in `gpui-kit-maintenance.json`.
- `accesskit_unix` 0.22.1, `accesskit_atspi_common` 0.19.1, and
  `atspi-common` and `atspi-proxies` 0.13.0 use the zbus 6 transport and
  lockstep tooling with their existing AccessKit node schema and AT-SPI
  protocol. The AccessKit background thread keeps ownership of adapter
  state while zbus drives its bus connections.
- The `zbus-secret-service-keyring-store` 1.0.1 port takes the transport
  changes from upstream draft PR 39 and pins its Secret Service release
  candidate. Credential identifiers, the default store and its Rust
  crypto feature stay the same. See `linux-dbus-maintenance.json` for
  exact sources and `tools/parity/check_dbus_vendor.py` for verification.
  GPUI also uses ashpd 0.14.0 and oo7 0.7.1 for its existing Linux portals
  and credential operations.
- `serialport` 4.10.1 services read/write readiness combined with a peer hangup,
  preserving queued input and ready writes while retaining error precedence.
  Its MPL-2.0 source and notice remain intact; see `serialport.json` and
  `tools/parity/check_serial_vendor.py`. It also exposes explicit native
  nonblocking mode, preserving other descriptor flags. The connection owner
  combines readiness waits with nonblocking syscalls to enforce a single frame
  deadline; a readiness wait alone cannot bound a blocking write syscall.
  A native RTS query preserves the Unix constructor's query-before-set order.
  Linux fallback discovery returns an empty list if `/sys/class/tty` is absent
  and reports other directory errors. Manual device paths remain available.
  On macOS, a pseudo-terminal rejects the `IOSSIOSPEED` baud-rate ioctl with
  `ENOTTY`; the port then stores the rate through termios instead, so other
  apps' virtual serial ports open.
  These changes do not establish complete .NET serial API compatibility.
- `cosmic-text` 0.19.0 backports the upstream fontdb 0.24 requirement.
  Fontconfig and the existing shaping and rasterization code are retained.
  See `cosmic-text-fontdb.json` for the exact published archive and upstream
  commit. The Apache and MIT licenses and bundled sample font notices remain
  in the source tree. The `licenses/` directory also preserves the notices
  for fontdb and the ttf-parser metadata subset shipped by fontdb 0.24.

- `gpui-base` and `gpui-component` 0.10.0 backport the [GPUI kit Jiff migration](https://github.com/longbridge/gpui-kit/commit/69dab1accf3570bf3c0974bc32241bb031cc0b1b).
  Calendar, date picker and time field APIs now take Jiff civil types. Calendar
  navigation uses the local date and the widgets retain their display formats.
- `gpui-pre` and `gpui-pre-scheduler` 0.3.12 retain their registry sources and
  Apache-2.0 notices. The wall-clock change adapts [Zed PR 67089](https://github.com/zed-industries/zed/pull/67089)
  to the pinned release. `Clock::utc_now` and `TestClock::set_utc_now` now use
  `web_time::SystemTime`. The scheduler still uses `web_time::Instant` for elapsed
  time. The accessibility debug timestamp uses Jiff local time with millisecond
  precision and a numeric offset. See `gpui-chrono.json` for archive and patch pins.
- `gpui-pre` and `gpui-component` use resvg/usvg 0.50.0. GPUI's SVG emoji
  coverage uses the same skrifa character mapping as usvg. The original
  package archives and the ordered maintenance patches are verified together.
  See `gpui-svg.json` for patch checksums, upstream revisions and notices.
- `gpui-pre` and `gpui-pre-wgpu` 0.3.12 enable only the PNG, GIF and WebP
  codecs of `image`. The application renders embedded PNG and SVG assets only;
  GPUI's own animated-image decoders require GIF and WebP to compile. Other
  formats such as JPEG, TIFF, EXR and HDR now fail to decode at runtime instead
  of being linked. See `gpui-image.json` for the patch checksums.
- `gpui-pre` and `gpui-pre-wgpu` 0.3.12 reduce redraw work on software
  Vulkan adapters such as llvmpipe and lavapipe. Scene primitives derive
  `PartialEq`, and the atlas reports a revision that changes with every
  upload, removal and reset. On a CPU adapter whose surface accepts copies,
  frames up to one million pixels are rendered into a retained texture. When
  only quads changed, the renderer redraws the union of their old and new
  bounds through a scissor and copies that region into the retained frame;
  other scene or atlas changes redraw the whole frame, and an unchanged scene
  is not drawn again. The retained frame is then copied to the surface. Up to
  four unchanged path layers are reused instead of rasterized again. On every
  adapter, frame uniforms are written only when size, alpha mode or channel
  order change; hardware adapters otherwise keep full-frame rendering. These
  patches apply after the image patches; see `gpui-software.json` for the
  checksums.
- `gpui-pre` 0.3.12 adds `Window::set_inactive_frame_interval`, which changes
  the frame interval limit of an unfocused window at runtime and refreshes the
  window; `None` removes the limit. **Limit background FPS** uses it. This
  patch applies after the software patches; see `gpui-frame-pacing.json` for
  the checksum.

Original package files, including their published manifests and lockfiles, are
retained for provenance. The workspace lockfile determines application builds.
The composed dependency graph still requires native visual and platform verification.
