self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.rustyfunplayer;
  inherit (pkgs.stdenv.hostPlatform) isDarwin;
  # macOS apps keep their files under Application Support, which the app
  # reads managed settings and the theme from.
  configFile =
    name:
    if isDarwin then
      "Library/Application Support/RustyFunPlayer/${name}"
    else
      "${config.xdg.configHome}/rustyfunplayer/${name}";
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
      # macOS installs the app from its disk image; Nix manages only settings there.
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default or null;
      defaultText = lib.literalExpression "self.packages.\${system}.default or null";
      description = "Native RustyFunPlayer package, or null to manage only its settings.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = lib.optional (cfg.finalPackage != null) cfg.finalPackage;
    home.file.${configFile "managed-settings.json"} = lib.mkIf (cfg.settings != null) {
      source = cfg.managedSettingsFile;
    };
    home.file.${configFile "theme.json"} = lib.mkIf (cfg.stylix.theme != null) {
      source = cfg.stylix.themeFile;
    };
    assertions = [
      {
        assertion = cfg.gameDetection.service.enable -> (isDarwin || cfg.finalPackage != null);
        message = "programs.rustyfunplayer.gameDetection.service.enable requires a package.";
      }
    ];
    launchd.agents.rustyfunplayer-detect = lib.mkIf (isDarwin && cfg.gameDetection.service.enable) {
      enable = true;
      config = {
        ProgramArguments = cfg.gameDetection.service.arguments;
        RunAtLoad = true;
        KeepAlive.SuccessfulExit = false;
        ProcessType = "Interactive";
      };
    };
    systemd.user.services.rustyfunplayer-detect =
      lib.mkIf (!isDarwin && cfg.gameDetection.service.enable)
        {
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
