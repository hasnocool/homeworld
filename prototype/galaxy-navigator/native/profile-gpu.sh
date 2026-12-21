#!/usr/bin/env bash
# profile-gpu.sh — reproducible native Bevy renderer and GPU telemetry capture.
set -Eeuo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../../.." && pwd)"
PROFILE_SECONDS="$(printenv PROFILE_SECONDS || printf '90')"
PROFILE_STARS="$(printenv PROFILE_STARS || printf '10000')"
OUTPUT_DIR="$(printenv PROFILE_OUTPUT_DIR || true)"
TRACY=0
USE_MANGOHUD=0

usage() {
  cat <<'USAGE'
Usage: ./profile-gpu.sh [--seconds N] [--stars N] [--tracy] [--mangohud] [--output DIR]
  --seconds N   Windowed capture duration; default 90 seconds.
  --stars N     Synthetic stars to render; 0..10000, default 10000.
  --tracy       Build with bevy/trace_tracy and capture Tracy RenderQueue data.
  --mangohud    Run through MangoHud and collect its overlay/log metrics.
  --output DIR  Output directory for the report and telemetry.
USAGE
}

while (($#)); do
  case "$1" in
    --seconds) PROFILE_SECONDS="$2"; shift 2 ;;
    --stars) PROFILE_STARS="$2"; shift 2 ;;
    --tracy) TRACY=1; shift ;;
    --mangohud) USE_MANGOHUD=1; shift ;;
    --output) OUTPUT_DIR="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

[[ "$PROFILE_SECONDS" =~ ^[0-9]+$ ]] && ((PROFILE_SECONDS >= 15 && PROFILE_SECONDS <= 1800)) || {
  echo "PROFILE_SECONDS must be between 15 and 1800." >&2; exit 2;
}
[[ "$PROFILE_STARS" =~ ^[0-9]+$ ]] && ((PROFILE_STARS <= 10000)) || {
  echo "PROFILE_STARS must be between 0 and 10000." >&2; exit 2;
}

DISPLAY_VALUE="$(printenv DISPLAY || true)"
WAYLAND_VALUE="$(printenv WAYLAND_DISPLAY || true)"
if [[ -z "$DISPLAY_VALUE" && -z "$WAYLAND_VALUE" ]]; then
  echo "No graphical session detected. Run from the desktop session owning the GPU. Do not use Xvfb/software rendering for a target-GPU profile." >&2
  exit 3
fi

for command_name in cargo rustc timeout; do
  command -v "$command_name" >/dev/null 2>&1 || {
    echo "Required command not found: $command_name" >&2; exit 4;
  }
done
if ((USE_MANGOHUD)) && ! command -v mangohud >/dev/null 2>&1; then
  echo "MangoHud was requested but is not installed." >&2; exit 5;
fi

if [[ -z "$OUTPUT_DIR" ]]; then
  STATE_HOME="$(printenv XDG_STATE_HOME || printf '%s/.local/state' "$HOME")"
  OUTPUT_DIR="$STATE_HOME/galactic-navigator/profiles/$(date -u +%Y%m%dT%H%M%SZ)"
fi
mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd -- "$OUTPUT_DIR" && pwd)"
APP_LOG="$OUTPUT_DIR/application.log"
GPU_CSV="$OUTPUT_DIR/nvidia-smi.csv"
TIME_REPORT="$OUTPUT_DIR/time.txt"
TRACY_FILE="$OUTPUT_DIR/galactic-navigator.tracy"
TRACY_PID=""
GPU_MONITOR_PID=""

cleanup() {
  if [[ -n "$GPU_MONITOR_PID" ]]; then kill "$GPU_MONITOR_PID" 2>/dev/null || true; fi
  if [[ -n "$TRACY_PID" ]]; then kill "$TRACY_PID" 2>/dev/null || true; fi
}
trap cleanup EXIT INT TERM

{
  echo "profile_started_utc=$(date -u --iso-8601=seconds)"
  echo "profile_seconds=$PROFILE_SECONDS"
  echo "synthetic_star_count=$PROFILE_STARS"
  echo "tracy_enabled=$TRACY"
  echo "mangohud_enabled=$USE_MANGOHUD"
  echo "git_commit=$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
  echo
  echo "=== OS ==="
  uname -a
  [[ -r /etc/os-release ]] && cat /etc/os-release
  echo
  echo "=== Rust ==="
  rustc --version --verbose
  cargo --version
  echo
  echo "=== GPU devices ==="
  if command -v lspci >/dev/null 2>&1; then lspci -nn | grep -Ei 'VGA|3D|Display' || true; fi
  echo
  echo "=== NVIDIA driver and GPU state ==="
  if command -v nvidia-smi >/dev/null 2>&1; then nvidia-smi -q || true; else echo "nvidia-smi not installed"; fi
  echo
  echo "=== Vulkan adapter summary ==="
  if command -v vulkaninfo >/dev/null 2>&1; then vulkaninfo --summary 2>&1 || true; else echo "vulkaninfo not installed"; fi
  echo
  echo "=== Display session ==="
  echo "DISPLAY=$DISPLAY_VALUE"
  echo "WAYLAND_DISPLAY=$WAYLAND_VALUE"
  echo "XDG_SESSION_TYPE=$(printenv XDG_SESSION_TYPE || true)"
} > "$OUTPUT_DIR/hardware.txt" 2>&1

if command -v nvidia-smi >/dev/null 2>&1; then
  nvidia-smi --query-gpu=timestamp,index,name,utilization.gpu,utilization.memory,memory.used,memory.total,temperature.gpu,power.draw,clocks.gr,clocks.mem --format=csv -l 1 \
    > "$GPU_CSV" 2>"$OUTPUT_DIR/nvidia-smi.error.log" &
  GPU_MONITOR_PID=$!
else
  printf 'NVIDIA telemetry unavailable; use MangoHud or vendor-specific tooling.\n' > "$OUTPUT_DIR/gpu-monitor-notes.txt"
fi

echo "Building release application..."
(
  cd "$SCRIPT_DIR"
  if ((TRACY)); then
    cargo build --release --bin galactic-navigator --features bevy/trace_tracy
  else
    cargo build --release --bin galactic-navigator
  fi
  cargo run --release --bin pipeline-bench -- --smoke > "$OUTPUT_DIR/pipeline-benchmark.json"
)

if ((TRACY)); then
  CAPTURE_COMMAND="$(command -v tracy-capture || command -v capture-release || true)"
  if [[ -z "$CAPTURE_COMMAND" ]]; then
    echo "Tracy requested but neither tracy-capture nor capture-release was found." >&2; exit 6;
  fi
  "$CAPTURE_COMMAND" -o "$TRACY_FILE" > "$OUTPUT_DIR/tracy-capture.log" 2>&1 &
  TRACY_PID=$!
fi

APP="$SCRIPT_DIR/target/release/galactic-navigator"
[[ -x "$APP" ]] || { echo "Release executable was not produced: $APP" >&2; exit 7; }

echo "Starting a windowed run for $PROFILE_SECONDS seconds with $PROFILE_STARS synthetic stars."
echo "During capture, orbit, zoom, select stars and initiate a flight."
set +e
if ((USE_MANGOHUD)); then
  MANGOHUD_CONFIG="fps,frametime,frame_timing,gpu_stats,gpu_temp,gpu_power,vram,ram,cpu_stats,cpu_temp,autostart_log=3,log_duration=$PROFILE_SECONDS,output_folder=$OUTPUT_DIR" \
  GALACTIC_PROFILE_STAR_COUNT="$PROFILE_STARS" \
  /usr/bin/time -v -o "$TIME_REPORT" timeout --signal=INT --kill-after=10 "$PROFILE_SECONDS" \
    mangohud "$APP" > "$APP_LOG" 2>&1
  APP_STATUS=$?
else
  GALACTIC_PROFILE_STAR_COUNT="$PROFILE_STARS" \
  /usr/bin/time -v -o "$TIME_REPORT" timeout --signal=INT --kill-after=10 "$PROFILE_SECONDS" \
    "$APP" > "$APP_LOG" 2>&1
  APP_STATUS=$?
fi
set -e
cat "$APP_LOG"

# Close Tracy cleanly after the application disconnects so its report is flushed.
if [[ -n "$TRACY_PID" ]]; then
  kill -INT "$TRACY_PID" 2>/dev/null || true
  for attempt in 1 2 3 4 5; do
    kill -0 "$TRACY_PID" 2>/dev/null || break
    sleep 1
  done
  kill -TERM "$TRACY_PID" 2>/dev/null || true
  wait "$TRACY_PID" 2>/dev/null || true
  TRACY_PID=""
fi

# GNU timeout returns 124 when the requested capture duration is reached.
if ((APP_STATUS != 0 && APP_STATUS != 124 && APP_STATUS != 130)); then
  echo "Application/profile failed with exit code $APP_STATUS." >&2
  exit "$APP_STATUS"
fi

{
  echo "profile_completed_utc=$(date -u --iso-8601=seconds)"
  echo "application_exit_code=$APP_STATUS"
  echo "duration_seconds=$PROFILE_SECONDS"
  echo "synthetic_star_count=$PROFILE_STARS"
} > "$OUTPUT_DIR/result.txt"

echo
echo "Profile artifacts: $OUTPUT_DIR"
echo "  hardware.txt                 OS, Rust, display, GPU and driver metadata"
echo "  application.log              Bevy startup and frame-cadence telemetry"
echo "  time.txt                     Process peak RSS and CPU time"
echo "  nvidia-smi.csv               One-second GPU telemetry when NVIDIA tools exist"
echo "  pipeline-benchmark.json      Headless CPU/data-path benchmark"
if ((TRACY)); then echo "  galactic-navigator.tracy     Tracy render/CPU capture"; fi
if ((USE_MANGOHUD)); then echo "  MangoHud output              FPS, frame pacing and GPU/VRAM metrics"; fi
echo "A valid target-GPU result must identify the physical device and driver in hardware.txt."
