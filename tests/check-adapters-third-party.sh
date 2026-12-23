#!/usr/bin/env bash
# Vendored agents: the adapters that link agents/*.md must skip agents/THIRD-PARTY.md
# (an attribution table, not an agent). Dry-runs EVERY adapter against a throwaway COPY of
# the repo that holds a decoy THIRD-PARTY.md in agents/ and in each bundle's agents/, and
# fails if one reports installing it or leaves a decoy changed. Adapters run with the copy's
# root as install root and working directory, so the real checkout is not where they read or
# write. A write into the copy (other than a decoy) or an absolute path is not detected.
#
# Each adapter is classified once, in kind_of, by how it reports agent installs:
#   link  - "Linked: <dst> -> <src>/agents/x.md" or "DRY: ln -s[f] <src>/agents/x.md <dst>"
#   gen   - "DRY: agent  coco-<name>" (pi-desktop writes generated agent files, no links)
#   none  - installs no agent files by design (compiles one file, or has no subagent target);
#           it must print no such line at all
# A new adapter directory must be added to kind_of, so it cannot pass unchecked.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() { echo "FAIL: $*" >&2; exit 1; }

kind_of() {
  case $1 in
    amazon-q|claude-code|cline|github-copilot-cli|grok|hermes|roo-code|vscode|vscode-continue|windsurf|zed) echo link ;;
    pi-desktop) echo gen ;;
    aider|codex|cursor|generic) echo none ;;
    *) fail "adapter $1 is not classified in tests/check-adapters-third-party.sh (add it to kind_of)" ;;
  esac
}

LINK_RE='^(Linked: .*/agents/[^ ]+\.md|DRY: ln -sf? ([^ ]*/)?agents/[^ ]+\.md )'
GEN_RE='^DRY: agent  '
# A reported action naming THIRD-PARTY as a whole token: also its stem (pi-desktop's
# coco-THIRD-PARTY) and a renamed copy (.agent.md). Any verb counts except the ones that
# install nothing, so "DRY: skipping agents/THIRD-PARTY.md" is fine and a new verb is not.
THIRD_RE='^(Linked|DRY): .*[^A-Za-z0-9]THIRD-PARTY([^A-Za-z0-9_-]|$)'
NOOP_RE='^DRY: (skip|keep|unchanged|rm |remove )'
DECOY='# Third-party attribution'

H=""; M=""
cleanup() { rm -rf "$H" "$M"; return 0; }
trap cleanup EXIT

# The names of a bundle's .md files that are not also in agents/, joined by "|". The decoy is in both.
agents_of() {
  local f names=""
  for f in "$M/systems/$1/agents"/*.md; do
    [[ -e "$f" && ! -e "$M/agents/${f##*/}" ]] && names+="|$(basename "$f" .md)"
  done
  echo "${names#|}"
}

# The copy, under its physical path so that logical and physical lookups agree.
M=$(mktemp -d); M=$(cd "$M" && pwd -P)
for e in "$ROOT"/* "$ROOT"/.[!.]*; do
  [[ -e "$e" && "$(basename "$e")" != .git ]] && cp -R "$e" "$M/"
done
bundles=(); decoys=()
for d in "$M/agents" "$M"/systems/*/agents; do
  [[ -d "$d" ]] || continue
  [[ "$d" == "$M/agents" ]] || bundles+=("$(basename "$(dirname "$d")")")
  rm -f "$d/THIRD-PARTY.md"; printf '%s\n' "$DECOY" > "$d/THIRD-PARTY.md"
  decoys+=("$d/THIRD-PARTY.md")
done
[[ ${#bundles[@]} -gt 0 ]] || fail "no systems/<bundle>/agents found; the bundle check would be vacuous"
for b in "${bundles[@]}"; do
  [[ -n "$(agents_of "$b")" ]] || fail "bundle $b ships no agent of its own; the bundle check would be vacuous for it"
done
bundle_list=$(IFS=,; echo "${bundles[*]}")

# Dry-run adapter $1 with extra args; sets $out. Fails clearly if the adapter rejects
# --dry-run, ignores it and writes into HOME, installs the decoy or changes a decoy.
dry_run() {
  local a=$1 d rc=0; shift
  H=$(mktemp -d)
  out=$(cd "$M" && HOME="$H" bash "$M/adapters/$a/install.sh" --dry-run "$@" 2>&1) || rc=$?
  if [[ $rc -ne 0 ]]; then
    fail "$a did not accept '--dry-run${*:+ $*}' (exit $rc); every adapter must support --dry-run. Output: $(head -n 3 <<<"$out" | tr '\n' ' ')"
  fi
  [[ -z "$(ls -A "$H")" ]] || fail "$a --dry-run${*:+ $*} wrote into HOME; --dry-run must write nothing"
  rm -rf "$H"; H=""
  # No -q: with pipefail an early exit would turn a match into a failed pipeline.
  if grep -E "$THIRD_RE" <<<"$out" | grep -vE "$NOOP_RE" >/dev/null; then fail "$a${*:+ $*} links or generates agents/THIRD-PARTY.md"; fi
  for d in "${decoys[@]}"; do
    [[ -f "$d" && ! -L "$d" && "$(cat "$d")" == "$DECOY" ]] || fail "$a --dry-run${*:+ $*} changed the decoy $d"
  done
}

checked=0; deep=0
for dir in "$ROOT"/adapters/*/; do
  a=$(basename "$dir")
  kind=$(kind_of "$a")
  dry_run "$a"
  case $kind in
    link) grep -qE "$LINK_RE" <<<"$out" || fail "$a printed no agent link line (Linked: or DRY: ln); the check would be vacuous for it" ;;
    gen)  grep -qE "$GEN_RE" <<<"$out" || fail "$a printed no 'DRY: agent' line; the check would be vacuous for it" ;;
    none) ! grep -qE "$LINK_RE|$GEN_RE" <<<"$out" || fail "$a is classified none but prints agent link/gen lines; reclassify it in kind_of" ;;
  esac
  checked=$((checked + 1))
  [[ $kind == none ]] && continue
  # Opt-in bundles: --systems must reach each bundle's agents/ (which holds the decoy). Any
  # agent of the bundle will do, and a link may name it from the copy's root.
  dry_run "$a" --systems "$bundle_list"
  for b in "${bundles[@]}"; do
    if [[ $kind == link ]]; then hit=$(grep -E "$LINK_RE" <<<"$out" | grep -F -e "$M/systems/$b/agents/" -e " systems/$b/agents/" -e " ./systems/$b/agents/" || true)
    else hit=$(grep -E "${GEN_RE}coco-($(agents_of "$b"))( |\$)" <<<"$out" || true); fi
    [[ -n "$hit" ]] || fail "$a --systems $bundle_list never reached systems/$b/agents; the bundle check would be vacuous for it"
  done
  deep=$((deep + 1))
done
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md; bundles ($bundle_list) checked on $deep adapters"
