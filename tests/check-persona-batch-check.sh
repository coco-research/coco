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
    cat > "$ev_base/maya-kestrel/carries.tsv" <<EOF
c01	other	
c02	other	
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

  # Cases 6a-6k: Synthetic carry-gate fixture (made-up persons, 0 network)
  write_synth_manifest <<'EOF'
2026-06-15T12:00:00Z	maya-kestrel	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
2026-06-15T12:01:00Z	clara-mendez	bio.html	https://example.invalid/bio	200	https://example.invalid/bio	text/html	100
EOF
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"

  run_carry_case() {
    local slug_path="$1"
    cd "$date_repo" && STUB_LINKS_RC=0 STUB_CURL_RC=0 STUB_ROUTER_RC=0 \
      COCO_EMBED_URL="http://127.0.0.1:11434/v1/embeddings" \
      "$sh_bin" scripts/persona-batch-check.sh --evidence-dir "$ev_base" gtm "$slug_path" 2>&1
  }

  # Case 6a (RED, rule 3): authorship from a copyright footer quote
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Newsletter co-author	https://example.invalid/bio	© 2026 Maya Kestrel and Jonas Reid
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	authorship	Maya Kestrel and Jonas Reid
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 3\] row=c03"; then
    pass "[$sh_bin] carry RED (rule 3): copyright footer authorship fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 3 failed (rc=$rc): $out"
  fi

  # Case 6b (RED, rule 4): authorship span missing surname exits 1
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Report authorship	https://example.invalid/bio	Advisory Panel on Synthetic Forecasting Report
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	authorship	Advisory Panel on Synthetic Forecasting
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 4\] row=c03 authorship span missing surname Kestrel"; then
    pass "[$sh_bin] carry RED (rule 4): authorship span without surname fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 4 authorship failed (rc=$rc): $out"
  fi

  # Case 6b2 (GREEN, rule 4): role span missing surname exits 0 and prints WARN + role_warns=1
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	role	Advisory Panel on Synthetic Forecasting
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$" && printf '%s\n' "$out" | grep -q "^carry: role_warns=1$" \
     && printf '%s\n' "$out" | grep -q "^carry: WARN .*maya-kestrel.md:- \[rule 4\] row=c03 role span missing surname Kestrel$"; then
    pass "[$sh_bin] carry GREEN (rule 4): role span without surname warns only -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN rule 4 role warn failed (rc=$rc): $out"
  fi

  # Case 6c (RED, rule 2): authorship row with span NONE
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Package authorship	https://example.invalid/bio	Northstar Utilities: synthetic cohort toolkit
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	authorship	NONE
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 2\] row=c03"; then
    pass "[$sh_bin] carry RED (rule 2): authorship with NONE span fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 2 NONE failed (rc=$rc): $out"
  fi

  # #671: recent_signal_12mo list boundaries, pinned to 2026-06-15.
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Signal year	https://example.invalid/bio	Published a forecasting report in 2025.
EOF
  printf 'c01\tother\t\nc02\tother\t\nc03\tother\t\n' > "$ev_base/maya-kestrel/carries.tsv"
  check_signal_case() {
    local label="$1" want_rc="$2" counts="$3" want_pat="$4" layout="$5"
    write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "$6" "${7:-2025-06-16}"
    "$REAL_PYTHON3" - "$synth_md" "$layout" <<'PY'
import pathlib, sys, textwrap
p = pathlib.Path(sys.argv[1])
head, rest = p.read_text(encoding="utf-8").split("recent_signal_12mo:\n", 1)
block, tail = rest.split("\n---\n", 1)
layout = sys.argv[2]
if layout != "indented":
    block = textwrap.dedent(block)
if layout == "comment":
    first, expired = block.split("\n- title:", 1)
    second = first.replace("Kestrel Releases Synthetic Benchmark", "Kestrel Publishes Forecasting Report").replace("/post-1", "/bio")
    block = first + "\n" + second + "\n# Another signal\n- title:" + expired
elif layout == "sibling":
    block += "\n-name: 1999"
p.write_text(head + "recent_signal_12mo:\n" + block + "\n---\n" + tail, encoding="utf-8")
PY
    out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
    rc=$?
    if [ "$rc" -eq "$want_rc" ] && printf '%s\n' "$out" | grep -q '^dates: pinned_date=2026-06-15 ' \
       && ! printf '%s\n' "$out" | grep '^FAIL ' | grep -qv '^FAIL dates:' \
       && printf '%s\n' "$out" | grep -qF " b=$counts)" && printf '%s\n' "$out" | grep -q "$want_pat"; then
      pass "[$sh_bin] dates: $label"
    else
      fail_ "[$sh_bin] dates: $label failed (rc=$rc): $out"
    fi
  }

  for layout in indented zero-indent; do
    check_signal_case "$layout expired signal" 1 2/1 '\[b\] out of window 2025-06-14' "$layout" "2025-06-14"
    check_signal_case "$layout inclusive cutoff" 0 2/0 '^ok dates$' "$layout" "2025-06-15"
  done
  check_signal_case 'flush-left comment between signals' 1 3/1 '\[b\] out of window 2025-06-14' comment "2025-06-15" "2025-06-14"
  check_signal_case 'dash-prefixed sibling key stays in check (a)' 1 2/0 '\[a\] unmatched .*1999' sibling "2025-06-15"

  # Case 6d (RED, rule 5): frontmatter title with year tied to "taught ... since" span
  write_synth_persona "$synth_md" "Harbor University (Professor of Forecasting, since 2016)" "2026-04-10" "2026-05-01"
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor teaching since 2016	https://example.invalid/bio	Maya Kestrel is Professor of Forecasting at Harbor University, where she has taught at Harbor since 2016.
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	dated-title	taught at Harbor since 2016
c02	other	
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "maya-kestrel.md:13 \[rule 5\] row=c01"; then
    pass "[$sh_bin] carry RED (rule 5): dated-title mismatch on frontmatter title line fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 5 failed (rc=$rc): $out"
  fi

  # Case 6e (RED, rule 2): non-verbatim span (case difference counts)
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Byline credit	https://example.invalid/bio	By Maya Kestrel, Principal Analyst
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	authorship	by maya kestrel
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 2\] row=c03"; then
    pass "[$sh_bin] carry RED (rule 2): non-verbatim span fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 2 non-verbatim failed (rc=$rc): $out"
  fi

  # Case 6f (RED, rule 1): claims row with no carries line
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Untagged claim	https://example.invalid/bio	Northstar Labs synthetic benchmark note
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 1\] row=c03"; then
    pass "[$sh_bin] carry RED (rule 1): missing carries line fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 1 failed (rc=$rc): $out"
  fi

  # Case 6g (GREEN): byline authorship row
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Byline authorship	https://example.invalid/bio	By Maya Kestrel, Principal Analyst
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	authorship	By Maya Kestrel
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN: byline authorship passes -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN byline authorship failed (rc=$rc): $out"
  fi

  # Case 6h (GREEN): role naming the person
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Role at Northstar	https://example.invalid/bio	Maya Kestrel serves as Principal Analyst at Northstar Labs.
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	role	Maya Kestrel serves as Principal Analyst
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN: role naming person passes -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN role failed (rc=$rc): $out"
  fi

  # Case 6i (GREEN): dated title printed as one span in the line
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Maya Kestrel served as Senior Fellow at Harbor Institute, 2018-21.
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	dated-title	Senior Fellow at Harbor Institute, 2018-21
c02	other	
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN: dated-title one-span match passes -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN dated-title failed (rc=$rc): $out"
  fi

  # Case 6j (GREEN): row of kind other
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN: kind other passes -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN other failed (rc=$rc): $out"
  fi

  # Case 6k (GREEN): accented surname in real_name (with Jr. suffix stripped + uppercase possessive match)
  "$REAL_PYTHON3" - "$date_repo/systems/superintelligence/gtm/registry.json" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
data = json.loads(p.read_text(encoding="utf-8"))
data["personas"]["clara-mendez"] = {"slug": "clara-mendez", "cell": "demand-generation"}
p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY
  accent_md="$date_repo/systems/superintelligence/gtm/personas/clara-mendez.md"
  sed -e 's/^slug: maya-kestrel$/slug: clara-mendez/' \
      -e 's/^real_name: Maya Kestrel$/real_name: "Clara Méndez, Jr."/' \
      -e 's/# Maya Kestrel/# Clara Méndez/' \
      -e 's/Maya Kestrel/Clara Méndez/g' \
      -e 's/Kestrel/Méndez/g' \
      "$synth_md" > "$accent_md"
  mkdir -p "$ev_base/clara-mendez"
  cat > "$ev_base/clara-mendez/claims.tsv" <<'EOF'
c01	Harbor Institute appointment	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Canonical book year	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Accented credit	https://example.invalid/bio	MÉNDEZ's synthetic demand brief was adopted by Northstar Labs.
EOF
  cat > "$ev_base/clara-mendez/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	credit	MÉNDEZ's synthetic demand brief
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/clara-mendez.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN: accented surname with Jr. suffix and uppercase possessive passes -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN accented surname failed (rc=$rc): $out"
  fi

  # Cases 6l-6m (Rule 4 NFKD diacritic fold): accented real_name Lucía Ortíz vs ASCII Ortiz (GREEN) and Ortega (RED)
  "$REAL_PYTHON3" - "$date_repo/systems/superintelligence/gtm/registry.json" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
data = json.loads(p.read_text(encoding="utf-8"))
data["personas"]["lucia-ortiz"] = {"slug": "lucia-ortiz", "cell": "demand-generation"}
p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY
  ortiz_md="$date_repo/systems/superintelligence/gtm/personas/lucia-ortiz.md"
  sed -e 's/^slug: maya-kestrel$/slug: lucia-ortiz/' \
      -e 's/^real_name: Maya Kestrel$/real_name: "Lucía Ortíz"/' \
      -e 's/# Maya Kestrel/# Lucía Ortíz/' \
      -e 's/Maya Kestrel/Lucía Ortíz/g' \
      -e 's/Kestrel/Ortíz/g' \
      "$synth_md" > "$ortiz_md"
  mkdir -p "$ev_base/lucia-ortiz"
  printf '2026-06-15T12:02:00Z\tlucia-ortiz\tbio.html\thttps://example.invalid/bio\t200\thttps://example.invalid/bio\ttext/html\t100\n' >> "$ev_base/manifest.tsv"
  printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\nc03\tPaper\thttps://example.invalid/bio\tBy Lucia Ortiz, Synthetic Forecasting Review\n' > "$ev_base/lucia-ortiz/claims.tsv"
  printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Lucia Ortiz\n' > "$ev_base/lucia-ortiz/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/lucia-ortiz.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN (rule 4 fold): accented real_name Lucía Ortíz matches ASCII Ortiz -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN rule 4 fold failed (rc=$rc): $out"
  fi

  printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\nc03\tPaper\thttps://example.invalid/bio\tBy Lucia Ortega, Synthetic Forecasting Review\n' > "$ev_base/lucia-ortiz/claims.tsv"
  printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Lucia Ortega\n' > "$ev_base/lucia-ortiz/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/lucia-ortiz.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 4\] row=c03"; then
    pass "[$sh_bin] carry RED (rule 4 fold): accented real_name Lucía Ortíz rejects Ortega -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 4 fold failed (rc=$rc): $out"
  fi

  # Cases 6n-6t (Rule 5 tightened: scan set, stop list, prefix match, abbreviation)
  check_r5_case() {
    local label="$1" want_rc="$2" aff="$3" extra_body="$4" q1="$5" sp1="$6"
    write_synth_persona "$synth_md" "$aff" "2026-04-10" "2026-05-01"
    if [ -n "$extra_body" ]; then
      printf '\n%s\n' "$extra_body" >> "$synth_md"
    fi
    printf 'c01\tDated title\thttps://example.invalid/bio\t%s\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\n' "$q1" > "$ev_base/maya-kestrel/claims.tsv"
    printf 'c01\tdated-title\t%s\nc02\tother\t\n' "$sp1" > "$ev_base/maya-kestrel/carries.tsv"
    out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
    rc=$?
    if [ "$want_rc" -eq 0 ]; then
      if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    else
      if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 5\] row=c01"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    fi
  }

  # 6n (RED, scan set): dated-title year on past_affiliations line with different title -> exit 1
  check_r5_case "carry RED (rule 5 scan set): affiliations line with different title -> exit 1" 1 \
    "Harbor Institute (Director of Policy, 2018-2021)" "" \
    "Fellow at Harbor Institute, 2018-2021" "Fellow at Harbor Institute, 2018-2021"

  # 6o (GREEN, scan set): dated-title year 2022 on canonical_works year: 2022 & signal sentence with no title word -> exit 0
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  printf '\nIn 2022, Kestrel released a synthetic demand benchmark.\n' >> "$synth_md"
  printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tChair 2022\thttps://example.invalid/bio\tChair of Forecasting (2022)\n' > "$ev_base/maya-kestrel/claims.tsv"
  printf 'c01\tother\t\nc02\tdated-title\tChair of Forecasting (2022)\n' > "$ev_base/maya-kestrel/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN (rule 5 scan set): canonical_works year and unrelated signal sentence skipped -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN rule 5 scan set failed (rc=$rc): $out"
  fi

  # 6p (GREEN, stop list): only missing words are stop words (served, from) -> exit 0
  check_r5_case "carry GREEN (rule 5 stop list): stop-word-only delta passes -> exit 0" 0 \
    "Harbor Institute (Senior Fellow, 2018-2021)" "" \
    "served as Senior Fellow at Harbor Institute from 2018-2021" "served as Senior Fellow at Harbor Institute from 2018-2021"

  # 6q (RED, stop list): missing word is a title word (Dean) -> exit 1
  check_r5_case "carry RED (rule 5 stop list): missing title word Dean fails -> exit 1" 1 \
    "Harbor Institute (Senior Fellow, 2018-2021)" "" \
    "served as Dean at Harbor Institute from 2018-2021" "served as Dean at Harbor Institute from 2018-2021"

  # 6r (GREEN, prefix match): co-directed matches Co-Director (>=6 shared, <=3 left) -> exit 0
  check_r5_case "carry GREEN (rule 5 prefix): co-directed matches Co-Director -> exit 0" 0 \
    "Synthetic Program (Co-Director, 2018-2021)" "" \
    "co-directed the Synthetic Program, 2018-2021" "co-directed the Synthetic Program, 2018-2021"

  # 6s (RED, prefix match): Professor vs Profit only (4-char shared start) -> exit 1
  check_r5_case "carry RED (rule 5 prefix): Professor rejects Profit (4-char start) -> exit 1" 1 \
    "Harbor Analytics (Profit Lead, 2018-2021)" "" \
    "Professor of Harbor Analytics, 2018-2021" "Professor of Harbor Analytics, 2018-2021"

  # 6t (RED, abbreviation): NYC vs New York City only -> exit 1
  check_r5_case "carry RED (rule 5 abbreviation): NYC rejects New York City -> exit 1" 1 \
    "New York City Advisory Panel (2018-2021)" "" \
    "NYC Advisory Panel, 2018-2021" "NYC Advisory Panel, 2018-2021"

  # 6u-6w (Fix A: inline affiliations_2026 and past_affiliations key lines)
  check_inline_affil_case() {
    local label="$1" want_rc="$2" aff26="$3" past="$4" q1="$5" sp1="$6"
    write_synth_persona "$synth_md" "Northstar Labs (Analyst)" "2026-04-10" "2026-05-01"
    "$REAL_PYTHON3" - "$synth_md" "$aff26" "$past" <<'PY'
import pathlib, re, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
txt = re.sub(r"affiliations_2026:\n  - [^\n]+", f"affiliations_2026: {sys.argv[2]}", txt, count=1)
txt = re.sub(r"past_affiliations:\n  - [^\n]+", f"past_affiliations: {sys.argv[3]}", txt, count=1)
p.write_text(txt, encoding="utf-8")
PY
    printf 'c01\tDated title\thttps://example.invalid/bio\t%s\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\n' "$q1" > "$ev_base/maya-kestrel/claims.tsv"
    printf 'c01\tdated-title\t%s\nc02\tother\t\n' "$sp1" > "$ev_base/maya-kestrel/carries.tsv"
    out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
    rc=$?
    if [ "$want_rc" -eq 0 ]; then
      if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    else
      if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 5\] row=c01"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    fi
  }

  check_inline_affil_case "carry GREEN (rule 5 inline aff26): matching inline affiliations_2026 -> exit 0" 0 \
    '["Harbor Institute (Senior Fellow, 2018-2021)"]' '["Northstar Labs (Analyst)"]' \
    "Senior Fellow at Harbor Institute, 2018-2021" "Senior Fellow at Harbor Institute, 2018-2021"
  check_inline_affil_case "carry RED (rule 5 inline aff26): mismatched inline affiliations_2026 -> exit 1" 1 \
    '["Harbor Institute (Director of Policy, 2018-2021)"]' '["Northstar Labs (Analyst)"]' \
    "Fellow at Harbor Institute, 2018-2021" "Fellow at Harbor Institute, 2018-2021"
  check_inline_affil_case "carry RED (rule 5 inline past): mismatched inline past_affiliations -> exit 1" 1 \
    '["Northstar Labs (Principal Analyst)"]' '["Harbor Institute (Director of Policy, 2018-2021)"]' \
    "Fellow at Harbor Institute, 2018-2021" "Fellow at Harbor Institute, 2018-2021"

  # 6x-6y (Fix B: body blockquote lines are scanned when carrying a title word)
  check_quote_body_case() {
    local label="$1" want_rc="$2" quote_line="$3"
    write_synth_persona "$synth_md" "Northstar Labs (Analyst, 2014-2016)" "2026-04-10" "2026-05-01"
    printf '\n%s\n' "$quote_line" >> "$synth_md"
    printf 'c01\tPast\thttps://example.invalid/bio\tAnalyst at Northstar Labs, 2014-2016\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\nc03\tDean\thttps://example.invalid/bio\tDean at Harbor Institute, 2018-2021\n' > "$ev_base/maya-kestrel/claims.tsv"
    printf 'c01\tother\t\nc02\tother\t\nc03\tdated-title\tDean at Harbor Institute, 2018-2021\n' > "$ev_base/maya-kestrel/carries.tsv"
    out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
    rc=$?
    if [ "$want_rc" -eq 0 ]; then
      if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    else
      if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 5\] row=c03"; then
        pass "[$sh_bin] $label"
      else
        fail_ "[$sh_bin] $label failed (rc=$rc): $out"
      fi
    fi
  }

  check_quote_body_case "carry RED (rule 5 body quote): blockquote with mismatched title fails -> exit 1" 1 \
    "> In 2018-2021, Kestrel worked at Harbor Institute."
  check_quote_body_case "carry GREEN (rule 5 body quote): blockquote with matching title passes -> exit 0" 0 \
    "> In 2018-2021, Kestrel served as Dean at Harbor Institute."

  # 6z1-6z12 (1617 + 1619: Fix 1-5 + rule 1 & finding 6 RED branches)
  check_r1_red() {
    local label="$1" want_pat="$2" claims_body="$3" carries_body="$4" forbid_pat="${5:-}" md_mode="${6:-}"
    local past_aff="Harbor Institute (Senior Fellow, 2018-2021)"
    [ "$md_mode" = "aff26" ] && past_aff="Northstar Labs (Analyst)"
    write_synth_persona "$synth_md" "$past_aff" "2026-04-10" "2026-05-01"
    [ "$md_mode" = "no_rn" ] && { grep -v '^real_name:' "$synth_md" > "$synth_md.tmp" && mv "$synth_md.tmp" "$synth_md"; }
    [ "$md_mode" = "aff26" ] && { sed 's/Northstar Labs (Principal Analyst)/Harbor Institute (Senior Fellow, 2018-2021)/' "$synth_md" > "$synth_md.tmp" && mv "$synth_md.tmp" "$synth_md"; }
    if [ "$claims_body" = "__RM__" ]; then rm -f "$ev_base/maya-kestrel/claims.tsv"; else printf '%s\n' "$claims_body" > "$ev_base/maya-kestrel/claims.tsv"; fi
    if [ "$carries_body" = "__RM__" ]; then rm -f "$ev_base/maya-kestrel/carries.tsv"; else printf '%s\n' "$carries_body" > "$ev_base/maya-kestrel/carries.tsv"; fi
    out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
    rc=$?
    if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -qF "$want_pat" && { [ -z "$forbid_pat" ] || ! printf '%s\n' "$out" | grep -qF "$forbid_pat"; }; then
      pass "[$sh_bin] $label"
    else
      fail_ "[$sh_bin] $label failed (rc=$rc): $out"
    fi
  }
  base_claims=$(printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.')
  base_carries=$(printf 'c01\tother\t\nc02\tother\t')

  check_r1_red "carry RED (rule 1 malformed claims): 3-field claims row fails -> exit 1" \
    "[rule 1] row=c03 malformed claims.tsv line" \
    "$(printf '%s\nc03\tTruncated\thttps://example.invalid/bio' "$base_claims")" "$base_carries"
  check_r1_red "carry RED (rule 1 malformed carries): 2-field carries row fails once -> exit 1" \
    "[rule 1] row=c01 malformed carries.tsv line" \
    "$base_claims" "$(printf 'c01\tother\nc02\tother\t')" "row=c01 missing carries.tsv line"
  check_r1_red "carry RED (rule 1 unknown kind): bogus kind fails -> exit 1" \
    "[rule 1] row=c01 unknown kind 'bogus'" \
    "$base_claims" "$(printf 'c01\tbogus\t\nc02\tother\t')"
  check_r1_red "carry RED (rule 1 orphan carries id): carries id not in claims fails -> exit 1" \
    "[rule 1] row=c99 carries row id not in claims.tsv" \
    "$base_claims" "$(printf '%s\nc99\tother\t' "$base_carries")"
  check_r1_red "carry RED (rule 1 missing carries.tsv): absent carries file fails -> exit 1" \
    "[rule 1] row=c01 missing carries.tsv line" "$base_claims" "__RM__"
  check_r1_red "carry RED (rule 1 missing claims.tsv): absent claims file fails -> exit 1" \
    "[rule 1] row=- missing claims.tsv" "__RM__" "$base_carries"
  check_r1_red "carry RED (fix 4 rule 5 date-only span): date-only span on affiliations_2026 fails -> exit 1" \
    "[rule 5] row=c01 dated-title tie failed for 2018-2021" \
    "$base_claims" "$(printf 'c01\tdated-title\t2018-2021\nc02\tother\t')" "" "aff26"
  check_r1_red "carry RED (rule 4 missing real_name): authorship without real_name fails -> exit 1" \
    "[rule 4] row=c02 missing real_name" \
    "$(printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tBy Maya Kestrel, Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tother\t\nc02\tauthorship\tBy Maya Kestrel')" "" "no_rn"
  check_r1_red "carry RED (rule 4 credit surname): credit span lacking surname fails -> exit 1" \
    "[rule 4] row=c02 credit span missing surname Kestrel" \
    "$(printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tEditorial board published Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tother\t\nc02\tcredit\tEditorial board published')"
  check_r1_red "carry RED (rule 3 span copyright): copyright in span only fails -> exit 1" \
    "[rule 3] row=c02 authorship footer/copyright marker" \
    "$base_claims" "$(printf 'c01\tother\t\nc02\tauthorship\tCopyright 2022 Maya Kestrel')"
  check_r1_red "carry RED (rule 2 dated-title NONE): dated-title NONE span fails -> exit 1" \
    "[rule 2] row=c01 dated-title empty or NONE span" \
    "$base_claims" "$(printf 'c01\tdated-title\tNONE\nc02\tother\t')"

  # Fix 2 RED: non-verbatim dated-title on affiliations_2026 emits [rule 2] only, no [rule 5]
  write_synth_persona "$synth_md" "Northstar Labs (Analyst)" "2026-04-10" "2026-05-01"
  "$REAL_PYTHON3" - "$synth_md" <<'PY'
import pathlib, re, sys
p = pathlib.Path(sys.argv[1])
txt = re.sub(r"affiliations_2026:\n  - [^\n]+", 'affiliations_2026: ["Harbor Institute (Senior Fellow, 2018-2021)"]', p.read_text(encoding="utf-8"), count=1)
p.write_text(txt, encoding="utf-8")
PY
  printf '%s\n' "$base_claims" > "$ev_base/maya-kestrel/claims.tsv"
  printf 'c01\tdated-title\tsenior fellow at harbor institute, 2018-2021\nc02\tother\t\n' > "$ev_base/maya-kestrel/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "\[rule 2\] row=c01" && ! printf '%s\n' "$out" | grep -q "\[rule 5\]"; then
    pass "[$sh_bin] carry RED (fix 2): non-verbatim dated-title emits rule 2 only, no rule 5 -> exit 1"
  else
    fail_ "[$sh_bin] carry RED fix 2 failed (rc=$rc): $out"
  fi

  # Rule 5 follow-up: stop words (position/time/honor), real_name token skip, min(2, len) body scan, plus rule 3/5/summary coverage
  check_r5_case "carry GREEN (rule 5 stop list C+honor): position, time, honor ignored -> exit 0" 0 \
    "Harbor Institute (Senior Fellow, 2018-2021)" "" \
    "had the honor of having held that position for 1/5 time as Senior Fellow at Harbor Institute, 2018-2021" \
    "had the honor of having held that position for 1/5 time as Senior Fellow at Harbor Institute, 2018-2021"
  check_r5_case "carry RED (rule 5 stop list C+honor): missing title word with stop words still fails -> exit 1" 1 \
    "Harbor Institute (Senior Fellow, 2018-2021)" "" \
    "had the honor of having held that position for 1/5 time as Chief Economist at Harbor Institute, 2018-2021" \
    "had the honor of having held that position for 1/5 time as Chief Economist at Harbor Institute, 2018-2021"

  # F: real_name tokens (diacritic-folded first + last name) excluded from rule 5 title words
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  sed 's/^real_name: .*/real_name: Sofía Navarro/' "$synth_md" > "$synth_md.tmp" && mv "$synth_md.tmp" "$synth_md"
  printf '\nShe served as Senior Fellow at Harbor Institute in 2018-2021.\n' >> "$synth_md"
  printf 'c01\tAppt\thttps://example.invalid/bio\tSofia Navarro served as Senior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\n' > "$ev_base/maya-kestrel/claims.tsv"
  printf 'c01\tdated-title\tSofia Navarro served as Senior Fellow at Harbor Institute, 2018-2021\nc02\tother\t\n' > "$ev_base/maya-kestrel/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN (rule 5 real_name F): diacritic-folded first and last name ignored -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN rule 5 real_name F failed (rc=$rc): $out"
  fi

  printf 'c01\tAppt\thttps://example.invalid/bio\tSofia Navarro served as Dean at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\n' > "$ev_base/maya-kestrel/claims.tsv"
  printf 'c01\tdated-title\tSofia Navarro served as Dean at Harbor Institute, 2018-2021\nc02\tother\t\n' > "$ev_base/maya-kestrel/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 5\] row=c01"; then
    pass "[$sh_bin] carry RED (rule 5 real_name F): real_name ignored but missing title word Dean still fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 5 real_name F failed (rc=$rc): $out"
  fi

  # Body scan-set gate: min(2, len(tws))
  check_r5_case "carry GREEN (rule 5 body scan min2): single shared title word from multi-word span skipped -> exit 0" 0 \
    "Harbor Institute (Dean of Policy Research, 2018-2021)" \
    "In 2018-2021, Kestrel published a Harbor monograph on demand elasticity." \
    "Dean of Policy Research at Harbor Institute, 2018-2021" \
    "Dean of Policy Research at Harbor Institute, 2018-2021"
  check_r5_case "carry RED (rule 5 body scan min2): two shared title words from multi-word span still fail -> exit 1" 1 \
    "Harbor Institute (Dean of Policy Research, 2018-2021)" \
    "In 2018-2021, Kestrel worked at Harbor Institute." \
    "Dean of Policy Research at Harbor Institute, 2018-2021" \
    "Dean of Policy Research at Harbor Institute, 2018-2021"

  # min(2, len) GREEN: 1-title-word span enters scan set, passes, and counts in spans_checked (flat 2 would give spans_checked=1)
  write_synth_persona "$synth_md" "Northstar Labs (Analyst, 2014-2016)" "2026-04-10" "2026-05-01"
  printf '\nIn 2010, Kestrel served as Director.\n' >> "$synth_md"
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Past	https://example.invalid/bio	Analyst at Northstar Labs, 2014-2016
c02	Book	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Dir	https://example.invalid/bio	Director in 2010
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	dated-title	Director in 2010
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$" && printf '%s\n' "$out" | grep -qF "spans_checked=2 failed=0"; then
    pass "[$sh_bin] carry GREEN (rule 5 min2 1-word): 1-title-word span enters scan set and counts in spans_checked -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN rule 5 min2 1-word failed (rc=$rc): $out"
  fi

  # min(2, len) RED: 1-title-word span (date in quote only) + 2nd row (date + different title) -> fails under min(2, len); flat 2 would pass
  write_synth_persona "$synth_md" "Northstar Labs (Analyst, 2014-2016)" "2026-04-10" "2026-05-01"
  printf '\nIn 2010, Kestrel served as Director.\n' >> "$synth_md"
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Past	https://example.invalid/bio	Analyst at Northstar Labs, 2014-2016
c02	Book	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Dir	https://example.invalid/bio	Appointed Director at Harbor in 2010
c04	Lect	https://example.invalid/bio	Lecturer at Ridgewood in 2010
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	other	
c02	other	
c03	dated-title	Director
c04	dated-title	Lecturer at Ridgewood in 2010
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -q "\[rule 5\] row=c03,c04"; then
    pass "[$sh_bin] carry RED (rule 5 min2 1-word): 1-title-word span pulls sentence into scan set and fails -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 5 min2 1-word failed (rc=$rc): $out"
  fi

  # Additional carry coverage: rule 3 credit footer, rule 5 multi-line same date, per-file summary counts
  check_r1_red "carry RED (rule 3 credit): credit row with footer marker fails -> exit 1" \
    "[rule 3] row=c02 credit footer/copyright marker" \
    "$(printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tCredit\thttps://example.invalid/bio\t© 2026 Maya Kestrel, All Rights Reserved')" \
    "$(printf 'c01\tother\t\nc02\tcredit\tMaya Kestrel')"

  # Rule 5 multi-line same date expr: two affiliations and two body sentences sharing 2018-2021
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  "$REAL_PYTHON3" - "$synth_md" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
txt = txt.replace(
    "  - Harbor Institute (Senior Fellow, 2018-2021)\n",
    "  - Harbor Institute (Senior Fellow, 2018-2021)\n  - Harbor Institute (Director of Operations, 2018-2021)\n",
    1,
)
txt += "\nShe was Senior Fellow at Harbor Institute in 2018-2021. In 2018-2021, she worked at Harbor Institute.\n"
p.write_text(txt, encoding="utf-8")
PY
  printf 'c01\tAppt\thttps://example.invalid/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://example.invalid/bio\tPublished Synthetic Demand Guide in 2022.\n' > "$ev_base/maya-kestrel/claims.tsv"
  printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t\n' > "$ev_base/maya-kestrel/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  r5_hits=$(printf '%s\n' "$out" | grep -c "\[rule 5\] row=c01" || true)
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && [ "$r5_hits" -eq 2 ]; then
    pass "[$sh_bin] carry RED (rule 5 multi-line same expr): two affiliations and two body sentences sharing 2018-2021 -> exit 1"
  else
    fail_ "[$sh_bin] carry RED rule 5 multi-line failed (rc=$rc r5_hits=$r5_hits): $out"
  fi

  # Per-file summary counts (kinds=, spans_checked=) asserted
  write_synth_persona "$synth_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  cat > "$ev_base/maya-kestrel/claims.tsv" <<'EOF'
c01	Appt	https://example.invalid/bio	Senior Fellow at Harbor Institute, 2018-2021
c02	Book	https://example.invalid/bio	Published Synthetic Demand Guide in 2022.
c03	Byline	https://example.invalid/bio	By Maya Kestrel, Principal Analyst
c04	Credit	https://example.invalid/bio	Credited to Maya Kestrel
c05	Role	https://example.invalid/bio	Maya Kestrel leads demand research at Northstar Labs
EOF
  cat > "$ev_base/maya-kestrel/carries.tsv" <<'EOF'
c01	dated-title	Senior Fellow at Harbor Institute, 2018-2021
c02	other	
c03	authorship	By Maya Kestrel
c04	credit	Credited to Maya Kestrel
c05	role	Maya Kestrel leads demand research
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/maya-kestrel.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$" && printf '%s\n' "$out" | grep -qF "carry: systems/superintelligence/gtm/personas/maya-kestrel.md kinds=authorship:1,credit:1,role:1,dated-title:1,other:1,missing:0,unknown:0 spans_checked=5 failed=0 role_warns=0"; then
    pass "[$sh_bin] carry GREEN (summary counts): per-file kinds= and spans_checked= asserted -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN summary counts failed (rc=$rc): $out"
  fi

  # Cases 7a-7s (A9-B4 + #687 own-page gate): Rowan Q. Vellis (.example hosts only), 17 RED + 2 GREEN (19 cases)
  "$REAL_PYTHON3" - "$date_repo/systems/superintelligence/gtm/registry.json" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
data = json.loads(p.read_text(encoding="utf-8"))
data["personas"]["rowan-vellis"] = {"slug": "rowan-vellis", "cell": "demand-generation"}
p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY
  rowan_md="$date_repo/systems/superintelligence/gtm/personas/rowan-vellis.md"
  mkdir -p "$ev_base/rowan-vellis"
  write_synth_persona "$rowan_md" "Harbor Institute (Senior Fellow, 2018-2021)" "2026-04-10" "2026-05-01"
  "$REAL_PYTHON3" - "$rowan_md" <<'PY'
import pathlib, sys
p = pathlib.Path(sys.argv[1])
txt = p.read_text(encoding="utf-8")
txt = txt.replace("maya-kestrel", "rowan-vellis").replace("Maya Kestrel", "Rowan Q. Vellis").replace("Kestrel", "Vellis")
p.write_text(txt, encoding="utf-8")
PY

  check_rowan_red() {
    local desc="$1" want_pat="$2" claims_body="$3" carries_body="$4"
    printf '%s\n' "$claims_body" > "$ev_base/rowan-vellis/claims.tsv"
    printf '%s\n' "$carries_body" > "$ev_base/rowan-vellis/carries.tsv"
    out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
    rc=$?
    if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" && printf '%s\n' "$out" | grep -qF "$want_pat"; then
      pass "[$sh_bin] $desc"
    else
      fail_ "[$sh_bin] $desc failed (rc=$rc): $out"
    fi
  }

  check_rowan_red "carry RED (7a rule 4 cv): authorship on cv.pdf fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (cv)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/files/cv.pdf\tBy Rowan Q. Vellis, Synthetic Cohort Analysis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Rowan Q. Vellis')"

  check_rowan_red "carry RED (7b rule 4 site): credit on rowanvellis.example fails -> exit 1" \
    "[rule 4] row=c03 credit on own page (site)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tCredit\thttps://rowanvellis.example/about\tCredited to Rowan Q. Vellis for design')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tcredit\tCredited to Rowan Q. Vellis')"

  check_rowan_red "carry RED (7c rule 4 profile): authorship on /people/rowan-vellis fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/people/rowan-vellis\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"

  check_rowan_red "carry RED (7d rule 6 profile): dated-title on /faculty/rowan-vellis fails -> exit 1" \
    "[rule 6] row=c01 dated-title on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://u.example/faculty/rowan-vellis\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t')"

  check_rowan_red "carry RED (7e rule 6 cv): dated-title on vita pdf fails -> exit 1" \
    "[rule 6] row=c01 dated-title on own page (cv)" \
    "$(printf 'c01\tAppt\thttps://u.example/docs/vellis-vita-2026.pdf\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t')"

  check_rowan_red "carry RED (7f rule 6 author): dated-title on /author/rowan-vellis fails -> exit 1" \
    "[rule 6] row=c01 dated-title on own page (author)" \
    "$(printf 'c01\tAppt\thttps://pub.example/author/rowan-vellis\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t')"

  # Case 7g (G1 RED): vitae token in curriculum-vitae.pdf
  check_rowan_red "carry RED (7g G1 rule 4 cv vitae): authorship on curriculum-vitae.pdf fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (cv)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/files/curriculum-vitae.pdf\tBy Rowan Q. Vellis, Synthetic Cohort Analysis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Rowan Q. Vellis')"

  # Case 7h (G2 RED): malformed url prints one FAIL line, no Traceback, other rows still checked
  printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttp://[::1\tBy Rowan Q. Vellis, Synthetic Cohort Analysis\nc04\tCredit\thttps://u.example/files/cv.pdf\tCredited to Rowan Q. Vellis for design\n' > "$ev_base/rowan-vellis/claims.tsv"
  printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Rowan Q. Vellis\nc04\tcredit\tCredited to Rowan Q. Vellis\n' > "$ev_base/rowan-vellis/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" \
    && printf '%s\n' "$out" | grep -qF "[rule 4] row=c03 authorship malformed url" \
    && printf '%s\n' "$out" | grep -qF "[rule 4] row=c04 credit on own page (cv)" \
    && ! printf '%s\n' "$out" | grep -q "Traceback"; then
    pass "[$sh_bin] carry RED (7h G2 malformed url): http://[::1 fails cleanly, checks c04, no Traceback -> exit 1"
  else
    fail_ "[$sh_bin] carry RED (7h G2 malformed url) failed (rc=$rc): $out"
  fi

  # Case 7i (G4 RED): given-initial + surname in profile segment (/people/rvellis)
  check_rowan_red "carry RED (7i G4 rule 4 profile initial): authorship on /people/rvellis fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/people/rvellis\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"

  # Case 7j (G5 RED .pdf): .pdf extension stripped in profile segment (/faculty/vellis.pdf)
  check_rowan_red "carry RED (7j G5 rule 4 profile .pdf): authorship on /faculty/vellis.pdf fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/faculty/vellis.pdf\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"

  # Case 7k (G5 RED .docx): .docx extension stripped in profile segment (/faculty/rowan-vellis.docx)
  check_rowan_red "carry RED (7k G5 rule 4 profile .docx): authorship on /faculty/rowan-vellis.docx fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/faculty/rowan-vellis.docx\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"

  # Case 7l (G7a RED): rule 6 dated-title on name-built site host (kind site)
  check_rowan_red "carry RED (7l G7a rule 6 site): dated-title on rowanvellis.example fails -> exit 1" \
    "[rule 6] row=c01 dated-title on own page (site)" \
    "$(printf 'c01\tAppt\thttps://rowanvellis.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.')" \
    "$(printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t')"

  # Case 7m (G7b RED): host made of given initial plus surname classifies as site
  check_rowan_red "carry RED (7m G7b rule 4 initial-host site): authorship on rvellis.example fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (site)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://rvellis.example/notes\tBy Rowan Q. Vellis, Synthetic Cohort Analysis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tBy Rowan Q. Vellis')"

  # Case 7n (G7c RED): own-page authorship with empty or NONE carry span still emits its rule 4 line
  printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/files/cv.pdf\tBy Rowan Q. Vellis, Synthetic Cohort Analysis\n' > "$ev_base/rowan-vellis/claims.tsv"
  printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tNONE\n' > "$ev_base/rowan-vellis/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" \
    && printf '%s\n' "$out" | grep -qF "[rule 2] row=c03 authorship empty or NONE span" \
    && printf '%s\n' "$out" | grep -qF "[rule 4] row=c03 authorship on own page (cv)"; then
    pass "[$sh_bin] carry RED (7n G7c empty/NONE span own-page): rule 2 + rule 4 cv both fire -> exit 1"
  else
    fail_ "[$sh_bin] carry RED (7n G7c empty/NONE span own-page) failed (rc=$rc): $out"
  fi

  # Case 7o (G3 GREEN): single clean file covering all 6 allowed patterns + near-miss cv words (cvs, resumed, vital)
  cat > "$ev_base/rowan-vellis/claims.tsv" <<'EOF'
c01	Appt	https://news.example/announcements/fellows	Senior Fellow at Harbor Institute, 2018-2021
c02	Book	https://pub.example/guide	Published Synthetic Demand Guide in 2022.
c03	Byline	https://journal.example/articles/cohort-study	By Rowan Q. Vellis, Contributing Editor
c04	AuthorPage	https://pub.example/author/rowan-vellis	Rowan Q. Vellis wrote Synthetic Demand Guide
c05	Role	https://u.example/people/rowan-vellis	Rowan Q. Vellis serves as Senior Advisor
c06	SubwordHost	https://marvellis.example/	Co-authored by Rowan Q. Vellis
c07	NewsSlug	https://news.example/stories/rowan-vellis	Article by Rowan Q. Vellis on baselines
c08	NearCvs	https://news.example/companies/cvs/report	By Rowan Q. Vellis on pharmacy cohorts
c09	NearResumed	https://news.example/updates/resumed-talks	Credited to Rowan Q. Vellis for commentary
c10	NearVital	https://journal.example/vital/metrics-study	Written by Rowan Q. Vellis on vital metrics
EOF
  cat > "$ev_base/rowan-vellis/carries.tsv" <<'EOF'
c01	dated-title	Senior Fellow at Harbor Institute, 2018-2021
c02	other	
c03	authorship	By Rowan Q. Vellis
c04	authorship	Rowan Q. Vellis
c05	role	Rowan Q. Vellis serves as Senior Advisor
c06	credit	Rowan Q. Vellis
c07	authorship	Article by Rowan Q. Vellis
c08	authorship	By Rowan Q. Vellis
c09	credit	Credited to Rowan Q. Vellis
c10	authorship	Written by Rowan Q. Vellis
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN (7o G3 own-page + near-miss cvs/resumed/vital): all 9 allowed patterns -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN (7o G3 own-page + near-miss cvs/resumed/vital) failed (rc=$rc): $out"
  fi

  # Case 7p (G4 GREEN): segment boundary excludes unrelated prefix (/people/ovellis for Rowan Q. Vellis)
  cat > "$ev_base/rowan-vellis/claims.tsv" <<'EOF'
c01	Appt	https://news.example/announcements/fellows	Senior Fellow at Harbor Institute, 2018-2021
c02	Book	https://pub.example/guide	Published Synthetic Demand Guide in 2022.
c03	Byline	https://u.example/people/ovellis	By Rowan Q. Vellis on cohort baselines
EOF
  cat > "$ev_base/rowan-vellis/carries.tsv" <<'EOF'
c01	dated-title	Senior Fellow at Harbor Institute, 2018-2021
c02	other	
c03	authorship	By Rowan Q. Vellis
EOF
  out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
  rc=$?
  if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q "^ok carry$"; then
    pass "[$sh_bin] carry GREEN (7p G4 segment boundary): /people/ovellis stays clean for Rowan Q. Vellis -> exit 0"
  else
    fail_ "[$sh_bin] carry GREEN (7p G4 segment boundary) failed (rc=$rc): $out"
  fi

  # Case 7q (G2 rule 6 RED): dated-title with malformed url prints rule 6 line, checks c03, no Traceback
  printf 'c01\tAppt\thttp://[::1\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/files/cv.pdf\tBy Rowan Q. Vellis, Synthetic Cohort Analysis\n' > "$ev_base/rowan-vellis/claims.tsv"
  printf 'c01\tdated-title\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tother\t\nc03\tauthorship\tBy Rowan Q. Vellis\n' > "$ev_base/rowan-vellis/carries.tsv"
  out=$(run_carry_case systems/superintelligence/gtm/personas/rowan-vellis.md)
  rc=$?
  if [ "$rc" -eq 1 ] && printf '%s\n' "$out" | grep -q "^FAIL carry:" \
    && printf '%s\n' "$out" | grep -qF "[rule 6] row=c01 dated-title malformed url" \
    && printf '%s\n' "$out" | grep -qF "[rule 4] row=c03 authorship on own page (cv)" \
    && ! printf '%s\n' "$out" | grep -q "Traceback"; then
    pass "[$sh_bin] carry RED (7q G2 rule 6 malformed url): dated-title on http://[::1 fails cleanly, checks c03, no Traceback -> exit 1"
  else
    fail_ "[$sh_bin] carry RED (7q G2 rule 6 malformed url) failed (rc=$rc): $out"
  fi

  # Case 7r (G4 RED middle initial, full given): /people/rowanqvellis -> profile
  check_rowan_red "carry RED (7r G4 rule 4 profile given+middle): authorship on /people/rowanqvellis fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/people/rowanqvellis\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"

  # Case 7s (G4 RED middle initial, initials): /people/rqvellis -> profile
  check_rowan_red "carry RED (7s G4 rule 4 profile initials): authorship on /people/rqvellis fails -> exit 1" \
    "[rule 4] row=c03 authorship on own page (profile)" \
    "$(printf 'c01\tAppt\thttps://news.example/bio\tSenior Fellow at Harbor Institute, 2018-2021\nc02\tBook\thttps://pub.example/guide\tPublished Synthetic Demand Guide in 2022.\nc03\tByline\thttps://u.example/people/rqvellis\tWritten by Rowan Q. Vellis')" \
    "$(printf 'c01\tother\t\nc02\tother\t\nc03\tauthorship\tWritten by Rowan Q. Vellis')"
done

if [ "$fail" -eq 0 ]; then
  echo "check-persona-batch-check: all passed"
else
  echo "check-persona-batch-check: FAILED"
fi
exit "$fail"
