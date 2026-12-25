#!/usr/bin/env bash
# Puts a release build into dist/, ready to publish. Usage: package.sh <target>
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

target=${1:?usage: package.sh <target>}
suffix=
[[ $target != *windows* ]] || suffix=.exe

binary=target/$target/release/murmur$suffix
[[ -f $binary ]] || { echo "error: $binary does not exist; build it first" >&2; exit 1; }

name=murmur-$target
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
mkdir -p dist "$staging/$name"
cp "$binary" "$staging/$name/"
# The licences of the fonts inside the program must travel with it.
cp crates/murmur-desktop/assets/OFL.txt "$staging/$name/OFL-badge.txt"
cp crates/murmur-window/assets/AdwaitaSans-LICENSE.txt "$staging/$name/OFL-window.txt"
cp LICENSE "$staging/$name/"
python=$(command -v python3 || command -v python)
"$python" scripts/third-party.py "$target" "$staging/$name/THIRD-PARTY.txt"

if [[ $target == *windows* ]]; then
  output=$PWD/dist/$name.zip
  rm -f "$output"
  (cd "$staging" && 7z a -bso0 "$output" "$name")
else
  tar -C "$staging" -czf "dist/$name.tar.gz" "$name"
fi
