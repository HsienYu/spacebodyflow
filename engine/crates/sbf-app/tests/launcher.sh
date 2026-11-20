#!/bin/bash
set -euo pipefail
script="$(cd "$(dirname "$0")/../../.." && pwd)/run-app-mac.sh"
tmp="$(mktemp -d)"
mkdir -p "$tmp/engine/target/release" "$tmp/sensing" "$tmp/bin"
cp "$script" "$tmp/engine/run-app-mac.sh"
printf '#!/bin/bash\necho ROOT "$SBF_ROOT"\necho CWD "$PWD"\necho APP "$@"\n' > "$tmp/engine/target/release/sbf-app"
printf '#!/bin/bash\nexit 0\n' > "$tmp/bin/cargo"
printf '#!/bin/bash\necho Opened: camera >&2\necho fps_a=30 >&2\nsleep 2\n' > "$tmp/sensing/run-mac.sh"
chmod +x "$tmp/engine/target/release/sbf-app" "$tmp/bin/cargo" "$tmp/sensing/run-mac.sh"
PATH="$tmp/bin:$PATH" "$tmp/engine/run-app-mac.sh" > "$tmp/no-camera.txt"
grep -q "^ROOT $tmp$" "$tmp/no-camera.txt"
grep -q "^CWD $tmp/engine$" "$tmp/no-camera.txt"
grep -q '^APP$' "$tmp/no-camera.txt"
if PATH="$tmp/bin:$PATH" "$tmp/engine/run-app-mac.sh" --cam-a > "$tmp/missing.txt" 2>&1; then echo 'missing value accepted'; exit 1; fi
grep -q 'needs a camera' "$tmp/missing.txt"
PATH="$tmp/bin:$PATH" "$tmp/engine/run-app-mac.sh" --cam-a A --cam-b B > "$tmp/camera.txt"
grep -q '^APP --cam-a A --cam-b B$' "$tmp/camera.txt"
printf 'launcher: no-camera, camera pair, and missing value passed\n'
# First-run setup occurs inside the app; the launcher must not wait for it.
printf '#!/bin/bash\nsleep 30\necho Opened: camera >&2\necho fps_a=30 >&2\nsleep 2\n' > "$tmp/sensing/run-mac.sh"
PATH="$tmp/bin:$PATH" "$tmp/engine/run-app-mac.sh" --cam-a A --cam-b B > "$tmp/slow-prepare.txt"
grep -q '^APP --cam-a A --cam-b B$' "$tmp/slow-prepare.txt"
printf 'launcher: preparation delegated to app passed\n'
