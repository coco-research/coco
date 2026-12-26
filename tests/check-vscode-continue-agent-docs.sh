#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SANDBOX=$(mktemp -d)
trap 'rm -rf "$SANDBOX"' EXIT
EXCLUDED=(README.md INDEX.md THIRD-PARTY.md)
AGENTS_DIR="$SANDBOX/custom-continue/agents"

for name in "${EXCLUDED[@]}"; do
  [[ -f "$ROOT/agents/$name" ]] || { echo "FAIL: expected agent documentation missing: $name" >&2; exit 1; }
done

# Simulate a previous install that linked the documentation as agents.
mkdir -p "$AGENTS_DIR"
for name in "${EXCLUDED[@]}"; do
  ln -s "$ROOT/agents/$name" "$AGENTS_DIR/$name"
done

CONTINUE_HOME="$SANDBOX/custom-continue" HOME="$SANDBOX" bash "$ROOT/adapters/vscode-continue/install.sh" --core-only >/dev/null
[[ -d "$AGENTS_DIR" ]] || { echo 'FAIL: agents directory was not created' >&2; exit 1; }

# Every agent in the source directory that is not documentation must be linked, and nothing else.
expected=0
expected_names=()
for agent in "$ROOT/agents"/*.md; do
  [[ -f "$agent" ]] || continue
  name=$(basename "$agent")
  is_excluded=0
  for ex in "${EXCLUDED[@]}"; do
    if [[ "$name" == "$ex" ]]; then is_excluded=1; break; fi
  done
  if [[ $is_excluded -eq 0 ]]; then
    expected=$((expected + 1))
    expected_names+=("$name")
    link="$AGENTS_DIR/$name"
    [[ -L "$link" ]] || { echo "FAIL: agent not linked: $name" >&2; exit 1; }
    [[ -f "$link" ]] || { echo "FAIL: agent link does not resolve: $name" >&2; exit 1; }
    [[ "$(readlink "$link")" == "$agent" ]] || { echo "FAIL: $name links to $(readlink "$link"), expected $agent" >&2; exit 1; }
  fi
done

[[ "$expected" -gt 0 ]] || { echo 'FAIL: no agents found in source directory' >&2; exit 1; }

# Every entry in the agents directory must be a symlink to an expected agent.
linked=0
while IFS= read -r path; do
  name=$(basename "$path")
  [[ -L "$path" ]] || { echo "FAIL: non-symlink entry in agents directory: $name" >&2; exit 1; }
  known=0
  for n in "${expected_names[@]}"; do
    if [[ "$n" == "$name" ]]; then known=1; break; fi
  done
  [[ $known -eq 1 ]] || { echo "FAIL: unexpected entry in agents directory: $name" >&2; exit 1; }
  linked=$((linked + 1))
done < <(find "$AGENTS_DIR" -mindepth 1 -maxdepth 1)
[[ "$linked" -eq "$expected" ]] || { echo "FAIL: expected $expected agent links, found $linked" >&2; exit 1; }

for name in "${EXCLUDED[@]}"; do
  [[ ! -e "$AGENTS_DIR/$name" && ! -L "$AGENTS_DIR/$name" ]] || { echo "FAIL: documentation linked as agent: $name" >&2; exit 1; }
done
echo "PASS: Continue links $linked agents and excludes ${EXCLUDED[*]}"
