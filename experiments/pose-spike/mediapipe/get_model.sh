#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
url='https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_full/float16/latest/pose_landmarker_full.task'
expected='4eaa5eb7a98365221087693fcc286334cf0858e2eb6e15b506aa4a7ecdcec4ad'
target="$here/pose_landmarker_full.task"
if [[ ! -f "$target" ]]; then curl -fL --retry 3 "$url" -o "$target"; fi
actual="$(shasum -a 256 "$target" | cut -d' ' -f1)"
if [[ "$actual" != "$expected" ]]; then printf 'Model SHA-256 mismatch: %s\n' "$actual" >&2; exit 1; fi
printf 'Model verified: %s\n' "$target"
