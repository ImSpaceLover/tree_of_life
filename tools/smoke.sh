#!/usr/bin/env bash
# Play the game's smoke test without drawing anything (about a minute): lands, digs,
# flies, hooks, saves, dies and respawns through the real Godot front end.
#   tools/smoke.sh [test script]
# For pictures use tools/screenshots.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
GODOT="$(tools/godot.sh)"
SCRIPT="${1:-tests/smoke_test.gd}"
cargo build -p tree_of_life_gd
HOME_DIR="$(mktemp -d)"
trap 'rm -rf "$HOME_DIR"' EXIT
export XDG_DATA_HOME="$HOME_DIR"
"$GODOT" --path godot --headless --import >/dev/null 2>&1 || true
timeout 600 "$GODOT" --path godot --headless --script "res://$SCRIPT" 2>&1 | tee "$HOME_DIR/log"
# a script that does not parse, or stops half way, still exits 0
grep -q "SMOKE OK" "$HOME_DIR/log"
! grep -q "SCRIPT ERROR\|SMOKE FAILED\|\[panic " "$HOME_DIR/log"
