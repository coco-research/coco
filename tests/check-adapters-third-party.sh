#!/usr/bin/env bash
# Vendored agents: the adapters that link agents/*.md must skip agents/THIRD-PARTY.md
# (an attribution table, not an agent). Dry-runs each adapter with a throwaway HOME
# and fails if any dry-run reports linking THIRD-PARTY.md.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() { echo "FAIL: $*" >&2; exit 1; }

H=""
cleanup() { [[ -n "$H" ]] && rm -rf "$H"; return 0; }
trap cleanup EXIT

# Every adapter directory is checked, so a new adapter is covered without editing this script.
checked=0
agent_linkers=0
for dir in "$ROOT"/adapters/*/; do
  a=$(basename "$dir")
  H=$(mktemp -d)
  out=$(HOME="$H" bash "$ROOT/adapters/$a/install.sh" --dry-run 2>&1) || fail "$a --dry-run exited non-zero"
  rm -rf "$H"; H=""
  # Match only the "Linked: <dst> -> <src>" lines that link_dir prints, not free-form messages.
  if grep -qE '^Linked: .*THIRD-PARTY\.md' <<<"$out"; then
    fail "$a links agents/THIRD-PARTY.md"
  fi
  if grep -qE '^Linked: .*/agents/' <<<"$out"; then agent_linkers=$((agent_linkers + 1)); fi
  checked=$((checked + 1))
done
# Guard against a vacuous pass: at least one adapter must really link an agent file.
[[ $agent_linkers -gt 0 ]] || fail "no adapter linked any agents/*.md; check is vacuous"
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md"
