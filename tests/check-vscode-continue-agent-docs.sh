#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H=$(mktemp -d)
trap 'rm -rf "$H"' EXIT
CONTINUE_HOME="$H/custom-continue" HOME="$H" bash "$ROOT/adapters/vscode-continue/install.sh" >/dev/null
[[ -d "$H/custom-continue/agents" ]] || { echo 'FAIL: agents directory was not created' >&2; exit 1; }
for name in README.md INDEX.md; do
  [[ -f "$ROOT/agents/$name" ]] || { echo "FAIL: expected agent documentation missing: $name" >&2; exit 1; }
done
found_agent=0
for path in "$H/custom-continue/agents"/*.md; do
  [[ -L "$path" ]] || continue
  found_agent=1
done
[[ "$found_agent" -eq 1 ]] || { echo 'FAIL: no agent links were created' >&2; exit 1; }
for name in README.md INDEX.md; do
  [[ ! -e "$H/custom-continue/agents/$name" && ! -L "$H/custom-continue/agents/$name" ]] || { echo "FAIL: documentation linked as agent: $name" >&2; exit 1; }
done
echo 'PASS: Continue excludes README.md and INDEX.md from agents'
