# Declarative settings shared by the NixOS and Home Manager modules.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.rustyfunplayer;
  format = pkgs.formats.json { };
in
{
  options.programs.rustyfunplayer = {
    settings = lib.mkOption {
      type = lib.types.nullOr (lib.types.attrsOf format.type);
      default = null;
      example = {
        orientation = "horizontal";
        logging.level = "info";
        mcp_enabled = false;
        throttle_background_fps = false;
        updates = {
          check_on_startup = false;
          channel = "prerelease";
        };
        per_integration_device_range = true;
        mpv_auto_connect = true;
      };
      description = ''
        Declarative RustyFunPlayer profile using the native settings.json keys and values.
        Omitted keys use application defaults. In-app settings changes last for the session.
        Set to null to leave the profile unmanaged by this module.
      '';
    };
    managedSettingsFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      internal = true;
      readOnly = true;
      description = "Generated managed-settings.json, or null when the settings are unmanaged.";
    };
  };

  config.programs.rustyfunplayer.managedSettingsFile =
    if cfg.settings == null then
      null
    else
      format.generate "rustyfunplayer-managed-settings.json" cfg.settings;
}
