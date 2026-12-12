#!/usr/bin/env bash
# coco-bootstrap.sh — one-shot installer
#
# Usage:
#   bash <(curl -fsSL https://raw.githubusercontent.com/coco-research/coco/main/bin/coco-bootstrap.sh)
#   bash <(curl -fsSL ...) -- --adapter cursor --systems gsd
#   bash <(curl -fsSL ...) -- --dry-run
#   COCO_DIR=~/tools/coco bash <(curl -fsSL ...)
#
# Flags (passed through to install.sh after --, or set via env):
#   --adapter <name>    claude-code | cursor | grok | vscode | antigravity | codex |
#                       generic | aider | amazon-q | cline | github-copilot-cli | hermes |
#                       pi-desktop | roo-code | vscode-continue | windsurf | zed
#   --systems <list>    e.g. gsd,brain,team
#   --dry-run           preview only, no writes
#   --yes               skip the commit-verification prompt (for CI/scripted installs)
#
# Security:
#   This script does NOT execute anything from the network directly. It uses
#   `git clone` to fetch the full repository (TLS-verified), then pauses so
#   you can inspect the commit hash before proceeding.
#   To skip the pause in CI, set COCO_BOOTSTRAP_YES=1 or pass --yes. Only the exact
#   value 1 (or --yes) skips it; anything else, including 0, keeps the prompt.
set -euo pipefail

REPO_URL="https://github.com/coco-research/coco.git"
# Keep in sync with package.json version. Clone the last tagged release, not floating main.
PINNED_TAG="v2.8.0" # x-release-please-version
INSTALL_DIR="${COCO_DIR:-$HOME/.coco}"
YES="${COCO_BOOTSTRAP_YES:-}"
PASS_THROUGH=()

# Parse our own flags; collect the rest for install.sh
while [[ $# -gt 0 ]]; do
  case "$1" in
    --yes|-y) YES=1 ;;
    --dry-run|--adapter|--systems)
      PASS_THROUGH+=("$1")
      [[ "$1" != "--dry-run" ]] && { shift; PASS_THROUGH+=("$1"); }
      ;;
    --) shift; PASS_THROUGH+=("$@"); break ;;
    *) PASS_THROUGH+=("$1") ;;
  esac
  shift
done

detect_adapter() {
  if [[ -n "${CLAUDECODE:-}" || -d "$HOME/.claude/skills" ]]; then
    echo "claude-code"
  elif [[ -d "$HOME/.cursor" ]]; then
    echo "cursor"
  elif [[ -d "$HOME/.grok" ]]; then
    echo "grok"
  elif command -v codex >/dev/null 2>&1; then
    echo "codex"
  else
    echo "generic"
  fi
}

# Inject --adapter if not already in pass-through args
if ! printf '%s\0' "${PASS_THROUGH[@]+"${PASS_THROUGH[@]}"}" | grep -qz -- '--adapter'; then
  PASS_THROUGH=("--adapter" "$(detect_adapter)" "${PASS_THROUGH[@]+"${PASS_THROUGH[@]}"}")
fi

echo "Coco bootstrap"
echo "Install directory: $INSTALL_DIR"
echo "Adapter: $(printf '%s\n' "${PASS_THROUGH[@]+"${PASS_THROUGH[@]}"}" | grep -A1 '\-\-adapter' | tail -1 || echo auto)"

if ! command -v git >/dev/null 2>&1; then
  echo "Error: git is required but not installed." >&2
  exit 1
fi

# ── Clone or update ──────────────────────────────────────────────────────────
if [ -d "$INSTALL_DIR/.git" ]; then
  # Detached HEAD is the tagged install. A branch checkout (typical prior bootstrap
  # of main) must not be force-moved onto an older pin.
  if git -C "$INSTALL_DIR" symbolic-ref -q HEAD >/dev/null; then
    echo "Coco already exists at $INSTALL_DIR. Pulling latest..."
    git -C "$INSTALL_DIR" pull --ff-only
  else
    echo "Coco already exists at $INSTALL_DIR (detached). Updating to $PINNED_TAG..."
    git -C "$INSTALL_DIR" fetch --tags --force --depth 1 origin "refs/tags/${PINNED_TAG}:refs/tags/${PINNED_TAG}"
    git -C "$INSTALL_DIR" checkout --force "$PINNED_TAG"
  fi
else
  # bin/coco.js caches its update check in ~/.coco/.update-check.json, so a bare ~/.coco
  # may hold only that regenerable file. Drop it so the clone can land; anything else
  # in the directory is user data and is still refused below.
  if [ -d "$INSTALL_DIR" ] && [ -f "$INSTALL_DIR/.update-check.json" ] && [ "$(ls -A "$INSTALL_DIR")" = ".update-check.json" ]; then
    rm -f "$INSTALL_DIR/.update-check.json"
  fi
  if [ -e "$INSTALL_DIR" ] && ! { [ -d "$INSTALL_DIR" ] && [ -z "$(ls -A "$INSTALL_DIR")" ]; }; then
    echo "Error: $INSTALL_DIR exists but is not a Coco clone." >&2
    echo "Remove it manually or set COCO_DIR to a different path." >&2
    exit 1
  fi
  echo "Cloning Coco $PINNED_TAG..."
  git clone --quiet --branch "$PINNED_TAG" --depth 1 "$REPO_URL" "$INSTALL_DIR"
fi

# ── Commit verification gate ─────────────────────────────────────────────────
COMMIT_HASH="$(git -C "$INSTALL_DIR" rev-parse HEAD)"
COMMIT_DATE="$(git -C "$INSTALL_DIR" log -1 --format='%ci' HEAD)"
COMMIT_MSG="$(git -C "$INSTALL_DIR" log -1 --format='%s' HEAD)"

echo ""
echo "┌─ Verify before you run ──────────────────────────────────────────────┐"
echo "│  Commit : $COMMIT_HASH"
echo "│  Date   : $COMMIT_DATE"
echo "│  Message: $COMMIT_MSG"
echo "│"
echo "│  Confirm this matches the $PINNED_TAG release on GitHub:"
echo "│  https://github.com/coco-research/coco/releases/tag/$PINNED_TAG"
echo "└──────────────────────────────────────────────────────────────────────┘"
echo ""

if [[ "$YES" != "1" ]]; then
  read -r -p "Proceed with installation? [y/N] " REPLY
  case "$REPLY" in
    [yY][eE][sS]|[yY]) ;;
    *)
      echo "Aborted. The clone is at $INSTALL_DIR — inspect it, then run:"
      echo "  bash \"$INSTALL_DIR/install.sh\" ${PASS_THROUGH[*]+"${PASS_THROUGH[*]}"}"
      exit 0
      ;;
  esac
fi

# ── Install ──────────────────────────────────────────────────────────────────
if [ ! -f "$INSTALL_DIR/install.sh" ]; then
  echo "Error: install.sh not found in cloned repo." >&2
  exit 1
fi

bash "$INSTALL_DIR/install.sh" "${PASS_THROUGH[@]+"${PASS_THROUGH[@]}"}"

echo ""
echo "Coco installed successfully at $INSTALL_DIR"
echo "Commit: $COMMIT_HASH"
