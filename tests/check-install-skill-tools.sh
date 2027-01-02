#!/usr/bin/env bash
# Tests for scripts/install-skill-tools.sh and its install.sh hook.
# Throwaway HOME, no network, no Cargo builds, bash 3.2 compatible.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="$ROOT/scripts/install-skill-tools.sh"
INSTALLER="$ROOT/install.sh"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/coco-test-st.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

WARN_PREFIX="coco-skill-tools was not installed: "
WARN_SUFFIX=". Skills that require it will report it missing instead of running."
fail() { echo "FAIL: $*" >&2; exit 1; }

sha256_of() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    sha256sum "$1" | awk '{print $1}'
  fi
}

target_for_host() {
  case "$(uname -s)/$(uname -m)" in
    Darwin/arm64|Darwin/aarch64) echo "aarch64-apple-darwin" ;;
    Darwin/x86_64) echo "x86_64-apple-darwin" ;;
    Linux/x86_64|Linux/amd64) echo "x86_64-unknown-linux-gnu" ;;
    Linux/arm64|Linux/aarch64) echo "aarch64-unknown-linux-gnu" ;;
    *) echo "unsupported" ;;
  esac
}

TARGET="$(target_for_host)"
[ "$TARGET" != "unsupported" ] || fail "host platform is unsupported for fixture test"
ASSET="coco-skill-tools-$TARGET"

FIX="$WORK/fixtures"
mkdir -p "$FIX"
printf '#!/bin/sh\necho "coco-skill-tools 0.1.0"\n' > "$FIX/$ASSET"
chmod 0755 "$FIX/$ASSET"
GOOD_SHA="$(sha256_of "$FIX/$ASSET")"
printf '%s  %s\n' "$GOOD_SHA" "$ASSET" > "$FIX/coco-skill-tools-SHA256SUMS"

# (a) Valid fixture binary + matching SHA256SUMS via --from-dir installs 0755 and passes --version.
H_A="$WORK/home-a"
mkdir -p "$H_A" "$WORK/tmp-a"
HOME="$H_A" TMPDIR="$WORK/tmp-a" bash "$SCRIPT" --from-dir "$FIX" >"$WORK/a.out" 2>"$WORK/a.err" \
  || fail "(a) valid fixture install exited non-zero: $(cat "$WORK/a.err")"
DEST_A="$H_A/.local/bin/coco-skill-tools"
[ -x "$DEST_A" ] || fail "(a) binary not installed or not executable at $DEST_A"
MODE_A="$(stat -f '%Lp' "$DEST_A" 2>/dev/null || stat -c '%a' "$DEST_A")"
[ "$MODE_A" = "755" ] || fail "(a) expected mode 755, got $MODE_A"
VER_A="$("$DEST_A" --version)"
[ "$VER_A" = "coco-skill-tools 0.1.0" ] || fail "(a) unexpected --version output: $VER_A"
[ -z "$(ls -A "$WORK/tmp-a")" ] || fail "(a) staging temp dir leaked"

# Also check COCO_SKILL_TOOLS_FIXTURE_DIR + COCO_BIN_DIR override.
H_ENV="$WORK/home-env"
BIN_ENV="$WORK/custom-bin"
mkdir -p "$H_ENV"
HOME="$H_ENV" COCO_BIN_DIR="$BIN_ENV" COCO_SKILL_TOOLS_FIXTURE_DIR="$FIX" bash "$SCRIPT" \
  >"$WORK/env.out" 2>"$WORK/env.err" || fail "(a) env fixture install failed"
[ "$("$BIN_ENV/coco-skill-tools" --version)" = "coco-skill-tools 0.1.0" ] || fail "(a) custom bin failed"
echo "ok   (a) valid fixture installs atomically (0755) and passes --version"

# (b) Tampered SHA256SUMS fails closed, cleans staging dir, preserves pre-existing binary.
BAD_FIX="$WORK/bad-fixtures"
mkdir -p "$BAD_FIX" "$WORK/tmp-b"
cp "$FIX/$ASSET" "$BAD_FIX/$ASSET"
BAD_SHA="0000000000000000000000000000000000000000000000000000000000000000"
printf '%s  %s\n' "$BAD_SHA" "$ASSET" > "$BAD_FIX/coco-skill-tools-SHA256SUMS"
H_B="$WORK/home-b"
mkdir -p "$H_B/.local/bin"
DEST_B="$H_B/.local/bin/coco-skill-tools"
printf '#!/bin/sh\necho "existing-bin"\n' > "$DEST_B"
chmod 0755 "$DEST_B"
cp "$DEST_B" "$WORK/b-before"
rc_b=0
HOME="$H_B" TMPDIR="$WORK/tmp-b" bash "$SCRIPT" --from-dir "$BAD_FIX" --soft-fail \
  >"$WORK/b.out" 2>"$WORK/b.err" || rc_b=$?
[ "$rc_b" -ne 0 ] || fail "(b) tampered SHA256SUMS must fail closed even with --soft-fail"
cmp -s "$DEST_B" "$WORK/b-before" || fail "(b) pre-existing binary was modified"
[ -z "$(ls -A "$WORK/tmp-b")" ] || fail "(b) staging temp dir was not cleaned up"

H_B2="$WORK/home-b2"
mkdir -p "$H_B2" "$WORK/tmp-b2"
rc_b2=0
HOME="$H_B2" TMPDIR="$WORK/tmp-b2" bash "$SCRIPT" --from-dir "$BAD_FIX" \
  >"$WORK/b2.out" 2>"$WORK/b2.err" || rc_b2=$?
[ "$rc_b2" -ne 0 ] || fail "(b) tampered SHA256SUMS on empty HOME must fail closed"
[ ! -e "$H_B2/.local/bin/coco-skill-tools" ] || fail "(b) tampered run wrote target path"
[ -z "$(ls -A "$WORK/tmp-b2")" ] || fail "(b) empty-HOME staging temp dir leaked"
echo "ok   (b) tampered SHA256SUMS fails closed and leaves target untouched"

# (c) HTTP URL refused fail-closed; offline HTTPS warns cleanly in --soft-fail and install.sh.
STUB_BIN="$WORK/stub-bin"
mkdir -p "$STUB_BIN"
printf '#!/bin/sh\necho "curl-called" >> "%s"\nexit 6\n' "$WORK/curl-calls" > "$STUB_BIN/curl"
chmod 0755 "$STUB_BIN/curl"

H_HTTP="$WORK/home-http"
mkdir -p "$H_HTTP"
rc_http=0
HOME="$H_HTTP" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  COCO_SKILL_TOOLS_BASE_URL="http://127.0.0.1:9/releases" \
  bash "$SCRIPT" --soft-fail >"$WORK/http.out" 2>"$WORK/http.err" || rc_http=$?
[ "$rc_http" -ne 0 ] || fail "(c) http:// URL must be refused fail-closed"
[ ! -e "$WORK/curl-calls" ] || fail "(c) http:// refusal must not invoke curl"
[ ! -e "$H_HTTP/.local/bin/coco-skill-tools" ] || fail "(c) http:// wrote a binary"

H_OFF="$WORK/home-off"
mkdir -p "$H_OFF"
HOME="$H_OFF" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$SCRIPT" --soft-fail >"$WORK/off.out" 2>"$WORK/off.err" \
  || fail "(c) --soft-fail offline exited non-zero"
[ ! -e "$H_OFF/.local/bin/coco-skill-tools" ] || fail "(c) offline run wrote a binary"
grep -qF "$WARN_PREFIX" "$WORK/off.err" || fail "(c) missing warning prefix: $(cat "$WORK/off.err")"
grep -qF "$WARN_SUFFIX" "$WORK/off.err" || fail "(c) missing warning suffix: $(cat "$WORK/off.err")"
rm -f "$WORK/curl-calls"

# install.sh offline --json keeps stdout pure JSONL and finishes cleanly.
H_JSON="$WORK/home-json"
mkdir -p "$H_JSON"
HOME="$H_JSON" CLAUDE_HOME="$H_JSON/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$INSTALLER" --adapter claude-code --core-only --json >"$WORK/j.out" 2>"$WORK/j.err" \
  || fail "(c) install.sh offline --json exited non-zero: $(cat "$WORK/j.err")"
cmp -s "$WORK/j.out" "$H_JSON/.claude/.coco/manifest.jsonl" || fail "(c) --json stdout polluted"
grep -qF "$WARN_PREFIX" "$WORK/j.err" || fail "(c) install.sh stderr missing warning"
echo "ok   (c) http:// refused fail-closed; offline warns cleanly and preserves --json stdout"

# (d) Unsupported OS/arch, --dry-run, --uninstall, and opt-out hooks.
H_OS="$WORK/home-os"
mkdir -p "$H_OS"
HOME="$H_OS" COCO_OS="FreeBSD" COCO_ARCH="amd64" bash "$SCRIPT" --soft-fail \
  >"$WORK/os.out" 2>"$WORK/os.err" || fail "(d) unsupported OS --soft-fail exited non-zero"
grep -qF "${WARN_PREFIX}unsupported platform FreeBSD/amd64${WARN_SUFFIX}" "$WORK/os.err" \
  || fail "(d) unexpected unsupported-OS warning: $(cat "$WORK/os.err")"
[ ! -e "$H_OS/.local/bin/coco-skill-tools" ] || fail "(d) unsupported OS wrote a binary"

rm -f "$WORK/curl-calls"
H_DRY="$WORK/home-dry"
mkdir -p "$H_DRY"
HOME="$H_DRY" PATH="$STUB_BIN:/usr/bin:/bin" bash "$SCRIPT" --dry-run >"$WORK/dry.out" 2>"$WORK/dry.err" \
  || fail "(d) --dry-run exited non-zero"
[ ! -e "$WORK/curl-calls" ] || fail "(d) --dry-run invoked curl"
[ ! -e "$H_DRY/.local/bin/coco-skill-tools" ] || fail "(d) --dry-run wrote a binary"

HOME="$H_DRY" CLAUDE_HOME="$H_DRY/.claude" PATH="$STUB_BIN:/usr/bin:/bin" \
  bash "$INSTALLER" --adapter claude-code --core-only --dry-run >"$WORK/idry.out" 2>"$WORK/idry.err" \
  || fail "(d) install.sh --dry-run failed"
HOME="$H_DRY" CLAUDE_HOME="$H_DRY/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKIP_SKILL_TOOLS=1 \
  bash "$INSTALLER" --adapter claude-code --core-only >"$WORK/iskip.out" 2>"$WORK/iskip.err" \
  || fail "(d) install.sh COCO_SKIP_SKILL_TOOLS=1 failed"
HOME="$H_DRY" CLAUDE_HOME="$H_DRY/.claude" PATH="$STUB_BIN:/usr/bin:/bin" \
  bash "$INSTALLER" --adapter claude-code --workflow-only --dry-run >"$WORK/iwf.out" 2>"$WORK/iwf.err" \
  || fail "(d) install.sh --workflow-only failed"
[ ! -e "$WORK/curl-calls" ] || fail "(d) dry-run/skip/workflow-only invoked curl"

HOME="$H_A" bash "$SCRIPT" --uninstall >"$WORK/u1.out" 2>"$WORK/u1.err" || fail "(d) --uninstall failed"
[ ! -e "$DEST_A" ] || fail "(d) --uninstall left binary behind"
HOME="$H_A" bash "$SCRIPT" --uninstall >"$WORK/u2.out" 2>"$WORK/u2.err" || fail "(d) --uninstall no-op failed"
HOME="$H_ENV" COCO_BIN_DIR="$BIN_ENV" CLAUDE_HOME="$H_ENV/.claude" \
  bash "$INSTALLER" --uninstall --adapter claude-code >"$WORK/u3.out" 2>"$WORK/u3.err" \
  || fail "(d) install.sh --uninstall failed"
[ ! -e "$BIN_ENV/coco-skill-tools" ] || fail "(d) install.sh --uninstall left binary behind"
echo "ok   (d) unsupported OS, --dry-run, opt-out, and --uninstall passed"

echo "PASS: install-skill-tools"
