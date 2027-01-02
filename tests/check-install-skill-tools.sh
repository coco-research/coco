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

# install.sh --with-skill-tools offline --json keeps stdout pure JSONL and finishes cleanly.
H_JSON="$WORK/home-json"
mkdir -p "$H_JSON"
HOME="$H_JSON" CLAUDE_HOME="$H_JSON/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools --json >"$WORK/j.out" 2>"$WORK/j.err" \
  || fail "(c) install.sh --with-skill-tools offline --json exited non-zero: $(cat "$WORK/j.err")"
cmp -s "$WORK/j.out" "$H_JSON/.claude/.coco/manifest.jsonl" || fail "(c) --json stdout polluted"
grep -qF "$WARN_PREFIX" "$WORK/j.err" || fail "(c) install.sh --with-skill-tools stderr missing warning"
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
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools --dry-run >"$WORK/idry.out" 2>"$WORK/idry.err" \
  || fail "(d) install.sh --with-skill-tools --dry-run failed"
HOME="$H_DRY" CLAUDE_HOME="$H_DRY/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKIP_SKILL_TOOLS=1 \
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools >"$WORK/iskip.out" 2>"$WORK/iskip.err" \
  || fail "(d) install.sh COCO_SKIP_SKILL_TOOLS=1 failed"
HOME="$H_DRY" CLAUDE_HOME="$H_DRY/.claude" PATH="$STUB_BIN:/usr/bin:/bin" \
  bash "$INSTALLER" --adapter claude-code --workflow-only --with-skill-tools --dry-run >"$WORK/iwf.out" 2>"$WORK/iwf.err" \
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

# (e) I1: ownership manifest gates install/upgrade and --uninstall.
assert_manifest() {
  local man_path="$1"
  local want_path="$2"
  local want_sha="$3"
  [ -f "$man_path" ] || fail "(e) manifest missing at $man_path"
  python3 - "$man_path" "$want_path" "$want_sha" <<'PY'
import json, sys
man_path, want_path, want_sha = sys.argv[1:]
data = json.load(open(man_path, encoding="utf-8"))
if data.get("path") != want_path:
    sys.exit(f"manifest path mismatch: {data.get('path')!r} != {want_path!r}")
if data.get("sha256") != want_sha:
    sys.exit(f"manifest sha256 mismatch: {data.get('sha256')!r} != {want_sha!r}")
PY
}

# Pre-existing foreign file with no manifest: both install and --uninstall refuse.
H_FOREIGN="$WORK/home-foreign"
mkdir -p "$H_FOREIGN/.local/bin"
DEST_FOREIGN="$H_FOREIGN/.local/bin/coco-skill-tools"
MAN_FOREIGN="$H_FOREIGN/.coco/skill-tools-manifest.json"
printf '#!/bin/sh\necho "user-owned-tool"\n' > "$DEST_FOREIGN"
chmod 0755 "$DEST_FOREIGN"
cp "$DEST_FOREIGN" "$WORK/foreign-before"

rc_fi=0
HOME="$H_FOREIGN" bash "$SCRIPT" --from-dir "$FIX" --soft-fail \
  >"$WORK/fi.out" 2>"$WORK/fi.err" || rc_fi=$?
[ "$rc_fi" -ne 0 ] || fail "(e) install must refuse to overwrite foreign file even under --soft-fail"
grep -qF "coco-skill-tools install refused:" "$WORK/fi.err" \
  || fail "(e) foreign install refusal missing expected prefix: $(cat "$WORK/fi.err")"
cmp -s "$DEST_FOREIGN" "$WORK/foreign-before" || fail "(e) foreign file was modified on install"
[ ! -e "$MAN_FOREIGN" ] || fail "(e) foreign install refusal must not write manifest"

rc_fu=0
HOME="$H_FOREIGN" bash "$SCRIPT" --uninstall \
  >"$WORK/fu.out" 2>"$WORK/fu.err" || rc_fu=$?
[ "$rc_fu" -ne 0 ] || fail "(e) --uninstall must refuse to remove foreign file"
grep -qF "coco-skill-tools install refused:" "$WORK/fu.err" \
  || fail "(e) foreign uninstall refusal missing expected prefix: $(cat "$WORK/fu.err")"
cmp -s "$DEST_FOREIGN" "$WORK/foreign-before" || fail "(e) foreign file was modified or removed on uninstall"

# Symlink at destination (including dangling symlink): both install and --uninstall refuse.
H_SYM="$WORK/home-sym"
mkdir -p "$H_SYM/.local/bin"
DEST_SYM="$H_SYM/.local/bin/coco-skill-tools"
printf '#!/bin/sh\necho "sym-target"\n' > "$WORK/sym-target"
ln -s "$WORK/sym-target" "$DEST_SYM"

rc_si=0
HOME="$H_SYM" bash "$SCRIPT" --from-dir "$FIX" --soft-fail \
  >"$WORK/si.out" 2>"$WORK/si.err" || rc_si=$?
[ "$rc_si" -ne 0 ] || fail "(e) install must refuse to overwrite symlink"
[ -L "$DEST_SYM" ] || fail "(e) symlink was replaced on install"
[ "$(cat "$WORK/sym-target")" = $'#!/bin/sh\necho "sym-target"' ] || fail "(e) symlink target modified on install"

rc_su=0
HOME="$H_SYM" bash "$SCRIPT" --uninstall \
  >"$WORK/su.out" 2>"$WORK/su.err" || rc_su=$?
[ "$rc_su" -ne 0 ] || fail "(e) --uninstall must refuse to remove symlink"
[ -L "$DEST_SYM" ] || fail "(e) symlink was removed on uninstall"

rm -f "$DEST_SYM"
ln -s "$WORK/does-not-exist" "$DEST_SYM"
rc_ds=0
HOME="$H_SYM" bash "$SCRIPT" --from-dir "$FIX" --soft-fail \
  >"$WORK/ds.out" 2>"$WORK/ds.err" || rc_ds=$?
[ "$rc_ds" -ne 0 ] || fail "(e) install must refuse to overwrite dangling symlink"
[ -L "$DEST_SYM" ] || fail "(e) dangling symlink was replaced on install"

# Owned binary: install writes manifest, upgrade updates manifest, modified refuses, uninstall cleans up.
FIX2="$WORK/fixtures-v2"
mkdir -p "$FIX2"
printf '#!/bin/sh\necho "coco-skill-tools 0.2.0"\n' > "$FIX2/$ASSET"
chmod 0755 "$FIX2/$ASSET"
V2_SHA="$(sha256_of "$FIX2/$ASSET")"
printf '%s  %s\n' "$V2_SHA" "$ASSET" > "$FIX2/coco-skill-tools-SHA256SUMS"

H_OWN="$WORK/home-own"
mkdir -p "$H_OWN"
DEST_OWN="$H_OWN/.local/bin/coco-skill-tools"
MAN_OWN="$H_OWN/.coco/skill-tools-manifest.json"
HOME="$H_OWN" bash "$SCRIPT" --from-dir "$FIX" >"$WORK/own1.out" 2>"$WORK/own1.err" \
  || fail "(e) initial owned install failed: $(cat "$WORK/own1.err")"
assert_manifest "$MAN_OWN" "$DEST_OWN" "$GOOD_SHA"

HOME="$H_OWN" bash "$SCRIPT" --from-dir "$FIX2" >"$WORK/own2.out" 2>"$WORK/own2.err" \
  || fail "(e) owned upgrade failed: $(cat "$WORK/own2.err")"
[ "$("$DEST_OWN" --version)" = "coco-skill-tools 0.2.0" ] || fail "(e) upgrade did not install v0.2.0"
assert_manifest "$MAN_OWN" "$DEST_OWN" "$V2_SHA"

# Modify the owned binary: both re-install and --uninstall must refuse.
printf '# user modification\n' >> "$DEST_OWN"
cp "$DEST_OWN" "$WORK/own-modified"
rc_mi=0
HOME="$H_OWN" bash "$SCRIPT" --from-dir "$FIX" --soft-fail \
  >"$WORK/mi.out" 2>"$WORK/mi.err" || rc_mi=$?
[ "$rc_mi" -ne 0 ] || fail "(e) re-install must refuse modified owned binary even under --soft-fail"
cmp -s "$DEST_OWN" "$WORK/own-modified" || fail "(e) modified owned binary changed on re-install"
assert_manifest "$MAN_OWN" "$DEST_OWN" "$V2_SHA"

rc_mu=0
HOME="$H_OWN" bash "$SCRIPT" --uninstall \
  >"$WORK/mu.out" 2>"$WORK/mu.err" || rc_mu=$?
[ "$rc_mu" -ne 0 ] || fail "(e) --uninstall must refuse modified owned binary"
cmp -s "$DEST_OWN" "$WORK/own-modified" || fail "(e) modified owned binary changed or removed on uninstall"
assert_manifest "$MAN_OWN" "$DEST_OWN" "$V2_SHA"

# Unmodified owned binary (with custom COCO_SKILL_TOOLS_MANIFEST) uninstalls cleanly and deletes manifest.
H_CUST="$WORK/home-cust"
MAN_CUST="$WORK/custom-manifest.json"
mkdir -p "$H_CUST"
DEST_CUST="$H_CUST/.local/bin/coco-skill-tools"
HOME="$H_CUST" COCO_SKILL_TOOLS_MANIFEST="$MAN_CUST" bash "$SCRIPT" --from-dir "$FIX" \
  >"$WORK/cust1.out" 2>"$WORK/cust1.err" || fail "(e) custom manifest install failed: $(cat "$WORK/cust1.err")"
assert_manifest "$MAN_CUST" "$DEST_CUST" "$GOOD_SHA"

HOME="$H_CUST" COCO_SKILL_TOOLS_MANIFEST="$MAN_CUST" bash "$SCRIPT" --uninstall \
  >"$WORK/cust2.out" 2>"$WORK/cust2.err" || fail "(e) custom manifest uninstall failed: $(cat "$WORK/cust2.err")"
[ ! -e "$DEST_CUST" ] || fail "(e) owned binary was not removed on uninstall"
[ ! -e "$MAN_CUST" ] || fail "(e) manifest was not removed on uninstall"

# Stale manifest (binary already gone) is cleaned up on --uninstall.
HOME="$H_CUST" COCO_SKILL_TOOLS_MANIFEST="$MAN_CUST" bash "$SCRIPT" --from-dir "$FIX" \
  >"$WORK/cust3.out" 2>"$WORK/cust3.err" || fail "(e) stale setup install failed"
rm -f "$DEST_CUST"
HOME="$H_CUST" COCO_SKILL_TOOLS_MANIFEST="$MAN_CUST" bash "$SCRIPT" --uninstall \
  >"$WORK/cust4.out" 2>"$WORK/cust4.err" || fail "(e) stale manifest uninstall failed"
[ ! -e "$MAN_CUST" ] || fail "(e) stale manifest was not cleaned up"

# Manifest recording a different path does not grant ownership of DEST.
H_PATH="$WORK/home-path"
mkdir -p "$H_PATH/.local/bin" "$H_PATH/.coco"
DEST_PATH="$H_PATH/.local/bin/coco-skill-tools"
MAN_PATH="$H_PATH/.coco/skill-tools-manifest.json"
cp "$FIX/$ASSET" "$DEST_PATH"
printf '{"path":"%s","sha256":"%s"}\n' "$H_PATH/other/coco-skill-tools" "$GOOD_SHA" > "$MAN_PATH"
rc_pi=0
HOME="$H_PATH" bash "$SCRIPT" --from-dir "$FIX2" >"$WORK/pi.out" 2>"$WORK/pi.err" || rc_pi=$?
[ "$rc_pi" -ne 0 ] || fail "(e) install must refuse when manifest path does not match DEST"
cmp -s "$DEST_PATH" "$FIX/$ASSET" || fail "(e) mismatched-path file changed on install"
rc_pu=0
HOME="$H_PATH" bash "$SCRIPT" --uninstall >"$WORK/pu.out" 2>"$WORK/pu.err" || rc_pu=$?
[ "$rc_pu" -ne 0 ] || fail "(e) --uninstall must refuse when manifest path does not match DEST"
cmp -s "$DEST_PATH" "$FIX/$ASSET" || fail "(e) mismatched-path file changed on uninstall"
echo "ok   (e) ownership manifest enforces refusal on foreign, symlink, modified, and mismatched paths"

# (f) I2: install.sh only installs skill-tools when --with-skill-tools is explicitly passed.
rm -f "$WORK/curl-calls"
H_PLAIN="$WORK/home-plain"
mkdir -p "$H_PLAIN"
HOME="$H_PLAIN" CLAUDE_HOME="$H_PLAIN/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$INSTALLER" --adapter claude-code --core-only >"$WORK/plain.out" 2>"$WORK/plain.err" \
  || fail "(f) plain install.sh failed: $(cat "$WORK/plain.err")"
[ ! -e "$WORK/curl-calls" ] || fail "(f) plain install.sh must not invoke curl"
[ ! -e "$H_PLAIN/.local/bin/coco-skill-tools" ] || fail "(f) plain install.sh must not install coco-skill-tools"
[ ! -e "$H_PLAIN/.coco/skill-tools-manifest.json" ] || fail "(f) plain install.sh must not write skill-tools manifest"
if grep -qF "$WARN_PREFIX" "$WORK/plain.err"; then
  fail "(f) plain install.sh must not emit skill-tools warning"
fi

HOME="$H_PLAIN" CLAUDE_HOME="$H_PLAIN/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$INSTALLER" --adapter claude-code --core-only --json >"$WORK/plain-j.out" 2>"$WORK/plain-j.err" \
  || fail "(f) plain install.sh --json failed: $(cat "$WORK/plain-j.err")"
[ ! -e "$WORK/curl-calls" ] || fail "(f) plain install.sh --json must not invoke curl"
cmp -s "$WORK/plain-j.out" "$H_PLAIN/.claude/.coco/manifest.jsonl" || fail "(f) plain --json stdout polluted"
if grep -qF "$WARN_PREFIX" "$WORK/plain-j.err"; then
  fail "(f) plain install.sh --json must not emit skill-tools warning"
fi

# --with-skill-tools opts in and invokes install-skill-tools.sh.
H_OPT="$WORK/home-opt"
mkdir -p "$H_OPT"
HOME="$H_OPT" CLAUDE_HOME="$H_OPT/.claude" PATH="$STUB_BIN:/usr/bin:/bin" COCO_SKILL_TOOLS_NO_CARGO=1 \
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools >"$WORK/opt.out" 2>"$WORK/opt.err" \
  || fail "(f) install.sh --with-skill-tools offline failed: $(cat "$WORK/opt.err")"
[ -s "$WORK/curl-calls" ] || fail "(f) install.sh --with-skill-tools did not invoke curl"
grep -qF "$WARN_PREFIX" "$WORK/opt.err" || fail "(f) install.sh --with-skill-tools missing warning"

H_OPT_FIX="$WORK/home-opt-fix"
mkdir -p "$H_OPT_FIX"
HOME="$H_OPT_FIX" CLAUDE_HOME="$H_OPT_FIX/.claude" COCO_SKILL_TOOLS_FIXTURE_DIR="$FIX" \
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools >"$WORK/optfix.out" 2>"$WORK/optfix.err" \
  || fail "(f) install.sh --with-skill-tools fixture install failed: $(cat "$WORK/optfix.err")"
[ -x "$H_OPT_FIX/.local/bin/coco-skill-tools" ] || fail "(f) --with-skill-tools did not install binary"
assert_manifest "$H_OPT_FIX/.coco/skill-tools-manifest.json" "$H_OPT_FIX/.local/bin/coco-skill-tools" "$GOOD_SHA"

# --uninstall without --with-skill-tools cleans up an owned install (via manifest) and refuses if modified.
HOME="$H_OPT_FIX" CLAUDE_HOME="$H_OPT_FIX/.claude" \
  bash "$INSTALLER" --uninstall --adapter claude-code >"$WORK/optu.out" 2>"$WORK/optu.err" \
  || fail "(f) install.sh --uninstall did not remove owned binary: $(cat "$WORK/optu.err")"
[ ! -e "$H_OPT_FIX/.local/bin/coco-skill-tools" ] || fail "(f) install.sh --uninstall left owned binary"
[ ! -e "$H_OPT_FIX/.coco/skill-tools-manifest.json" ] || fail "(f) install.sh --uninstall left manifest"

H_OPT_MOD="$WORK/home-opt-mod"
mkdir -p "$H_OPT_MOD"
HOME="$H_OPT_MOD" CLAUDE_HOME="$H_OPT_MOD/.claude" COCO_SKILL_TOOLS_FIXTURE_DIR="$FIX" \
  bash "$INSTALLER" --adapter claude-code --core-only --with-skill-tools >"$WORK/optm1.out" 2>"$WORK/optm1.err" \
  || fail "(f) install.sh --with-skill-tools setup failed"
printf '# local edit\n' >> "$H_OPT_MOD/.local/bin/coco-skill-tools"
cp "$H_OPT_MOD/.local/bin/coco-skill-tools" "$WORK/opt-mod-before"
rc_omu=0
HOME="$H_OPT_MOD" CLAUDE_HOME="$H_OPT_MOD/.claude" \
  bash "$INSTALLER" --uninstall --adapter claude-code >"$WORK/optm2.out" 2>"$WORK/optm2.err" || rc_omu=$?
[ "$rc_omu" -ne 0 ] || fail "(f) install.sh --uninstall must refuse modified owned binary"
cmp -s "$H_OPT_MOD/.local/bin/coco-skill-tools" "$WORK/opt-mod-before" || fail "(f) modified binary touched"

# --uninstall without --with-skill-tools leaves a foreign file untouched when no manifest exists;
# with --with-skill-tools it refuses loudly and leaves the foreign file untouched.
H_UFOR="$WORK/home-ufor"
mkdir -p "$H_UFOR/.local/bin" "$H_UFOR/.claude"
printf '#!/bin/sh\necho "foreign"\n' > "$H_UFOR/.local/bin/coco-skill-tools"
chmod 0755 "$H_UFOR/.local/bin/coco-skill-tools"
cp "$H_UFOR/.local/bin/coco-skill-tools" "$WORK/ufor-before"
HOME="$H_UFOR" CLAUDE_HOME="$H_UFOR/.claude" \
  bash "$INSTALLER" --uninstall --adapter claude-code >"$WORK/ufor1.out" 2>"$WORK/ufor1.err" \
  || fail "(f) plain install.sh --uninstall without manifest failed: $(cat "$WORK/ufor1.err")"
cmp -s "$H_UFOR/.local/bin/coco-skill-tools" "$WORK/ufor-before" || fail "(f) plain --uninstall touched foreign file"

rc_ufor=0
HOME="$H_UFOR" CLAUDE_HOME="$H_UFOR/.claude" \
  bash "$INSTALLER" --uninstall --adapter claude-code --with-skill-tools >"$WORK/ufor2.out" 2>"$WORK/ufor2.err" || rc_ufor=$?
[ "$rc_ufor" -ne 0 ] || fail "(f) install.sh --uninstall --with-skill-tools must refuse foreign file"
cmp -s "$H_UFOR/.local/bin/coco-skill-tools" "$WORK/ufor-before" || fail "(f) --with-skill-tools --uninstall touched foreign file"

# Usage help documents --with-skill-tools.
bash "$INSTALLER" --help >"$WORK/help.out"
grep -qF -- "--with-skill-tools" "$WORK/help.out" \
  || fail "(f) install.sh --help does not document --with-skill-tools"
echo "ok   (f) install.sh defaults to skipping skill-tools and supports --with-skill-tools opt-in"

echo "PASS: install-skill-tools"
