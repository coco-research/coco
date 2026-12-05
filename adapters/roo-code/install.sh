#!/usr/bin/env bash
# Roo Code (VS Code extension) adapter — wires Coco artifacts into ~/.roo-code/
#
# Usage:
#   bash adapters/roo-code/install.sh
#   bash adapters/roo-code/install.sh --systems gsd
#   bash adapters/roo-code/install.sh --dry-run

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARGET_HOME="${ROO_CODE_HOME:-$HOME/.roo-code}"
DRY_RUN=0
SYSTEMS=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --systems) shift; IFS=',' read -ra SYSTEMS <<< "$1" ;;
    --core-only) CORE_ONLY=1 ;;
    --help|-h) bash "$REPO_ROOT/scripts/print-usage.sh" "${BASH_SOURCE[0]}"; exit 0 ;;
    *) echo "Unknown flag: $1" >&2; exit 1 ;;
  esac
  shift
done
# --core-only wins over --systems, as in every other adapter.
[[ -z "${CORE_ONLY:-}" ]] || SYSTEMS=()

run() { [[ $DRY_RUN -eq 1 ]] && echo "DRY: $*" || "$@"; }

link_dir() {
  local src=$1 dst=$2
  case "$dst" in
    "$TARGET_HOME"/*) ;;
    *) echo "REFUSE: $dst is outside $TARGET_HOME — skipping"; return ;;
  esac
  [[ -e "$dst" && ! -L "$dst" ]] && { echo "Skip (exists, not symlink): $dst"; return; }
  [[ -L "$dst" ]] && run rm "$dst"
  run mkdir -p "$(dirname "$dst")"
  run ln -sf "$src" "$dst"
  echo "Linked: $dst -> $src"
}

echo "Coco · Roo Code adapter"
echo "Source: $REPO_ROOT"
echo "Target: $TARGET_HOME"

# Rules
if [[ -d "$REPO_ROOT/rules" ]]; then
  run mkdir -p "$TARGET_HOME/rules"
  for rule in "$REPO_ROOT/rules"/*.md; do
    [[ -f "$rule" ]] || continue
    name=$(basename "$rule")
    if [[ $DRY_RUN -eq 1 ]]; then
      echo "DRY: cp $rule $TARGET_HOME/rules/$name"
    else
      cp "$rule" "$TARGET_HOME/rules/$name"
      echo "Copied: $TARGET_HOME/rules/$name"
    fi
  done
fi

# Agents
for agent in "$REPO_ROOT/agents"/*.md; do
  [[ -f "$agent" ]] || continue
  name=$(basename "$agent")
  [[ "$name" == "THIRD-PARTY.md" ]] && continue
  link_dir "$agent" "$TARGET_HOME/agents/$name"
done

# Systems bundles
# Only bundles that ship agents/ can be wired by this adapter; it has no skills
# support, so brain (skills only) and team (no installable artifacts) are not advertised.
for sys in "${SYSTEMS[@]:-}"; do
  [[ -n "$sys" ]] || continue
  sys_dir="$REPO_ROOT/systems/$sys"
  [[ -d "$sys_dir" ]] || { echo "Unknown system: $sys" >&2; continue; }
  if [[ -d "$sys_dir/agents" ]]; then
    for a in "$sys_dir/agents"/*.md; do
      [[ -f "$a" ]] || continue
      name=$(basename "$a")
      [[ "$name" == "THIRD-PARTY.md" ]] && continue
      link_dir "$a" "$TARGET_HOME/agents/$name"
    done
  fi
done

echo "Done."
