# shellcheck shell=bash
# Compares MultiFunPlayer 1.32.1 under Wine with RustyFunPlayer on a hidden
# headless sway session. Run it through `nix run .#bench-wine -- [out-dir]`;
# the Nix wrapper supplies MFP_ZIP, RFP_BIN, RFP_VERSION, BENCH_DIR and LVP_ICD.
set -euo pipefail

out=$(realpath -m "${1:-rfp-bench-$(date +%Y%m%d-%H%M%S)}")
settle=${BENCH_SETTLE:-30}
sample=${BENCH_SAMPLE:-60}
fps_seconds=${BENCH_FPS_SECONDS:-30}
starts=${BENCH_STARTS:-5}
port=${BENCH_OFS_PORT:-18095}
mkdir -p "$out"

log() { printf '[%s] %s\n' "$(date +%T)" "$*" >&2; }

# Kills every process whose environment contains the marker, other than us.
kill_marked() {
  local entry pid
  for entry in /proc/[0-9]*; do
    pid=${entry#/proc/}
    [[ $pid == "$$" || $pid == "$BASHPID" ]] && continue
    if { tr "\0" "\n" <"$entry/environ"; } 2>/dev/null | grep -qx "$1"; then
      kill "$pid" 2>/dev/null || true
    fi
  done
}

runtime=$(mktemp -d /tmp/rfp-bench.XXXXXX)
chmod 700 "$runtime"
sway_pid=
ofs_pid=
cleanup() {
  kill_marked BENCH_APP=wine
  kill_marked BENCH_APP=rfp
  [[ -n $ofs_pid ]] && kill "$ofs_pid" 2>/dev/null
  [[ -n $sway_pid ]] && kill "$sway_pid" 2>/dev/null
  wait 2>/dev/null || true
  rm -rf "$runtime"
}
trap cleanup EXIT

read -r load _ </proc/loadavg
if awk -v l="$load" 'BEGIN { exit !(l > 1.5) }'; then
  log "warning: load average is $load; close other programs for comparable numbers"
fi

gpu=false renderer=pixman vulkan=()
if find /dev/dri -maxdepth 1 -name 'renderD*' 2>/dev/null | grep -q .; then
  gpu=true renderer=gles2
else
  log "no GPU render node; both the compositor and RustyFunPlayer render on the CPU"
  vulkan=(VK_ICD_FILENAMES="$LVP_ICD")
fi

# A private headless compositor: nothing appears on the desktop, and only the
# benchmarked window can damage its output.
x11_sockets() { find /tmp/.X11-unix -maxdepth 1 -name 'X*' -printf '%f\n' 2>/dev/null || true; }
cat >"$out/sway.conf" <<'EOF'
output HEADLESS-1 resolution 1280x800 position 0 0 scale 1
xwayland force
default_border none
default_floating_border none
for_window [app_id=".*"] floating enable
for_window [class=".*"] floating enable
EOF
x11_before=$(x11_sockets)
env -u WAYLAND_DISPLAY -u DISPLAY -u SWAYSOCK XDG_RUNTIME_DIR="$runtime" \
  WLR_BACKENDS=headless WLR_RENDERER="$renderer" WLR_LIBINPUT_NO_DEVICES=1 \
  sway --config "$out/sway.conf" >"$out/sway.log" 2>&1 &
sway_pid=$!
wayland='' display='' swaysock=''
for _ in $(seq 200); do
  wayland=$(find "$runtime" -maxdepth 1 -name 'wayland-*' ! -name '*.lock' -printf '%f\n' | head -1)
  swaysock=$(find "$runtime" -maxdepth 1 -name 'sway-ipc.*.sock' | head -1)
  display=$(comm -13 <(printf '%s\n' "$x11_before" | sort) <(x11_sockets | sort) | head -1)
  [[ -n $wayland && -n $swaysock && -n $display ]] && break
  sleep 0.1
done
[[ -n $wayland && -n $swaysock && -n $display ]] || {
  log "sway did not start; see $out/sway.log"
  exit 1
}
display=":${display#X}"
export SWAYSOCK=$swaysock
compositor=(env XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY="$wayland")

prefix="$out/wine-prefix"
wine_env=(env -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="$runtime"
  DISPLAY="$display" WINEPREFIX="$prefix" WINEDEBUG=-all
  WINEDLLOVERRIDES='mshtml=;winemenubuilder.exe=' DOTNET_EnableWriteXorExecute=0
  BENCH_APP=wine)
if [[ ! -e $prefix/drive_c/MultiFunPlayer/MultiFunPlayer.exe ]]; then
  log "creating the Wine prefix"
  "${wine_env[@]}" wineboot -i >"$out/wineboot.log" 2>&1
  "${wine_env[@]}" wineserver -w
  mkdir -p "$prefix/drive_c/MultiFunPlayer"
  unzip -q "$MFP_ZIP" -d "$prefix/drive_c/MultiFunPlayer"
fi

power=$(powerprofilesctl get 2>/dev/null || cat /sys/firmware/acpi/platform_profile 2>/dev/null || echo unknown)
cat >"$out/environment.json" <<EOF
{
  "date": "$(date -u +%F)",
  "power_profile": "$power",
  "gpu_render_node": $gpu,
  "compositor_renderer": "$renderer",
  "wine": "$("${wine_env[@]}" wine --version 2>/dev/null)",
  "multifunplayer": "1.32.1 self-contained",
  "rustyfunplayer": "${RFP_VERSION%% (*}",
  "settle_seconds": $settle,
  "sample_seconds": $sample,
  "fps_seconds": $fps_seconds
}
EOF
if [[ $power == power-saver || $power == low-power ]]; then
  log "warning: power profile is $power; RustyFunPlayer then limits itself to 30 fps"
fi

node "$BENCH_DIR/profiles.mjs" "$BENCH_DIR/base-profile.json" "$out" "$port"
node "$BENCH_DIR/ofs-server.mjs" "$port" &
ofs_pid=$!

has_window() {
  swaymsg -t get_tree | jq -e "[.. | objects | select($1)] | length > 0" >/dev/null
}
wine_window='.window_properties?.class? == "multifunplayer.exe" and .window_properties?.title? == "MultiFunPlayer"'
rfp_window='.app_id? == "io.github.faplandpartydev.RustyFunPlayer"'

start_app() {
  local app=$1 profile=$2
  case $app in
    wine)
      cp "$profile" "$prefix/drive_c/MultiFunPlayer/MultiFunPlayer.config.json"
      (cd "$prefix/drive_c/MultiFunPlayer" &&
        exec "${wine_env[@]}" wine MultiFunPlayer.exe >>"$out/wine.log" 2>&1) &
      ;;
    rfp)
      local home="$out/rfp-home"
      rm -rf "$home"
      mkdir -p "$home/.config/rustyfunplayer"
      cp "$profile" "$home/.config/rustyfunplayer/settings.json"
      env -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="$runtime" \
        WAYLAND_DISPLAY="$wayland" HOME="$home" XDG_CONFIG_HOME="$home/.config" \
        XDG_DATA_HOME="$home/.local/share" XDG_STATE_HOME="$home/.local/state" \
        XDG_CACHE_HOME="$home/.cache" "${vulkan[@]}" BENCH_APP=rfp \
        "$RFP_BIN" >>"$out/rfp.log" 2>&1 &
      ;;
  esac
}

wait_window() {
  local filter=$1 deadline=$((SECONDS + 120))
  until has_window "$filter"; do
    ((SECONDS < deadline)) || return 1
    sleep 0.05
  done
}

stop_app() {
  if [[ $1 == wine ]]; then "${wine_env[@]}" wineserver -k 2>/dev/null || true; fi
  kill_marked "BENCH_APP=$1"
  sleep 3
}

window_filter() { if [[ $1 == wine ]]; then echo "$wine_window"; else echo "$rfp_window"; fi; }

# RustyFunPlayer imports each MultiFunPlayer profile on its first start and
# saves the result right away. Keep that import with Limit background FPS off:
# the headless window never gets keyboard focus, and that setting caps an
# unfocused window at 30 fps.
for scenario in idle play vals; do
  stop_app rfp
  start_app rfp "$out/$scenario.json"
  wait_window "$rfp_window"
  sleep 2
  stop_app rfp
  jq ".throttle_background_fps = false" "$out/rfp-home/.config/rustyfunplayer/settings.json" \
    >"$out/rfp-$scenario.json"
done
profile() { if [[ $1 == wine ]]; then echo "$out/$2.json"; else echo "$out/rfp-$2.json"; fi; }

for app in wine rfp; do
  : >"$out/$app-startup.txt"
done
for i in $(seq "$starts"); do
  for app in wine rfp; do
    stop_app "$app"
    t0=$(date +%s%N)
    start_app "$app" "$(profile "$app" idle)"
    wait_window "$(window_filter "$app")" || {
      log "$app: no window"
      exit 1
    }
    t1=$(date +%s%N)
    echo $(((t1 - t0) / 1000000)) >>"$out/$app-startup.txt"
    log "$app start $i: $(tail -1 "$out/$app-startup.txt") ms"
  done
done

for app in wine rfp; do
  for scenario in idle play vals; do
    stop_app "$app"
    log "$app $scenario: settle ${settle}s, sample ${sample}s"
    start_app "$app" "$(profile "$app" "$scenario")"
    wait_window "$(window_filter "$app")"
    sleep "$settle"
    node "$BENCH_DIR/sample.mjs" "BENCH_APP=$app" "$sample" "$out/$app-$scenario.samples.jsonl"
    "${compositor[@]}" grim -o HEADLESS-1 "$out/$app-$scenario.png"
    if [[ $scenario == vals ]]; then
      log "$app vals: recording ${fps_seconds}s"
      "${compositor[@]}" timeout -s INT "$fps_seconds" \
        wf-recorder -o HEADLESS-1 -c libx264 -p preset=ultrafast -f "$out/$app-vals.mkv" -y \
        >/dev/null 2>&1 || true
      ffprobe -v error -select_streams v:0 -show_entries frame=pts_time -of csv=p=0 \
        "$out/$app-vals.mkv" | tr -d , >"$out/$app-vals.frames.txt"
    fi
  done
  stop_app "$app"
done

node "$BENCH_DIR/report.mjs" "$out"
log "results: $out/results.md"
