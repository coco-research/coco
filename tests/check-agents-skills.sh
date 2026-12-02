#!/usr/bin/env bash
# Hermetic verification for `bash install.sh --agents-skills` (`scripts/link-agents-skills.sh`).
# Compatible with bash 3.2 and bash 5. Never touches the caller's real HOME.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
ROOT_REAL=$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$ROOT")

WORK=$(mktemp -d)
cleanup() {
  chmod -R u+w "$WORK" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }

tree_id() {
  python3 - "$1" <<'PY'
import hashlib, os, sys
root = os.path.abspath(sys.argv[1])
rows = []
if os.path.isdir(root):
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        for name in sorted(dirnames):
            p = os.path.join(dirpath, name)
            rel = os.path.relpath(p, root)
            if os.path.islink(p):
                rows.append("l " + rel + " -> " + os.readlink(p))
            else:
                rows.append("d " + rel + " %o" % (os.lstat(p).st_mode & 0o7777))
        for name in sorted(filenames):
            p = os.path.join(dirpath, name)
            rel = os.path.relpath(p, root)
            if os.path.islink(p):
                rows.append("l " + rel + " -> " + os.readlink(p))
            elif os.path.isfile(p):
                digest = hashlib.sha256(open(p, "rb").read()).hexdigest()
                rows.append("f " + rel + " " + digest + " %o" % (os.lstat(p).st_mode & 0o7777))
rows.sort()
sys.stdout.write("\n".join(rows) + ("\n" if rows else ""))
PY
}

# 1. Fresh HOME: links all default skills (core + installable-bundles + 13 SI front doors),
#    excludes opt-in `reverse-skill`, writes `.coco-agents-skills`, and is byte-identical on re-run.
FRESH_HOME="$WORK/fresh-home"
mkdir -p "$FRESH_HOME"

env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$FRESH_HOME" \
  bash "$ROOT/install.sh" --agents-skills >"$WORK/fresh-1.log" 2>&1

SKILLS_DIR="$FRESH_HOME/.agents/skills"
MARKER="$SKILLS_DIR/.coco-agents-skills"
[[ -d "$SKILLS_DIR" ]] || fail "missing $SKILLS_DIR"
[[ -f "$MARKER" && ! -L "$MARKER" ]] || fail "missing marker $MARKER"
grep -qx '# managed-by: coco' "$MARKER" || fail "marker missing managed-by header"
grep -q "links-only mode" "$WORK/fresh-1.log" || fail "links-only summary missing"
! grep -q "Coco v.* installed" "$WORK/fresh-1.log" || fail "links-only run printed full install footer"

# Check counts, SI front door resolution, and absence of reverse-skill by default.
LINK_COUNT=$(python3 - "$SKILLS_DIR" "$ROOT_REAL" <<'PY'
import os, sys
skills_dir, root_real = sys.argv[1], sys.argv[2]
links = []
for name in sorted(os.listdir(skills_dir)):
    if name == ".coco-agents-skills":
        continue
    p = os.path.join(skills_dir, name)
    assert os.path.islink(p), f"expected symlink at {p}"
    real = os.path.realpath(p)
    assert real.startswith(root_real + os.sep), f"link {name} points outside repo: {real}"
    assert os.path.isfile(os.path.join(real, "SKILL.md")), f"link {name} missing SKILL.md"
    assert "/systems/reverse-skill/" not in real, f"opt-in reverse-skill leaked into default install: {name}"
    links.append(name)
assert "humanizer" in links, "missing core skill humanizer"
assert "ai-super-intelligence" in links, "missing SI front door ai-super-intelligence"
assert "gtm-super-intelligence" in links, "missing SI front door gtm-super-intelligence"
print(len(links))
PY
)
[[ "$LINK_COUNT" -ge 180 ]] || fail "expected >= 180 default links, got $LINK_COUNT"

tree_id "$FRESH_HOME/.agents" >"$WORK/fresh-before.txt"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$FRESH_HOME" \
  bash "$ROOT/install.sh" --agents-skills >"$WORK/fresh-2.log" 2>&1
tree_id "$FRESH_HOME/.agents" >"$WORK/fresh-after.txt"
cmp -s "$WORK/fresh-before.txt" "$WORK/fresh-after.txt" \
  || fail "re-running --agents-skills changed ~/.agents bytes or links"

# 2. User folders and foreign symlinks are NEVER replaced or deleted (including on --uninstall).
USER_HOME="$WORK/user-home"
EXT_DIR="$WORK/external-skill"
mkdir -p "$USER_HOME/.agents/skills/my-custom-skill" \
         "$USER_HOME/.agents/skills/humanizer" \
         "$EXT_DIR"
printf 'custom\n' >"$USER_HOME/.agents/skills/my-custom-skill/SKILL.md"
printf 'user-owned-humanizer\n' >"$USER_HOME/.agents/skills/humanizer/SKILL.md"
printf 'external\n' >"$EXT_DIR/SKILL.md"
ln -s "$EXT_DIR" "$USER_HOME/.agents/skills/prd-generator"

env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$USER_HOME" \
  bash "$ROOT/install.sh" --agents-skills >"$WORK/user-1.log" 2>&1

grep -q "skip humanizer: user folder kept" "$WORK/user-1.log" \
  || fail "did not report keeping user folder 'humanizer'"
grep -q "skip prd-generator: user link kept" "$WORK/user-1.log" \
  || fail "did not report keeping user symlink 'prd-generator'"
[[ ! -L "$USER_HOME/.agents/skills/humanizer" ]] || fail "user folder humanizer was turned into a symlink"
[[ "$(cat "$USER_HOME/.agents/skills/humanizer/SKILL.md")" == "user-owned-humanizer" ]] \
  || fail "user folder humanizer content changed"
[[ "$(cat "$USER_HOME/.agents/skills/my-custom-skill/SKILL.md")" == "custom" ]] \
  || fail "unrelated user folder my-custom-skill was altered"
[[ -L "$USER_HOME/.agents/skills/prd-generator" && "$(readlink "$USER_HOME/.agents/skills/prd-generator")" == "$EXT_DIR" ]] \
  || fail "foreign user symlink prd-generator was replaced"

#Narrowing to --core-only removes Coco bundle links while keeping all user folders/links intact.
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$USER_HOME" \
  bash "$ROOT/install.sh" --agents-skills --core-only >"$WORK/user-core.log" 2>&1
[[ ! -e "$USER_HOME/.agents/skills/ai-super-intelligence" && ! -L "$USER_HOME/.agents/skills/ai-super-intelligence" ]] \
  || fail "--core-only did not prune Coco-managed bundle link ai-super-intelligence"
[[ "$(cat "$USER_HOME/.agents/skills/humanizer/SKILL.md")" == "user-owned-humanizer" ]] \
  || fail "--core-only touched user folder humanizer"
[[ "$(cat "$USER_HOME/.agents/skills/my-custom-skill/SKILL.md")" == "custom" ]] \
  || fail "--core-only touched user folder my-custom-skill"

# Uninstall removes Coco links + marker and leaves user folders and foreign symlink untouched.
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$USER_HOME" \
  bash "$ROOT/scripts/link-agents-skills.sh" --uninstall >"$WORK/user-uninst.log" 2>&1
[[ ! -e "$USER_HOME/.agents/skills/.coco-agents-skills" ]] || fail "uninstall left marker file"
[[ -f "$USER_HOME/.agents/skills/humanizer/SKILL.md" ]] || fail "uninstall removed user folder humanizer"
[[ -f "$USER_HOME/.agents/skills/my-custom-skill/SKILL.md" ]] || fail "uninstall removed my-custom-skill"
[[ -L "$USER_HOME/.agents/skills/prd-generator" ]] || fail "uninstall removed foreign symlink prd-generator"

# 3. --dry-run creates nothing in a clean HOME.
DRY_HOME="$WORK/dry-home"
mkdir -p "$DRY_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$DRY_HOME" \
  bash "$ROOT/install.sh" --agents-skills --dry-run >"$WORK/dry.log" 2>&1
[[ ! -e "$DRY_HOME/.agents" ]] || fail "--dry-run created ~/.agents"

# 4. --packs integration narrows links to core + gsd.
PACK_HOME="$WORK/pack-home"
mkdir -p "$PACK_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$PACK_HOME" \
  bash "$ROOT/install.sh" --agents-skills --packs gsd >"$WORK/pack.log" 2>&1
[[ ! -L "$PACK_HOME/.agents/skills/ai-super-intelligence" ]] || fail "--packs gsd included si front door"
[[ -L "$PACK_HOME/.agents/skills/humanizer" ]] || fail "--packs gsd missing core skill"

# 5. Replacing a previously-managed symlink with a foreign symlink preserves the foreign target, and combined --uninstall --adapter --agents-skills cleans both.
EXT_SKILL="$WORK/ext-foreign-skill"
mkdir -p "$EXT_SKILL"
rm "$PACK_HOME/.agents/skills/humanizer"
ln -s "$EXT_SKILL" "$PACK_HOME/.agents/skills/humanizer"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$PACK_HOME" \
  bash "$ROOT/install.sh" --agents-skills --core-only >"$WORK/relink.log" 2>&1
[[ "$(readlink "$PACK_HOME/.agents/skills/humanizer")" == "$EXT_SKILL" ]] \
  || fail "previously-managed name replaced user's foreign symlink"

COMB_HOME="$WORK/comb-home"
mkdir -p "$COMB_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$COMB_HOME" \
  bash "$ROOT/install.sh" --adapter cursor --agents-skills --core-only -y >"$WORK/comb-inst.log" 2>&1
[[ -f "$COMB_HOME/.agents/skills/.coco-agents-skills" ]] || fail "combined install missed ~/.agents/skills"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$COMB_HOME" \
  bash "$ROOT/install.sh" --uninstall --adapter cursor --agents-skills >"$WORK/comb-uninst.log" 2>&1
[[ ! -e "$COMB_HOME/.agents/skills/.coco-agents-skills" ]] || fail "combined --uninstall --adapter --agents-skills did not remove ~/.agents/skills"

# 6a. Combined --adapter cursor --agents-skills --packs gsd links only core + gsd (no si/m0/brain bundles).
COMB_GSD="$WORK/comb-gsd"
mkdir -p "$COMB_GSD"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$COMB_GSD" \
  bash "$ROOT/install.sh" --adapter cursor --agents-skills --packs gsd -y >"$WORK/comb-gsd.log" 2>&1
[[ -L "$COMB_GSD/.agents/skills/humanizer" ]] || fail "combined --packs gsd missing core skill humanizer"
[[ -L "$COMB_GSD/.agents/skills/gsd-code-review" ]] || fail "combined --packs gsd missing gsd skill"
[[ ! -e "$COMB_GSD/.agents/skills/ai-super-intelligence" && ! -L "$COMB_GSD/.agents/skills/ai-super-intelligence" ]] \
  || fail "combined --packs gsd leaked si front door into ~/.agents/skills"

# 6b. Adapter uninstall non-zero exit status is preserved instead of masked by exit 0.
FAIL_REPO="$WORK/fail-repo"
mkdir -p "$FAIL_REPO/adapters/fake-fail"
cp "$ROOT/install.sh" "$FAIL_REPO/install.sh"
for item in scripts skills systems package.json; do
  ln -s "$ROOT/$item" "$FAIL_REPO/$item"
done
printf '{"name":"fake-fail","version":"0.1.0","description":"stub","supports_systems":["gsd"]}\n' \
  >"$FAIL_REPO/adapters/fake-fail/manifest.json"
printf '#!/usr/bin/env bash\nexit 42\n' >"$FAIL_REPO/adapters/fake-fail/install.sh"
chmod +x "$FAIL_REPO/adapters/fake-fail/install.sh"

FAIL_RC=0
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$COMB_GSD" \
  bash "$FAIL_REPO/install.sh" --uninstall --adapter fake-fail --agents-skills >"$WORK/fail-uninst.log" 2>&1 || FAIL_RC=$?
[[ "$FAIL_RC" -eq 42 ]] || fail "expected failing adapter uninstall exit 42, got $FAIL_RC"
[[ ! -e "$COMB_GSD/.agents/skills/.coco-agents-skills" ]] || fail "agents-skills cleanup skipped after adapter uninstall"

# 6c. Tampered marker entries with ../ or nested paths are refused in prune loop, and atomic relinking leaves 0 temp files.
TAMPER_HOME="$WORK/tamper-home"
mkdir -p "$TAMPER_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$TAMPER_HOME" \
  bash "$ROOT/install.sh" --agents-skills --packs gsd >"$WORK/tamper-1.log" 2>&1
ln -s "$ROOT/skills/humanizer" "$TAMPER_HOME/.agents/victim-link"
rm "$TAMPER_HOME/.agents/skills/humanizer"
ln -s "$ROOT/skills/brainstorming" "$TAMPER_HOME/.agents/skills/humanizer"
printf '../victim-link\nnested/escape\n..\n.\n' >>"$TAMPER_HOME/.agents/skills/.coco-agents-skills"

env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$TAMPER_HOME" \
  bash "$ROOT/install.sh" --agents-skills --core-only >"$WORK/tamper-2.log" 2>&1
[[ -L "$TAMPER_HOME/.agents/victim-link" ]] || fail "tampered ../victim-link marker deleted symlink outside skills dir"
[[ "$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$TAMPER_HOME/.agents/skills/humanizer")" == "$ROOT_REAL/skills/humanizer" ]] \
  || fail "atomic relink did not restore humanizer target"
[[ ! -e "$ROOT/skills/brainstorming/link" ]] || fail "relink dereferenced target directory"
stray_tmp=$(find "$TAMPER_HOME/.agents/skills" -maxdepth 1 \( -name '.coco-link*' -o -name '.coco-agents-skills.*' \))
[[ -z "$stray_tmp" ]] || fail "stray .coco-* temp entries left in skills dir: $stray_tmp"

# 7a. ln failure into a read-only dir (chmod 555) prints error to stderr and exits non-zero.
if [[ "$(id -u)" -eq 0 ]]; then
  echo "SKIP (running as root): 7a read-only skills dir"
else
  RO_HOME="$WORK/ro-home"
  RO_DIR="$RO_HOME/.agents/skills"
  mkdir -p "$RO_DIR"
  chmod 555 "$RO_DIR"
  RO_RC=0
  env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$RO_HOME" \
    bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/ro.out" 2>"$WORK/ro.err" || RO_RC=$?
  chmod 755 "$RO_DIR"
  [[ "$RO_RC" -ne 0 ]] || fail "expected non-zero exit on read-only skills dir, got 0"
  grep -Eq '^error: could not link [^:]+: .+' "$WORK/ro.err" \
    || fail "missing 'error: could not link <name>: <reason>' on stderr: $(cat "$WORK/ro.err")"
  ! grep -q "user link kept" "$WORK/ro.out" \
    || fail "read-only ln failure falsely reported 'user link kept'"
fi

# 7b. --systems as the last argument exits 2 with '--systems needs a value'.
NO_SYS_RC=0
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$WORK/nosys-home" \
  bash "$ROOT/scripts/link-agents-skills.sh" --systems >"$WORK/nosys.out" 2>"$WORK/nosys.err" || NO_SYS_RC=$?
[[ "$NO_SYS_RC" -eq 2 ]] || fail "expected exit 2 for trailing --systems, got $NO_SYS_RC"
grep -q -- "--systems needs a value" "$WORK/nosys.err" \
  || fail "missing '--systems needs a value' on stderr: $(cat "$WORK/nosys.err")"

# 7c. Invalid --systems bogus is rejected with exit 1.
BOGUS_RC=0
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$WORK/bogus-home" \
  bash "$ROOT/scripts/link-agents-skills.sh" --systems bogus >"$WORK/bogus.out" 2>"$WORK/bogus.err" || BOGUS_RC=$?
[[ "$BOGUS_RC" -eq 1 ]] || fail "expected invalid --systems bogus to be rejected with exit 1, got $BOGUS_RC"

# 7d. A user symlink pointing into the repo whose name is NOT in the marker survives a re-run.
UNMARKED_HOME="$WORK/unmarked-home"
mkdir -p "$UNMARKED_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$UNMARKED_HOME" \
  bash "$ROOT/install.sh" --agents-skills --core-only >"$WORK/unmarked-1.log" 2>&1
ln -s "$ROOT_REAL/skills/humanizer" "$UNMARKED_HOME/.agents/skills/gsd-code-review"
ln -s "$ROOT_REAL/skills/humanizer" "$UNMARKED_HOME/.agents/skills/my-repo-alias"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$UNMARKED_HOME" \
  bash "$ROOT/install.sh" --agents-skills >"$WORK/unmarked-2.log" 2>&1
grep -q "skip gsd-code-review: user link kept" "$WORK/unmarked-2.log" \
  || fail "did not report keeping unmarked repo symlink gsd-code-review"
[[ -L "$UNMARKED_HOME/.agents/skills/gsd-code-review" && "$(readlink "$UNMARKED_HOME/.agents/skills/gsd-code-review")" == "$ROOT_REAL/skills/humanizer" ]] \
  || fail "unmarked repo symlink gsd-code-review was overwritten on re-run"
! grep -qx "gsd-code-review" "$UNMARKED_HOME/.agents/skills/.coco-agents-skills" \
  || fail "unmarked repo symlink gsd-code-review was added to marker"
[[ -L "$UNMARKED_HOME/.agents/skills/my-repo-alias" && "$(readlink "$UNMARKED_HOME/.agents/skills/my-repo-alias")" == "$ROOT_REAL/skills/humanizer" ]] \
  || fail "unmarked custom repo symlink my-repo-alias did not survive re-run"

# 7e. --json --dry-run keeps stdout to valid JSON lines only, with human notes on stderr.
JSON_DRY_HOME="$WORK/json-dry-home"
mkdir -p "$JSON_DRY_HOME"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$JSON_DRY_HOME" \
  bash "$ROOT/scripts/link-agents-skills.sh" --json --dry-run >"$WORK/json-dry.out" 2>"$WORK/json-dry.err"
[[ ! -e "$JSON_DRY_HOME/.agents" ]] || fail "--json --dry-run created ~/.agents"
python3 - "$WORK/json-dry.out" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as fh:
    for lineno, raw in enumerate(fh, 1):
        line = raw.rstrip("\r\n")
        if not line:
            sys.exit(f"blank non-JSON line on stdout at line {lineno}")
        json.loads(line)
PY
grep -q "^DRY: ln -s " "$WORK/json-dry.err" \
  || fail "expected DRY notes on stderr under --json --dry-run"
grep -q "~/.agents/skills: " "$WORK/json-dry.err" \
  || fail "expected summary note on stderr under --json --dry-run"

# 7f. Relinking an existing Coco link in a read-only dir (chmod 555) reports temp-dir error, exits 1, and creates no /link.
if [[ "$(id -u)" -eq 0 ]]; then
  echo "SKIP (running as root): 7f read-only relink dir"
else
  RO_RELINK_HOME="$WORK/ro-relink-home"
  RO_RELINK_DIR="$RO_RELINK_HOME/.agents/skills"
  mkdir -p "$RO_RELINK_DIR"
  env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$RO_RELINK_HOME" \
    bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/ro-relink-init.log" 2>&1
  rm "$RO_RELINK_DIR/humanizer"
  ln -s "$ROOT_REAL/skills/brainstorming" "$RO_RELINK_DIR/humanizer"
  chmod 555 "$RO_RELINK_DIR"
  RO_RELINK_RC=0
  env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$RO_RELINK_HOME" \
    bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/ro-relink.out" 2>"$WORK/ro-relink.err" || RO_RELINK_RC=$?
  chmod 755 "$RO_RELINK_DIR"
  [[ "$RO_RELINK_RC" -eq 1 ]] || fail "expected exit 1 on read-only relink dir, got $RO_RELINK_RC"
  grep -Fq "error: could not create a temp dir in $RO_RELINK_DIR" "$WORK/ro-relink.err" \
    || fail "missing 'error: could not create a temp dir in $RO_RELINK_DIR' on stderr: $(cat "$WORK/ro-relink.err")"
  grep -Fq "error: could not write marker file: $RO_RELINK_DIR/.coco-agents-skills" "$WORK/ro-relink.err" \
    || fail "missing marker write error on stderr when FAILED_COUNT > 0: $(cat "$WORK/ro-relink.err")"
  [[ -L "$RO_RELINK_DIR/humanizer" && "$(readlink "$RO_RELINK_DIR/humanizer")" == "$ROOT_REAL/skills/brainstorming" ]] \
    || fail "read-only relink dir modified existing humanizer link"
  [[ ! -e "$RO_RELINK_DIR/link" && ! -L "$RO_RELINK_DIR/link" ]] \
    || fail "atomic_symlink leaked link inside $RO_RELINK_DIR on mktemp failure"
fi

# 7g. Relink failure when mv and python3 both fail prints replace error, exits 1, keeps old link, and skips linked count.
REAL_MV=$(command -v mv)
REAL_PY=$(command -v python3)
STUB_HOME="$WORK/stub-replace-home"
STUB_SKILLS="$STUB_HOME/.agents/skills"
mkdir -p "$STUB_SKILLS" "$WORK/stub-bin"
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$STUB_HOME" \
  bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/stub-init.log" 2>&1
INIT_LINKED=$(sed -n 's/.*: \([0-9][0-9]*\) linked.*/\1/p' "$WORK/stub-init.log")
[[ -n "$INIT_LINKED" && "$INIT_LINKED" -gt 1 ]] || fail "unexpected initial linked count in stub test: $(cat "$WORK/stub-init.log")"
rm "$STUB_SKILLS/humanizer"
ln -s "$ROOT_REAL/skills/brainstorming" "$STUB_SKILLS/humanizer"
cat >"$WORK/stub-bin/mv" <<EOF
#!/usr/bin/env bash
for arg in "\$@"; do
  case "\$arg" in
    */.coco-link.*) exit 1 ;;
  esac
done
exec "$REAL_MV" "\$@"
EOF
cat >"$WORK/stub-bin/python3" <<EOF
#!/usr/bin/env bash
for arg in "\$@"; do
  case "\$arg" in
    */.coco-link.*) exit 1 ;;
  esac
done
exec "$REAL_PY" "\$@"
EOF
chmod +x "$WORK/stub-bin/mv" "$WORK/stub-bin/python3"
STUB_RC=0
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$STUB_HOME" PATH="$WORK/stub-bin:$PATH" \
  bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/stub.out" 2>"$WORK/stub.err" || STUB_RC=$?
[[ "$STUB_RC" -eq 1 ]] || fail "expected exit 1 when mv and python3 fail, got $STUB_RC"
grep -Fq "error: could not replace $STUB_SKILLS/humanizer" "$WORK/stub.err" \
  || fail "missing 'error: could not replace $STUB_SKILLS/humanizer' on stderr: $(cat "$WORK/stub.err")"
[[ -L "$STUB_SKILLS/humanizer" && "$(readlink "$STUB_SKILLS/humanizer")" == "$ROOT_REAL/skills/brainstorming" ]] \
  || fail "old link was modified when replace failed"
STUB_LINKED=$(sed -n 's/.*: \([0-9][0-9]*\) linked.*/\1/p' "$WORK/stub.out")
[[ "$STUB_LINKED" -eq $((INIT_LINKED - 1)) ]] \
  || fail "expected linked count $((INIT_LINKED - 1)) (humanizer excluded), got ${STUB_LINKED:-empty} ($(cat "$WORK/stub.out"))"
stray_stub=$(find "$STUB_SKILLS" -maxdepth 1 -name '.coco-link*')
[[ -z "$stray_stub" ]] || fail "stray .coco-link temp entries left after failed replace: $stray_stub"

# 7h. Marker publish failure prints write error, exits non-zero, and leaves 0 stray temp marker files.
MARKER_FAIL_HOME="$WORK/marker-fail-home"
MARKER_FAIL_SKILLS="$MARKER_FAIL_HOME/.agents/skills"
mkdir -p "$MARKER_FAIL_SKILLS" "$WORK/marker-stub-bin"
cat >"$WORK/marker-stub-bin/mv" <<EOF
#!/usr/bin/env bash
for arg in "\$@"; do
  case "\$arg" in
    */.coco-agents-skills.*) exit 1 ;;
  esac
done
exec "$REAL_MV" "\$@"
EOF
chmod +x "$WORK/marker-stub-bin/mv"
MARKER_FAIL_RC=0
env -u CLAUDECODE -u AGENTS_HOME -u AGENTS_SKILLS_DIR HOME="$MARKER_FAIL_HOME" PATH="$WORK/marker-stub-bin:$PATH" \
  bash "$ROOT/scripts/link-agents-skills.sh" --core-only >"$WORK/marker-fail.out" 2>"$WORK/marker-fail.err" || MARKER_FAIL_RC=$?
[[ "$MARKER_FAIL_RC" -eq 1 ]] || fail "expected exit 1 when marker mv fails, got $MARKER_FAIL_RC"
grep -Fq "error: could not write $MARKER_FAIL_SKILLS/.coco-agents-skills" "$WORK/marker-fail.err" \
  || fail "missing 'error: could not write $MARKER_FAIL_SKILLS/.coco-agents-skills' on stderr: $(cat "$WORK/marker-fail.err")"
stray_marker=$(find "$MARKER_FAIL_SKILLS" -maxdepth 1 -name '.coco-agents-skills.*')
[[ -z "$stray_marker" ]] || fail "stray temp marker files left after failed publish: $stray_marker"

echo "~/.agents/skills: ${LINK_COUNT} links · idempotent · user folders kept · packs + dry-run clean"
