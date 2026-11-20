#!/bin/bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cam_a=""
cam_b=""
app_args=()
while (($#)); do
  case "$1" in
    --cam-a|--cam-b)
      if [[ $# -lt 2 || -z "$2" || "$2" == --* ]]; then echo "$1 needs a camera name or uniqueID" >&2; exit 2; fi
      if [[ "$1" == --cam-a ]]; then cam_a="$2"; else cam_b="$2"; fi
      shift 2 ;;
    *) app_args+=("$1"); shift ;;
  esac
done
if [[ -n "$cam_a" && -z "$cam_b" || -z "$cam_a" && -n "$cam_b" ]]; then echo 'Both --cam-a and --cam-b are required' >&2; exit 2; fi
cargo build --release --quiet --manifest-path "$here/Cargo.toml" -p sbf-app
source_pid=""
cleanup() { if [[ -n "$source_pid" ]]; then kill "$source_pid" 2>/dev/null || true; wait "$source_pid" 2>/dev/null || true; fi; }
trap cleanup EXIT
if [[ -n "$cam_a" ]]; then
  mkdir -p "$here/logs"
  source_log="$here/logs/sensing-$(date -u +%Y%m%dT%H%M%SZ).log"
  PYTHONUNBUFFERED=1 "$here/../sensing/run-mac.sh" --cam-a "$cam_a" --cam-b "$cam_b" >"$source_log" 2>&1 &
  source_pid=$!
  opened=0
  for ((i=0;i<600;i++)); do
    if grep -q '^Opened:' "$source_log"; then opened=1; break; fi
    if ! kill -0 "$source_pid" 2>/dev/null; then break; fi
    if ((i%10==0)); then echo "Preparing sensing (up to 10 minutes): $source_log"; fi
    sleep 1
  done
  if ((opened==0)); then
    echo "Sensing stopped or did not open a camera within 10 minutes. Last lines of $source_log:" >&2
    tail -n 20 "$source_log" >&2
    echo "List cameras: $here/../sensing/run-mac.sh --list-cameras" >&2
    exit 1
  fi
  ready=0
  for ((i=0;i<40;i++)); do
    if grep -q 'fps_a=' "$source_log"; then ready=1; break; fi
    if ! kill -0 "$source_pid" 2>/dev/null; then break; fi
    sleep 0.5
  done
  if ((ready==0)); then
    echo "Sensing did not stream within 20 seconds of opening a camera. Last lines of $source_log:" >&2
    tail -n 20 "$source_log" >&2
    echo "List cameras: $here/../sensing/run-mac.sh --list-cameras" >&2
    exit 1
  fi
  echo "Sensing log: $source_log"
fi
"$here/target/release/sbf-app" ${app_args[@]+"${app_args[@]}"}
