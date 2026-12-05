#!/usr/bin/env bash
# Vendored agents: the adapters that link agents/*.md must skip agents/THIRD-PARTY.md
# (an attribution table, not an agent). Dry-runs each adapter with a throwaway HOME
# and fails if any dry-run output links THIRD-PARTY.md.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() { echo "FAIL: $*" >&2; exit 1; }

adapters="amazon-q cline roo-code zed hermes windsurf vscode-continue grok vscode"
checked=0
for a in $adapters; do
  H=$(mktemp -d)
  out=$(HOME="$H" bash "$ROOT/adapters/$a/install.sh" --dry-run 2>&1) || fail "$a --dry-run exited non-zero"
  rm -rf "$H"
  if printf '%s\n' "$out" | grep -qE 'agents/THIRD-PARTY\.md'; then
    fail "$a links agents/THIRD-PARTY.md"
  fi
  checked=$((checked + 1))
done
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md"
