# `nix run .#bench-wine`: MultiFunPlayer 1.32.1 under Wine against this build of
# RustyFunPlayer on a hidden headless compositor. Every tool and both
# applications are pinned by the flake lock and the release hash below.
{
  lib,
  stdenv,
  writeShellApplication,
  fetchurl,
  coreutils,
  ffmpeg-headless,
  findutils,
  gawk,
  gnugrep,
  gnused,
  grim,
  jq,
  mesa,
  nodejs,
  sway,
  unzip,
  wf-recorder,
  wineWow64Packages,
  rustyfunplayer,
  revision,
}:
let
  multifunplayer = fetchurl {
    url = "https://github.com/Yoooi0/MultiFunPlayer/releases/download/1.32.1/MultiFunPlayer-1.32.1-SelfContained.10.0.102.zip";
    hash = "sha256-H8i1Vo77ForrGU+DtwZy7DaJEmFmJAijpwG1a4YDFzU=";
  };
in
writeShellApplication {
  name = "rfp-bench-wine";
  runtimeInputs = [
    coreutils
    ffmpeg-headless
    findutils
    gawk
    gnugrep
    gnused
    grim
    jq
    nodejs
    sway
    unzip
    wf-recorder
    wineWow64Packages.stable
  ];
  runtimeEnv = {
    MFP_ZIP = multifunplayer;
    RFP_BIN = lib.getExe rustyfunplayer;
    RFP_VERSION = "${rustyfunplayer.version} (${revision})";
    BENCH_DIR = ../tools/bench/wine-comparison;
    LVP_ICD = "${mesa}/share/vulkan/icd.d/lvp_icd.${stdenv.hostPlatform.uname.processor}.json";
  };
  text = builtins.readFile ../tools/bench/wine-comparison/run.sh;
  meta.platforms = [ "x86_64-linux" ];
}
