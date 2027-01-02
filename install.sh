#!/usr/bin/env bash
# Coco — single-entry installer
#
# Usage:
#   bash install.sh                            # auto-detect IDE, install core + all bundles
#   bash install.sh --adapter claude-code      # install for Claude Code
#   bash install.sh --adapter claude-code --workflow-only  # only the coco workflow pieces
#   bash install.sh --adapter cursor           # install for Cursor
#   bash install.sh --adapter grok             # install for Grok Build / Grok CLI
#   bash install.sh --adapter pi-desktop       # install for PI-Desktop
#   bash install.sh --adapter vscode           # install for VS Code / Copilot CLI
#   bash install.sh --adapter codex            # generate AGENTS.md (Codex)
#   bash install.sh --adapter generic          # generate AGENTS.md (any tool)
#   bash install.sh --agents-skills            # link skills into ~/.agents/skills/
#   bash install.sh --with-skill-tools         # also install coco-skill-tools binary (opt-in)
#   bash install.sh --core-only                # core only, no bundles
#   bash install.sh --packs gsd,si             # core + only these packs (skips picker)
#   bash install.sh --all                      # core + all packs including reverse-skill
#   bash install.sh --yes                      # default packs, no prompt
#   bash install.sh --uninstall --packs gsd    # print removal list and remove pack(s)
#   bash install.sh --adapter claude-code --systems gsd,brain  # only these bundles
#   bash install.sh --list                     # list available adapters
#   bash install.sh --dry-run                  # preview only
#   bash install.sh --json                     # pass --json through to the adapter
#
# Every bundle named in scripts/installable-bundles.sh is installed by default. That
# file is a reviewed allow-list, not a scan of systems/, so a new bundle needs a
# one-line, reviewed addition there before it joins the default set.
# --core-only opts out of all bundles and wins over --systems; --systems <list>
# replaces the default set.
#
# One bundle, reverse-skill, is security and reverse-engineering tooling vendored
# under systems/reverse-skill/. It is deliberately absent from the allow-list, so
# it is never part of a default install for any adapter, and is only installed
# when named explicitly, the same way any other non-default bundle would be:
#   bash install.sh --adapter claude-code --systems reverse-skill  # opt in to security tooling

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ADAPTER=""
AUTODETECTED=0
DRY_RUN=""
JSON_FLAG=""
SYSTEMS=""
PACKS=""
ALL_PACKS=""
YES_FLAG=""
UNINSTALL=""
CORE_ONLY=""
WORKFLOW=""
WORKFLOW_ONLY=""
AGENTS_SKILLS=""
WITH_SKILL_TOOLS=""

# Human status. --json keeps stdout for the adapter's JSONL only.
note() {
  if [[ -n "$JSON_FLAG" ]]; then
    printf '%s\n' "$*" >&2
  else
    printf '%s\n' "$*"
  fi
}

show_help() {
  bash "$REPO_ROOT/scripts/print-usage.sh" "${BASH_SOURCE[0]}"
}

list_adapters() {
  echo "Available adapters:"
  for d in "$REPO_ROOT/adapters"/*/; do
    name=$(basename "$d")
    desc=$(jq -r '.description // empty' "$d/manifest.json" 2>/dev/null || echo "")
    printf "  %-15s %s\n" "$name" "$desc"
  done
}

detect_adapter() {
  local agents_home="${AGENTS_HOME:-$HOME/.agents}"
  local agents_skills_dir="${AGENTS_SKILLS_DIR:-$agents_home/skills}"
  if [[ -n "${CLAUDECODE:-}" || -d "${CLAUDE_HOME:-$HOME/.claude}/skills" || -f "${CLAUDE_HOME:-$HOME/.claude}/.coco/manifest.jsonl" ]]; then
    echo "claude-code"
  elif [[ -d "$HOME/.pi/agent" || -d "$agents_home/subagents" || ( -d "$agents_home" && ! -f "$agents_skills_dir/.coco-agents-skills" ) ]]; then
    echo "pi-desktop"
  elif [[ -d "$HOME/.cursor" ]]; then
    echo "cursor"
  elif [[ -d "$HOME/.copilot" || -d "$HOME/Library/Application Support/Code/User" || -d "${XDG_CONFIG_HOME:-$HOME/.config}/Code/User" ]]; then
    echo "vscode"
  elif [[ -d "$HOME/.grok" ]]; then
    echo "grok"
  elif command -v codex &>/dev/null; then
    echo "codex"
  else
    echo "generic"
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --adapter) shift; ADAPTER=$1 ;;
    --systems) shift; SYSTEMS=$1 ;;
    --packs) shift; PACKS="${1:-}"; [[ -n "$PACKS" ]] || { echo "--packs requires a value" >&2; exit 1; } ;;
    --packs=*) PACKS="${1#--packs=}" ;;
    --all) ALL_PACKS=1 ;;
    --yes|-y) YES_FLAG=1 ;;
    --uninstall) UNINSTALL=1 ;;
    --core-only) CORE_ONLY=1 ;;
    --workflow) WORKFLOW=1 ;;
    --workflow-only) WORKFLOW_ONLY=1 ;;
    --agents-skills) AGENTS_SKILLS=1 ;;
    --with-skill-tools) WITH_SKILL_TOOLS=1 ;;
    --dry-run) DRY_RUN="--dry-run" ;;
    --json) JSON_FLAG="--json" ;;
    --list) list_adapters; exit 0 ;;
    --help|-h) show_help; exit 0 ;;
    *) echo "Unknown flag: $1" >&2; exit 1 ;;
  esac
  shift
done

resolve_pack_flags() {
  if [[ -n "$CORE_ONLY" ]]; then
    SYSTEMS=""
    return 0
  fi
  if [[ -n "$PACKS" ]]; then
    RESOLVED_PACKS="$(bash "$REPO_ROOT/scripts/installable-bundles.sh" --resolve-install "$PACKS")"
    if [[ "$RESOLVED_PACKS" == "--core-only" ]]; then
      CORE_ONLY=1
      SYSTEMS=""
    else
      SYSTEMS="$RESOLVED_PACKS"
    fi
  elif [[ -n "$ALL_PACKS" ]]; then
    SYSTEMS="$(bash "$REPO_ROOT/scripts/installable-bundles.sh" --all-bundles)"
  fi
}

run_agents_skills() {
  local as_args=()
  [[ -n "$DRY_RUN" ]] && as_args+=("$DRY_RUN")
  [[ -n "$JSON_FLAG" ]] && as_args+=("$JSON_FLAG")
  if [[ -n "$UNINSTALL" ]]; then
    as_args+=("--uninstall")
  else
    resolve_pack_flags
    if [[ -n "$CORE_ONLY" ]]; then
      as_args+=("--core-only")
    elif [[ -n "$SYSTEMS" ]]; then
      as_args+=("--systems" "$SYSTEMS")
    fi
  fi
  if [[ ${#as_args[@]} -gt 0 ]]; then
    bash "$REPO_ROOT/scripts/link-agents-skills.sh" "${as_args[@]}"
  else
    bash "$REPO_ROOT/scripts/link-agents-skills.sh"
  fi
}

print_install_footer() {
  if [[ -z "$DRY_RUN" ]]; then
    local ver
    ver="$(python3 -c "import json;print(json.load(open('$REPO_ROOT/package.json'))['version'])" 2>/dev/null || echo "?")"
    note ""
    note "Coco v$ver installed. Check for updates anytime:"
    note "  bash \"$REPO_ROOT/scripts/check-update.sh\"      # git clones"
    note "  node \"$REPO_ROOT/bin/coco.js\" version                 # CLI wrapper"
    note "Suggest skills from repeated local workflows: node \"$REPO_ROOT/bin/coco.js\" suggest-skills"
  fi
}

if [[ -n "$UNINSTALL" && -n "$AGENTS_SKILLS" && -z "$ADAPTER" && -z "$WORKFLOW" && -z "$WORKFLOW_ONLY" ]]; then
  run_agents_skills
  exit 0
fi

if [[ -n "$AGENTS_SKILLS" && -z "$ADAPTER" && -z "$WORKFLOW" && -z "$WORKFLOW_ONLY" ]]; then
  resolve_pack_flags
  run_agents_skills
  if [[ -z "$DRY_RUN" ]]; then
    target_skills_dir="${AGENTS_SKILLS_DIR:-${AGENTS_HOME:-$HOME/.agents}/skills}"
    note "Shared skills linked in $target_skills_dir (links-only mode; no adapter settings modified)."
  fi
  exit 0
fi

if [[ -z "$ADAPTER" ]]; then
  ADAPTER=$(detect_adapter)
  AUTODETECTED=1
  note "Auto-detected adapter: $ADAPTER"
  note "(override with --adapter <name>)"
fi

ADAPTER_DIR="$REPO_ROOT/adapters/$ADAPTER"
if [[ ! -d "$ADAPTER_DIR" ]]; then
  echo "Unknown adapter: $ADAPTER" >&2
  list_adapters
  exit 1
fi

# The workflow wiring only exists in the claude-code adapter; the others have no hook
# lines and no coco-gate link to make, so the flag is refused rather than dropped.
if [[ -n "$WORKFLOW" && "$ADAPTER" != "claude-code" ]]; then
  echo "--workflow is only available with --adapter claude-code" >&2
  exit 1
fi
if [[ -n "$WORKFLOW_ONLY" && "$ADAPTER" != "claude-code" ]]; then
  echo "--workflow-only is only available with --adapter claude-code" >&2
  exit 1
fi
if [[ -n "$WORKFLOW_ONLY" && ( -n "$CORE_ONLY" || -n "$SYSTEMS" || -n "$PACKS" || -n "$ALL_PACKS" ) ]]; then
  echo "--workflow-only cannot be combined with --systems, --packs, --all or --core-only" >&2
  exit 1
fi

if [[ -n "$UNINSTALL" ]]; then
  UARGS=(--uninstall)
  [[ -n "$DRY_RUN" ]] && UARGS+=("$DRY_RUN")
  [[ -n "$JSON_FLAG" ]] && UARGS+=("$JSON_FLAG")
  [[ -n "$WORKFLOW_ONLY" ]] && UARGS+=(--workflow-only)
  [[ -n "$PACKS" ]] && UARGS+=(--packs "$(bash "$REPO_ROOT/scripts/installable-bundles.sh" --resolve-uninstall "$PACKS")")
  rc=0
  bash "$ADAPTER_DIR/install.sh" "${UARGS[@]}" || rc=$?
  if [[ -n "$AGENTS_SKILLS" && -z "$WORKFLOW_ONLY" ]]; then
    as_rc=0
    run_agents_skills || as_rc=$?
    [[ "$rc" -eq 0 ]] && rc=$as_rc
  fi
  skill_tools_manifest="${COCO_SKILL_TOOLS_MANIFEST:-$HOME/.coco/skill-tools-manifest.json}"
  if [[ -z "$WORKFLOW_ONLY" && "${COCO_SKIP_SKILL_TOOLS:-0}" != "1" ]] \
    && [[ -n "$WITH_SKILL_TOOLS" || -f "$skill_tools_manifest" ]]; then
    st_uargs=(--uninstall)
    [[ -n "$DRY_RUN" ]] && st_uargs+=("$DRY_RUN")
    [[ -n "$JSON_FLAG" ]] && st_uargs+=("$JSON_FLAG")
    st_rc=0
    bash "$REPO_ROOT/scripts/install-skill-tools.sh" "${st_uargs[@]}" || st_rc=$?
    [[ "$rc" -eq 0 ]] && rc=$st_rc
  fi
  exit "$rc"
fi

if [[ -z "$WORKFLOW_ONLY" ]]; then
  if [[ -n "$PACKS" || -n "$ALL_PACKS" ]]; then
    resolve_pack_flags
  elif [[ -z "$CORE_ONLY" && -z "$SYSTEMS" && -z "$YES_FLAG" && -z "$JSON_FLAG" && -t 0 && -t 1 ]]; then
    PICKER_LINE="$(bash "$REPO_ROOT/scripts/installable-bundles.sh" --picker-line)"  # set -e stops here, before read
    printf '%s' "$PICKER_LINE"
    IFS= read -r PICKER_REPLY || { echo "" >&2; echo "Cancelled." >&2; exit 1; }
    case "${PICKER_REPLY%$'\r'}" in
      ""|[yY]|[yY][eE][sS]) ;;
      *) echo "Cancelled." >&2; exit 1 ;;
    esac
  fi
fi

# The default bundle set is offered only to adapters that advertise support for the flag.
# An adapter that declares no bundles installs the core only, which is what --core-only
# would ask for anyway; handing it a flag it does not accept would turn a plain install
# into an error.
adapter_supports_systems() {
  local manifest="$ADAPTER_DIR/manifest.json"
  [[ -f "$manifest" ]] || return 1
  local list=""
  if command -v python3 >/dev/null 2>&1; then
    list=$(python3 -c 'import json,sys; print(",".join(json.load(open(sys.argv[1])).get("supports_systems") or []))' "$manifest" 2>/dev/null) || list=""
  elif command -v jq >/dev/null 2>&1; then
    list=$(jq -r '(.supports_systems // []) | join(",")' "$manifest" 2>/dev/null) || list=""
  fi
  [[ -n "$list" ]]
}

ARGS=()
[[ -n "$DRY_RUN" ]] && ARGS+=("$DRY_RUN")
[[ -n "$JSON_FLAG" ]] && ARGS+=("$JSON_FLAG")
[[ -n "$WORKFLOW" ]] && ARGS+=("--workflow")
[[ -n "$WORKFLOW_ONLY" ]] && ARGS+=("--workflow-only")

if [[ -z "$WORKFLOW_ONLY" ]]; then
  if [[ -n "$CORE_ONLY" ]]; then
    # Explicit opt-out: no bundles, and never an error, even alongside --systems.
    adapter_supports_systems && ARGS+=("--core-only")
  elif [[ -n "$SYSTEMS" ]]; then
    ARGS+=("--systems" "$SYSTEMS")
  else
    # No --systems: install every bundle that ships skills or agents, so a plain run
    # delivers the advertised totals instead of a silent subset.
    DEFAULT_SYSTEMS="$(bash "$REPO_ROOT/scripts/installable-bundles.sh" 2>/dev/null || true)"
    if [[ -n "$DEFAULT_SYSTEMS" ]] && adapter_supports_systems; then
      ARGS+=("--systems" "$DEFAULT_SYSTEMS")
    fi
  fi
fi

# The adapter's refusal message can only explain the generic fallback if it knows the
# tool was auto-detected; a user who passed --adapter chose deliberately (issue #238).
if [[ "$AUTODETECTED" -eq 1 ]]; then
  export COCO_AUTODETECTED=1
fi

if [[ ${#ARGS[@]} -gt 0 ]]; then
  bash "$ADAPTER_DIR/install.sh" "${ARGS[@]}"
else
  bash "$ADAPTER_DIR/install.sh"
fi

if [[ -n "$AGENTS_SKILLS" && -z "$WORKFLOW_ONLY" ]]; then
  resolve_pack_flags
  run_agents_skills
fi

if [[ -n "$WITH_SKILL_TOOLS" && -z "$WORKFLOW_ONLY" && "${COCO_SKIP_SKILL_TOOLS:-0}" != "1" ]]; then
  if [[ -n "$DRY_RUN" ]]; then
    st_args=(--dry-run)
  else
    st_args=(--soft-fail)
  fi
  [[ -n "$JSON_FLAG" ]] && st_args+=("$JSON_FLAG")
  bash "$REPO_ROOT/scripts/install-skill-tools.sh" "${st_args[@]}"
fi

# Report installed version + how to stay current (no network call here).
print_install_footer
