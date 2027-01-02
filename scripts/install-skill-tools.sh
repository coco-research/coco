#!/usr/bin/env bash
# Install or remove the coco-skill-tools helper binary with SHA-256 verification.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${COCO_BIN_DIR:-$HOME/.local/bin}"
DEST="$BIN_DIR/coco-skill-tools"
BASE_URL="${COCO_SKILL_TOOLS_BASE_URL:-https://github.com/coco-research/coco/releases/download}"
FIXTURE_DIR="${COCO_SKILL_TOOLS_FIXTURE_DIR:-}"
DRY_RUN=0; SOFT_FAIL=0; UNINSTALL=0; JSON_FLAG=0; ALLOW_CARGO=0
STAGE_DIR=""; TMP_DEST=""

cleanup() {
  if [ -n "${TMP_DEST:-}" ] && [ -e "$TMP_DEST" ]; then rm -f "$TMP_DEST"; fi
  if [ -n "${STAGE_DIR:-}" ] && [ -d "$STAGE_DIR" ]; then rm -rf "$STAGE_DIR"; fi
}
trap cleanup EXIT HUP INT TERM

note() {
  if [ "$JSON_FLAG" -eq 1 ]; then printf '%s\n' "$*" >&2; else printf '%s\n' "$*"; fi
}
fail_closed() { printf 'coco-skill-tools install refused: %s\n' "$*" >&2; exit 1; }
warn_skip() {
  printf 'coco-skill-tools was not installed: %s. Skills that require it will report it missing instead of running.\n' "$*" >&2
  if [ "$SOFT_FAIL" -eq 1 ]; then exit 0; fi
  exit 1
}
sha256_of() {
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'
  else return 1; fi
}
fetch() {
  curl --proto '=https' --proto-redir '=https' --connect-timeout 10 --max-time 60 -fsSL -o "$1" "$2" 2>/dev/null
}

while [ $# -gt 0 ]; do
  case "$1" in
    --from-dir) [ $# -ge 2 ] || fail_closed "--from-dir requires a value"; shift; FIXTURE_DIR="$1" ;;
    --from-dir=*) FIXTURE_DIR="${1#--from-dir=}" ;;
    --dry-run) DRY_RUN=1 ;;
    --soft-fail) SOFT_FAIL=1 ;;
    --uninstall) UNINSTALL=1 ;;
    --allow-cargo-fallback) ALLOW_CARGO=1 ;;
    --json) JSON_FLAG=1 ;;
    --help|-h) note "Usage: bash scripts/install-skill-tools.sh [--from-dir DIR] [--dry-run] [--soft-fail] [--allow-cargo-fallback] [--uninstall] [--json]"; exit 0 ;;
    *) fail_closed "unknown flag: $1" ;;
  esac
  shift
done

if [ "$UNINSTALL" -eq 1 ]; then
  if [ -f "$DEST" ] || [ -L "$DEST" ]; then
    if [ "$DRY_RUN" -eq 1 ]; then note "Would remove $DEST"; else rm -f "$DEST"; note "Removed $DEST"; fi
  elif [ -e "$DEST" ]; then
    fail_closed "$DEST exists and is not a regular file or symlink"
  fi
  exit 0
fi

read_version() {
  local ver
  ver="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$REPO_ROOT/package.json" | head -n 1)"
  [[ "$ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] && printf '%s\n' "$ver"
}

install_staged() {
  local src="$1"
  mkdir -p "$BIN_DIR"
  TMP_DEST="$(mktemp "$BIN_DIR/.coco-skill-tools.XXXXXX")"
  cp "$src" "$TMP_DEST"
  chmod 0755 "$TMP_DEST"
  "$TMP_DEST" --version >/dev/null 2>&1 || fail_closed "staged binary failed --version smoke check"
  mv -f "$TMP_DEST" "$DEST"
  TMP_DEST=""
  "$DEST" --version >/dev/null 2>&1 || fail_closed "installed binary failed --version smoke check"
  note "Installed coco-skill-tools to $DEST"
}

try_cargo_or_warn() {
  if [ "$ALLOW_CARGO" -eq 1 ] && [ "${COCO_SKILL_TOOLS_NO_CARGO:-0}" != "1" ] \
    && [ -f "$REPO_ROOT/crates/coco-skill-tools/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
    if (cd "$REPO_ROOT" && cargo build --release --locked --offline -p coco-skill-tools) >&2; then
      [ -s "$REPO_ROOT/target/release/coco-skill-tools" ] || fail_closed "cargo output binary is empty"
      install_staged "$REPO_ROOT/target/release/coco-skill-tools"
      exit 0
    fi
  fi
  warn_skip "$1"
}

OS_NAME="${COCO_OS:-$(uname -s)}"
ARCH_NAME="${COCO_ARCH:-$(uname -m)}"
case "$OS_NAME/$ARCH_NAME" in
  Darwin/arm64|Darwin/aarch64) TARGET="aarch64-apple-darwin" ;;
  Darwin/x86_64)               TARGET="x86_64-apple-darwin" ;;
  Linux/x86_64|Linux/amd64)    TARGET="x86_64-unknown-linux-gnu" ;;
  Linux/arm64|Linux/aarch64)   TARGET="aarch64-unknown-linux-gnu" ;;
  *) warn_skip "unsupported platform $OS_NAME/$ARCH_NAME" ;;
esac
ASSET="coco-skill-tools-$TARGET"
SUMS_NAME="coco-skill-tools-SHA256SUMS"

if [ -z "$FIXTURE_DIR" ]; then
  BASE_URL="${BASE_URL%/}"
  [[ "$BASE_URL" =~ ^https://[^[:space:]/]+ ]] || fail_closed "refusing non-HTTPS URL: $BASE_URL"
  VER="$(read_version)" || fail_closed "invalid version in package.json"
  if [ "$DRY_RUN" -eq 1 ]; then note "Would download $BASE_URL/v$VER/$ASSET to $DEST"; exit 0; fi
  command -v curl >/dev/null 2>&1 || try_cargo_or_warn "curl is not installed"
else
  if [ "$DRY_RUN" -eq 1 ]; then note "Would install $FIXTURE_DIR/$ASSET to $DEST"; exit 0; fi
  [ -s "$FIXTURE_DIR/$ASSET" ] && [ -s "$FIXTURE_DIR/$SUMS_NAME" ] \
    || fail_closed "missing or empty fixture files in $FIXTURE_DIR"
fi

STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/coco-skill-tools.XXXXXX")"
STAGED_BIN="$STAGE_DIR/$ASSET"
STAGED_SUMS="$STAGE_DIR/$SUMS_NAME"
if [ -z "$FIXTURE_DIR" ]; then
  fetch "$STAGED_BIN" "$BASE_URL/v$VER/$ASSET" || try_cargo_or_warn "download failed for $BASE_URL/v$VER/$ASSET"
  fetch "$STAGED_SUMS" "$BASE_URL/v$VER/$SUMS_NAME" || try_cargo_or_warn "download failed for $BASE_URL/v$VER/$SUMS_NAME"
  [ -s "$STAGED_BIN" ] && [ -s "$STAGED_SUMS" ] || fail_closed "downloaded release asset is empty"
else
  cp "$FIXTURE_DIR/$ASSET" "$STAGED_BIN"
  cp "$FIXTURE_DIR/$SUMS_NAME" "$STAGED_SUMS"
fi

EXPECTED="$(awk -v name="$ASSET" '
  substr($0, 65) == "  " name && substr($0, 1, 64) ~ /^[0-9a-fA-F]+$/ { n++; v = tolower(substr($0, 1, 64)) }
  END { if (n == 1) print v }' "$STAGED_SUMS")"
[ -n "$EXPECTED" ] || fail_closed "missing or invalid SHA-256 entry for $ASSET"
ACTUAL="$(sha256_of "$STAGED_BIN")" || fail_closed "no SHA-256 tool (shasum or sha256sum) found"
ACTUAL="$(printf '%s' "$ACTUAL" | tr 'A-F' 'a-f')"
[ "$ACTUAL" = "$EXPECTED" ] || fail_closed "SHA-256 checksum mismatch for $ASSET"
install_staged "$STAGED_BIN"
