# Stylix integration: the mixer interface and tray take Stylix's base16
# colors, polarity and sans-serif font. The values go to
# `rustyfunplayer/theme.json` instead of the managed profile, so in-app
# settings keep being saved, and the running app recolors when the file
# changes.
{
  config,
  lib,
  options,
  pkgs,
  ...
}:
let
  cfg = config.programs.rustyfunplayer.stylix;
  # Present only when the Stylix module is imported.
  available = options ? stylix && options.stylix ? enable;
  names = [
    "base00"
    "base01"
    "base02"
    "base03"
    "base04"
    "base05"
    "base06"
    "base07"
    "base08"
    "base09"
    "base0A"
    "base0B"
    "base0C"
    "base0D"
    "base0E"
    "base0F"
  ];
in
{
  options.programs.rustyfunplayer.stylix = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = available && config.stylix.enable && config.stylix.autoEnable;
      defaultText = lib.literalExpression "config.stylix.enable && config.stylix.autoEnable";
      description = ''
        Color the mixer interface and the tray popover with the Stylix theme.
        Stylix also supplies the interface font.
      '';
    };
    themeFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      internal = true;
      readOnly = true;
      default =
        if cfg.theme == null then
          null
        else
          (pkgs.formats.json { }).generate "rustyfunplayer-theme.json" cfg.theme;
    };
    theme = lib.mkOption {
      type = lib.types.nullOr (lib.types.attrsOf lib.types.anything);
      internal = true;
      readOnly = true;
      description = "Contents of `rustyfunplayer/theme.json`, or null without Stylix.";
      default =
        if available && cfg.enable then
          {
            source = "Stylix";
            base16 = lib.genAttrs names (name: config.lib.stylix.colors.withHashtag.${name});
            font = config.stylix.fonts.sansSerif.name;
          }
          // lib.optionalAttrs (config.stylix.polarity != "either") {
            dark = config.stylix.polarity == "dark";
          }
        else
          null;
    };
  };
}
