#!/usr/bin/env bash
# VS Code (via Continue) adapter — wires Coco artifacts into ~/.continue/
#
# Usage:
#   bash adapters/vscode-continue/install.sh
#   bash adapters/vscode-continue/install.sh --systems gsd,brain
#   bash adapters/vscode-continue/install.sh --dry-run

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARGET_HOME="${CONTINUE_HOME:-$HOME/.continue}"
DRY_RUN=0
SYSTEMS=()
CORE_ONLY=0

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

# Bundles install by default. This adapter predates that contract and installed the
# core set alone unless --systems was passed, so a plain run delivered 74 of its 188
# skills. Naming a subset still wins; --core-only is the opt-out.
if [[ $CORE_ONLY -eq 1 ]]; then
  SYSTEMS=()
elif [[ ${#SYSTEMS[@]} -eq 0 ]]; then
  while IFS= read -r bundle; do
    [[ -n "$bundle" ]] && SYSTEMS+=("$bundle")
  done < <(bash "$REPO_ROOT/scripts/installable-bundles.sh" --one-per-line 2>/dev/null || true)
  if [[ ${#SYSTEMS[@]} -eq 0 ]]; then
    echo "WARNING: scripts/installable-bundles.sh listed no bundles; installing core only." >&2
  fi
fi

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

echo "Coco · VS Code (Continue) adapter"
echo "Source: $REPO_ROOT"
echo "Target: $TARGET_HOME"

# Skills → Continue custom slash commands directory
for skill in "$REPO_ROOT/skills"/*/; do
  name=$(basename "$skill")
  link_dir "$skill" "$TARGET_HOME/skills/$name"
done

# Agents
for agent in "$REPO_ROOT/agents"/*.md; do
  [[ -f "$agent" ]] || continue
  name=$(basename "$agent")
  case "$name" in
    THIRD-PARTY.md|README.md|INDEX.md)
      # Older installs linked these docs as agents. Remove only those stale symlinks into this repo.
      stale="$TARGET_HOME/agents/$name"
      if [[ -L "$stale" && "$(readlink "$stale")" == "$REPO_ROOT/agents/"* ]]; then
        run rm "$stale"
        echo "Removed stale doc link: $stale"
      fi
      continue ;;
  esac
  link_dir "$agent" "$TARGET_HOME/agents/$name"
done

# Rules as context providers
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

# Systems bundles
for sys in "${SYSTEMS[@]:-}"; do
  [[ -n "$sys" ]] || continue
  sys_dir="$REPO_ROOT/systems/$sys"
  [[ -d "$sys_dir" ]] || { echo "Unknown system: $sys" >&2; continue; }
  if [[ -d "$sys_dir/skills" ]]; then
    for s in "$sys_dir/skills"/*/; do
      name=$(basename "$s")
      link_dir "$s" "$TARGET_HOME/skills/$name"
    done
  fi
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
