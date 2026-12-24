#!/usr/bin/env bash
# Print the path of the Godot build the project is pinned to (Linux x86_64),
# downloading it first if needed.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(grep -oP 'GODOT_VERSION: "\K[^"]+' .github/workflows/windows-build.yml)"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/tree_of_life/godot-$VERSION"
GODOT="$CACHE/Godot_v${VERSION}-stable_linux.x86_64"
if [ ! -x "$GODOT" ]; then
	mkdir -p "$CACHE"
	curl -sSfL -o "$CACHE/godot.zip" "https://github.com/godotengine/godot/releases/download/${VERSION}-stable/Godot_v${VERSION}-stable_linux.x86_64.zip"
	unzip -o -q "$CACHE/godot.zip" -d "$CACHE"
	rm "$CACHE/godot.zip"
fi
echo "$GODOT"
