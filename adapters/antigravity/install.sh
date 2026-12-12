#!/usr/bin/env bash
# Google Antigravity adapter — wires Coco artifacts into ~/.gemini/config/
#
# Usage:
#   bash adapters/antigravity/install.sh
#   bash adapters/antigravity/install.sh --systems gsd,brain
#   bash adapters/antigravity/install.sh --dry-run

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck disable=SC1091
source "$REPO_ROOT/scripts/lib/frontmatter.sh"
TARGET_HOME="${ANTIGRAVITY_HOME:-$HOME/.gemini/config}"
DRY_RUN=0
SYSTEMS=()
CORE_ONLY=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --systems)
      [[ $# -ge 2 && -n "$2" && "$2" != --* ]] || { echo "--systems requires a comma-separated list" >&2; exit 1; }
      shift; IFS=',' read -ra SYSTEMS <<< "$1" ;;
    --core-only) CORE_ONLY=1 ;;
    --help|-h) bash "$REPO_ROOT/scripts/print-usage.sh" "${BASH_SOURCE[0]}"; exit 0 ;;
    *) echo "Unknown flag: $1" >&2; exit 1 ;;
  esac
  shift
done

# Bundles install by default. Naming a subset with --systems still wins; --core-only
# is the opt-out.
if [[ $CORE_ONLY -eq 1 ]]; then
  SYSTEMS=()
elif [[ ${#SYSTEMS[@]} -eq 0 ]]; then
  while IFS= read -r bundle; do
    [[ -n "$bundle" ]] && SYSTEMS+=("$bundle")
  done < <(bash "$REPO_ROOT/scripts/installable-bundles.sh" --one-per-line || true)
  if [[ ${#SYSTEMS[@]} -eq 0 ]]; then
    echo "WARNING: scripts/installable-bundles.sh listed no bundles; installing core only." >&2
  fi
fi

run() {
  if [[ $DRY_RUN -eq 1 ]]; then
    echo "DRY: $*"
  else
    "$@"
  fi
}

# Destinations linked during this run, so two sources with the same name are
# reported instead of one silently replacing the other.
declare -A LINKED=()

link_dir() {
  local src=$1 dst=$2
  # Safety: refuse to remove anything outside TARGET_HOME
  case "$dst" in
    "$TARGET_HOME"/*) ;;
    *) echo "REFUSE: $dst is outside $TARGET_HOME — skipping"; return ;;
  esac
  [[ -e "$dst" && ! -L "$dst" ]] && { echo "Skip (exists, not symlink): $dst"; return; }
  if [[ -n "${LINKED[$dst]:-}" && "${LINKED[$dst]}" != "$src" ]]; then
    echo "WARNING: $dst already links to ${LINKED[$dst]}; not replacing it with $src" >&2
    return
  fi
  if [[ -L "$dst" ]]; then
    # Replace only links into this clone (a re-run). A link to somewhere else is the user's.
    case "$(readlink "$dst")" in
      "$REPO_ROOT"/*) run rm "$dst" ;;
      *) echo "Skip (symlink to elsewhere): $dst"; return ;;
    esac
  fi
  LINKED[$dst]=$src
  run mkdir -p "$(dirname "$dst")"
  run ln -sf "$src" "$dst"
  if [[ $DRY_RUN -eq 1 ]]; then
    echo "Would link: $dst -> $src"
  else
    echo "Linked: $dst -> $src"
  fi
}

echo "Coco · Antigravity adapter"
echo "Source: $REPO_ROOT"
echo "Target: $TARGET_HOME"

# Skills
for skill in "$REPO_ROOT/skills"/*/; do
  [[ -d "$skill" ]] || continue
  name=$(basename "$skill")
  link_dir "$skill" "$TARGET_HOME/skills/$name"
done

# Agents
for agent in "$REPO_ROOT/agents"/*.md; do
  [[ -f "$agent" ]] || continue
  name=$(basename "$agent")
  # README.md, INDEX.md and PROMPT-DEFENSE.md sit beside the agents but are not agents.
  case "$name" in README.md|INDEX.md|PROMPT-DEFENSE.md) continue ;; esac
  link_dir "$agent" "$TARGET_HOME/agents/$name"
done

# Systems bundles
for sys in "${SYSTEMS[@]:-}"; do
  [[ -n "$sys" ]] || continue
  sys_dir="$REPO_ROOT/systems/$sys"
  [[ -d "$sys_dir" ]] || { echo "Unknown system: $sys" >&2; continue; }
  if [[ -d "$sys_dir/skills" ]]; then
    for s in "$sys_dir/skills"/*/; do
      [[ -d "$s" ]] || continue
      name=$(basename "$s")
      link_dir "$s" "$TARGET_HOME/skills/$name"
    done
  fi
  # Team front doors: systems/<bundle>/<team>/SKILL.md. Some bundles keep one front
  # door per team rather than under skills/ — the 13 Super Intelligence teams do — and
  # this walked only skills/, so every one of them was missing from the install. The
  # directory is a short slug (ai, gtm); the frontmatter name is the canonical id
  # (ai-super-intelligence) that the generated index and the role roster use.
  for t in "$sys_dir"/*/; do
    [[ -f "$t/SKILL.md" ]] || continue
    name=$(frontmatter_name "$t/SKILL.md")
    [[ -n "$name" ]] || name=$(basename "$t")
    link_dir "$t" "$TARGET_HOME/skills/$name"
  done
  if [[ -d "$sys_dir/agents" ]]; then
    for a in "$sys_dir/agents"/*.md; do
      [[ -f "$a" ]] || continue
      name=$(basename "$a")
      case "$name" in README.md|INDEX.md|PROMPT-DEFENSE.md) continue ;; esac
      link_dir "$a" "$TARGET_HOME/agents/$name"
    done
  fi
done

echo "Done."
