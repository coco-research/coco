#!/usr/bin/env bash
# Zed editor adapter — writes what Zed reads: the rules into ~/.config/zed/AGENTS.md
# and the skills as links in ~/.agents/skills/.
#
# Usage:
#   bash adapters/zed/install.sh
#   bash adapters/zed/install.sh --systems gsd
#   bash adapters/zed/install.sh --dry-run

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARGET_HOME="${ZED_HOME:-$HOME/.config/zed}"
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

echo "Coco · Zed adapter"
echo "Source: $REPO_ROOT"
echo "Target: $TARGET_HOME/AGENTS.md and ~/.agents/skills"

# Zed's agent can open files outside the project only under ~/.agents/skills, so the rules are
# pasted, not linked, and their skill paths point there. A line that names a file Coco does not
# ship is left out, as in adapters/codex/install.sh.
rules_block() {
  local rule line path from='~/.cursor/skills/' to='~/.agents/skills/' bare='`skills/'
  echo "<!-- coco:rules-start -->"
  echo "<!-- Written by adapters/zed/install.sh from rules/cursor-mdc/. Re-run the install to refresh. -->"
  for rule in "$REPO_ROOT"/rules/cursor-mdc/*.mdc; do
    echo
    # Only the first --- pair is front matter; rule bodies use --- too.
    awk '{ sub(/\r$/, "") }
      NR == 1 && /^---$/ { head = 1; next }
      head { if (/^---$/) head = 0; next }
      { print }' "$rule"
  done | while IFS= read -r line; do
    line=${line//"$bare"/\`$from}
    if [[ "$line" == *"$from"* ]]; then
      path=${line#*"$from"}
      path=${path%%[\`[:space:]]*}
      [[ "$path" == "["* || -e "$REPO_ROOT/skills/$path" ]] || continue
    fi
    printf '%s\n' "${line//"$from"/$to}"
  done | awk '
    # Hold an opening fence until its block has a line, so an emptied block goes whole.
    /^```/ { if (!fence) { fence = 1; held = $0; next } fence = 0; if (held != "") { held = ""; next } }
    held != "" { print held; held = "" }
    { print }'
  echo "<!-- coco:rules-end -->"
}

if [[ $DRY_RUN -eq 1 ]]; then
  echo "DRY: would write the Coco rules block to $TARGET_HOME/AGENTS.md"
else
  # Into a file first: a block cut short by an error must not reach the user's AGENTS.md.
  block=$(mktemp)
  trap 'rm -f "$block"' EXIT
  rules_block > "$block"
  mkdir -p "$TARGET_HOME"
  bash "$REPO_ROOT/scripts/write-rules-block.sh" "$TARGET_HOME/AGENTS.md" < "$block"
fi

# Skills, through the linker that keeps the user's own folders and links. Without --systems or
# --core-only it adds the default bundles itself.
link_args=()
[[ -z "${CORE_ONLY:-}" ]] || link_args+=(--core-only)
[[ ${#SYSTEMS[@]} -eq 0 ]] || link_args+=(--systems "$(IFS=,; echo "${SYSTEMS[*]}")")
[[ $DRY_RUN -eq 0 ]] || link_args+=(--dry-run)
bash "$REPO_ROOT/scripts/link-agents-skills.sh" ${link_args[@]+"${link_args[@]}"}

echo "Done."
