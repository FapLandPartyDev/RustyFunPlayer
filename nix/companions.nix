# Optional runtime companions shared by the NixOS and Home Manager modules.
{ config, lib, ... }:
let
  cfg = config.programs.rustyfunplayer;
  companion =
    name: description:
    lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        Whether the package wrapper puts ${description} on the application's search path.
        Disable it to shrink the closure; RustyFunPlayer then uses ${name} from the
        session's PATH or the executable configured in its settings.
      '';
    };
  companionNames = [
    "withMpv"
    "withChromium"
    "withPluginHost"
  ];
  # Only options changed from their defaults are passed to the package. A
  # package that does not accept them (another flake revision, an overlay or a
  # wrapper) is then installed unchanged.
  requested = lib.filterAttrs (_: enabled: !enabled) (lib.getAttrs companionNames cfg);
  acceptsCompanions =
    cfg.package ? override
    && lib.all (name: (lib.functionArgs cfg.package.override) ? ${name}) (lib.attrNames requested);
in
{
  options.programs.rustyfunplayer = {
    withMpv = companion "mpv" "the bundled mpv player";
    withChromium = companion "a browser" "the bundled Chromium for the Web source";
    withPluginHost = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        Whether the package includes the native .NET helper that runs C# plugins,
        together with its .NET runtime. Without it, plugins load only when
        `RFP_DOTNET` and `RFP_PLUGIN_HOST_DLL` point to a separately installed helper.
      '';
    };
    finalPackage = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      readOnly = true;
      description = "The installed package after applying the companion options.";
    };
  };

  config.programs.rustyfunplayer.finalPackage =
    if cfg.package == null || requested == { } || !acceptsCompanions then
      cfg.package
    else
      cfg.package.override requested;

  config.assertions = lib.mkIf cfg.enable [
    {
      assertion = cfg.package == null || requested == { } || acceptsCompanions;
      message = "programs.rustyfunplayer: ${lib.concatStringsSep ", " (lib.attrNames requested)} = false requires a package built from nix/package.nix that accepts these override arguments.";
    }
  ];
}
