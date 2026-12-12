#!/usr/bin/env bash
# Issue #458. Embedded rule bodies must not add top-level `##` headings to AGENTS.md:
# each top-level section (## Commands, ## Rules, ...) appears exactly once, so an
# outline reader or script that counts `##` sections gets the right answer.
# Run from anywhere: bash tests/check-codex-agents-md-sections.sh
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/proj" "$tmp/home"
if ! (cd "$tmp/proj" && env -u CLAUDE_HOME -u CURSOR_HOME -u COCO_HOME -u XDG_CONFIG_HOME \
    HOME="$tmp/home" bash "$ROOT/adapters/codex/install.sh" --core-only >"$tmp/log" 2>&1); then
  echo "FAIL: codex install exited non-zero" >&2
  cat "$tmp/log" >&2
  exit 1
fi

dups=$(grep '^## ' "$tmp/proj/AGENTS.md" | sort | uniq -c | awk '$1 > 1 { $1 = $1; print }' || true)
if [[ -n "$dups" ]]; then
  echo "FAIL: duplicate top-level AGENTS.md sections (count, heading):" >&2
  printf '%s\n' "$dups" >&2
  exit 1
fi

# The demoted headings must still be there, so the check cannot pass by dropping rule text.
if ! grep -q '^#### Commit Message Format$' "$tmp/proj/AGENTS.md"; then
  echo "FAIL: expected rule heading '#### Commit Message Format' is missing from AGENTS.md" >&2
  exit 1
fi

echo "ok: each top-level AGENTS.md section appears once"
