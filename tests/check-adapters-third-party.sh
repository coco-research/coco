#!/usr/bin/env bash
# Vendored agents: the adapters that link agents/*.md must skip agents/THIRD-PARTY.md
# (an attribution table, not an agent). Dry-runs EVERY adapter with a throwaway HOME and
# fails if one reports linking or generating THIRD-PARTY.md.
#
# Each adapter is classified by how it reports agent installs, and must show positive
# evidence in its own output (a global count could be satisfied by one adapter alone):
#   link  - "Linked: <dst> -> <src>/agents/x.md" or "DRY: ln -s[f] <src>/agents/x.md <dst>"
#   gen   - "DRY: agent  <name>" (pi-desktop writes generated agent files, no links)
#   none  - installs no agent files by design (compiles one file, or has no subagent target);
#           only the negative check applies
# A new adapter directory must be added to one of the lists, so it cannot pass unchecked.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() { echo "FAIL: $*" >&2; exit 1; }

LINK_ADAPTERS=" amazon-q claude-code cline github-copilot-cli grok hermes roo-code vscode vscode-continue windsurf zed "
GEN_ADAPTERS=" pi-desktop "
NONE_ADAPTERS=" aider codex cursor generic "

LINK_RE='^(Linked: .*/agents/[^ ]+\.md|DRY: ln -sf? [^ ]*/agents/[^ ]+\.md )'
GEN_RE='^DRY: agent  '
# Exact attribution file name; also its stem (pi-desktop) and a renamed copy (<name>.agent.md).
THIRD_RE='^(Linked|DRY): .*[ /-]THIRD-PARTY(\.agent)?(\.md)?( |$)'

H=""
cleanup() { [[ -n "$H" ]] && rm -rf "$H"; return 0; }
trap cleanup EXIT

# Dry-run adapter $1 from install root $2 with extra args; sets $out. Fails clearly if the
# adapter rejects --dry-run or ignores it and writes into HOME.
dry_run() {
  local a=$1 root=$2; shift 2
  local rc=0
  H=$(mktemp -d)
  out=$(HOME="$H" bash "$root/adapters/$a/install.sh" --dry-run "$@" 2>&1) || rc=$?
  if [[ $rc -ne 0 ]]; then
    fail "$a did not accept '--dry-run${*:+ $*}' (exit $rc); every adapter must support --dry-run. Output: $(head -n 3 <<<"$out" | tr '\n' ' ')"
  fi
  [[ -z "$(find "$H" -mindepth 1 -print -quit)" ]] || fail "$a --dry-run${*:+ $*} wrote into HOME; --dry-run must write nothing"
  rm -rf "$H"; H=""
}

check_negative() {
  if grep -qE "$THIRD_RE" <<<"$out"; then fail "$1 links or generates agents/THIRD-PARTY.md"; fi
}

checked=0
for dir in "$ROOT"/adapters/*/; do
  a=$(basename "$dir")
  dry_run "$a" "$ROOT"
  check_negative "$a"
  case "$LINK_ADAPTERS$GEN_ADAPTERS$NONE_ADAPTERS" in
    *" $a "*) ;;
    *) fail "adapter $a is not classified in tests/check-adapters-third-party.sh (add it to LINK_, GEN_ or NONE_ADAPTERS)" ;;
  esac
  if [[ "$LINK_ADAPTERS" == *" $a "* ]]; then
    grep -qE "$LINK_RE" <<<"$out" || fail "$a printed no agent link line (Linked: or DRY: ln); the check would be vacuous for it"
  elif [[ "$GEN_ADAPTERS" == *" $a "* ]]; then
    grep -qE "$GEN_RE" <<<"$out" || fail "$a printed no 'DRY: agent' line; the check would be vacuous for it"
  fi
  checked=$((checked + 1))
done
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md"
