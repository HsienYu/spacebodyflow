#!/bin/bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# The camera helper targets macOS 14 so a copy runs on Macs older than the build Mac
# (swiftc defaults to the build Mac's own version, and an older macOS then aborts it at launch).
# A packaged copy (scripts/package-mac.sh) carries its own Python with every package installed.
bundled="$here/../python/bin/python3.11"
if [[ -x "$bundled" ]]; then
  py="$bundled"
else
  venv="$here/.venv"
  if [[ ! -x "$venv/bin/python" ]]; then /opt/homebrew/bin/python3.11 -m venv "$venv"; fi
  req="$here/requirements.txt"
  stamp="$venv/.requirements.sha256"
  want="$(shasum -a 256 "$req" | cut -d' ' -f1)"
  if [[ ! -f "$stamp" || "$(cat "$stamp")" != "$want" ]]; then
    "$venv/bin/python" -m pip install --disable-pip-version-check -r "$req"
    printf '%s\n' "$want" > "$stamp"
  fi
  py="$venv/bin/python"
fi
if [[ "${1:-}" == --analyze ]]; then shift; exec "$py" "$here/analyze.py" "$@"; fi
src="$here/CameraCapture.swift"
app="$here/camera-capture"
if [[ ! -x "$app" || ( -f "$src" && "$src" -nt "$app" ) ]]; then swiftc -O -target "$(uname -m)-apple-macos14.0" "$src" -o "$app"; fi
if [[ "${1:-}" == --list-cameras ]]; then exec "$py" "$here/main.py" --list-cameras; fi
for arg in "$@"; do
  if [[ "$arg" == --calibrate-from-clicks || "$arg" == --lens-from-frames ]]; then exec "$py" "$here/main.py" "$@"; fi
done
"$here/get_model.sh"
exec "$py" "$here/main.py" "$@"
