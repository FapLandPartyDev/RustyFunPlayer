{
  lib,
  stdenvNoCC,
  dotnetCorePackages,
  fetchurl,
}:
let
  arch =
    {
      x86_64-linux = "x64";
      aarch64-linux = "arm64";
    }
    .${stdenvNoCC.hostPlatform.system};
  # The flake's nixpkgs predates the SDK and runtime required by the helper.
  # Reuse its ELF patching and download the exact newer Microsoft binaries.
  pinDotnet =
    package: directory: component: version: hashes:
    package.unwrapped.overrideAttrs {
      inherit version;
      src = fetchurl {
        url = "https://builds.dotnet.microsoft.com/dotnet/${directory}/${version}/dotnet-${component}-${version}-linux-${arch}.tar.gz";
        hash = hashes.${arch};
      };
    };
  sdk = pinDotnet dotnetCorePackages.sdk_10_0-bin "Sdk" "sdk" "10.0.404" {
    x64 = "sha512:577d0eb17fec33d029104c5c63a1ab0accc3e28776274abef2218dbac5af18d2109b5406d26b31d76f5c245215e3ba0926a94c20246c672c41847c9e1eb1dc50";
    arm64 = "sha512:3533a3869da219cac45c567aadac3d8e96cdf1c6a04fe1c1d5fdeefea5d45af8424488f0144730d11b4a751f7ad546fb11e4c2b2725cd8401efee726711f8f11";
  };
  runtime = pinDotnet dotnetCorePackages.runtime_10_0-bin "Runtime" "runtime" "10.0.15" {
    x64 = "sha512:a90177d75bc891f71aa814dde3bcf76a356f5a506824669f1891754457954a3d13b72f3ca04c98fa0fe588514a5a781f8a87b17930ee802105c14f9edb28318a";
    arm64 = "sha512:e2e8b907d9eb6c239cccf5c1fe67fd9a72c56fddccedca9ba41c8a53ff034293b335fdd9f7ab504f09bf7b3f165e0d14e34fc9ea1f06cc0e86d0dfb06d274b6a";
  };
  nugetPackages = lib.mapAttrsToList (
    name:
    { version, hash }:
    fetchurl {
      url = "https://api.nuget.org/v3-flatcontainer/${name}/${version}/${name}.${version}.nupkg";
      inherit hash;
    }
  ) (lib.importJSON ./plugin-host-nuget.json);
  project = ../native/plugin-host;
  sources = lib.mapAttrsToList (name: _: project + "/${name}") (
    lib.filterAttrs (name: type: type == "regular" && lib.hasSuffix ".cs" name) (
      builtins.readDir project
    )
  );
in
stdenvNoCC.mkDerivation {
  pname = "rfp-plugin-host";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions (
      [
        ../LICENSE.md
        ../licenses
        (project + "/.editorconfig")
        (project + "/Rfp.PluginHost.csproj")
        (project + "/global.json")
        (project + "/packages.lock.json")
      ]
      ++ sources
    );
  };

  buildPhase = ''
    runHook preBuild
    export DOTNET_CLI_HOME="$TMPDIR/dotnet-home"
    export DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE=1
    export NUGET_PACKAGES="$TMPDIR/nuget-cache"
    export DOTNET_CLI_TELEMETRY_OPTOUT=1
    export XDG_DATA_HOME="$TMPDIR/dotnet-data"
    # The build starts with an empty NuGet cache. There is no user data to
    # migrate and no need for NuGet's machine-wide first-run mutex here.
    mkdir -p "$XDG_DATA_HOME/NuGet/Migrations"
    touch "$XDG_DATA_HOME/NuGet/Migrations/1"
    mkdir "$TMPDIR/feed"
    for package in ${lib.escapeShellArgs (map toString nugetPackages)}; do
      filename="''${package##*/}"
      ln -s "$package" "$TMPDIR/feed/''${filename#*-}"
    done
    (
      cd native/plugin-host
      ${sdk}/bin/dotnet restore --locked-mode --source "$TMPDIR/feed" -p:UseAppHost=false
      ${sdk}/bin/dotnet publish --configuration Release --no-restore \
        -p:UseAppHost=false -p:PathMap="$PWD=/_/native/plugin-host" -o "$TMPDIR/publish"
    )
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/lib/rfp-plugin-host" "$out/share/doc/rfp-plugin-host/licenses"
    cp -r "$TMPDIR/publish/." "$out/lib/rfp-plugin-host/"
    install -m644 LICENSE.md "$out/share/doc/rfp-plugin-host/"
    install -m644 \
      licenses/MultiFunPlayer-Upstream-MIT.txt \
      licenses/NLog-BSD-3-Clause.txt \
      licenses/Newtonsoft.Json-MIT.txt \
      licenses/Roslyn-MIT.txt \
      licenses/Roslyn-ThirdPartyNotices.rtf \
      "$out/share/doc/rfp-plugin-host/licenses/"
    runHook postInstall
  '';

  passthru = { inherit runtime sdk; };
  meta = {
    description = "Native .NET helper for RustyFunPlayer C# plugins";
    license = lib.licenses.agpl3Plus;
    platforms = [
      "x86_64-linux"
      "aarch64-linux"
    ];
  };
}
