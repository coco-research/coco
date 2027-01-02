#!/usr/bin/env bash
# Install or remove the coco-skill-tools helper binary with SHA-256 verification
# and an ownership manifest at ${COCO_SKILL_TOOLS_MANIFEST:-$HOME/.coco/skill-tools-manifest.json}.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${COCO_BIN_DIR:-$HOME/.local/bin}"
BIN_DIR="${BIN_DIR%/}"
DEST="${BIN_DIR}/coco-skill-tools"
MANIFEST="${COCO_SKILL_TOOLS_MANIFEST:-$HOME/.coco/skill-tools-manifest.json}"
BASE_URL="${COCO_SKILL_TOOLS_BASE_URL:-https://github.com/coco-research/coco/releases/download}"
FIXTURE_DIR="${COCO_SKILL_TOOLS_FIXTURE_DIR:-}"

DRY_RUN=0
SOFT_FAIL=0
UNINSTALL=0
JSON_FLAG=0
ALLOW_CARGO=0
STAGE_DIR=""
TMP_DEST=""
TMP_MANIFEST=""

cleanup() {
  if [ -n "${TMP_DEST:-}" ] && [ -e "$TMP_DEST" ]; then
    rm -f "$TMP_DEST"
  fi
  if [ -n "${TMP_MANIFEST:-}" ] && [ -e "$TMP_MANIFEST" ]; then
    rm -f "$TMP_MANIFEST"
  fi
  if [ -n "${STAGE_DIR:-}" ] && [ -d "$STAGE_DIR" ]; then
    rm -rf "$STAGE_DIR"
  fi
}
trap cleanup EXIT HUP INT TERM

note() {
  if [ "$JSON_FLAG" -eq 1 ]; then
    printf '%s\n' "$*" >&2
  else
    printf '%s\n' "$*"
  fi
}

fail_closed() {
  printf 'coco-skill-tools install refused: %s\n' "$*" >&2
  exit 1
}

warn_skip() {
  printf 'coco-skill-tools was not installed: %s. Skills that require it will report it missing instead of running.\n' "$*" >&2
  if [ "$SOFT_FAIL" -eq 1 ]; then
    exit 0
  fi
  exit 1
}

require_python3() {
  if ! command -v python3 >/dev/null 2>&1; then
    fail_closed "python3 is required for the skill-tools manifest"
  fi
}

sha256_of() {
  local raw
  if command -v shasum >/dev/null 2>&1; then
    raw="$(shasum -a 256 "$1" | awk '{print $1}')"
  elif command -v sha256sum >/dev/null 2>&1; then
    raw="$(sha256sum "$1" | awk '{print $1}')"
  else
    return 1
  fi
  printf '%s' "$raw" | tr 'A-F' 'a-f'
}

fetch() {
  curl --proto '=https' --proto-redir '=https' --connect-timeout 10 --max-time 60 -fsSL -o "$1" "$2" 2>/dev/null
}

read_manifest_status() {
  python3 - "$MANIFEST" "$DEST" <<'PY'
import json
import os
import re
import stat
import sys

man_path, dest_path = sys.argv[1], sys.argv[2]

try:
    st = os.lstat(man_path)
except FileNotFoundError:
    print("missing")
    raise SystemExit(0)
except OSError:
    print("invalid")
    raise SystemExit(0)

if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
    print("invalid")
    raise SystemExit(0)

try:
    with open(man_path, encoding="utf-8") as fh:
        data = json.load(fh)
except (OSError, ValueError):
    print("invalid")
    raise SystemExit(0)

if not isinstance(data, dict):
    print("invalid")
    raise SystemExit(0)

rec_path = data.get("path")
rec_sha = data.get("sha256")
if not isinstance(rec_path, str) or not isinstance(rec_sha, str):
    print("invalid")
    raise SystemExit(0)

if not re.fullmatch(r"[0-9a-f]{64}", rec_sha):
    print("invalid")
    raise SystemExit(0)

if rec_path != dest_path:
    print("mismatch_path")
    raise SystemExit(0)

print(f"ok:{rec_sha}")
PY
}

write_manifest() {
  local dest_path="$1"
  local sha_hex="$2"
  local manifest_dir
  manifest_dir="$(dirname "$MANIFEST")"

  require_python3
  if [ -L "$MANIFEST" ]; then
    fail_closed "manifest at $MANIFEST is a symlink"
  fi
  if [ -e "$MANIFEST" ] && [ ! -f "$MANIFEST" ]; then
    fail_closed "manifest at $MANIFEST is not a regular file"
  fi

  mkdir -p "$manifest_dir"
  TMP_MANIFEST="$(mktemp "$manifest_dir/.skill-tools-manifest.XXXXXX")"
  python3 - "$TMP_MANIFEST" "$dest_path" "$sha_hex" <<'PY'
import json
import sys

tmp_path, dest_path, sha_hex = sys.argv[1], sys.argv[2], sys.argv[3]
payload = json.dumps({"path": dest_path, "sha256": sha_hex}, separators=(",", ":"))
with open(tmp_path, "w", encoding="utf-8") as fh:
    fh.write(payload + "\n")
PY
  chmod 0600 "$TMP_MANIFEST"
  mv -f "$TMP_MANIFEST" "$MANIFEST"
  TMP_MANIFEST=""
}

verify_manifest_matches_dest() {
  local action="$1"
  local status recorded_sha current_sha

  require_python3
  status="$(read_manifest_status)"
  case "$status" in
    missing|mismatch_path)
      fail_closed "will not $action unowned file at $DEST (not recorded in $MANIFEST)"
      ;;
    invalid)
      fail_closed "will not $action $DEST (manifest at $MANIFEST is unreadable or invalid)"
      ;;
    ok:*)
      recorded_sha="${status#ok:}"
      current_sha="$(sha256_of "$DEST")" || fail_closed "no SHA-256 tool (shasum or sha256sum) found"
      if [ "$current_sha" != "$recorded_sha" ]; then
        fail_closed "will not $action modified file at $DEST (SHA-256 differs from manifest)"
      fi
      ;;
    *)
      fail_closed "will not $action $DEST (unexpected manifest check status)"
      ;;
  esac
}

verify_dest_for_install() {
  if [ -L "$DEST" ]; then
    fail_closed "will not overwrite symlink at $DEST (not owned by Coco)"
  fi
  if [ -e "$DEST" ] && [ ! -f "$DEST" ]; then
    fail_closed "will not overwrite non-regular file at $DEST (not owned by Coco)"
  fi
  if [ -L "$MANIFEST" ]; then
    fail_closed "manifest at $MANIFEST is a symlink"
  fi
  if [ -e "$MANIFEST" ] && [ ! -f "$MANIFEST" ]; then
    fail_closed "manifest at $MANIFEST is not a regular file"
  fi
  if [ -f "$DEST" ]; then
    verify_manifest_matches_dest "overwrite"
  fi
}

handle_uninstall() {
  local status

  if [ -L "$DEST" ]; then
    fail_closed "will not remove symlink at $DEST (Coco did not install it)"
  fi
  if [ -e "$DEST" ] && [ ! -f "$DEST" ]; then
    fail_closed "will not remove non-regular file at $DEST (Coco did not install it)"
  fi

  if [ ! -e "$DEST" ]; then
    if [ -L "$MANIFEST" ]; then
      fail_closed "manifest at $MANIFEST is a symlink"
    fi
    if [ -e "$MANIFEST" ] && [ ! -f "$MANIFEST" ]; then
      fail_closed "manifest at $MANIFEST is not a regular file"
    fi
    if [ -f "$MANIFEST" ]; then
      require_python3
      status="$(read_manifest_status)"
      case "$status" in
        ok:*)
          if [ "$DRY_RUN" -eq 1 ]; then
            note "Would remove stale manifest $MANIFEST"
          else
            rm -f "$MANIFEST"
            note "Removed stale manifest $MANIFEST"
          fi
          ;;
        invalid)
          fail_closed "manifest at $MANIFEST is unreadable or invalid"
          ;;
        missing|mismatch_path)
          ;;
      esac
    fi
    exit 0
  fi

  verify_manifest_matches_dest "remove"
  if [ "$DRY_RUN" -eq 1 ]; then
    note "Would remove $DEST"
  else
    rm -f "$DEST"
    rm -f "$MANIFEST"
    note "Removed $DEST"
  fi
  exit 0
}

print_usage() {
  note "Usage: bash scripts/install-skill-tools.sh [--from-dir DIR] [--dry-run] [--soft-fail] [--allow-cargo-fallback] [--uninstall] [--json]"
}

while [ $# -gt 0 ]; do
  case "$1" in
    --from-dir)
      [ $# -ge 2 ] || fail_closed "--from-dir requires a value"
      shift
      FIXTURE_DIR="$1"
      ;;
    --from-dir=*)
      FIXTURE_DIR="${1#--from-dir=}"
      ;;
    --dry-run)
      DRY_RUN=1
      ;;
    --soft-fail)
      SOFT_FAIL=1
      ;;
    --uninstall)
      UNINSTALL=1
      ;;
    --allow-cargo-fallback)
      ALLOW_CARGO=1
      ;;
    --json)
      JSON_FLAG=1
      ;;
    --help|-h)
      print_usage
      exit 0
      ;;
    *)
      fail_closed "unknown flag: $1"
      ;;
  esac
  shift
done

if [ "$UNINSTALL" -eq 1 ]; then
  handle_uninstall
fi

read_version() {
  local ver
  ver="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$REPO_ROOT/package.json" | head -n 1)"
  if [[ "$ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
    printf '%s\n' "$ver"
    return 0
  fi
  return 1
}

install_staged() {
  local src="$1"
  local final_sha

  require_python3
  mkdir -p "$BIN_DIR" "$(dirname "$MANIFEST")"
  TMP_DEST="$(mktemp "$BIN_DIR/.coco-skill-tools.XXXXXX")"
  cp "$src" "$TMP_DEST"
  chmod 0755 "$TMP_DEST"
  "$TMP_DEST" --version >/dev/null 2>&1 || fail_closed "staged binary failed --version smoke check"

  verify_dest_for_install
  mv -f "$TMP_DEST" "$DEST"
  TMP_DEST=""
  "$DEST" --version >/dev/null 2>&1 || fail_closed "installed binary failed --version smoke check"

  final_sha="$(sha256_of "$DEST")" || fail_closed "no SHA-256 tool (shasum or sha256sum) found"
  write_manifest "$DEST" "$final_sha"
  note "Installed coco-skill-tools to $DEST"
}

try_cargo_or_warn() {
  if [ "$ALLOW_CARGO" -eq 1 ] && [ "${COCO_SKILL_TOOLS_NO_CARGO:-0}" != "1" ] \
    && [ -f "$REPO_ROOT/crates/coco-skill-tools/Cargo.toml" ] \
    && command -v cargo >/dev/null 2>&1; then
    if (cd "$REPO_ROOT" && cargo build --release --locked --offline -p coco-skill-tools) >&2; then
      [ -s "$REPO_ROOT/target/release/coco-skill-tools" ] || fail_closed "cargo output binary is empty"
      install_staged "$REPO_ROOT/target/release/coco-skill-tools"
      exit 0
    fi
  fi
  warn_skip "$1"
}

verify_dest_for_install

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
  if [ "$DRY_RUN" -eq 1 ]; then
    note "Would download $BASE_URL/v$VER/$ASSET to $DEST"
    exit 0
  fi
  command -v curl >/dev/null 2>&1 || try_cargo_or_warn "curl is not installed"
else
  if [ "$DRY_RUN" -eq 1 ]; then
    note "Would install $FIXTURE_DIR/$ASSET to $DEST"
    exit 0
  fi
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
[ "$ACTUAL" = "$EXPECTED" ] || fail_closed "SHA-256 checksum mismatch for $ASSET"
install_staged "$STAGED_BIN"
