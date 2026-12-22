#!/usr/bin/env bash
# Fast self-contained verification for scripts/count-readme-claims.sh.
# Compatible with stock macOS /bin/bash (3.2) and Linux bash. Zero Python/Node/jq.
set -euo pipefail

SHELL_BIN="${BASH:-bash}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT="$ROOT/scripts/count-readme-claims.sh"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/check-readme-claims.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
pass() { echo "PASS: $*"; }

# 1. Live repository check (git mode + --no-git tarball walk mode)
out_git="$WORK/live-git.out"
"$SHELL_BIN" "$SCRIPT" --root "$ROOT" > "$out_git" 2>&1 || { cat "$out_git" >&2; fail "live git check failed"; }
grep -q "Summary: checked=" "$out_git" || fail "missing Summary line in git mode"
grep -q "failed=0" "$out_git" || fail "expected failed=0 in git mode"
pass "live repo matches README.md in git mode"

out_find="$WORK/live-find.out"
"$SHELL_BIN" "$SCRIPT" --root "$ROOT" --no-git > "$out_find" 2>&1 || { cat "$out_find" >&2; fail "live --no-git check failed"; }
grep -q "failed=0" "$out_find" || fail "expected failed=0 in --no-git mode"
pass "live repo matches README.md in --no-git tarball mode"

# 2. JSON output sanity check
json_out="$("$SHELL_BIN" "$SCRIPT" --root "$ROOT" --json)"
printf '%s\n' "$json_out" | grep -q '"skills":' || fail "missing skills key in --json"
printf '%s\n' "$json_out" | grep -q '"personas":' || fail "missing personas key in --json"
pass "--json emits structured tree counts"

# 3. Negative test: tampered README claims must fail closed (exit 1)
BAD_README="$WORK/README-bad.md"
sed \
  -e 's/badge\/skills-[0-9][0-9]*-/badge\/skills-999-/' \
  -e 's/| \*\*Engineering\*\* | [0-9][0-9]* |/| **Engineering** | 12 |/' \
  -e 's/([0-9][0-9]* adapters total)/(99 adapters total)/' \
  "$ROOT/README.md" > "$BAD_README"

bad_out="$WORK/bad.out"
set +e
"$SHELL_BIN" "$SCRIPT" --root "$ROOT" --readme "$BAD_README" > "$bad_out" 2>&1
bad_rc=$?
set -e
[ "$bad_rc" -eq 1 ] || fail "expected exit 1 on tampered README, got $bad_rc"
grep -q "FAIL .*badge skills" "$bad_out" || fail "did not flag tampered skills badge"
grep -q "FAIL .*dept engineering" "$bad_out" || fail "did not flag tampered Engineering dept row"
grep -q "FAIL .*install-note adapters" "$bad_out" || fail "did not flag tampered adapters count"
pass "tampered README fails closed and names every mismatched claim"

# 4. Synthetic fixture tree test (no .git): verifies held-persona exclusion + tree mutation detection
FIX="$WORK/fixture"
mkdir -p \
  "$FIX/skills/alpha" \
  "$FIX/skills/beta" \
  "$FIX/systems/pack1/skills/gamma" \
  "$FIX/commands/team" \
  "$FIX/agents" \
  "$FIX/systems/pack1/agents" \
  "$FIX/rules/cursor-mdc" \
  "$FIX/adapters/codex" \
  "$FIX/systems/superintelligence/ai/personas"

printf -- '---\nname: alpha\n---\n' > "$FIX/skills/alpha/SKILL.md"
printf -- '---\nname: beta\n---\n' > "$FIX/skills/beta/SKILL.md"
printf -- '---\nname: gamma\n---\n' > "$FIX/systems/pack1/skills/gamma/SKILL.md"
printf -- '# cmd\n' > "$FIX/commands/team/run.md"
printf -- '# agent\n' > "$FIX/agents/reviewer.md"
printf -- '# doc\n' > "$FIX/agents/README.md"
printf -- '# doc\n' > "$FIX/agents/PROMPT-DEFENSE.md"
printf -- '# bundle agent\n' > "$FIX/systems/pack1/agents/helper.md"
printf -- '# rule\n' > "$FIX/rules/cursor-mdc/r1.mdc"
printf -- '#!/bin/sh\n' > "$FIX/adapters/codex/install.sh"
printf -- '---\nslug: p1\nstatus: active\n---\n' > "$FIX/systems/superintelligence/ai/personas/p1.md"
printf -- '---\nslug: p2\nstatus: held\n---\n' > "$FIX/systems/superintelligence/ai/personas/p2.md"

# Expected on fixture: skills=3 (2 core + 1 bundle), cmds=43 (1 shipped across 1 ns + 42 generated /SI-* = 17 + 25*1),
# agents=2 (1 core + 1 bundle), rules=1, adapters=1, depts=1, personas=1 (p2 held excluded).
cat > "$FIX/README.md" <<'EOF'
<img src="x" alt="Coco Super Intelligence: 1 PERSONAS | 3 SKILLS | 43 COMMANDS">
The full repository holds 1 personas across 1 departments, **3 skills** and **43 commands** (1 install adapters).
Coco ships **3 skills** (2 core + 1 across bundles).
Coco delivers **43 customer-facing slash commands**: **1 shipped commands** across 1 namespaces plus **42 generated `/SI-*` commands**.
<td><h3>2</h3><sub>Specialized Agents</sub><br><small>1 Core + 1 Bundle</small></td>
<td><h3>1</h3><sub>Cross-IDE Rules</sub></td>
**1 expert personas**, organized across 1 specialized departments:
| **AI** | 1 | Focus |
EOF

fix_ok="$WORK/fix-ok.out"
"$SHELL_BIN" "$SCRIPT" --root "$FIX" --no-git > "$fix_ok" 2>&1 || { cat "$fix_ok" >&2; fail "synthetic fixture should pass"; }
grep -q "failed=0" "$fix_ok" || fail "synthetic fixture expected failed=0"
pass "synthetic fixture counts accurately and excludes status: held personas"

# Mutate fixture tree by adding a 3rd core skill without updating README -> must fail
mkdir -p "$FIX/skills/delta"
printf -- '---\nname: delta\n---\n' > "$FIX/skills/delta/SKILL.md"
fix_fail="$WORK/fix-fail.out"
set +e
"$SHELL_BIN" "$SCRIPT" --root "$FIX" --no-git > "$fix_fail" 2>&1
fix_rc=$?
set -e
[ "$fix_rc" -eq 1 ] || fail "expected exit 1 after adding untracked skill to fixture, got $fix_rc"
grep -q "FAIL .*catalog skills total" "$fix_fail" || fail "did not detect new skill drift"
pass "adding a skill without updating README fails closed (exit 1)"

# 5. Empty README fail-closed guard
EMPTY_README="$WORK/empty.md"
printf '# Empty\n' > "$EMPTY_README"
set +e
"$SHELL_BIN" "$SCRIPT" --root "$FIX" --readme "$EMPTY_README" --no-git > /dev/null 2>&1
empty_rc=$?
set -e
[ "$empty_rc" -eq 1 ] || fail "expected exit 1 on README with 0 matched claims, got $empty_rc"
pass "README with 0 matched claims fails closed (exit 1)"

echo "ALL CHECKS PASSED"
