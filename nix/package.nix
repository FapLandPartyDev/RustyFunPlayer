{
  lib,
  stdenv,
  rust-bin,
  craneLib,
  symlinkJoin,
  pkg-config,
  makeWrapper,
  python3,
  librsvg,
  fontconfig,
  freetype,
  libxkbcommon,
  wayland,
  vulkan-loader,
  cacert,
  libx11,
  libxcb,
  libxcursor,
  libxi,
  systemdMinimal,
  libxrandr,
  mpv,
  chromium,
  xdg-utils,
  libnotify,
  systemd,
  util-linux,
  pluginHost ? null,
  # Optional runtime companions. Disabling one shrinks the closure; the app then
  # uses an executable from PATH or its settings instead.
  withMpv ? true,
  withChromium ? true,
  withPluginHost ? true,
  # The Handy application ID used when the user enters none. An empty string
  # leaves the field required.
  handyApplicationId ? "HCZPRYcETBuUYgQcXLW~Em.EXVa0qiqI",
  # The flake revision shown after the version in the About dialog, as the build
  # has no Git checkout to read a commit from. null shows the version alone.
  flakeRev ? null,
}:
let
  crane = craneLib.overrideToolchain (rust-bin.fromRustupToolchainFile ../rust-toolchain.toml);
  runtimeLibraries = [
    fontconfig
    freetype
    libxkbcommon
    wayland
    vulkan-loader
    libx11
    libxcb
    libxcursor
    libxi
    (lib.getLib systemdMinimal)
    libxrandr
  ];
  # The wrapper only sets defaults, so a user environment can still override them.
  wrapperArgs =
    lib.optionals withPluginHost [
      "--set-default"
      "RFP_DOTNET"
      "${pluginHost.runtime}/bin/dotnet"
      "--set-default"
      "RFP_PLUGIN_HOST_DLL"
      "${pluginHost}/lib/rfp-plugin-host/Rfp.PluginHost.dll"
    ]
    ++ [
      # NixOS and Home Manager keep the classic layout and skip the first start page.
      "--set-default"
      "RFP_DEFAULT_INTERFACE_STYLE"
      "classic"
      "--prefix"
      "LD_LIBRARY_PATH"
      ":"
      (lib.makeLibraryPath runtimeLibraries)
      "--prefix"
      "PATH"
      ":"
      (lib.makeBinPath (lib.optional withMpv mpv ++ lib.optional withChromium chromium ++ [ xdg-utils ]))
    ];
  meta = {
    description = "Native Rust/GPUI rewrite of MultiFunPlayer (parity acceptance incomplete)";
    homepage = "https://github.com/FapLandPartyDev/RustyFunPlayer";
    license = lib.licenses.agpl3Plus;
    platforms = lib.platforms.linux;
    mainProgram = "rustyfunplayer";
  };
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../rust-toolchain.toml
      ../LICENSE.md
      ../CHANGELOG.md
      ../docs/CHANGELOG.zh-Hans.md
      ../licenses
      ../tools/parity/cargo_notices.py
      ../assets
      ../vendor
      ../parity/fixtures
      ../reference/windows-1.32.1/native-initial/saved-config.json
      (lib.fileset.fileFilter (file: file.hasExt "rs" || file.name == "Cargo.toml") ../crates)
      (lib.fileset.maybeMissing ../crates/rfp-ui/locales)
      ../crates/rfp-adapters/src/inputs/usb_gadget.sh
      ../crates/rfp-adapters/src/sources/web/player.js
      ../crates/rfp-adapters/tests/fixtures/zsync
    ];
  };
  vendorSrc = lib.fileset.toSource {
    root = ../.;
    fileset = ../vendor;
  };
  cargoBuildArgs = lib.escapeShellArgs [
    "--package"
    "rfp-ui"
    "--bin"
    "rustyfunplayer"
    "--package"
    "rfp-detect"
    "--bin"
    "rustyfunplayer-detect"
  ];
  testedPackages = [
    "rfp-core"
    "rfp-adapters"
    "rfp-detect"
  ];
  commonArgs = {
    pname = "rustyfunplayer-unwrapped";
    version = "0.1.1";
    inherit src;
    strictDeps = true;
    nativeBuildInputs = [
      pkg-config
      python3
    ];
    buildInputs = runtimeLibraries ++ [ (lib.getDev systemdMinimal) ];
  };
  # The dependencies, the vendored GPUI stack among them, build in a derivation
  # of their own, so a change to the workspace crates reuses them. The tests use
  # the release profile to share these artifacts.
  cargoArtifacts = crane.buildDepsOnly (
    removeAttrs commonArgs [ "src" ]
    // {
      # crane's dummy source stubs out every path dependency like a workspace
      # crate; restore the real vendor/ sources so they are cached as well.
      dummySrc = crane.mkDummySrc {
        inherit src;
        extraDummyScript = ''
          rm -rf "$out/vendor"
          cp -r --no-preserve=ownership ${vendorSrc}/vendor "$out/vendor"
          chmod -R +w "$out/vendor"
        '';
      };
      cargoVendorDir = crane.vendorCargoDeps { inherit src; };
      doCheck = false;
      buildPhaseCargoCommand = ''
        cargoWithProfile build --locked ${cargoBuildArgs}
      ''
      + lib.concatMapStrings (package: ''
        cargoWithProfile test --locked --no-run --package ${package}
      '') testedPackages;
    }
  );
  # Kernel PTYs and a running native player belong to the runtime integration suite,
  # outside Nix's restricted build sandbox. Deterministic and IPC tests still run here.
  # crane's cargoTest would run the whole workspace, so this states the commands.
  tests = crane.mkCargoDerivation (
    commonArgs
    // {
      pname = "rustyfunplayer-tests";
      inherit cargoArtifacts;
      env.RFP_HANDY_APPLICATION_ID = handyApplicationId;
      # The USB gadget helper tests take its lock with flock.
      nativeBuildInputs = commonArgs.nativeBuildInputs ++ [ (lib.getBin util-linux) ];
      doCheck = true;
      doInstallCargoArtifacts = false;
      buildPhaseCargoCommand = "";
      checkPhaseCargoCommand = ''
        # The adapter tests load the rustls root store inside the build sandbox.
        export SSL_CERT_FILE="${cacert}/etc/ssl/certs/ca-bundle.crt"
        cargoWithProfile test --locked --package rfp-core
        cargoWithProfile test --locked --package rfp-adapters --lib
        cargoWithProfile test --locked --package rfp-adapters --test mpv_ipc
        cargoWithProfile test --locked --package rfp-adapters --test upstream_mpv
        cargoWithProfile test --locked --package rfp-adapters --test script_files
        cargoWithProfile test --locked --package rfp-detect
      '';
    }
  );
  # The Rust build does not depend on the companion options, so changing one
  # only rebuilds the small wrapper below.
  unwrapped = crane.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      nativeBuildInputs = commonArgs.nativeBuildInputs ++ [ librsvg ];
      cargoExtraArgs = "--locked ${cargoBuildArgs}";
      env = {
        RFP_HANDY_APPLICATION_ID = handyApplicationId;
      }
      // lib.optionalAttrs (flakeRev != null) { RFP_FLAKE_REV = flakeRev; };
      # Strip symbols as well as debug info, matching `profile.release`.
      stripAllList = [ "bin" ];
      # The tests run in their own derivation, so the package does not wait for them.
      doCheck = false;

      postInstall = ''
        # Desktop integration uses the app ID, which is also the Wayland app ID
        # and X11 window class. Fixed-size icons serve menus and panels that
        # do not scale SVG icons.
        appId=io.github.faplandpartydev.RustyFunPlayer
        install -Dm644 assets/icon.svg "$out/share/icons/hicolor/scalable/apps/$appId.svg"
        install -Dm644 assets/icon-symbolic.svg "$out/share/icons/hicolor/symbolic/apps/$appId-symbolic.svg"
        for size in 16 22 24 32 48 64 128 256 512; do
          mkdir -p "$out/share/icons/hicolor/''${size}x''${size}/apps"
          rsvg-convert --width "$size" --height "$size" assets/icon.svg \
            --output "$out/share/icons/hicolor/''${size}x''${size}/apps/$appId.png"
        done
        install -Dm644 "assets/$appId.desktop" "$out/share/applications/$appId.desktop"
        install -Dm644 "assets/$appId.metainfo.xml" "$out/share/metainfo/$appId.metainfo.xml"
        install -Dm644 assets/README.md "$out/share/doc/rustyfunplayer/icon-README.md"
        install -Dm644 LICENSE.md "$out/share/doc/rustyfunplayer/LICENSE.md"
        install -Dm644 assets/fonts/LICENSE.txt "$out/share/doc/rustyfunplayer/licenses/Roboto-Apache-2.0.txt"
        install -Dm644 assets/fonts/README.md "$out/share/doc/rustyfunplayer/fonts-README.md"
        install -Dm644 assets/icons/provenance.json "$out/share/doc/rustyfunplayer/licenses/MaterialDesign-Icons-provenance.json"
        install -Dm644 vendor/gpui-pre-linux/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/GPUI-Linux-Apache-2.0.txt"
        install -Dm644 vendor/gpui-base/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/GPUI-Base-Apache-2.0.txt"
        install -Dm644 vendor/gpui-pre/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/GPUI-Core-Apache-2.0.txt"
        install -Dm644 vendor/gpui-pre-scheduler/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/GPUI-Scheduler-Apache-2.0.txt"
        install -Dm644 vendor/gpui-component/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/GPUI-Component-Apache-2.0.txt"
        install -Dm644 vendor/README.md "$out/share/doc/rustyfunplayer/dependency-patches.md"
        install -Dm644 vendor/gpui-kit-maintenance.json "$out/share/doc/rustyfunplayer/dependency-patches.json"
        install -Dm644 vendor/gpui-component-menu.patch "$out/share/doc/rustyfunplayer/gpui-component-menu.patch"
        install -Dm644 vendor/gpui-chrono.json "$out/share/doc/rustyfunplayer/gpui-clock-patches.json"
        install -Dm644 vendor/linux-dbus-maintenance.json "$out/share/doc/rustyfunplayer/linux-dbus-maintenance.json"
        for vendorPackage in accesskit_unix accesskit_atspi_common atspi-common atspi-proxies zbus-secret-service-keyring-store; do
          for license in vendor/"$vendorPackage"/LICENSE*; do
            install -Dm644 "$license" "$out/share/doc/rustyfunplayer/licenses/$vendorPackage-$(basename "$license")"
          done
        done
        install -Dm644 vendor/serialport/LICENSE.txt "$out/share/doc/rustyfunplayer/licenses/serialport-MPL-2.0.txt"
        install -Dm644 vendor/serialport.json "$out/share/doc/rustyfunplayer/serialport-patch.json"
        install -Dm644 vendor/cosmic-text/LICENSE-APACHE "$out/share/doc/rustyfunplayer/licenses/Cosmic-Text-Apache-2.0.txt"
        install -Dm644 vendor/cosmic-text/LICENSE-MIT "$out/share/doc/rustyfunplayer/licenses/Cosmic-Text-MIT.txt"
        install -Dm644 vendor/cosmic-text-fontdb.json "$out/share/doc/rustyfunplayer/cosmic-text-fontdb.json"
        install -Dm644 vendor/gpui-svg.json "$out/share/doc/rustyfunplayer/gpui-svg.json"
        install -Dm644 vendor/gpui-pre-svg.patch "$out/share/doc/rustyfunplayer/gpui-pre-svg.patch"
        install -Dm644 vendor/gpui-component-svg.patch "$out/share/doc/rustyfunplayer/gpui-component-svg.patch"
        install -Dm644 vendor/gpui-image.json "$out/share/doc/rustyfunplayer/gpui-image.json"
        install -Dm644 vendor/gpui-pre-image.patch "$out/share/doc/rustyfunplayer/gpui-pre-image.patch"
        install -Dm644 vendor/gpui-pre-wgpu-image.patch "$out/share/doc/rustyfunplayer/gpui-pre-wgpu-image.patch"
        install -Dm644 vendor/gpui-software.json "$out/share/doc/rustyfunplayer/gpui-software.json"
        install -Dm644 vendor/gpui-pre-software.patch "$out/share/doc/rustyfunplayer/gpui-pre-software.patch"
        install -Dm644 vendor/gpui-pre-wgpu-software.patch "$out/share/doc/rustyfunplayer/gpui-pre-wgpu-software.patch"
        install -Dm644 vendor/gpui-frame-pacing.json "$out/share/doc/rustyfunplayer/gpui-frame-pacing.json"
        install -Dm644 vendor/gpui-pre-frame-pacing.patch "$out/share/doc/rustyfunplayer/gpui-pre-frame-pacing.patch"
        install -Dm644 vendor/gpui-pre-wgpu-frame-pacing.patch "$out/share/doc/rustyfunplayer/gpui-pre-wgpu-frame-pacing.patch"
        mkdir -p "$out/share/doc/rustyfunplayer/sources"
        cp -r vendor/serialport "$out/share/doc/rustyfunplayer/sources/serialport-4.10.1"
        cp licenses/* "$out/share/doc/rustyfunplayer/licenses/"
        python3 tools/parity/cargo_notices.py --offline \
          --target "${stdenv.hostPlatform.rust.rustcTarget}" \
          --output "$out/share/doc/rustyfunplayer/licenses/cargo"
      '';

      passthru = {
        inherit
          runtimeLibraries
          handyApplicationId
          cargoArtifacts
          tests
          ;
      };
      meta = meta // {
        description = "${meta.description}; executable without runtime wrapper";
      };
    }
  );
in
assert lib.assertMsg (
  withPluginHost -> pluginHost != null
) "withPluginHost requires the pluginHost package";
symlinkJoin {
  pname = "rustyfunplayer";
  inherit (unwrapped) version;
  paths = [ unwrapped ];
  nativeBuildInputs = [ makeWrapper ];
  # wrapProgram replaces the linked executable with the wrapper and keeps the
  # link as .rustyfunplayer-wrapped, as it did inside the Rust build.
  postBuild = ''
    wrapProgram "$out/bin/rustyfunplayer" ${lib.escapeShellArgs wrapperArgs} \
      --set-default RFP_DETECTOR "$out/bin/rustyfunplayer-detect"
    # The detector service offers to open the app through a desktop notification
    # and starts it in its own scope with systemd-run.
    wrapProgram "$out/bin/rustyfunplayer-detect" \
      --prefix PATH : ${
        lib.makeBinPath [
          libnotify
          systemd
        ]
      } \
      --set-default RFP_EXECUTABLE "$out/bin/rustyfunplayer"
  '';

  passthru = {
    inherit
      unwrapped
      runtimeLibraries
      withMpv
      withChromium
      withPluginHost
      ;
  };
  inherit meta;
}
