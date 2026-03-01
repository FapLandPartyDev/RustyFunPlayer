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
      ../tools/gui/smoke_information_x11.py
      ../tools/gui/smoke_internal_x11.py
      ../tools/gui/smoke_x11.py
      ../tools/gui/smoke_media_navigation_x11.py
      ../tools/gui/smoke_media_path_x11.py
      ../tools/gui/smoke_orientation_x11.py
      ../tools/gui/smoke_pipe_x11.py
      ../tools/gui/smoke_plex_x11.py
      ../tools/gui/smoke_plugin_x11.py
      ../tools/gui/smoke_recording_x11.py
      ../tools/gui/smoke_shortcut_x11.py
      ../tools/gui/smoke_action_catalog_x11.py
      ../tools/gui/smoke_keyboard_x11.py
      ../tools/gui/smoke_mouse_x11.py
      ../tools/gui/smoke_logging_x11.py
      ../tools/gui/smoke_tcode_gestures_x11.py
      ../tools/gui/smoke_script_drop_x11.py
      ../tools/gui/smoke_serial_cubic_x11.py
      ../tools/gui/smoke_serial_polled_x11.py
      ../tools/gui/smoke_static_library_x11.py
      ../tools/gui/smoke_stream_polled_x11.py
      ../tools/gui/smoke_sync_x11.py
      ../tools/gui/smoke_tcp_x11.py
      ../tools/gui/smoke_udp_x11.py
      ../tools/gui/smoke_view_x11.py
      ../tools/gui/smoke_vlc_x11.py
      ../tools/gui/smoke_web_x11.py
      ../tools/gui/smoke_websocket_x11.py
      ../tools/gui/smoke_whirligig_x11.py
      ../tools/gui/smoke_window_location_x11.py
      ../tools/gui/smoke_error_display_x11.py
      ../tools/gui/smoke_zoom_x11.py
      ../tools/gui/with_secret_service.sh
      ../tools/gui/mpv.py
      ../tools/gui/serial_probe.py
    ];
  };
  python = python3.withPackages (packages: [
    packages.python-xlib
    packages.pillow
  ]);
  webFixture = runCommand "mfp-web-fixture.webm" { nativeBuildInputs = [ ffmpeg-headless ]; } ''
    ffmpeg -hide_banner -loglevel error \
      -f lavfi -i color=size=128x72:rate=5:duration=120 \
      -f lavfi -i anullsrc=r=48000:cl=mono:d=120 \
      -c:v libvpx -c:a libopus -threads 1 -f webm "$out"
  '';
  shortcutFixture = fetchurl {
    url = "https://gist.githubusercontent.com/Yoooi0/a5976f75574e09cc683aec01a1df804c/raw/b84704bd4309d01b4e9cf8e6575a92692b1f80e6/SimplePlugin.cs";
    hash = "sha256-eQCZHjF5435SKpE92K+6OyjwoozSROSuD7MMhe9ILkU=";
  };
  authorSources = builtins.fromJSON (
    builtins.readFile ../parity/evidence/plugin-inspection-linux/author-source-check.json
  );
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
in
testers.runNixOSTest {
  name = "multifunplayer-native";
  # Use hardware acceleration when available, but retain a real booted NixOS
  # test on builders that need QEMU's software CPU emulation.
  requiredFeatures.kvm = false;
  globalTimeout = 4200;

  nodes.machine = {
    imports = [ module ];
    programs.multifunplayer = {
      enable = true;
      inherit package;
      serialUsers = [ "mfp-test" ];
    };
    users.users.mfp-test.isNormalUser = true;
    users.users.unrelated.isNormalUser = true;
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
      smokeSource
      util-linux
      viewFixture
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

  testScript = ''
    from datetime import timedelta

    machine.start()
    machine.wait_for_console_text("Reached target.*Multi-User System", timeout=1200)
    machine.wait_for_unit("multi-user.target")
    assert machine.succeed("systemctl show -p Result --value register-nix-paths.service").strip() == "success"
    machine.succeed('nix-store --check-validity "$(dirname "$(dirname "$(readlink -f /run/current-system/sw/bin/multifunplayer)")")"')
    machine.succeed("test -x /run/current-system/sw/bin/multifunplayer")
    assert "dialout" in machine.succeed("id -nG mfp-test").split()
    assert "dialout" not in machine.succeed("id -nG unrelated").split()
    machine.succeed("test -x ${xvfb-run}/bin/xvfb-run && test -r ${smokeSource}/smoke_plugin_x11.py")

    user = (
        "${util-linux}/bin/runuser -u mfp-test -- env LP_NUM_THREADS=2 "
        "VK_ICD_FILENAMES=${mesa}/share/vulkan/icd.d/lvp_icd.${architecture}.json "
    )
    desktop = (
        "${xvfb-run}/bin/xvfb-run -a -s '-screen 0 1280x1024x24' "
        "${python}/bin/python "
    )

    failures = []

    def exercise(name: str, script: str, args: str, output: str, artifact: str, session: str = "") -> None:
        with subtest(name):
            result, log = machine.execute(
                user + session + desktop + f"${smokeSource}/{script} --binary /run/current-system/sw/bin/multifunplayer "
                f"{args} --output {output}", timeout=timedelta(minutes=30)
            )
            print(log)
            status, _ = machine.execute(f"test -d {output}")
            if status == 0:
                machine.copy_from_machine(output, artifact)
            if result:
                failures.append(f"{name}: exit {result}")

    # Permit 100 six-axis frames per second within globalTimeout. The PTY
    # verifier checks every command and post-close silence across that budget.
    capture_budget = "--serial-max-bytes 32000000"
    exercise("Installed compact General and live mpv/Serial orientation", "smoke_orientation_x11.py",
             "--timeout 180 --playback", "/tmp/mfp-general-orientation", "native-general-orientation")
    exercise("Installed General logging and XDG state", "smoke_logging_x11.py",
             "--timeout 180", "/tmp/mfp-logging", "native-logging")
    exercise("Installed native error notifications and details", "smoke_error_display_x11.py",
             "--timeout 180", "/tmp/mfp-error-display", "native-error-display")
    exercise("Installed native global keyboard", "smoke_keyboard_x11.py",
             "--timeout 180", "/tmp/mfp-keyboard-x11", "native-keyboard-x11")
    exercise("Installed global X11 mouse through native C#", "smoke_mouse_x11.py",
             "--timeout 180", "/tmp/mfp-mouse-x11", "native-mouse-x11")
    assert not failures, "\n".join(failures)
  '';
}
