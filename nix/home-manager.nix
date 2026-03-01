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
      type = lib.types.nullOr lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      description = "Native RustyFunPlayer package, or null to manage only its settings.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = lib.optional (cfg.finalPackage != null) cfg.finalPackage;
    xdg.configFile."rustyfunplayer/managed-settings.json" = lib.mkIf (cfg.settings != null) {
      source = cfg.managedSettingsFile;
    };
    xdg.configFile."rustyfunplayer/theme.json" = lib.mkIf (cfg.stylix.theme != null) {
      source = cfg.stylix.themeFile;
    };
    assertions = [
      {
        assertion = cfg.gameDetection.service.enable -> cfg.finalPackage != null;
        message = "programs.rustyfunplayer.gameDetection.service.enable requires a package.";
      }
    ];
    systemd.user.services.rustyfunplayer-detect = lib.mkIf cfg.gameDetection.service.enable {
      Unit = {
        Description = "RustyFunPlayer game, app and device detector and IVE bridge";
        PartOf = [ "graphical-session.target" ];
        After = [ "graphical-session.target" ];
      };
      Service = {
        ExecStart = cfg.gameDetection.service.execStart;
        Restart = "on-failure";
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
