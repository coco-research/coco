#!/usr/bin/env bash
# Hermetic tests for scripts/persona-batch-check.sh (0 network calls).
# Works under bash 5 and macOS /bin/bash 3.2.
# Run from anywhere: bash tests/check-persona-batch-check.sh
set -u

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT" || exit 1

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/persona-batch-test.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

STUB_BIN="$TMP_DIR/bin"
mkdir -p "$STUB_BIN"

REAL_PYTHON3="$(command -v python3)"
if [ -z "$REAL_PYTHON3" ]; then
  echo "FAIL: python3 not found"
  exit 1
fi

cat > "$STUB_BIN/python3" <<EOF
#!/usr/bin/env bash
set -u
has_check_personas=0
has_links=0
has_router=0
for arg in "\$@"; do
  case "\$arg" in
    *scripts/check-personas.py) has_check_personas=1 ;;
    --links) has_links=1 ;;
    *evals/routing/check_regression.py) has_router=1 ;;
  esac
done
# Plain scripts/check-personas.py (without --links) falls through to REAL_PYTHON3 so the real offline checker runs.
if [ "\$has_check_personas" -eq 1 ] && [ "\$has_links" -eq 1 ]; then
  rc="\${STUB_LINKS_RC:-0}"
  if [ "\$rc" -ne 0 ]; then
    echo "stubbed link check failure" >&2
  fi
  exit "\$rc"
fi
if [ "\$has_router" -eq 1 ]; then
  rc="\${STUB_ROUTER_RC:-0}"
  if [ "\$rc" -ne 0 ]; then
    echo "REGRESSION: top-1 0.800 < previous 0.900 - 0.02"
  fi
  exit "\$rc"
fi
exec "$REAL_PYTHON3" "\$@"
EOF

cat > "$STUB_BIN/curl" <<'EOF'
#!/usr/bin/env bash
set -u
if [ -n "${STUB_CURL_MARKER:-}" ]; then
  printf 'called\n' > "$STUB_CURL_MARKER"
fi
exit "${STUB_CURL_RC:-0}"
EOF

chmod +x "$STUB_BIN/python3" "$STUB_BIN/curl"

export PATH="$STUB_BIN:$PATH"

fail=0
pass() { echo "  PASS: $1"; }
fail_() { echo "  FAIL: $1"; fail=1; }

assert_line_count() {
  local out="$1"
  local want="$2"
  local label="$3"
  local got
  got=$(printf '%s\n' "$out" | wc -l | tr -d ' ')
  if [ "$got" -ne "$want" ]; then
    fail_ "$label: expected $want lines, got $got"
    printf '%s\n' "$out" | sed 's/^/    | /'
    return 1
  fi
  return 0
}

make_temp_repo() {
  local dst="$1"
  mkdir -p "$dst/scripts" "$dst/tests" "$dst/evals/routing" "$dst/agents"
  cp scripts/persona-batch-check.sh "$dst/scripts/"
  cp scripts/check-personas.py "$dst/scripts/"
  cp scripts/sync-counts.py "$dst/scripts/"
  cp tests/check-count-sync.py "$dst/tests/"
  cp evals/routing/check_regression.py "$dst/evals/routing/"
  cp -R docs "$dst/docs"
  cp README.md package.json "$dst/"
  cp agents/README.md "$dst/agents/"
  cp -R systems "$dst/systems"
  local places rel
  if ! places=$("$REAL_PYTHON3" - <<'PY'
import importlib.util, sys
spec = importlib.util.spec_from_file_location("sync_counts", "scripts/sync-counts.py")
if spec is None or spec.loader is None:
    sys.exit(1)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
paths = sorted({p[0] for p in mod.PLACES})
if not paths or any(not p for p in paths):
    sys.exit(1)
print("\n".join(paths))
PY
  ); then
    echo "FAIL: could not load PLACES from scripts/sync-counts.py" >&2
    exit 1
  fi
  [ -n "$places" ] || { echo "FAIL: empty PLACES list" >&2; exit 1; }
  while IFS= read -r rel; do
    [ -f "$rel" ] || { echo "FAIL: missing PLACES source file: $rel" >&2; exit 1; }
    mkdir -p -- "$dst/$(dirname "$rel")" || exit 1
    cp -- "$rel" "$dst/$rel" || exit 1
  done <<< "$places"
}

# Pick two existing files from a clean department dynamically.
shopt -s nullglob
gtm_files=(systems/superintelligence/gtm/personas/*.md)
shopt -u nullglob
if [ "${#gtm_files[@]}" -lt 2 ]; then
  echo "FAIL: fewer than 2 persona files in systems/superintelligence/gtm/personas/"
  exit 1
fi
clean_f1="${gtm_files[0]}"
clean_f2="${gtm_files[1]}"

# Choose shell list: always bash on PATH, plus /bin/bash only when it is a different binary.
shells_to_test=("bash")
bash_on_path="$(command -v bash)"
if [ -x "/bin/bash" ] && ! [ "$bash_on_path" -ef /bin/bash ]; then
  shells_to_test[${#shells_to_test[@]}]="/bin/bash"
fi

for sh_bin in "${shells_to_test[@]}"; do
  echo "=== Testing with $sh_bin ==="

  # Case 1: Clean department's two existing files -> 4 ok lines, exit 0
  out=$(STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  want_ok=$(printf 'ok checker\nok links\nok router-eval\nok count-sync')
  if [ "$rc" -eq 0 ] && [ "$out" = "$want_ok" ]; then
    pass "[$sh_bin] clean dept two files -> 4 ok lines, exit 0"
  else
    fail_ "[$sh_bin] clean dept case failed (rc=$rc)"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 2: Planted bad fixture in an isolated temp repo copy -> FAIL checker, exit 1
  repo_copy="$TMP_DIR/repo-$RANDOM"
  make_temp_repo "$repo_copy"
  cp tests/fixtures/personas/edtech/personas/bad-a-frontmatter.md \
    "$repo_copy/systems/superintelligence/gtm/personas/planted-bad.md"

  out=$(cd "$repo_copy" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm systems/superintelligence/gtm/personas/planted-bad.md 2>&1)
  rc=$?
  if [ "$rc" -ne 1 ]; then
    fail_ "[$sh_bin] planted bad fixture expected exit 1, got $rc"
  elif assert_line_count "$out" 4 "[$sh_bin] planted bad fixture"; then
    l1=$(printf '%s\n' "$out" | sed -n '1p')
    l2=$(printf '%s\n' "$out" | sed -n '2p')
    l3=$(printf '%s\n' "$out" | sed -n '3p')
    l4=$(printf '%s\n' "$out" | sed -n '4p')
    case "$l1" in
      "FAIL checker: "*)
        if [ "$l2" = "ok links" ] && [ "$l3" = "ok router-eval" ] && [ "$l4" = "ok count-sync" ]; then
          pass "[$sh_bin] planted bad fixture -> FAIL checker, exit 1"
        else
          fail_ "[$sh_bin] unexpected lines 2-4 on planted bad fixture: $l2 | $l3 | $l4"
        fi
        ;;
      *)
        fail_ "[$sh_bin] line 1 did not start with 'FAIL checker: ': $l1"
        ;;
    esac
  fi

  # Case 2b: Links failure (STUB_LINKS_RC!=0) -> FAIL links, exit 1
  out=$(STUB_LINKS_RC=1 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  want_links_fail=$(printf 'ok checker\nFAIL links: stubbed link check failure\nok router-eval\nok count-sync')
  if [ "$rc" -eq 1 ] && [ "$out" = "$want_links_fail" ]; then
    pass "[$sh_bin] links stub failure -> FAIL links, exit 1"
  else
    fail_ "[$sh_bin] links stub failure case failed (rc=$rc)"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 3a: No embed host -> FAIL router-eval: no embed host, exit 1
  out=$(STUB_LINKS_RC=0 STUB_CURL_RC=7 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:9/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  want_no_embed=$(printf 'ok checker\nok links\nFAIL router-eval: no embed host\nok count-sync')
  if [ "$rc" -eq 1 ] && [ "$out" = "$want_no_embed" ]; then
    pass "[$sh_bin] no embed host -> FAIL router-eval: no embed host, exit 1"
  else
    fail_ "[$sh_bin] no embed host case failed (rc=$rc)"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 3b: Embed host up, router regression failure (STUB_ROUTER_RC!=0) -> FAIL router-eval: <reason>, exit 1
  out=$(STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=1 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  want_router_fail=$(printf 'ok checker\nok links\nFAIL router-eval: REGRESSION: top-1 0.800 < previous 0.900 - 0.02\nok count-sync')
  if [ "$rc" -eq 1 ] && [ "$out" = "$want_router_fail" ]; then
    pass "[$sh_bin] router regression stub failure -> FAIL router-eval: <reason>, exit 1"
  else
    fail_ "[$sh_bin] router regression stub failure failed (rc=$rc)"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 3c: Stale count in temp repo copy -> FAIL count-sync, exit 1 (real repo untouched)
  sync_repo_copy="$TMP_DIR/sync-repo-$RANDOM"
  make_temp_repo "$sync_repo_copy"
  "$REAL_PYTHON3" - "$sync_repo_copy/README.md" <<'PY'
import pathlib, re, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
new_txt, n = re.subn(r"badge/personas-\d+-", "badge/personas-9999-", txt, count=1)
assert n == 1, "expected personas badge in README.md"
p.write_text(new_txt, encoding="utf-8")
PY
  out=$(cd "$sync_repo_copy" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  if [ "$rc" -ne 1 ]; then
    fail_ "[$sh_bin] count-sync failure expected exit 1, got $rc"
  elif assert_line_count "$out" 4 "[$sh_bin] count-sync failure"; then
    l1=$(printf '%s\n' "$out" | sed -n '1p')
    l2=$(printf '%s\n' "$out" | sed -n '2p')
    l3=$(printf '%s\n' "$out" | sed -n '3p')
    l4=$(printf '%s\n' "$out" | sed -n '4p')
    case "$l4" in
      "FAIL count-sync: "*)
        if [ "$l1" = "ok checker" ] && [ "$l2" = "ok links" ] && [ "$l3" = "ok router-eval" ]; then
          pass "[$sh_bin] stale count in temp repo -> FAIL count-sync, exit 1"
        else
          fail_ "[$sh_bin] unexpected lines 1-3 on count-sync failure: $l1 | $l2 | $l3"
        fi
        ;;
      *)
        fail_ "[$sh_bin] line 4 did not start with 'FAIL count-sync: ': $l4"
        ;;
    esac
  fi

  # Case 3d: Non-local COCO_EMBED_URL -> FAIL router-eval: non-local embed host, exit 1, zero curl call
  marker_nonlocal="$TMP_DIR/curl-nonlocal-$RANDOM"
  out=$(STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 STUB_CURL_MARKER="$marker_nonlocal" \
    COCO_EMBED_URL="http://example.com:8080/embed" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  want_nonlocal=$(printf 'ok checker\nok links\nFAIL router-eval: non-local embed host\nok count-sync')
  if [ "$rc" -eq 1 ] && [ "$out" = "$want_nonlocal" ] && [ ! -e "$marker_nonlocal" ]; then
    pass "[$sh_bin] non-local COCO_EMBED_URL -> refused with exit 1 and 0 curl calls"
  else
    fail_ "[$sh_bin] non-local COCO_EMBED_URL failed (rc=$rc, marker=$([ -e "$marker_nonlocal" ] && echo exists || echo absent))"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 3e: Local COCO_EMBED_URL (127.0.0.1:<port>) -> passes localhost guard and reaches curl stub
  marker_local="$TMP_DIR/curl-local-$RANDOM"
  out=$(STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 STUB_CURL_MARKER="$marker_local" \
    COCO_EMBED_URL="http://127.0.0.1:19999/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$clean_f2" 2>&1)
  rc=$?
  if [ "$rc" -eq 0 ] && [ "$out" = "$want_ok" ] && [ -f "$marker_local" ]; then
    pass "[$sh_bin] local 127.0.0.1 COCO_EMBED_URL -> passes localhost guard and reaches curl stub"
  else
    fail_ "[$sh_bin] local COCO_EMBED_URL failed (rc=$rc, marker=$([ -e "$marker_local" ] && echo exists || echo absent))"
    printf '%s\n' "$out" | sed 's/^/    | /'
  fi

  # Case 4a: Wrong <dept> -> exit 2 (exact message, dept text not echoed)
  bad_dept="sentinel-invalid-dept-888"
  out=$("$sh_bin" scripts/persona-batch-check.sh "$bad_dept" "$clean_f1" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid department at argument 1" ]; then
    pass "[$sh_bin] wrong dept -> exit 2 with exact message"
  else
    fail_ "[$sh_bin] wrong dept failed (rc=$rc): $out"
  fi

  # Case 4b: Non-dept subdir under systems/superintelligence (scripts) -> exit 2
  out=$("$sh_bin" scripts/persona-batch-check.sh scripts "$clean_f1" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid department at argument 1" ]; then
    pass "[$sh_bin] non-dept subdir 'scripts' -> exit 2 with exact message"
  else
    fail_ "[$sh_bin] non-dept subdir 'scripts' expected exit 2, got $rc: $out"
  fi

  # Case 4c: Path outside personas/, non-existent file, directory, wrong dept, non-.md, symlink outside -> exit 2, exact position message
  sentinel_rel="../sentinel-traversal-777.md"
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$sentinel_rel" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 3" ]; then
    pass "[$sh_bin] traversal path at arg 3 -> exit 2 naming exact position 3"
  else
    fail_ "[$sh_bin] traversal path failed (rc=$rc): $out"
  fi

  sentinel_abs="/tmp/sentinel-abs-777.md"
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm "$sentinel_abs" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 2" ]; then
    pass "[$sh_bin] absolute outside path at arg 2 -> exit 2 naming exact position 2"
  else
    fail_ "[$sh_bin] absolute outside path failed (rc=$rc): $out"
  fi

  sentinel_wrong_dept="systems/superintelligence/ai/personas/sentinel-other-dept-777.md"
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm "$sentinel_wrong_dept" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 2" ]; then
    pass "[$sh_bin] wrong dept file path at arg 2 -> exit 2 naming exact position 2"
  else
    fail_ "[$sh_bin] wrong dept file path failed (rc=$rc): $out"
  fi

  sentinel_ext="systems/superintelligence/gtm/personas/sentinel-not-md-777.txt"
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm "$sentinel_ext" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 2" ]; then
    pass "[$sh_bin] non-.md file at arg 2 -> exit 2 naming exact position 2"
  else
    fail_ "[$sh_bin] non-.md file failed (rc=$rc): $out"
  fi

  sentinel_missing="systems/superintelligence/gtm/personas/sentinel-does-not-exist-777.md"
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm "$clean_f1" "$sentinel_missing" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 3" ]; then
    pass "[$sh_bin] non-existent file at arg 3 -> exit 2 naming exact position 3"
  else
    fail_ "[$sh_bin] non-existent file failed (rc=$rc): $out"
  fi

  mkdir -p "$repo_copy/systems/superintelligence/gtm/personas/dir-not-file.md"
  out=$(cd "$repo_copy" && "$sh_bin" scripts/persona-batch-check.sh gtm systems/superintelligence/gtm/personas/dir-not-file.md 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 2" ]; then
    pass "[$sh_bin] directory ending in .md at arg 2 -> exit 2 naming exact position 2"
  else
    fail_ "[$sh_bin] directory ending in .md failed (rc=$rc): $out"
  fi

  # Symlink inside personas/ pointing outside
  sym_outside="$TMP_DIR/sentinel-sym-target-777.md"
  echo "outside" > "$sym_outside"
  ln -sf "$sym_outside" "$repo_copy/systems/superintelligence/gtm/personas/sym-escape.md"
  out=$(cd "$repo_copy" && "$sh_bin" scripts/persona-batch-check.sh gtm systems/superintelligence/gtm/personas/sym-escape.md 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "error: invalid file path at argument 2" ]; then
    pass "[$sh_bin] symlink pointing outside personas/ -> exit 2 naming exact position 2"
  else
    fail_ "[$sh_bin] symlink outside failed (rc=$rc): $out"
  fi

  # Missing file args -> exit 2
  out=$("$sh_bin" scripts/persona-batch-check.sh gtm 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && [ "$out" = "usage: persona-batch-check.sh <dept> <file...>" ]; then
    pass "[$sh_bin] missing file arg -> exit 2 with exact usage"
  else
    fail_ "[$sh_bin] missing file arg expected exit 2, got $rc: $out"
  fi

  # Cases 5a-5j: Synthetic date-gate fixture (made-up person, fixed pinned date, 0 network)
  date_repo="$TMP_DIR/date-repo-$RANDOM"
  make_temp_repo "$date_repo"
  "$REAL_PYTHON3" - "$date_repo/systems/superintelligence/gtm/registry.json" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
data = json.loads(p.read_text(encoding="utf-8"))
data["personas"]["maya-kestrel"] = {"slug": "maya-kestrel", "cell": "demand-generation"}
p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY

  write_synth_persona() {
    local dst_md="$1"
    local aff_line="$2"
    local sig1_date="$3"
    local sig2_date="$4"
    local sig2_block=""
    if [ "$sig2_date" = "__UNDATED__" ]; then
      sig2_block=$(printf '  - title: "Kestrel on Synthetic Metrics"\n    url: https://example.invalid/post-2')
    else
      sig2_block=$(printf '  - title: "Kestrel on Synthetic Metrics"\n    date: "%s"\n    url: https://example.invalid/post-2' "$sig2_date")
    fi
    cat > "$dst_md" <<EOF
---
slug: maya-kestrel
teams: [gtm-super-intelligence]
home_team: gtm-super-intelligence
cell: demand-generation
cell_role: specialist
real_name: Maya Kestrel
archetype: Synthetic pricing analyst used strictly for offline test verification
status: active
affiliations_2026:
  - Northstar Labs (Principal Analyst)
past_affiliations:
  - ${aff_line}
domains:
  - synthetic demand modeling
signature_moves:
  - Model unit economics before scaling spend
public_stances:
  - stance: "Synthetic cohorts should be tested against fixed baselines."
    evidence_url: https://example.invalid/bio
voice_style: Clear analytical style. [extrapolated]
confidence: 0.9
sources:
  - https://example.invalid/bio
  - https://example.invalid/1999.01234
  - https://example.invalid/post-1
  - https://example.invalid/post-2
canonical_works:
  - title: "Synthetic Demand Guide"
    kind: book
    year: 2022
    url: https://example.invalid/bio
recent_signal_12mo:
  - title: "Kestrel Releases Synthetic Benchmark"
    date: "${sig1_date}"
    url: https://example.invalid/post-1
${sig2_block}
---

# Maya Kestrel

> *Illustrative AI persona — not affiliated with or endorsed by the person named. Synthesized from public writings, talks, and documented positions.*

Maya Kestrel leads synthetic demand analysis at Northstar Labs.
EOF
  }

  synth_md="$date_repo/systems/superintelligence/gtm/personas/maya-kestrel.md"
  ev_base="$TMP_DIR/date-ev-$RANDOM"
  mkdir -p "$ev_base/maya-kestrel"

  write_synth_claims() {
    local app_quote="$1"
    cat > "$ev_base/maya-kestrel/claims.tsv" <<EOF
c01	Harbor Institute appointment	https://example.invalid/bio	${app_quote}
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
EOF
  }

  write_synth_manifest() {
    cat > "$ev_base/manifest.tsv"
  }

  # Case 5a (GREEN): single exact range (two-digit end year expanded) + in-window full dates
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2025-06-15"
  write_synth_claims "Senior Fellow at Harbor Institute, 2018-21"
  write_synth_manifest <<'EOF'
2026-06-15T12:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
EOF
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 0 ] \
     && printf '%s\n' "$out" | grep -q "^ok dates$" \
     && printf '%s\n' "$out" | grep -q "pinned_date=2026-06-15" \
     && printf '%s\n' "$out" | grep -q "checked=4 failed=0"; then
    pass "[$sh_bin] date gate GREEN: exact range + in-window full date -> exit 0"
  else
    fail_ "[$sh_bin] date gate GREEN exact case failed (rc=$rc): $out"
  fi

  # Case 5b (GREEN): two-date manifest span uses latest date (2026-06-15, not 2026-06-10) + spaced en-dash
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-06-12" "2025-06-15"
  write_synth_claims "Senior Fellow at Harbor Institute, 2018 – 2021"
  write_synth_manifest <<'EOF'
2026-06-10T09:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
2026-06-10T09:01:00Z	maya-kestrel	post1.html	https://example.invalid/post-1	200	https://example.invalid/post-1	text/html	100
2026-06-15T12:00:00Z	maya-kestrel	post2.html	https://example.invalid/post-2	200	https://example.invalid/post-2	text/html	100
EOF
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 0 ] \
     && printf '%s\n' "$out" | grep -q "^ok dates$" \
     && printf '%s\n' "$out" | grep -q "pinned_date=2026-06-15" \
     && printf '%s\n' "$out" | grep -q "2026-06-10" \
     && printf '%s\n' "$out" | grep -q "2026-06-15"; then
    pass "[$sh_bin] date gate GREEN: two-date manifest span uses latest date -> exit 0"
  else
    fail_ "[$sh_bin] date gate GREEN two-date span failed (rc=$rc): $out"
  fi

  # Case 5c (RED): stretched range (2018-2023 vs quote 2018-2021)
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2023)" "2026-04-10" "2026-05-01"
  write_synth_claims "Senior Fellow at Harbor Institute, 2018-2021"
  write_synth_manifest <<'EOF'
2026-06-15T12:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
EOF
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -q "2018-2023"; then
    pass "[$sh_bin] date gate RED: stretched range fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED stretched range failed (rc=$rc): $out"
  fi

  # Case 5d (RED): quote holding two appointments
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  write_synth_claims "Senior Fellow, 2018-2021; Director, 2021-2024"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -q "2018-2021"; then
    pass "[$sh_bin] date gate RED: quote with two appointments fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED two-appointment quote failed (rc=$rc): $out"
  fi

  # Case 5e (RED): recent_signal_12mo item 4 days before cutoff (2025-06-11 vs cutoff 2025-06-15)
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2025-06-11"
  write_synth_claims "Senior Fellow at Harbor Institute, 2018-2021"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -q "2025-06-11"; then
    pass "[$sh_bin] date gate RED: item 4 days before cutoff fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED 4-days-before-cutoff failed (rc=$rc): $out"
  fi

  # Case 5f (RED): straddling month (2025-06 against cutoff 2025-06-15)
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2025-06"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -q "2025-06"; then
    pass "[$sh_bin] date gate RED: straddling month fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED straddling month failed (rc=$rc): $out"
  fi

  # Case 5g (RED): undated recent_signal_12mo item
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "__UNDATED__"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -qi "undated"; then
    pass "[$sh_bin] date gate RED: undated recent item fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED undated item failed (rc=$rc): $out"
  fi

  # Case 5g2 (RED): year-only recent_signal_12mo item
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates:" && printf '%s\n' "$out" | grep -q "year-only date 2026"; then
    pass "[$sh_bin] date gate RED: year-only recent item fails -> exit 1"
  else
    fail_ "[$sh_bin] date gate RED year-only item failed (rc=$rc): $out"
  fi

  # Case 5h (RED): missing manifest.tsv -> fails closed with "no pinned date"
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  rm -f "$ev_base/manifest.tsv"
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates: no pinned date$"; then
    pass "[$sh_bin] date gate RED: missing manifest -> FAIL dates: no pinned date, exit 1"
  else
    fail_ "[$sh_bin] date gate RED missing manifest failed (rc=$rc): $out"
  fi

  # Case 5i (RED): manifest with no HTTP 200 rows -> fails closed with "no pinned date"
  write_synth_manifest <<'EOF'
2026-06-15T12:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	404	https://example.invalid/bio	text/html	0
2026-06-15T12:01:00Z	maya-kestrel	post1.html	https://example.invalid/post-1	403	https://example.invalid/post-1	text/html	0
EOF
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates: no pinned date$"; then
    pass "[$sh_bin] date gate RED: manifest with no 200 rows -> FAIL dates: no pinned date, exit 1"
  else
    fail_ "[$sh_bin] date gate RED no-200 manifest failed (rc=$rc): $out"
  fi

  # Case 5j (RED): manifest with an unparseable date row -> fails closed with "no pinned date"
  write_synth_manifest <<'EOF'
2026-06-15T12:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
not-a-date	maya-kestrel	post1.html	https://example.invalid/post-1	200	https://example.invalid/post-1	text/html	100
EOF
  out=$(cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
    COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
    "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm systems/superintelligence/gtm/personas/maya-kestrel.md 2>&1)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL dates: no pinned date$"; then
    pass "[$sh_bin] date gate RED: unparseable manifest date row -> FAIL dates: no pinned date, exit 1"
  else
    fail_ "[$sh_bin] date gate RED unparseable date row failed (rc=$rc): $out"
  fi
done

if [ "$fail" -eq 0 ]; then
  echo "check-persona-batch-check: all passed"
else
  echo "check-persona-batch-check: FAILED"
fi
exit "$fail"
