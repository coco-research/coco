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

adapters="amazon-q cline roo-code zed hermes windsurf vscode-continue grok vscode"
checked=0
linked_total=0
for a in $adapters; do
  H=$(mktemp -d)
  out=$(HOME="$H" bash "$ROOT/adapters/$a/install.sh" --dry-run 2>&1) || fail "$a --dry-run exited non-zero"
  rm -rf "$H"; H=""
  # Match only the "Linked: <dst> -> <src>" lines that link_dir prints, not free-form messages.
  if grep -qE '^Linked: .*THIRD-PARTY\.md' <<<"$out"; then
    fail "$a links agents/THIRD-PARTY.md"
  fi
  if grep -q '^Linked: ' <<<"$out"; then linked_total=$((linked_total + 1)); fi
  checked=$((checked + 1))
done
# Guard against a vacuous pass: at least one adapter must report a real link.
[[ $linked_total -gt 0 ]] || fail "no adapter reported any links; check is vacuous"
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md"
