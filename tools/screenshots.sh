#!/usr/bin/env bash
# Run the game's smoke test on a virtual screen and save screenshots.
# Linux only; renders in software when there is no GPU (slow).
#   tools/screenshots.sh [output dir] [test script]
# The test script defaults to the full smoke test; tests/quick_shot.gd only lands and
# takes one picture (quick looks while changing shaders).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(grep -oP 'GODOT_VERSION: "\K[^"]+' .github/workflows/windows-build.yml)"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/tree_of_life/godot-$VERSION"
GODOT="$CACHE/Godot_v${VERSION}-stable_linux.x86_64"
OUT="$(realpath -m "${1:-screenshots}")"
SCRIPT="${2:-tests/smoke_test.gd}"
if [ ! -x "$GODOT" ]; then
	mkdir -p "$CACHE"
	curl -sSL -o "$CACHE/godot.zip" "https://github.com/godotengine/godot/releases/download/${VERSION}-stable/Godot_v${VERSION}-stable_linux.x86_64.zip"
	unzip -o -q "$CACHE/godot.zip" -d "$CACHE"
	rm "$CACHE/godot.zip"
fi
cargo build -p tree_of_life_gd
HOME_DIR="$(mktemp -d)"
export XDG_DATA_HOME="$HOME_DIR"
# import assets once, then play the smoke test with screenshots
xvfb-run -a -s "-screen 0 1280x720x24" "$GODOT" --path godot --headless --import >/dev/null 2>&1 || true
xvfb-run -a -s "-screen 0 1280x720x24" timeout 900 "$GODOT" --path godot --rendering-driver opengl3 \
	--resolution 1280x720 --script "res://$SCRIPT" -- --shots 2>&1 | grep -v "^\s*$" | tail -60
mkdir -p "$OUT"
find "$HOME_DIR" -name "*.png" -exec cp {} "$OUT/" \;
ls -1 "$OUT"
