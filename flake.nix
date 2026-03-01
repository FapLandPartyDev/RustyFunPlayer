{
  description = "Native RustyFunPlayer Rust/GPUI rewrite";

  inputs = {
    nixpkgs.url = "https://codeload.github.com/NixOS/nixpkgs/tar.gz/d5cc6833999746cffdfe0598f7bc801a57b887a9";
    rust-overlay.url = "https://codeload.github.com/oxalica/rust-overlay/tar.gz/2ff7d39b901d79ee26d26f9fa32f90511eecaa0e";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
    crane.url = "https://codeload.github.com/ipetkov/crane/tar.gz/95e62def851e9d650f0eab63cb4f59a3306e20bd";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      crane,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      eachSystem = nixpkgs.lib.genAttrs systems;
      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
      pluginHostFor = system: (pkgsFor system).callPackage ./nix/plugin-host.nix { };
      packageFor =
        system:
        let
          pkgs = pkgsFor system;
        in
        pkgs.callPackage ./nix/package.nix {
          craneLib = crane.mkLib pkgs;
          pluginHost = pluginHostFor system;
          # The About dialog names the flake revision; the flake source has no .git.
          flakeRev = self.shortRev or self.dirtyShortRev or null;
        };
    in
    {
      packages = eachSystem (
        system:
        {
          default = packageFor system;
          rustyfunplayer = packageFor system;
          plugin-host = pluginHostFor system;
        }
        # MultiFunPlayer is a Windows x86-64 program; Wine runs it only there.
        // nixpkgs.lib.optionalAttrs (system == "x86_64-linux") {
          bench-wine = (pkgsFor system).callPackage ./nix/bench-wine.nix {
            rustyfunplayer = packageFor system;
            revision = self.shortRev or self.dirtyShortRev or "unknown";
          };
        }
      );

      apps.x86_64-linux.bench-wine = {
        type = "app";
        program = nixpkgs.lib.getExe self.packages.x86_64-linux.bench-wine;
        meta.description = "Compare MultiFunPlayer under Wine with RustyFunPlayer";
      };

      devShells = eachSystem (
        system:
        let
          pkgs = pkgsFor system;
          package = packageFor system;
        in
        {
          default = pkgs.mkShell {
            # The Rust build inputs; the wrapper only adds runtime search paths.
            inputsFrom = [ package.unwrapped ];
            packages = with pkgs; [
              # llvm-tools-preview serves cargo-llvm-cov; the package build skips it.
              ((rust-bin.fromRustupToolchainFile ./rust-toolchain.toml).override {
                extensions = [
                  "rustfmt"
                  "clippy"
                  "llvm-tools-preview"
                ];
              })
              cargo-deny
              cargo-llvm-cov
              cargo-mutants
              nodejs_24
              (python3.withPackages (packages: [
                packages.pillow
                packages.python-xlib
              ]))
              ruff
              nixfmt
              # Git hooks from .pre-commit-config.yaml and the checks they run.
              prek
              committed
              cargo-shear
              zizmor
              actionlint
              shellcheck
              # TLS fixtures for tools/gui/smoke_websocket_x11.py.
              openssl
              mpv
              xorg-server
              openbox
            ];
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath package.passthru.runtimeLibraries;
            # Builds from the shell carry the same built-in Handy application ID.
            RFP_HANDY_APPLICATION_ID = package.unwrapped.handyApplicationId;
            # Keep the Git hooks pointed at this shell's prek; CI checks out without them.
            shellHook = ''
              if [ -z "''${CI:-}" ] && git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
                prek install >/dev/null || echo "prek: Git hooks were not installed" >&2
              fi
            '';
          };
          # cargo-fuzz needs nightly sanitizer flags; CI fuzzes from this shell too.
          fuzz = pkgs.mkShell {
            packages = with pkgs; [
              (rust-bin.nightly."2026-11-10".minimal.override {
                extensions = [
                  "rustfmt"
                  "clippy"
                ];
              })
              cargo-fuzz
              python3
            ];
          };
        }
      );

      checks = eachSystem (
        system:
        let
          pkgs = pkgsFor system;
          runtimeGroups =
            (pkgs.callPackage ./nix/integration-test.nix {
              package = packageFor system;
              module = self.nixosModules.default;
            }).checks;
        in
        assert runtimeGroups != { };
        {
          package = packageFor system;
          tests = (packageFor system).unwrapped.tests;
          native-plugin-host = pkgs.callPackage ./nix/plugin-host-test.nix {
            pluginHost = pluginHostFor system;
          };
          native-runtime = pkgs.linkFarm "rustyfunplayer-native-runtime" runtimeGroups;
          build-tooling =
            pkgs.runCommand "rfp-build-tooling"
              {
                src = pkgs.lib.fileset.toSource {
                  root = ./.;
                  fileset = pkgs.lib.fileset.unions [
                    ./flake.nix
                    ./nix
                    ./.github
                  ];
                };
                nativeBuildInputs = [
                  pkgs.nixfmt
                  pkgs.actionlint
                  pkgs.shellcheck
                  pkgs.zizmor
                ];
              }
              ''
                cd "$src"
                nixfmt --check flake.nix nix/*.nix
                actionlint .github/workflows/*.yml
                zizmor --offline --config .github/zizmor.yml .github
                touch "$out"
              '';
        }
        // pkgs.lib.mapAttrs' (
          group: check: pkgs.lib.nameValuePair "native-runtime-${group}" check
        ) runtimeGroups
      );
      formatter = eachSystem (system: (pkgsFor system).nixfmt);
      nixosModules.default = import ./nix/module.nix self;
      homeManagerModules.default = import ./nix/home-manager.nix self;
    };
}
