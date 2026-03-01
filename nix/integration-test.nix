{
  lib,
  testers,
  fetchurl,
  runCommand,
  linkFarm,
  python3,
  mpv,
  ffmpeg-headless,
  vlc,
  dbus,
  gnome-keyring,
  openbox,
  openssl,
  weston,
  xvfb-run,
  mesa,
  stdenv,
  util-linux,
  package,
  module,
}:
let
  smokeSource = lib.fileset.toSource {
    root = ../tools/gui;
    fileset = lib.fileset.unions [
      ../tools/gui/smoke_compact_x11.py
      ../tools/gui/smoke_device_settings_x11.py
      ../tools/gui/smoke_information_x11.py
      ../tools/gui/smoke_marker_shortcuts_x11.py
      ../tools/gui/smoke_internal_x11.py
      ../tools/gui/smoke_x11.py
      ../tools/gui/smoke_media_navigation_x11.py
      ../tools/gui/smoke_media_path_x11.py
      ../tools/gui/smoke_media_shortcuts_x11.py
      ../tools/gui/smoke_mpv_auto_x11.py
      ../tools/gui/smoke_mpv_owned_window_x11.py
      ../tools/gui/smoke_mpv_settings_x11.py
      ../tools/gui/smoke_mpc_x11.py
      ../tools/gui/smoke_output_connections_x11.py
      ../tools/gui/smoke_output_endpoint_shortcuts_x11.py
      ../tools/gui/smoke_shortcut_clipboard_x11.py
      ../tools/gui/smoke_script_shortcut_x11.py
      ../tools/gui/smoke_orientation_x11.py
      ../tools/gui/smoke_pipe_x11.py
      ../tools/gui/smoke_plex_x11.py
      ../tools/gui/smoke_plugin_x11.py
      ../tools/gui/smoke_recording_x11.py
      ../tools/gui/smoke_shortcut_x11.py
      ../tools/gui/smoke_serial_advanced_x11.py
      ../tools/gui/smoke_action_catalog_x11.py
      ../tools/gui/smoke_keyboard_x11.py
      ../tools/gui/smoke_keyboard_wayland.py
      ../tools/gui/smoke_wayland_global_shortcuts.py
      ../tools/gui/smoke_gamepad_x11.py
      ../tools/gui/smoke_mouse_x11.py
      ../tools/gui/smoke_logging_x11.py
      ../tools/gui/smoke_settings_migration_x11.py
      ../tools/gui/smoke_legacy_outputs_x11.py
      ../tools/gui/smoke_tcode_gestures_x11.py
      ../tools/gui/smoke_script_drop_x11.py
      ../tools/gui/smoke_serial_cubic_x11.py
      ../tools/gui/smoke_serial_polled_x11.py
      ../tools/gui/smoke_static_library_x11.py
      ../tools/gui/smoke_stream_polled_x11.py
      ../tools/gui/smoke_sync_x11.py
      ../tools/gui/smoke_axis_sync_shortcuts_x11.py
      ../tools/gui/smoke_axis_script_shortcuts_x11.py
      ../tools/gui/smoke_axis_bypass_set_x11.py
      ../tools/gui/smoke_axis_numeric_x11.py
      ../tools/gui/smoke_axis_drive_x11.py
      ../tools/gui/smoke_axis_choices_x11.py
      ../tools/gui/smoke_smart_limit_shortcut_x11.py
      ../tools/gui/smoke_provider_parameter_x11.py
      ../tools/gui/smoke_provider_shortcuts_x11.py
      ../tools/gui/smoke_curve_points_shortcut_x11.py
      ../tools/gui/smoke_random_shortcuts_x11.py
      ../tools/gui/smoke_indexed_serial_x11.py
      ../tools/gui/smoke_indexed_file_x11.py
      ../tools/gui/smoke_indexed_tcp_x11.py
      ../tools/gui/smoke_ordered_outputs_x11.py
      ../tools/gui/smoke_motion_provider_x11.py
      ../tools/gui/smoke_manager_bridge_x11.py
      ../tools/gui/smoke_tcp_x11.py
      ../tools/gui/smoke_udp_x11.py
      ../tools/gui/smoke_view_x11.py
      ../tools/gui/smoke_plugin_checkbox_x11.py
      ../tools/gui/smoke_plugin_axis_async_x11.py
      ../tools/gui/smoke_vlc_x11.py
      ../tools/gui/smoke_web_x11.py
      ../tools/gui/smoke_websocket_x11.py
      ../tools/gui/smoke_whirligig_x11.py
      ../tools/gui/smoke_window_location_x11.py
      ../tools/gui/smoke_error_display_x11.py
      ../tools/gui/with_secret_service.sh
      ../tools/gui/mpv.py
      ../tools/gui/serial_probe.py
      ../tools/gui/serial_advanced.py
    ];
  };
  python = python3.withPackages (packages: [
    packages.python-xlib
    packages.pillow
    packages.evdev
    packages.dbus-next
  ]);
  webFixture = runCommand "rfp-web-fixture.webm" { nativeBuildInputs = [ ffmpeg-headless ]; } ''
    ffmpeg -hide_banner -loglevel error \
      -f lavfi -i color=size=128x72:rate=5:duration=120 \
      -f lavfi -i anullsrc=r=48000:cl=mono:d=120 \
      -c:v libvpx -c:a libopus -threads 1 -f webm "$out"
  '';
  shortcutFixture = fetchurl {
    url = "https://gist.githubusercontent.com/Yoooi0/a5976f75574e09cc683aec01a1df804c/raw/b84704bd4309d01b4e9cf8e6575a92692b1f80e6/SimplePlugin.cs";
    hash = "sha256-eQCZHjF5435SKpE92K+6OyjwoozSROSuD7MMhe9ILkU=";
  };
  managerBridgeFixture = fetchurl {
    name = "ManagerBridge.cs";
    url = "https://raw.githubusercontent.com/Enderbeacon/funscript-manager/9051befc52878eb0b02891bc4229ed76c8c8d2b3/resources/mfp-plugin/ManagerBridge.cs";
    hash = "sha256-yAU7AqKmyofgxfj0jocTYrMyHVGACVfhPXm+jahSdOg=";
  };
  authorSources = builtins.fromJSON (builtins.readFile ../parity/fixtures/author-plugin-sources.json);
  viewFixture = linkFarm "author-plugin-view" (
    map
      (name: {
        inherit name;
        path = fetchurl {
          inherit name;
          inherit (authorSources.${name}) url sha256;
        };
      })
      [
        "ViewPlugin.cs"
        "ViewPlugin.xaml"
      ]
  );
  architecture = stdenv.hostPlatform.parsed.cpu.name;

  machine = {
    imports = [ module ];
    programs.rustyfunplayer = {
      enable = true;
      inherit package;
      serialUsers = [ "rfp-test" ];
      serialSeatAccess = true;
    };
    users.users.rfp-test.isNormalUser = true;
    users.users.rfp-test.extraGroups = [ "rfp-test-controller" ];
    users.groups.rfp-test-controller = { };
    users.users.unrelated.isNormalUser = true;
    boot.kernelModules = [ "uinput" ];
    services.udev.extraRules = ''
      KERNEL=="uinput", GROUP="rfp-test-controller", MODE="0660"
      SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="RustyFunPlayer virtual gamepad", GROUP="rfp-test-controller", MODE="0660"
    '';
    services.dbus.enable = true;
    virtualisation.memorySize = 4096;
    # Separate the motion worker from software-rendering and X11 work on TCG.
    virtualisation.cores = 3;
    # Let registration create store links in the guest's writable overlay.
    virtualisation.useNixStoreImage = false;
    virtualisation.writableStore = true;
    virtualisation.additionalPaths = [
      mesa
      python
      webFixture
      shortcutFixture
      managerBridgeFixture
      smokeSource
      util-linux
      viewFixture
      weston
      xvfb-run
    ];
    environment.systemPackages = [
      dbus
      gnome-keyring
      mpv
      openbox
      openssl
      vlc
    ];
  };

  setup = ''
    from datetime import timedelta

    machine.start()
    machine.wait_for_console_text("Reached target Multi-User System[.]", timeout=1200)
    machine.wait_for_unit("multi-user.target")
    assert machine.succeed("systemctl show -p Result --value register-nix-paths.service").strip() == "success"
    machine.succeed('nix-store --check-validity "$(dirname "$(dirname "$(readlink -f /run/current-system/sw/bin/rustyfunplayer)")")"')
    machine.succeed("test -x /run/current-system/sw/bin/rustyfunplayer")
    assert "dialout" in machine.succeed("id -nG rfp-test").split()
    assert "dialout" not in machine.succeed("id -nG unrelated").split()
    machine.succeed("grep -qx 'SUBSYSTEM==\"tty\", SUBSYSTEMS==\"usb\", TAG+=\"uaccess\"' /etc/udev/rules.d/70-rustyfunplayer-serial.rules")
    machine.succeed("test -x ${xvfb-run}/bin/xvfb-run && test -r ${smokeSource}/smoke_plugin_x11.py")

    user = (
        "${util-linux}/bin/runuser -u rfp-test -- env LP_NUM_THREADS=2 "
        "VK_ICD_FILENAMES=${mesa}/share/vulkan/icd.d/lvp_icd.${architecture}.json "
    )
    desktop = (
        "${xvfb-run}/bin/xvfb-run -a -s '-screen 0 1280x1024x24' "
        "${python}/bin/python "
    )

    results: list[tuple[str, int]] = []

    def exercise(name: str, script: str, args: str, output: str, artifact: str, session: str = "") -> None:
        with subtest(name):
            result, log = machine.execute(
                user + session + desktop + f"${smokeSource}/{script} --binary /run/current-system/sw/bin/rustyfunplayer "
                f"{args} --output {output}", timeout=timedelta(minutes=30)
            )
            print(log)
            status, _ = machine.execute(f"test -d {output}")
            if status == 0:
                machine.copy_from_machine(output, artifact)
            results.append((name, result))

    # Permit 100 six-axis frames per second within globalTimeout. The PTY
    # verifier checks every command and post-close silence across that budget.
    capture_budget = "--serial-max-bytes 32000000"
  '';

  groups = {
    desktop-playback = ''
      exercise("Native GPUI compact window and automatic fit", "smoke_compact_x11.py",
               "--timeout 180", "/tmp/rfp-compact-smoke", "native-compact")
      exercise("Native GPUI Information dialog and browser actions", "smoke_information_x11.py",
               "--timeout 180", "/tmp/rfp-information-smoke", "native-information")
      exercise("Native Device Settings geometry and workflow", "smoke_device_settings_x11.py",
               "--timeout 180", "/tmp/rfp-device-settings", "native-device-settings")
      exercise("Native GPUI orientation with live mpv and Serial", "smoke_orientation_x11.py",
               "--timeout 180 --playback", "/tmp/rfp-orientation-smoke", "native-orientation")
      exercise("Native built-in media shortcuts through real mpv and Serial", "smoke_media_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-media-shortcuts", "native-media-shortcuts")
      exercise("Native script-load shortcut through mpv and Serial", "smoke_script_shortcut_x11.py",
               "--timeout 180", "/tmp/rfp-script-shortcut", "native-script-shortcut")
      exercise("Native chapter and bookmark shortcuts through mpv and Serial", "smoke_marker_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-marker-shortcuts", "native-marker-shortcuts")
      exercise("Native GPUI controls and mpv", "smoke_x11.py",
               f"--timeout 180 --serial {capture_budget}", "/tmp/rfp-gui-smoke", "native-gui")
      exercise("Native GPUI X11 window placement, stacking and manual resizing", "smoke_window_location_x11.py",
               "--timeout 180", "/tmp/rfp-window-location", "native-window-location")
      exercise("Native GPUI error notifications and dialogs", "smoke_error_display_x11.py",
               "--timeout 180", "/tmp/rfp-error-display", "native-error-display")
      exercise("Native date-based configuration upgrades", "smoke_settings_migration_x11.py",
               "--timeout 180", "/tmp/rfp-settings-migration", "native-settings-migration")
      exercise("Native General logging and XDG state", "smoke_logging_x11.py",
               "--timeout 180", "/tmp/rfp-logging", "native-logging")
      exercise("Native GPUI multi-file Xdnd script assignments", "smoke_script_drop_x11.py",
               "--timeout 180", "/tmp/rfp-script-drop-smoke", "native-script-drop")
      exercise("Native GPUI sync reasons and media offset", "smoke_sync_x11.py",
               "--timeout 180", "/tmp/rfp-sync-smoke", "native-sync")
      exercise("Native GPUI motion provider selection and common settings", "smoke_motion_provider_x11.py",
               "--timeout 180", "/tmp/rfp-motion-provider", "native-motion-provider")
      exercise("Native GPUI Auto-skip and AB loop with real mpv", "smoke_media_navigation_x11.py",
               "--timeout 180", "/tmp/rfp-media-navigation-smoke", "native-media-navigation")
    '';

    sources-credentials = ''
      exercise("Native MPV automatic attachment and launch through Serial", "smoke_mpv_auto_x11.py",
               "--timeout 180 --arguments-shortcut", "/tmp/rfp-mpv-auto", "native-mpv-auto")
      exercise("Real mpv and Serial after closing owned settings", "smoke_mpv_owned_window_x11.py",
               "--timeout 180 --visits 8", "/tmp/rfp-mpv-owned-window", "native-mpv-owned-window")
      exercise("Native compact MPV settings and Unix socket selection", "smoke_mpv_settings_x11.py",
               "--timeout 180", "/tmp/rfp-mpv-settings", "native-mpv-settings")
      exercise("Native GPUI Internal playlist and Serial shortcuts", "smoke_internal_x11.py",
               "--timeout 180 --shortcuts", "/tmp/rfp-internal-smoke", "native-internal")
      exercise("Native GPUI static script library and real mpv", "smoke_static_library_x11.py",
               "--timeout 180", "/tmp/rfp-static-library-smoke", "native-static-library")
      exercise("Native GPUI VLC credentials, playback and serial TCode", "smoke_vlc_x11.py",
               "--timeout 180", "/tmp/rfp-vlc-smoke", "native-vlc",
               "bash ${smokeSource}/with_secret_service.sh ")
      exercise("Native Chromium HTML video through Serial", "smoke_web_x11.py",
               "--timeout 150 --clip ${webFixture}", "/tmp/rfp-web-smoke", "native-web-player",
               "timeout --kill-after=15s 8m bash ${smokeSource}/with_secret_service.sh ")
      exercise("Native GPUI Plex account and Companion through serial TCode", "smoke_plex_x11.py",
               "--timeout 180 --auto-connect", "/tmp/rfp-plex-smoke", "native-plex",
               "bash ${smokeSource}/with_secret_service.sh ")
      exercise("Native GPUI MPC HTTP peer fixture through serial TCode", "smoke_mpc_x11.py",
               "--timeout 180", "/tmp/rfp-mpc-smoke", "native-mpc")
      exercise("Native GPUI Whirligig TimeCodeServer through serial TCode", "smoke_whirligig_x11.py",
               "--timeout 180", "/tmp/rfp-whirligig-smoke", "native-whirligig")
      exercise("Native GPUI media path rules and URL-to-file mapping", "smoke_media_path_x11.py",
               "--timeout 180", "/tmp/rfp-media-path-smoke", "native-media-path")
    '';

    output-transports = ''
      exercise("Native per-output connection shortcuts through Serial", "smoke_output_connections_x11.py",
               "--timeout 180", "/tmp/rfp-output-connections", "native-output-connections")
      exercise("Native per-output Auto-connect shortcuts through Serial", "smoke_output_connections_x11.py",
               "--timeout 180 --auto-connect", "/tmp/rfp-output-auto", "native-output-auto")
      exercise("Native indexed axis range shortcuts through Serial", "smoke_output_connections_x11.py",
               "--timeout 180 --axis-range", "/tmp/rfp-output-axis-range", "native-output-axis-range")
      for transport in ("tcp", "udp", "pipe", "websocket"):
          exercise(f"Native {transport} endpoint shortcuts through mpv and TCode", "smoke_output_endpoint_shortcuts_x11.py",
                   f"--timeout 180 --transport {transport}", f"/tmp/rfp-endpoint-{transport}", f"native-endpoint-{transport}")
      exercise("Native GPUI UDP through mpv and TCode", "smoke_udp_x11.py",
               "--timeout 180 --auto-connect", "/tmp/rfp-udp-smoke", "native-udp")
      exercise("Native GPUI import of original indexed outputs", "smoke_legacy_outputs_x11.py",
               "--timeout 180", "/tmp/rfp-original-outputs", "native-original-outputs")
      exercise("Native GPUI File output in Funscript and CSV formats", "smoke_recording_x11.py",
               "--timeout 180 --folder-fallback", "/tmp/rfp-recording-smoke", "native-recording")
      exercise("Two independently indexed native File recorders through mpv", "smoke_indexed_file_x11.py",
               "--timeout 180", "/tmp/rfp-indexed-file", "native-indexed-file")
      exercise("Native GPUI TCP FixedUpdate and reconnect", "smoke_tcp_x11.py",
               "--timeout 180", "/tmp/rfp-tcp-smoke", "native-tcp")
      exercise("Two independently indexed native GPUI TCP targets through mpv", "smoke_indexed_tcp_x11.py",
               "--timeout 180", "/tmp/rfp-indexed-tcp", "native-indexed-tcp")
      exercise("Mixed output creation order and selected overflow restoration", "smoke_ordered_outputs_x11.py",
               "--timeout 180", "/tmp/rfp-ordered-outputs", "native-ordered-outputs")
      exercise("Native GPUI Pipe FixedUpdate and reconnect", "smoke_pipe_x11.py",
               "--timeout 180", "/tmp/rfp-pipe-smoke", "native-pipe")
      exercise("Two independently indexed native GPUI Pipe targets through mpv", "smoke_indexed_tcp_x11.py",
               "--timeout 180 --transport pipe", "/tmp/rfp-indexed-pipe", "native-indexed-pipe")
      for transport in ("tcp", "pipe", "udp"):
          exercise(f"Native GPUI {transport.upper()} PolledUpdate and reconnect", "smoke_stream_polled_x11.py",
                   f"--timeout 180 --transport {transport}", f"/tmp/rfp-{transport}-polled", f"native-{transport}-polled")
      exercise("Native GPUI WebSocket PolledUpdate over trusted TLS", "smoke_stream_polled_x11.py",
               "--timeout 180 --transport websocket --tls", "/tmp/rfp-websocket-polled", "native-websocket-polled")
      exercise("Native GPUI WebSocket FixedUpdate over trusted TLS", "smoke_websocket_x11.py",
               "--timeout 180 --tls", "/tmp/rfp-websocket-smoke", "native-websocket")
      exercise("Two independently indexed native GPUI Serial targets through mpv", "smoke_indexed_serial_x11.py",
               "--timeout 180", "/tmp/rfp-indexed-serial", "native-indexed-serial")
      exercise("Native X11 Serial advanced settings and owned popup shutdown", "smoke_serial_advanced_x11.py",
               "--timeout 180", "/tmp/rfp-serial-advanced", "native-serial-advanced")
      exercise("Native GPUI Serial PolledUpdate with real mpv", "smoke_serial_polled_x11.py",
               "--timeout 180", "/tmp/rfp-serial-polled-smoke", "native-serial-polled")
      exercise("Native GPUI Serial TCode v0.4 with real mpv", "smoke_serial_cubic_x11.py",
               "--timeout 180", "/tmp/rfp-serial-cubic-smoke", "native-serial-cubic")
    '';

    input-actions = ''
      exercise("Native shortcut and action clipboard round-trip", "smoke_shortcut_clipboard_x11.py",
               "--timeout 180", "/tmp/rfp-shortcut-clipboard", "native-shortcut-clipboard")
      exercise("Native GPUI live C# shortcut action catalog", "smoke_action_catalog_x11.py",
               "--timeout 180", "/tmp/rfp-action-catalog", "native-action-catalog")
      exercise("Native global X11 keyboard through C# shortcuts", "smoke_keyboard_x11.py",
               "--timeout 180", "/tmp/rfp-keyboard-x11", "native-keyboard-x11")
      exercise("Native focused Wayland keyboard through C# shortcuts", "smoke_keyboard_wayland.py",
               "--timeout 180 --weston ${weston}/bin/weston", "/tmp/rfp-keyboard-wayland", "native-keyboard-wayland")
      exercise("Native Wayland global shortcuts through the desktop portal", "smoke_wayland_global_shortcuts.py",
               "--timeout 180 --weston ${weston}/bin/weston", "/tmp/rfp-wayland-global", "native-wayland-global",
               "${dbus}/bin/dbus-run-session --config-file=${dbus}/share/dbus-1/session.conf -- ")
      exercise("Native global X11 mouse through C# shortcuts", "smoke_mouse_x11.py",
               "--timeout 180", "/tmp/rfp-mouse-x11", "native-mouse-x11")
      exercise("Native Linux gamepad via uinput and C# shortcuts", "smoke_gamepad_x11.py",
               "--timeout 180", "/tmp/rfp-gamepad", "native-gamepad")
      for transport in ("serial", "udp"):
          exercise(f"Native {transport} TCode shortcuts", "smoke_tcode_gestures_x11.py",
                   f"--timeout 180 --click --hold --drive --offset --transport {transport}", f"/tmp/rfp-tcode-{transport}",
                   f"native-tcode-{transport}")
      exercise("Native GPUI axis Sync and Cancel shortcuts through mpv and Serial", "smoke_axis_sync_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-axis-sync-shortcuts", "native-axis-sync-shortcuts")
      exercise("Native GPUI axis script Clear and Reload through mpv and Serial", "smoke_axis_script_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-axis-script-shortcuts", "native-axis-script-shortcuts")
      exercise("Native GPUI axis Bypass Set shortcuts through mpv and Serial", "smoke_axis_bypass_set_x11.py",
               "--timeout 180", "/tmp/rfp-axis-bypass-set", "native-axis-bypass-set")
      exercise("Native GPUI numeric axis shortcuts through mpv and Serial", "smoke_axis_numeric_x11.py",
               "--timeout 180", "/tmp/rfp-axis-numeric", "native-axis-numeric")
      exercise("Native GPUI transition, drive and gap shortcuts through mpv and Serial", "smoke_axis_drive_x11.py",
               "--timeout 180", "/tmp/rfp-axis-drive", "native-axis-drive")
      exercise("Native GPUI axis choices through mpv and Serial", "smoke_axis_choices_x11.py",
               "--timeout 180", "/tmp/rfp-axis-choices", "native-axis-choices")
      exercise("Native GPUI smart limit curve shortcut through mpv and Serial", "smoke_smart_limit_shortcut_x11.py",
               "--timeout 180", "/tmp/rfp-smart-limit-shortcut", "native-smart-limit-shortcut")
      exercise("Native GPUI common provider shortcuts through mpv and Serial", "smoke_provider_parameter_x11.py",
               "--timeout 180", "/tmp/rfp-provider-parameters", "native-provider-parameters")
      exercise("Native GPUI provider-specific shortcut settings through mpv and Serial", "smoke_provider_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-provider-shortcuts", "native-provider-shortcuts")
      exercise("Native GPUI Custom Curve shortcut through mpv and Serial", "smoke_curve_points_shortcut_x11.py",
               "--timeout 180", "/tmp/rfp-curve-points-shortcut", "native-curve-points-shortcut")
      exercise("Native GPUI Random provider shortcuts through mpv and Serial", "smoke_random_shortcuts_x11.py",
               "--timeout 180", "/tmp/rfp-random-shortcuts", "native-random-shortcuts")
    '';

    managed-plugins = ''
      exercise("Native GPUI plugin manager", "smoke_plugin_x11.py",
               "--timeout 240", "/tmp/rfp-plugin-smoke", "native-plugins")
      exercise("Native GPUI C# shortcut editor through serial, mpv and TCode", "smoke_shortcut_x11.py",
               f"--timeout 180 --replace --resize-actions --fixture ${shortcutFixture} {capture_budget}",
               "/tmp/rfp-shortcut-smoke", "native-shortcuts")
      exercise("Native GPUI C# companion view through mpv and TCode", "smoke_view_x11.py",
               f"--timeout 300 --allow-transient-coalescing --fixture ${viewFixture} {capture_budget}",
               "/tmp/rfp-view-smoke", "native-plugin-view")
      exercise("Native GPUI two-way C# companion checkbox", "smoke_plugin_checkbox_x11.py",
               "--timeout 180", "/tmp/rfp-plugin-checkbox", "native-plugin-checkbox")
      exercise("Native awaited C# axis actions through mpv and Serial", "smoke_plugin_axis_async_x11.py",
               "--timeout 180", "/tmp/rfp-plugin-axis-async", "native-plugin-axis-async")
      exercise("Unchanged ManagerBridge with native mpv, script search and Serial", "smoke_manager_bridge_x11.py",
               "--timeout 180 --plugin ${managerBridgeFixture}", "/tmp/rfp-manager-bridge", "native-manager-bridge")
    '';
  };
in
{
  checks = lib.mapAttrs (
    group: cases:
    testers.runNixOSTest {
      name = "rustyfunplayer-native-${group}";
      # Use hardware acceleration when available, but retain a real booted NixOS
      # test on builders that need QEMU's software CPU emulation.
      requiredFeatures.kvm = false;
      # The 25-case transport suite reached its last case just before the
      # shared limit under TCG. Keep the individual workflow deadlines.
      globalTimeout = if group == "output-transports" then 4800 else 4200;
      nodes = { inherit machine; };
      testScript =
        setup
        + cases
        + ''
          assert results, "No smoke tests ran"
          failures = [f"{name}: exit {result}" for name, result in results if result]
          assert not failures, "\n".join(failures)
        '';
    }
  ) groups;
}
