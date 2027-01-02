#!/usr/bin/env bash
# scripts/check-personas.py: the good fixture passes, and each bad fixture fails
# naming only its own rule. Then the checker must run over the real tree without
# crashing (exit 0 or 1; real-persona failures are reported, not gated here).
# Works under bash 5 and macOS /bin/bash 3.2.
# Run from anywhere: bash tests/check-personas-test.sh
set -u
cd "$(dirname "$0")/.."

CHECK=scripts/check-personas.py
DIR=tests/fixtures/personas/edtech/personas
fail=0
fail_() { echo "  FAIL: $1"; fail=1; }
pass() { echo "  PASS: $1"; }

if out=$(python3 "$CHECK" "$DIR/good.md" 2>/dev/null); then
  pass "good.md -> exit 0"
else
  fail_ "good.md should pass, got: $out"
fi

for rule in a b c d e f g h; do
  f=$(ls "$DIR"/bad-"$rule"-*.md 2>/dev/null | head -n 1)
  if [ -z "$f" ]; then fail_ "no fixture for rule ($rule)"; continue; fi
  out=$(python3 "$CHECK" "$f" 2>/dev/null)
  rc=$?
  if [ "$rc" -ne 1 ]; then fail_ "$f: exit $rc, want 1"; continue; fi
  if ! printf '%s\n' "$out" | grep -q "($rule)"; then fail_ "$f: rule ($rule) not named: $out"; continue; fi
  if printf '%s\n' "$out" | grep -v "($rule)" | grep -q .; then fail_ "$f: other rules fired: $out"; continue; fi
  pass "$(basename "$f") -> exit 1 naming ($rule) only"
done

# Rule (j) and optout.sha256 presence/format gates in an isolated mirror tree (no env/flag override).
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/scripts" "$tmp/systems/superintelligence/templates" "$tmp/$DIR" "$tmp/docs/personas"
cp "$CHECK" "$tmp/$CHECK"
cp systems/superintelligence/templates/attribution.md "$tmp/systems/superintelligence/templates/attribution.md"
cp tests/fixtures/personas/edtech/registry.json "$tmp/tests/fixtures/personas/edtech/registry.json"
cp "$DIR/good.md" "$tmp/$DIR/good.md"

good_hash=$(python3 - "$DIR/good.md" <<'PY'
import hashlib, pathlib, re, sys
m = re.search(r"^real_name:\s*(.+)$", pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"), re.M)
norm = " ".join(m.group(1).strip().casefold().split())
print(hashlib.sha256(norm.encode("utf-8")).hexdigest())
PY
)

printf '# opted-out test row\n%s\n' "$good_hash" > "$tmp/docs/personas/optout.sha256"
out=$(cd "$tmp" && python3 "$CHECK" "$DIR/good.md" 2>/dev/null)
rc=$?
if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "(j)" \
   && ! printf '%s\n' "$out" | grep -v "(j)" | grep -q .; then
  pass "AC-3: good.md in optout.sha256 -> exit 1 naming (j) only"
else
  fail_ "AC-3: want exit 1 naming (j) only, got exit $rc: $out"
fi

printf '# comment-only opt-out list\n# no hashes\n' > "$tmp/docs/personas/optout.sha256"
if out=$(cd "$tmp" && python3 "$CHECK" "$DIR/good.md" 2>/dev/null); then
  pass "comment-only optout.sha256 -> exit 0"
else
  fail_ "comment-only optout.sha256 should pass, got: $out"
fi

rm -f "$tmp/docs/personas/optout.sha256"
out=$(cd "$tmp" && python3 "$CHECK" "$DIR/good.md" 2>"$tmp/err")
rc=$?
err=$(cat "$tmp/err")
if [ "$rc" -eq 2 ] && [ -z "$out" ] && [ -n "$err" ] \
   && [ "$(printf '%s\n' "$err" | wc -l | tr -d ' ')" -eq 1 ]; then
  pass "missing optout.sha256 -> exit 2"
else
  fail_ "missing optout.sha256: want exit 2 with 1 stderr line, got exit $rc, out='$out', err='$err'"
fi

printf '# malformed row test\nnot-a-hash\n' > "$tmp/docs/personas/optout.sha256"
out=$(cd "$tmp" && python3 "$CHECK" "$DIR/good.md" 2>"$tmp/err")
rc=$?
err=$(cat "$tmp/err")
if [ "$rc" -eq 2 ] && [ -z "$out" ] && [ -n "$err" ] \
   && ! printf '%s\n' "$err" | grep -Fq "not-a-hash"; then
  pass "malformed optout.sha256 (not-a-hash) -> exit 2 without echoing row"
else
  fail_ "malformed optout.sha256: want exit 2 without row echoed, got exit $rc, out='$out', err='$err'"
fi

# A Python traceback also exits 1, so require the summary line over every file and no traceback.
shopt -s nullglob
real=(systems/superintelligence/*/personas/*.md)
shopt -u nullglob
if [ "${#real[@]}" -eq 0 ]; then
  fail_ "glob matched no persona files; real tree was not checked"
else
  err=$(python3 "$CHECK" "${real[@]}" 2>&1 >/dev/null)
  rc=$?
  summary=$(printf '%s\n' "$err" | tr -d '\r' | grep "^check-personas: [0-9][0-9]*/${#real[@]} pass$" | tail -n 1)
  if [ "$rc" -le 1 ] && [ -n "$summary" ] \
     && ! printf '%s\n' "$err" | grep -q Traceback; then
    pass "real tree checked: $summary"
  else
    fail_ "real tree run crashed (exit $rc): $err"
  fi
fi

# Rules (i)-(k), --all and the offline --links safety cases.
if python3 tests/check-personas-rules-test.py; then
  pass "rules (i)-(k), --all and --links cases"
else
  fail_ "tests/check-personas-rules-test.py failed"
fi

[ "$fail" -eq 0 ] && echo "check-personas-test: all passed" || echo "check-personas-test: FAILED"
exit "$fail"
