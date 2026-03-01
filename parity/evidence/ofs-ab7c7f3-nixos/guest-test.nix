let
  app = builtins.getFlake ("path:" + builtins.readFile ./snapshot-path);
  pkgs = app.inputs.nixpkgs.legacyPackages.x86_64-linux;
  package = app.packages.x86_64-linux.default;
  smoke = pkgs.lib.fileset.toSource {
    root = ./tools/gui;
    fileset = pkgs.lib.fileset.unions [
      ./tools/gui/smoke_ofs_x11.py
      ./tools/gui/smoke_x11.py
      ./tools/gui/mpv.py
      ./tools/gui/serial_probe.py
    ];
  };
  python = pkgs.python3.withPackages (p: [ p.python-xlib p.pillow ]);
  endpoint = builtins.replaceStrings ["\n"] [""] (builtins.readFile ./endpoint);
in
pkgs.testers.runNixOSTest {
  name = "multifunplayer-ofs-native";
  requiredFeatures.kvm = false;
  globalTimeout = 1800;
  nodes.machine = {
    imports = [ app.nixosModules.default ];
    programs.multifunplayer = {
      enable = true;
      inherit package;
      serialUsers = [ "mfp-test" ];
    };
    users.users.mfp-test.isNormalUser = true;
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    environment.systemPackages = [ pkgs.openbox ];
  };
  testScript = ''
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("test -x /run/current-system/sw/bin/multifunplayer")
    with subtest("Unchanged OFS Linux peer, GPUI and serial on NixOS"):
        try:
            machine.succeed(
                "env LP_NUM_THREADS=2 "
                "VK_ICD_FILENAMES=${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json "
                "${pkgs.xvfb-run}/bin/xvfb-run -a -s '-screen 0 1280x1440x24' "
                "${python}/bin/python ${smoke}/smoke_ofs_x11.py "
                "--binary /run/current-system/sw/bin/multifunplayer "
                "--timeout 155 --endpoint ${endpoint} --output /tmp/mfp-ofs-smoke"
            )
        finally:
            status, _ = machine.execute("test -d /tmp/mfp-ofs-smoke")
            if status == 0:
                machine.copy_from_machine("/tmp/mfp-ofs-smoke", "native-ofs")
  '';
}
