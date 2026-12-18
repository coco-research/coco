#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H=$(mktemp -d)
trap 'rm -rf "$H"' EXIT
CONTINUE_HOME="$H/.continue" HOME="$H" bash "$ROOT/adapters/vscode-continue/install.sh" >/dev/null
for name in README.md INDEX.md; do
  [[ ! -L "$H/.continue/agents/$name" ]] || { echo "FAIL: documentation linked as agent: $name" >&2; exit 1; }
done
echo 'PASS: Continue excludes README.md and INDEX.md from agents'
