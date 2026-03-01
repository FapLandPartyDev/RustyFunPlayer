self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.rustyfunplayer;
in
{
  imports = [
    ./settings.nix
    ./companions.nix
    ./game-detection.nix
    ./stylix.nix
    (lib.mkRenamedOptionModule [ "programs" "multifunplayer" ] [ "programs" "rustyfunplayer" ])
  ];

  options.programs.rustyfunplayer = {
    enable = lib.mkEnableOption "native RustyFunPlayer";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      description = "Native RustyFunPlayer package.";
    };
    serialUsers = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Existing local users granted serial device access through the dialout group.";
    };
    serialSeatAccess = lib.mkEnableOption ''
      read and write access to USB serial devices for the user of the active
      local desktop session. logind grants it on login and session switch, so
      no group membership, re-login or password prompt is needed'';
    usbSerialGadget = lib.mkEnableOption ''
      a USB serial device for the virtual serial port, created at boot. The
      kernel emulates it, so udev lists it like any USB serial adapter and
      programs that only offer detected ports find it. The user of the active
      desktop session may open it, so the app never asks for a password. Use
      it with settings.inputs.virtual_serial.mode = "usb_gadget"'';
    funlinkLan.openFirewall = lib.mkEnableOption ''
      the firewall ports that Funlink discovery on the local network listens
      on: UDP 5353 for DNS-SD and UDP 37420 for the Funlink beacon. The app
      listens there only while settings.funlink.lan is true'';
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.finalPackage ];
    environment.etc."xdg/rustyfunplayer/managed-settings.json" = lib.mkIf (cfg.settings != null) {
      source = cfg.managedSettingsFile;
    };
    environment.etc."xdg/rustyfunplayer/theme.json" = lib.mkIf (cfg.stylix.theme != null) {
      source = cfg.stylix.themeFile;
    };
    networking.firewall.allowedUDPPorts = lib.mkIf cfg.funlinkLan.openFirewall [
      5353
      37420
    ];
    users.users = lib.genAttrs cfg.serialUsers (_: {
      extraGroups = [ "dialout" ];
    });
    # systemd applies uaccess in 73-seat-late.rules, so the tag must be set by
    # an earlier rule file. services.udev.extraRules is read too late.
    services.udev.packages =
      lib.optional cfg.serialSeatAccess (
        pkgs.writeTextDir "lib/udev/rules.d/70-rustyfunplayer-serial.rules" ''
          SUBSYSTEM=="tty", SUBSYSTEMS=="usb", TAG+="uaccess"
        ''
      )
      ++ lib.optional cfg.usbSerialGadget (
        pkgs.writeTextDir "lib/udev/rules.d/70-rustyfunplayer-usb-gadget.rules" ''
          SUBSYSTEM=="tty", KERNEL=="ttyGS[0-9]*", TAG+="uaccess"
          SUBSYSTEM=="tty", KERNEL=="ttyACM[0-9]*", ATTRS{manufacturer}=="RustyFunPlayer", TAG+="uaccess"
        ''
      );
    systemd.services.rustyfunplayer-usb-gadget = lib.mkIf cfg.usbSerialGadget {
      description = "RustyFunPlayer USB serial device";
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-udevd.service" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = pkgs.writeShellScript "rustyfunplayer-usb-gadget" ''
          name=$(${pkgs.jq}/bin/jq -r '.inputs.virtual_serial.usb_name // ""' ${
            if cfg.settings == null then pkgs.writeText "empty-settings.json" "{}" else cfg.managedSettingsFile
          })
          exec ${pkgs.runtimeShell} ${../crates/rfp-adapters/src/inputs/usb_gadget.sh} "" "$name"
        '';
      };
    };
    systemd.user.services.rustyfunplayer-detect = lib.mkIf cfg.gameDetection.service.enable {
      description = "RustyFunPlayer game, app and device detector and IVE bridge";
      partOf = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      wantedBy = [ "graphical-session.target" ];
      serviceConfig = {
        ExecStart = cfg.gameDetection.service.execStart;
        Restart = "on-failure";
      };
    };
  };
}
