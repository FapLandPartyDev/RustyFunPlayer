let
  subject = builtins.getFlake ("path:" + builtins.readFile ./snapshot-path);
  pkgs = subject.inputs.nixpkgs.legacyPackages.x86_64-linux;
  smoke = pkgs.lib.fileset.toSource {
    root = ./source/tools/gui;
    fileset = pkgs.lib.fileset.unions [
      ./source/tools/gui/smoke_x11.py
      ./source/tools/gui/mpv.py
      ./source/tools/gui/serial_probe.py
    ];
  };
  python = pkgs.python3.withPackages (p: [ p.python-xlib p.pillow ]);
in
pkgs.testers.runNixOSTest {
  name = "multifunplayer-mpv-native-user";
  requiredFeatures.kvm = false;
  globalTimeout = 2400;
  nodes.machine = {
    imports = [ subject.nixosModules.default ];
    programs.multifunplayer = {
      enable = true;
      package = subject.packages.x86_64-linux.default;
      serialUsers = [ "mfp-test" ];
    };
    users.users.mfp-test.isNormalUser = true;
    users.users.unrelated.isNormalUser = true;
    virtualisation.memorySize = 4096;
    virtualisation.cores = 3;
    environment.systemPackages = [ pkgs.mpv pkgs.openbox ];
  };
  testScript = ''
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("test -x /run/current-system/sw/bin/multifunplayer")
    assert "dialout" in machine.succeed("id -nG mfp-test").split()
    assert "dialout" not in machine.succeed("id -nG unrelated").split()
    with subtest("Native GPUI controls, alt script and mpv serial as the guest user"):
        try:
            machine.succeed(
                "${pkgs.util-linux}/bin/runuser -u mfp-test -- "
                "env LP_NUM_THREADS=2 "
                "VK_ICD_FILENAMES=${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json "
                "${pkgs.xvfb-run}/bin/xvfb-run -a -s '-screen 0 1280x1024x24' "
                "${python}/bin/python ${smoke}/smoke_x11.py "
                "--binary /run/current-system/sw/bin/multifunplayer "
                "--timeout 120 --serial --output /tmp/mfp-gui-smoke"
            )
        finally:
            status, _ = machine.execute("test -d /tmp/mfp-gui-smoke")
            if status == 0:
                machine.copy_from_machine("/tmp/mfp-gui-smoke", "native-gui")
  '';
}
