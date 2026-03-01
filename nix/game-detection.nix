# The optional EDI game detector and IVE bridge service shared by the NixOS and
# Home Manager modules.
{ config, lib, ... }:
let
  cfg = config.programs.rustyfunplayer;
  # macOS installs the app bundle from its disk image, outside Nix.
  detector =
    if cfg.finalPackage != null then
      "${toString cfg.finalPackage}/bin/rustyfunplayer-detect"
    else
      "/Applications/RustyFunPlayer.app/Contents/MacOS/rustyfunplayer-detect";
  arguments = [
    detector
    "--notify"
    "--edi-port"
    (toString ediPort)
  ];
  # Games call EDI on the port the app's settings choose; the app reads 0
  # as its default.
  chosenPort = lib.attrByPath [ "edi" "port" ] 5000 (
    if cfg.settings == null then { } else cfg.settings
  );
  ediPort = if chosenPort == 0 then 5000 else chosenPort;
in
{
  options.programs.rustyfunplayer.gameDetection.service = {
    enable = lib.mkEnableOption ''
      the EDI game detector as a user service in the graphical session. It
      announces running EDI games, OpenFunscripter, mpv and USB serial devices to
      RustyFunPlayer, and while RustyFunPlayer is closed it offers to open it
      through a desktop notification. While IVE is installed and
      `settings.ive.enabled` is not false, it also relays IVE's browser
      extension to the IVE Companion. Without the service, RustyFunPlayer runs
      the detector itself: while it is open to detect games, apps and
      devices, and from login while it relays IVE
    '';
    execStart = lib.mkOption {
      type = lib.types.str;
      internal = true;
      readOnly = true;
      description = "The detector command line of the user service.";
    };
    arguments = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      internal = true;
      readOnly = true;
      description = "The detector command line of the user service, as a list for launchd.";
    };
  };

  config.programs.rustyfunplayer.gameDetection.service = {
    execStart = lib.concatStringsSep " " arguments;
    inherit arguments;
  };
}
