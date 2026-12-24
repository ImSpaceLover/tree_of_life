#!/usr/bin/env bash
# Run the game's smoke test on a virtual screen and save screenshots.
# Linux only; renders in software when there is no GPU (slow).
#   tools/screenshots.sh [output dir] [test script] [arguments for the script...]
# RES=480x270 makes the pictures smaller and the run faster. The test script defaults to the full smoke test; tests/quick_shot.gd only lands and
# takes one picture (quick looks while changing shaders).
set -euo pipefail
cd "$(dirname "$0")/.."
GODOT="$(tools/godot.sh)"
OUT="$(realpath -m "${1:-screenshots}")"
SCRIPT="${2:-tests/smoke_test.gd}"
ARGS=("${@:3}")
cargo build -p tree_of_life_gd
HOME_DIR="$(mktemp -d)"
trap 'rm -rf "$HOME_DIR"' EXIT
export XDG_DATA_HOME="$HOME_DIR"
# import assets once, then play the smoke test with screenshots
xvfb-run -a -s "-screen 0 1280x720x24" "$GODOT" --path godot --headless --import >/dev/null 2>&1 || true
xvfb-run -a -s "-screen 0 1280x720x24" timeout 900 "$GODOT" --path godot --rendering-driver opengl3 \
	--resolution "${RES:-1280x720}" --script "res://$SCRIPT" -- --shots "${ARGS[@]}" 2>&1 | grep -v "^\s*$" | tail -60 || FAILED=1
mkdir -p "$OUT"
find "$HOME_DIR" -name "*.png" -exec cp {} "$OUT/" \;
ls -1 "$OUT"
exit "${FAILED:-0}" # the pictures of a failed test are the ones to look at
