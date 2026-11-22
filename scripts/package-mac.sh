#!/bin/bash
# Builds a self-contained copy of spacebodyflow for another Apple Silicon Mac:
# the release app, the camera helper, the pose model, and its own Python 3.11 with every
# sensing package installed, so the target Mac needs no Xcode, Homebrew, Rust or network.
# Run on the build Mac from the repository: scripts/package-mac.sh
# Output: dist/spacebodyflow-mac-<commit>.zip (and the unpacked folder next to it).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
[[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]] || { echo 'Run this on an Apple Silicon Mac' >&2; exit 2; }
for tool in cargo swiftc uv ditto shasum; do
  command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 2; }
done
if [[ -n "$(git -C "$root" status --porcelain --untracked-files=no)" ]]; then
  echo 'Tracked files have uncommitted changes; commit them so the package matches a commit' >&2; exit 2
fi
commit="$(git -C "$root" rev-parse --short HEAD)"
# MediaPipe 0.10.32's own library needs macOS 15.5; nothing else may need more.
max_floor=15.5
name="spacebodyflow-mac-$commit"
dist="$root/dist"
stage="$dist/$name"
rm -rf "$stage" "$dist/$name.zip"
mkdir -p "$stage/bin" "$stage/sensing"

echo "== app"
cargo build --release --quiet --manifest-path "$root/engine/Cargo.toml" -p sbf-app
cp "$root/engine/target/release/sbf-app" "$stage/bin/sbf-app"

echo "== camera helper and pose model"
swiftc -O -target arm64-apple-macos14.0 "$root/sensing/CameraCapture.swift" -o "$stage/sensing/camera-capture"
"$root/sensing/get_model.sh" >/dev/null
cp "$root/sensing/pose_landmarker_full.task" "$stage/sensing/"
for f in core.py main.py analyze.py run-mac.sh get_model.sh requirements.txt marks-example.json \
         README.md checkerboard-9x6-A3.pdf checkerboard-9x6-A3.svg; do
  cp "$root/sensing/$f" "$stage/sensing/"
done
# The taped area travels with the package; camera positions and lens models do not
# (calibrate again on the new Mac; the lens step is per physical camera).
if [[ -f "$root/sensing/marks.json" ]]; then cp "$root/sensing/marks.json" "$stage/sensing/"; fi

echo "== python 3.11 with the sensing packages"
pytmp="$(mktemp -d)"
uv python install 3.11 --install-dir "$pytmp" --no-bin >/dev/null
src="$(find "$pytmp" -maxdepth 1 -type d -name 'cpython-3.11*' | head -1)"
[[ -n "$src" && -x "$src/bin/python3.11" ]] || { echo 'uv did not install Python 3.11' >&2; exit 1; }
mv "$src" "$stage/python"
rm -rf "$pytmp"
rm -f "$stage/python/lib/python3.11/EXTERNALLY-MANAGED"
"$stage/python/bin/python3.11" -m pip install --quiet --disable-pip-version-check --no-warn-script-location \
  -r "$root/sensing/requirements.txt"
find "$stage" -name '__pycache__' -type d -prune -exec rm -rf {} +

cat > "$stage/spacebodyflow.command" <<'EOF'
#!/bin/bash
# Double-click to start spacebodyflow (opens in Terminal, which then holds the camera permission).
here="$(cd "$(dirname "$0")" && pwd)"
export SBF_ROOT="$here"
exec "$here/bin/sbf-app" "$@"
EOF
chmod +x "$stage/spacebodyflow.command" "$stage/sensing/run-mac.sh" "$stage/sensing/get_model.sh"

cat > "$stage/README.txt" <<EOF
spacebodyflow $commit (Apple Silicon, built $(date '+%Y-%m-%d %H:%M %Z'))

1. Copy this folder anywhere (for example ~/Applications/spacebodyflow).
2. In Terminal, once: xattr -dr com.apple.quarantine <this folder>
   (files copied by AirDrop or a download are blocked until then; nothing is signed).
3. Double-click spacebodyflow.command. Allow camera access for Terminal when macOS asks
   (System Settings > Privacy & Security > Camera).
4. Calibrate on this Mac: lens step per camera, then the 8 floor points. sensing/marks.json
   holds the taped area from the build Mac; edit it if the tape differs.
Settings, takes and exports go to the app's data folder on this Mac, not into this folder.

中文說明
1. 把這個資料夾放到任何位置（例如 ~/Applications/spacebodyflow）。
2. 在終端機執行一次：xattr -dr com.apple.quarantine <這個資料夾>
   （透過 AirDrop 或下載複製的檔案會被擋，執行後才能開；程式沒有簽章）。
3. 雙擊 spacebodyflow.command。macOS 詢問時允許終端機使用相機
   （系統設定 > 隱私權與安全性 > 相機）。
4. 在這台 Mac 重新校正：每台攝影機做鏡頭校正，再點 8 個地板點。sensing/marks.json
   是原本那台的膠帶範圍；膠帶不同就要修改。
設定、takes 與輸出存在這台 Mac 的 app 資料夾，不在這個資料夾裡。
EOF

echo "== check the package on its own"
env -i HOME="$HOME" PATH=/usr/bin:/bin "$stage/python/bin/python3.11" -c \
  "import sys; sys.path.insert(0,'$stage/sensing'); import cv2, mediapipe, numpy, main; print('python', sys.version.split()[0], 'cv2', cv2.__version__, 'mediapipe', mediapipe.__version__)"
shasum -a 256 "$stage/sensing/pose_landmarker_full.task" | grep -q 4eaa5eb7a98365221087693fcc286334cf0858e2eb6e15b506aa4a7ecdcec4ad

echo "== oldest macOS that can run every binary"
# The build Mac's own version leaks into binaries built without a target (the helper once
# needed macOS 27.2 and aborted on an older Mac); the floor is the newest minimum found.
# (otool reads universal files too; files that are not Mach-O print no minos line.)
floor="$(find "$stage" -type f \( -name '*.so' -o -name '*.dylib' -o -perm -u+x \) -print0 \
  | while IFS= read -r -d '' f; do otool -l "$f" 2>/dev/null | awk '/minos/{print $2}'; done \
  | sort -t. -k1,1n -k2,2n | tail -1)"
if [[ "$(printf '%s\n%s\n' "$floor" "$max_floor" | sort -t. -k1,1n -k2,2n | tail -1)" != "$max_floor" ]]; then
  echo "A packaged binary needs macOS $floor, newer than the allowed $max_floor" >&2; exit 1
fi
sed -i '' "s/^spacebodyflow $commit (Apple Silicon, /spacebodyflow $commit (Apple Silicon, macOS $floor or newer, /" "$stage/README.txt"
echo "macOS $floor or newer"

echo "== zip"
(cd "$dist" && ditto -c -k --keepParent "$name" "$name.zip")
du -sh "$stage" "$dist/$name.zip"
echo "Package: $dist/$name.zip"
