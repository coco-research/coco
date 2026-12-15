#!/usr/bin/env bash
# Vendored agents: the adapters that link agents/*.md must skip agents/THIRD-PARTY.md
# (an attribution table, not an agent). Dry-runs EVERY adapter against a throwaway COPY of
# the repo that holds a decoy THIRD-PARTY.md in agents/ and in every bundle's agents/, and
# fails if one reports linking or generating it. The copy means an adapter can never touch
# the real checkout, and evidence that does not point into the copy is not accepted.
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

LINK_RE='^(Linked: .*/agents/[^ ]+\.md|DRY: ln -sf? [^ ]*/agents/[^ ]+\.md )'
GEN_RE='^DRY: agent  '
# Exact attribution file name; also its stem (pi-desktop) and a renamed copy (<name>.agent.md).
THIRD_RE='^(Linked|DRY): .*[ /-]THIRD-PARTY(\.agent)?(\.md)?( |$)'

H=""; M=""
cleanup() { rm -rf "$H" "$M"; return 0; }
trap cleanup EXIT

# The copy, under its physical path so that logical and physical lookups agree.
M=$(cd "$(mktemp -d)" && pwd -P)
for e in "$ROOT"/* "$ROOT"/.[!.]*; do
  [[ -e "$e" && "$(basename "$e")" != .git ]] && cp -R "$e" "$M/"
done
bundles=()
for d in "$M"/systems/*/agents; do [[ -d "$d" ]] && bundles+=("$(basename "$(dirname "$d")")"); done
[[ ${#bundles[@]} -gt 0 ]] || fail "no systems/<bundle>/agents found; the bundle check would be vacuous"
for d in "$M/agents" "$M"/systems/*/agents; do
  [[ -d "$d" ]] || continue
  rm -f "$d/THIRD-PARTY.md"; printf '# Third-party attribution\n' > "$d/THIRD-PARTY.md"
done
bundle_list=$(IFS=,; echo "${bundles[*]}")

# Dry-run adapter $1 with extra args; sets $out. Fails clearly if the adapter rejects
# --dry-run or ignores it and writes into HOME. Nothing runs against the real checkout.
dry_run() {
  local a=$1; shift
  local rc=0
  H=$(mktemp -d)
  out=$(HOME="$H" bash "$M/adapters/$a/install.sh" --dry-run "$@" 2>&1) || rc=$?
  if [[ $rc -ne 0 ]]; then
    fail "$a did not accept '--dry-run${*:+ $*}' (exit $rc); every adapter must support --dry-run. Output: $(head -n 3 <<<"$out" | tr '\n' ' ')"
  fi
  [[ -z "$(find "$H" -mindepth 1 -print -quit)" ]] || fail "$a --dry-run${*:+ $*} wrote into HOME; --dry-run must write nothing"
  rm -rf "$H"; H=""
  if grep -qE "$THIRD_RE" <<<"$out"; then fail "$a${*:+ $*} links or generates agents/THIRD-PARTY.md"; fi
}

# The first real agent of each bundle: evidence that --systems reached the bundle's copy.
first_agent() { local f; for f in "$M/systems/$1/agents"/*.md; do [[ "$(basename "$f")" == THIRD-PARTY.md ]] || { basename "$f" .md; return; }; done; }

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
  # Opt-in bundles: --systems must reach each bundle's agents/ (which holds the decoy).
  dry_run "$a" --systems "$bundle_list"
  for b in "${bundles[@]}"; do
    n=$(first_agent "$b")
    if [[ $kind == link ]]; then pat="$M/systems/$b/agents/$n.md"; else pat=" coco-$n "; fi
    grep -qF -- "$pat" <<<"$out" || fail "$a --systems $bundle_list never reached $b's agents (no '$pat' in its output); the bundle check would be vacuous for it"
  done
  deep=$((deep + 1))
done
echo "PASS: $checked adapters dry-run without linking THIRD-PARTY.md; bundles ($bundle_list) checked on $deep adapters"
