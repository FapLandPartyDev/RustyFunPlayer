# Missing features after public 1.32.1

This checklist records behavior described in public announcements through **1.34.6**. It was first recorded before port implementation on 2026-11-17 and expanded by the requirements audit that day. Unchecked items remain unfinished. The port implements these behaviors alongside the public 1.32.1 baseline. The [provenance notes](../PROVENANCE.md#later-features) explain which sources were used. Bug fixes are grouped as regression checks below.

Sources:

- [1.33.0–1.33.10 public announcement](https://www.patreon.com/yoooi/posts/multifunplayer-122740969)
- [1.34.0–1.34.6 public announcement](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)
- [Public release index](https://www.patreon.com/yoooi/sitemap?l=es-ES)
- [SLR compatibility notice](https://www.patreon.com/yoooi/posts/slr-support-in-138375626)
- [Latest plugin API examples](https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c)

The seven SLR-specific entries below are historical. The user excluded the provider from acceptance. Shared Web playback, live script streaming and other providers retain their existing scope. [Requirements policy](../parity/requirements-policy.json)

## 1.33 feature additions

- [ ] Embedded Web player: video-element synchronization, start URL including custom ports, playback-rate control, fullscreen/F11, browser window controls, private mode and initialization failure handling. Replace the Windows Edge/WebView2 dependency with a genuinely native cross-platform implementation.
  The native Chromium window passed HTML media playback, seeking, explicit pause, replacement and Serial in an installed NixOS package. Browser embedding, the full controls and matched final UI remain open. [Browser evidence](../parity/evidence/web-linux/README.md)
- [ ] FapTap script repository, Web-source integration and matching.
  The repository, Web-source watch-page matching and CSV and funscript scripts passed adapter tests and a live faptap.net lookup; the Web player script followed the main FapTap player past autoplaying banners in headless Chromium. Use in the installed GUI with a device remains open. [FapTap repository](FAPTAP.md)
- [ ] SLR repository streaming in place of the older Haptics Connect mechanism, cached-session invalidation and correct chunk fetching.
- [ ] SLR login-code browser flow; version-accurate capabilities and diagnostics after 1.33.9 removes headset-local script discovery and Haptics Connect gestures.
- [ ] Secure script resources that plugins cannot read.
- [ ] Dynamic keyframes for live script streaming, including safe updates while playing.
- [ ] Multi-axis funscript parsing.
- [ ] Separate-axis heatmap previews.
  [Native split heatmap controls](../parity/evidence/heatmaps-linux/README.md)
  [Native script previews](../parity/evidence/heatmap-preview-linux/README.md)
- [ ] Heat normalization toggle and configurable maximum heat.
  [Native split heatmap controls](../parity/evidence/heatmaps-linux/README.md)
- [ ] Configurable engine update frequency and idle behavior.
- [ ] Optional looping for script motion providers.
- [ ] PotPlayer rate reading/writing when connected to a supporting native Windows peer.
  Excluded under the Linux scope on 2026-11-19.
- [ ] Configurable TCode duration stretching to compensate for jitter.
  [Native Serial and UDP FixedUpdate checkpoint](../parity/evidence/fixed-duration-linux/README.md)
- [ ] PolledUpdate support for script inversion, scaling, playback speed and correct limits.
  [Serial motion and limit tests](../parity/evidence/serial-polled-linux/README.md)
- [ ] Default serial/UDP elapsed-time compensation tuned for smooth updates.
- [ ] Input logging controls for keyboard/mouse/gamepad backends.
  Separate RawInput and XInput switches passed native X11 keyboard and pointer logging and an opt-in controller diagnostic on booted NixOS. Matched final-version Input visuals and latest installed packaging remain open. [Input logging evidence](../parity/evidence/input-logging-linux/README.md)
- [ ] Resizable action-search/assigned-actions split.
  [Reviewed native divider and shortcut regression](../parity/evidence/shortcut-split-linux/README.md)
- [ ] Script drop onto axis tabs and multiple-file drop.
  [Native single-file tab checkpoint](../parity/evidence/axis-tab-drop-linux/README.md)
  [Native multi-file axis assignment](../parity/evidence/multi-script-drop-linux/README.md)
- [ ] Individually disable assigned shortcut actions without deleting them.
  [Native assigned-action toggle checkpoint](../parity/evidence/shortcut-action-toggle-linux/README.md)
- [ ] Shortcut/action clipboard import/export.
  Native X11 verified shortcut and action round-trips, external clipboard validation and exact persisted values. The stock NixOS package also preserved disabled actions and signed zero across restart. Final-version interchange remains open. [Clipboard evidence](../parity/evidence/shortcut-clipboard-linux/README.md) · [Installed shortcut evidence](../parity/evidence/installed-stock-dd98921/README.md)
- [ ] Shortcut actions that load scripts.
  Native X11 verified paths, restart and ordered mpv and Serial effects. Independent review exercised failure handling, linked and locked axes, and an existing C# numeric action under the same name. The installed stock NixOS run passed the playback and persistence checks. Settled installed visuals and final-version shortcut interchange remain open. [Script shortcut evidence](../parity/evidence/script-shortcut-linux/README.md) · [Installed shortcut evidence](../parity/evidence/installed-stock-dd98921/README.md)
- [ ] Multi-key gestures can retrigger while some keys remain held.
- [ ] Password-style entry for all API secrets.
  [Native VLC password field and OS credential store](../parity/evidence/vlc-desktop-linux/README.md)
- [ ] Coalesced plugin file-watcher changes.
- [ ] Plugin FixedUpdate/PolledUpdate helpers.
- [ ] Plugins can invoke shortcuts and search local scripts.
- [ ] Pre-application script-change and post-search messages for plugins.
- [ ] Runtime action/property argument and return-type inspection.
- [ ] Dynamic-argument action invocation.
- [ ] Plugin view loading from companion XAML rather than CreateView.
  [Native author companion view checkpoint](../parity/evidence/plugin-view-linux/README.md)

## 1.34 feature additions

- [ ] Existing C# plugins compile and execute against the current .NET 10 API/runtime baseline; the application core and frontend remain Rust/GPUI. The managed compatibility architecture is still unresolved.
  The packaged native helper now runs tested portable C# plugins and companion views. Untested portable contracts remain open. Windows-only WPF and dependencies are outside the Linux scope.
  [Verified contracts and open compatibility cases](PLUGIN-COMPATIBILITY.md)
- [ ] Multiple candidate scripts per axis and colored script groups.
  [Native adjacent-file checkpoint](../parity/evidence/adjacent-script-groups-linux/README.md)
- [ ] Cross-axis group switching while preserving independent selection within a group.
  [Native adjacent-file checkpoint](../parity/evidence/adjacent-script-groups-linux/README.md)
- [ ] Next/previous script, within-group script and group shortcut actions.
- [ ] Alternative script names with extra text following the video basename.
  [Adjacent discovery checkpoint](../parity/evidence/alternate-script-names-linux/README.md)
- [ ] Independent synchronization opt-outs for settings/events.
  [Native editor, live TCode and media offset checkpoint](../parity/evidence/sync-settings-linux/README.md)
- [ ] Hide unused axes when heatmaps are split.
  [Native split heatmap controls](../parity/evidence/heatmaps-linux/README.md)
- [ ] Plex synchronization using user sessions; accurately expose remote-control capabilities.
  Native account monitoring and Companion forwarding passed against the real Linux server. An installed NixOS fixture passed for a stored account and vault-backed restart. A second installed test exercised manual account selection and the full fixture workflow. The real server on installed NixOS and matched UI remain open. [Reviewed Plex workflow](../parity/evidence/plex-linux/README.md) · [Installed manual account](../parity/evidence/plex-linux/installed-manual-account/README.md)
- [ ] ZoomPlayer adapter.
  Removed at the user's request on 2026-11-24. Zoom Player runs only on Windows, and the adapter was only tested against a protocol fixture. [Historical fixture evidence](../parity/evidence/zoom-tcp-linux/README.md)
- [ ] High-frequency TCode generation and improved fixed-tick pacing.
- [ ] Date-based configuration migrations with backups.
  Native schema upgrade and original General settings import passed with exact private backups and serialized saves. Wider original-profile import and installed confirmation remain open. [Settings migration evidence](../parity/evidence/settings-migration-linux/README.md)
- [ ] SLR: match every available scene script and multi-axis content.
- [ ] SLR: Web playback/streaming for both 2D and VR.
- [ ] SLR: modern hls_h265 media URL matching.
- [ ] FapTap: multi-axis scripts.
  A funscript with `axes` fills every axis it names. FapTap's public API served only single-axis CSV when checked on 2026-11-23, so no live multi-axis script was tested. [FapTap repository](FAPTAP.md)
- [ ] Implement the private-only HereSphere repository itself, its library API integration and matching, including all returned scripts; it is absent from the public baseline.
  Excluded at the user's request on 2026-11-19. HereSphere playback returned on 2026-11-26 without it.
- [ ] SLR: recognize local downloads using SLR_/SLRG_/SLRT_ filenames and scene IDs.
- [ ] Preload initial SLR chunks to discover multi-axis content.
- [ ] Display axes represented by script groups.
  [Native group menu and axis labels](../parity/evidence/streamed-catalog-linux/README.md)
- [ ] Web source support for videojs-vr, including Stash players.
  Unchanged Stash and Video.js VR 360 Mono passed local Chromium playback, hosted script matching, GPUI seek and Serial with independent SR6 replay. Headset use, remote authenticated Stash, other source forms and installed NixOS remain open. [Native Stash VR evidence](../parity/evidence/stash-videojs-vr-linux/README.md)
- [ ] Additional duration for PolledUpdate.
  [Native Serial additional duration and restart](../parity/evidence/serial-polled-linux/README.md)
  [Native TCP and Pipe additional duration and restart](../parity/evidence/stream-polled-linux/README.md)
  [Native UDP additional duration and restart](../parity/evidence/udp-polled-linux/README.md)
  [Native WebSocket additional duration and restart](../parity/evidence/websocket-polled-linux/README.md)
  [Installed UDP and WebSocket additional duration and restart](../parity/evidence/timed-udp-wss-nixos/README.md)
- [ ] Concurrent repository searches and streamed local-library results.
  Local, Stash and XBVR lookups run concurrently. The first complete library can publish before unrelated later roots. Refresh, within-root scanning and native delayed-menu coverage remain open. [Streamed catalog evidence](../parity/evidence/streamed-catalog-linux/README.md) · [Remote library evidence](../parity/evidence/remote-libraries-linux/README.md)
- [ ] TCode cubic moves for PolledUpdate/PCHIP/Makima with v0.4-capable firmware.
  [Published TCode 0.4 gradient wire format and missed-command behavior](https://github.com/multiaxis/TCode-Specification/blob/master/README.md#gradient-modifiers)
  [Reviewed native Serial and original Tempest firmware checkpoint](../parity/evidence/serial-cubic-linux/README.md)
  [Installed exact-move v0.4 and v0.3 retest](../parity/evidence/source-delivery-nixos/README.md)
- [ ] Handy firmware-v4 integration: HSSP script upload, HDSP polled actions, HSP buffered positions, each with its supported settings.
  Native Linux exercises all three modes against a dedicated HTTPS fixture. Physical firmware, HSP starvation recovery, installed NixOS and matched visuals remain open. [Handy fixture evidence](../parity/evidence/handy-linux/README.md)
- [ ] Static library indexes with explicit rebuild and fast remote-library lookup.
  [Native creation, rebuild, restart and missing-index recovery](../parity/evidence/static-library-index-linux/README.md)
- [ ] Precise-sleep defaults for newly created outputs.
  [Native File output and persisted timing controls](../parity/evidence/file-recording-linux/README.md)
- [ ] Shortcut replacement workflow.
  [Reviewed native Serial Button Press replacement](../parity/evidence/shortcut-replacement-linux/README.md). Other gesture families remain open.
- [ ] Configurable local-repository grouping.
  [Local settings and recursion checkpoint](../parity/evidence/local-script-libraries-linux/README.md)
- [ ] Internal playback obtains scripts through repositories.
  [Reviewed native automatic Internal repository assignment](../parity/evidence/internal-playlist-linux/README.md)
- [ ] Improved AB-loop behavior.
  [Native Auto-skip and retained AB loop workflow](../parity/evidence/media-navigation-linux/README.md)
- [ ] Front-panel current-media/script details.
- [ ] Plugin #:reference directives and #:name/version/author/description/url metadata.
- [ ] Plugin OnLaunch after settings load; OnClose before settings save.
- [ ] Dynamic-keyframe helper extensions.
- [ ] Actions can publish PolledUpdate events.
- [ ] Required #:plugin discovery directive and faster plugin loading.
- [ ] Browser credential persistence outside private mode.

## Regression obligations from these announcements

- [ ] Media adapters: correct mpv pause transitions/path deduplication/playlist handling/auto-start dialogs; Jellyfin Android/TV detection; valid Emby/Jellyfin selection; OFS endpoint updates; ZoomPlayer command encoding; Plex timeouts/accounts.
  ZoomPlayer command encoding no longer applies after the adapter's removal on 2026-11-24.
  Native Emby and Jellyfin exercise real device selection and capability-gated remote controls. Android and TV identifier handling has protocol coverage. [Reviewed Linux server workflows](../parity/evidence/media-servers-linux/README.md)
- [ ] Correct MPC-HC/BE state and reset behavior.
  Native fixture tests passed item replacement, unavailable duration, close with a stale path and cancellation across reconnect. An unchanged Windows peer and installed NixOS remain open. [Linux MPC evidence](../parity/evidence/mpc-http-linux/README.md)
- [ ] Correct PotPlayer timing, path and auto-start behavior.
  Excluded because these workflows require a local Windows process and window messages. [Original PotPlayer adapter](../reference/upstream/Source/MultiFunPlayer/MediaSource/ViewModels/PotPlayerMediaSource.cs)
- [ ] Script selection/loading: cancellation during rapid media changes; malformed scripts; no duplicate candidates; correct clear/reload/drop/wheel/group/link behavior, including disabled selection and internal playback; no circular/self links.
  [Native link, priority, target clearing and unchanged EroScripts plugin](../parity/evidence/script-links-linux/README.md)
- [ ] Motion: bounded shortcut transitions; no unwanted jumps on live updates or script replacement; playback-speed-aware providers; correct sync opt-outs; safe elapsed-time bounds; Handy ranges; custom-curve duration and tiling; output ranges cannot collapse below supported minimum.
- [ ] Protocol lifecycle: newline-terminated compensated TCode packets; valid PolledUpdate after scaling; disabled Buttplug axes; receive cancellation after UDP disposal; serial refresh cannot hang.
  [Native Serial refresh cancellation and process reaping](../parity/evidence/serial-refresh-linux/README.md)
  [Native Intiface Polled disable and fresh-segment re-enable](../parity/evidence/intiface-linux/README.md)
- [ ] Heatmap/curve views: negative time handling; faithful stepped/interpolated previews; controlled live-preview updates; bounded tooltips and script-end performance; persisted split/normalize settings; previews reset on media clear.
  [Native script previews and media reset](../parity/evidence/heatmap-preview-linux/README.md)
- [ ] Plugin lifecycle: safe compile/dispose/file-change concurrency; constructor recognition; BOM handling; references; initialization/disposal exceptions; cancellation token access after disposal; action cleanup; direct nested action execution without deadlock; safe DynamicKeyframeCollection.RemoveRange; compile after native UI initialization.
- [ ] Settings/UI: device fallback when missing or axis-less; custom device rename/clone/edit; all secret inputs protected; no duplicate list entries or reordered clones; window/session restoration; errors accessible from notifications; preserved action enabled state on paste; late action registration revalidates bindings; accurate UTC logs without duplicate/expensive disabled JSON formatting; theme contrast.
  Late C# action registration and removal revalidate bindings in open Settings. Host Linux review passed including callback loss. [Action catalog evidence](../parity/evidence/plugin-action-catalog-linux/README.md)
  Native X11 errors can open copyable details from a notification. The reviewed queue retains duplicates and unseen errors across minimization. Broader Settings parity remains open. [Error presentation evidence](../parity/evidence/error-display-linux/README.md)
  The native General logger writes UTC timestamps, records a script failure once, and logs settings operations without serializing settings for diagnostics. [Logging evidence](../parity/evidence/general-logging-linux/README.md)

## Version-specific removals

- [ ] Reproduce removal of local ZIP script discovery in 1.34.5; do not implement obsolete ZIP discovery as a prerequisite.

## Acceptance record

The native mpv checkpoints cover adjacent selection, configured local directory groups and the Recursive control. Native folder dialogs, the full grouping-control matrix, library indexes, remote groups and shortcuts remain open. Checklist items stay open until their full scope is verified. Account-dependent items require authorized runtime evidence. The upstream changelog also mentions unspecified minor improvements that the public descriptions do not enumerate.

### Historical media adapter row

The earlier grouped row `patreon.7acda3b95eb0` was split on 2026-11-19 to preserve release coverage for the Linux workflows. Its original wording was preserved below.

> Media adapters: correct mpv pause transitions/path deduplication/playlist handling/auto-start dialogs; Jellyfin Android/TV detection; valid Emby/Jellyfin selection; correct MPC state/reset; PotPlayer timing/path/auto-start behavior; OFS endpoint updates; ZoomPlayer command encoding; Plex timeouts/accounts.
