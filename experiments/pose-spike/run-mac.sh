#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source_name="${1:-}"
if [[ "$source_name" != mediapipe && "$source_name" != apple-vision ]]; then
  printf 'Usage: %s mediapipe [--calibrate-only] [source flags]\n       %s apple-vision --marks x,z\\;... --image-points-normalized x,y\\;... [source flags]\n' "$0" "$0" >&2; exit 2
fi
shift
venv="$here/.venv"
if [[ ! -d "$venv" ]]; then /opt/homebrew/bin/python3.11 -m venv "$venv"; fi
req="$here/mediapipe/requirements.txt"
stamp="$venv/.requirements.sha256"
want="$(shasum -a 256 "$req" | cut -d' ' -f1)"
if [[ ! -f "$stamp" || "$(cat "$stamp")" != "$want" ]]; then
  printf 'Installing Python requirements (first run or requirements changed)...\n'
  "$venv/bin/python" -m pip install -q --disable-pip-version-check -r "$req"
  printf '%s\n' "$want" > "$stamp"
fi
"$here/mediapipe/get_model.sh"
cargo build --release --manifest-path "$here/receiver/Cargo.toml"
(cd "$here/apple-vision" && swift build -c release)
if [[ "$source_name" == mediapipe ]]; then
  for arg in "$@"; do
    if [[ "$arg" == --calibrate-only || "$arg" == --list-devices ]]; then
      "$venv/bin/python" "$here/mediapipe/main.py" "$@"
      exit 0
    fi
  done
fi
run_marker="$(mktemp)"
"$here/receiver/target/release/pose-receiver" listen &
receiver_pid=$!
cleanup() {
  kill "$receiver_pid" 2>/dev/null || true
  wait "$receiver_pid" 2>/dev/null || true
  newest="$( { [[ -d "$here/runs" ]] && find "$here/runs" -type f -name pose.csv -path "*/$source_name-*/pose.csv" -newer "$run_marker" -print; } | sort | tail -1 )"
  if [[ -n "$newest" ]]; then
    printf '\nCSV: %s\n' "$newest"
    printf 'Summarize: %q summarize %q --static-window 0..10 --marks %q\n' "$here/receiver/target/release/pose-receiver" "$newest" "$here/marks-example.csv"
  else printf 'No CSV was written in this run.\n' >&2; fi
  rm -f "$run_marker"
}
trap cleanup EXIT
sleep 1
if ! kill -0 "$receiver_pid" 2>/dev/null; then printf 'Receiver exited early.\n' >&2; exit 1; fi
if [[ "$source_name" == mediapipe ]]; then
  "$venv/bin/python" "$here/mediapipe/main.py" "$@"
else
  "$here/apple-vision/.build/release/PoseSpike" "$@"
fi
