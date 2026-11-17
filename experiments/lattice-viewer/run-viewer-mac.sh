#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
pose="$here/../pose-spike"
live=0
device=()
viewer_args=()
while (($#)); do
  case "$1" in
    --live) live=1; shift ;;
    --device) [[ $# -ge 2 ]] || { echo '--device needs an index' >&2; exit 2; }; device=(--device "$2"); shift 2 ;;
    *) viewer_args+=("$1"); shift ;;
  esac
done
printf 'Building lattice viewer with Rust 1.98.1...\n'
cargo build --release --quiet --manifest-path "$here/Cargo.toml"
source_pid=""
cleanup() {
  if [[ -n "$source_pid" ]]; then
    printf 'Stopping MediaPipe source (PID %s)...\n' "$source_pid"
    kill "$source_pid" 2>/dev/null || true
    wait "$source_pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT
if ((live)); then
  printf 'Preparing existing MediaPipe source...\n'
  if [[ ! -d "$pose/.venv" ]]; then /opt/homebrew/bin/python3.11 -m venv "$pose/.venv"; fi
  req="$pose/mediapipe/requirements.txt"
  stamp="$pose/.venv/.requirements.sha256"
  want="$(shasum -a 256 "$req" | cut -d' ' -f1)"
  if [[ ! -f "$stamp" || "$(cat "$stamp")" != "$want" ]]; then
    printf 'Installing Python requirements (first run or requirements changed)...\n'
    "$pose/.venv/bin/python" -m pip install -q --disable-pip-version-check -r "$req"
    printf '%s\n' "$want" > "$stamp"
  fi
  "$pose/mediapipe/get_model.sh"
  printf 'Starting MediaPipe on camera index %s to 127.0.0.1:9601...\n' "${device[1]:-0}"
  mkdir -p "$pose/runs"
  source_log="$pose/runs/viewer-live-$(date +%Y%m%dT%H%M%S).log"
  "$pose/.venv/bin/python" -u "$pose/mediapipe/main.py" --target 127.0.0.1:9601 --skip-calibration ${device[@]+"${device[@]}"} > "$source_log" 2>&1 &
  source_pid=$!
  # Wait until MediaPipe reports it is streaming, or fail loudly: the viewer's
  # once-a-second log would otherwise bury a camera error.
  for _ in $(seq 1 40); do
    if grep -q '^Streaming pose' "$source_log" 2>/dev/null; then break; fi
    if ! kill -0 "$source_pid" 2>/dev/null; then
      wait "$source_pid" 2>/dev/null || true; source_pid=""
      printf '\nMediaPipe stopped before streaming. Last lines of %s:\n' "$source_log" >&2
      tail -n 15 "$source_log" >&2
      printf '\nTry another camera: %s/run-mac.sh mediapipe --list-devices, then --device N.\n' "$pose" >&2
      exit 1
    fi
    sleep 0.5
  done
  if ! grep -q '^Streaming pose' "$source_log" 2>/dev/null; then
    printf 'MediaPipe has not started streaming after 20 s; see %s\n' "$source_log" >&2
    exit 1
  fi
  grep '^Streaming pose' "$source_log"
  printf 'MediaPipe log: %s\n' "$source_log"
  viewer_args+=(--live)
fi
printf 'Starting lattice viewer...\n'
"$here/target/release/lattice-viewer" ${viewer_args[@]+"${viewer_args[@]}"}
