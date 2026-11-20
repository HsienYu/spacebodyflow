#!/bin/bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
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
cd "$here"
cargo build --release --quiet --manifest-path "$here/Cargo.toml" -p sbf-app
if [[ -n "$cam_a" ]]; then app_args+=(--cam-a "$cam_a" --cam-b "$cam_b"); fi
export SBF_ROOT="$root"
"$here/target/release/sbf-app" ${app_args[@]+"${app_args[@]}"}
