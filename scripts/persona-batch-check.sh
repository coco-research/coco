#!/usr/bin/env bash
# Batch verification gate for Super Intelligence persona edits.
# Usage: scripts/persona-batch-check.sh [--evidence-dir <dir>] <dept> <files...>
# Prints 4 status lines (checker, links, router-eval, count-sync), plus dates
# status and per-file counts when --evidence-dir is given.
# Exit codes: 0 = all ok, 1 = one or more checks failed, 2 = usage/input error.
set -u

usage_err() {
  printf '%s\n' "$1" >&2
  exit 2
}

short_reason() {
  local text="$1"
  local fallback="$2"
  local line
  line=$(printf '%s\n' "$text" | grep -v '^[[:space:]]*$' | tail -n 1 | tr '\r\n\t' '   ' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
  if [ -z "$line" ]; then
    line="$fallback"
  fi
  if [ "${#line}" -gt 120 ]; then
    line="${line:0:117}..."
  fi
  printf '%s' "$line"
}

CALLER_PWD="$(pwd -P)"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd -P)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd -P)"

has_evidence_dir=0
evidence_dir=""
if [ "$#" -gt 0 ]; then
  case "$1" in
    --evidence-dir)
      if [ "$#" -lt 2 ]; then
        usage_err "usage: persona-batch-check.sh [--evidence-dir <dir>] <dept> <file...>"
      fi
      has_evidence_dir=1
      evidence_dir="$2"
      shift 2
      ;;
    --evidence-dir=*)
      has_evidence_dir=1
      evidence_dir="${1#--evidence-dir=}"
      shift
      ;;
  esac
fi

if [ "$has_evidence_dir" -eq 1 ]; then
  if [ -z "$evidence_dir" ]; then
    usage_err "error: --evidence-dir requires a non-empty path"
  fi
  case "$evidence_dir" in
    /*) ;;
    *) evidence_dir="$CALLER_PWD/$evidence_dir" ;;
  esac
fi

if [ "$#" -lt 2 ]; then
  usage_err "usage: persona-batch-check.sh <dept> <file...>"
fi

dept="$1"
shift

case "$dept" in
  ai|climate-energy|data-analytics|education-edtech|engineering|finance|gtm|healthcare-life-sciences|legal-ip|product-design|risk-compliance|strategy|trading)
    ;;
  *)
    usage_err "error: invalid department at argument 1"
    ;;
esac

if [ ! -d "$ROOT/systems/superintelligence/$dept/personas" ]; then
  usage_err "error: invalid department at argument 1"
fi

validated_paths=$(python3 - "$ROOT" "$CALLER_PWD" "$dept" "$@" <<'PY'
import os
import sys

root = os.path.realpath(sys.argv[1])
caller_pwd = os.path.realpath(sys.argv[2])
dept = sys.argv[3]
personas_dir = os.path.realpath(
    os.path.join(root, "systems", "superintelligence", dept, "personas")
)


def is_under(child, parent):
    try:
        return os.path.commonpath([parent, child]) == parent and child != parent
    except ValueError:
        return False


expected_prefix = "systems/superintelligence/" + dept + "/personas/"

for pos, arg in enumerate(sys.argv[4:], start=2):
    if (
        not arg
        or "\n" in arg
        or "\r" in arg
        or "\x00" in arg
        or not arg.endswith(".md")
    ):
        print(f"error: invalid file path at argument {pos}", file=sys.stderr)
        sys.exit(2)
    if os.path.isabs(arg):
        cand = arg
    else:
        p_cwd = os.path.join(caller_pwd, arg)
        p_root = os.path.join(root, arg)
        cand = p_cwd if (os.path.lexists(p_cwd) or caller_pwd == root) else p_root
    resolved = os.path.realpath(cand)
    if (
        not is_under(resolved, personas_dir)
        or not resolved.endswith(".md")
        or not os.path.isfile(resolved)
    ):
        print(f"error: invalid file path at argument {pos}", file=sys.stderr)
        sys.exit(2)
    rel = os.path.relpath(resolved, root).replace(os.sep, "/")
    if not rel.startswith(expected_prefix):
        print(f"error: invalid file path at argument {pos}", file=sys.stderr)
        sys.exit(2)
    print(rel)
PY
)
val_rc=$?
if [ "$val_rc" -ne 0 ]; then
  exit 2
fi

rel_files=()
while IFS= read -r rel_line; do
  if [ -n "$rel_line" ]; then
    rel_files[${#rel_files[@]}]="$rel_line"
  fi
done <<EOF
$validated_paths
EOF

if [ "${#rel_files[@]}" -eq 0 ]; then
  usage_err "usage: persona-batch-check.sh <dept> <file...>"
fi

cd "$ROOT" || exit 2

overall=0

# 1. checker
checker_out=$(python3 scripts/check-personas.py "${rel_files[@]}" 2>&1)
checker_rc=$?
if [ "$checker_rc" -eq 0 ]; then
  line1="ok checker"
else
  line1="FAIL checker: $(short_reason "$checker_out" "exit $checker_rc")"
  overall=1
fi

# 2. links
links_out=$(python3 scripts/check-personas.py --links "${rel_files[@]}" 2>&1)
links_rc=$?
if [ "$links_rc" -eq 0 ]; then
  line2="ok links"
else
  line2="FAIL links: $(short_reason "$links_out" "exit $links_rc")"
  overall=1
fi

# 3. router-eval (matches .github/workflows/ci.yml router-eval job + evals/routing/check_regression.py)
COCO_EMBED_URL="${COCO_EMBED_URL:-http://127.0.0.1:11434/v1/embeddings}"
COCO_EMBED_MODEL="${COCO_EMBED_MODEL:-nomic-embed-text}"
COCO_ROUTER_M0="${COCO_ROUTER_M0:-0}"
export COCO_EMBED_URL COCO_EMBED_MODEL COCO_ROUTER_M0

probe_payload=$(python3 - "$COCO_EMBED_URL" "$COCO_EMBED_MODEL" 2>/dev/null <<'PY'
import json
import sys
import urllib.parse

url, model = sys.argv[1], sys.argv[2]
u = urllib.parse.urlparse(url)
if u.scheme not in ("http", "https") or u.hostname not in ("127.0.0.1", "localhost", "::1"):
    sys.exit(2)
print(json.dumps({"model": model, "input": ["ping"]}))
PY
)
probe_prep_rc=$?

if [ "$probe_prep_rc" -ne 0 ]; then
  line3="FAIL router-eval: non-local embed host"
  overall=1
elif ! curl -fsS --max-time 5 -X POST -H "Content-Type: application/json" -d "$probe_payload" "$COCO_EMBED_URL" >/dev/null 2>&1; then
  line3="FAIL router-eval: no embed host"
  overall=1
else
  router_out=$(python3 evals/routing/check_regression.py 2>&1)
  router_rc=$?
  if [ "$router_rc" -eq 0 ]; then
    line3="ok router-eval"
  elif printf '%s\n' "$router_out" | grep -qiE "embeddings not reachable|connection refused|no embedding server"; then
    line3="FAIL router-eval: no embed host"
    overall=1
  else
    line3="FAIL router-eval: $(short_reason "$router_out" "exit $router_rc")"
    overall=1
  fi
fi

# 4. count-sync
sync_out=$(python3 tests/check-count-sync.py 2>&1)
sync_rc=$?
if [ "$sync_rc" -eq 0 ]; then
  line4="ok count-sync"
else
  line4="FAIL count-sync: $(short_reason "$sync_out" "exit $sync_rc")"
  overall=1
fi

printf '%s\n' "$line1" "$line2" "$line3" "$line4"

# 5. dates (optional, enabled when --evidence-dir is given)
if [ "$has_evidence_dir" -eq 1 ]; then
  dates_out=$(python3 - "$ROOT" "$evidence_dir" "${rel_files[@]}" 2>&1 <<'PY'
from __future__ import annotations
import calendar
import datetime
import re
import sys
from pathlib import Path

root = Path(sys.argv[1])
ev_dir = Path(sys.argv[2])
rel_files = sys.argv[3:]

STAMP_RE = re.compile(
    r"^(\d{4}-\d{2}-\d{2})(?:$|T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?$)"
)
URL_RE = re.compile(r"https?://[^)\s\"'<>]+")
YAML_KEY_RE = re.compile(r"^\s*(?:-\s+)?[A-Za-z0-9_]+:(?!//)(.*)$")
DASH = r"[-\u2013\u2014\u2012\u2010\u2011\u2212]"
MONTH = (
    r"(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|"
    r"Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\.?,?"
)
DATE_EXPR_RE = re.compile(
    rf"(?P<mo_rng>{MONTH}(?:\s+\d{{1,2}},?)?\s+(?P<mo_y1>(?:19|20)\d{{2}})\s*(?:{DASH}+|to)\s*"
    rf"{MONTH}(?:\s+\d{{1,2}},?)?\s+(?P<mo_y2>(?:19|20)\d{{2}}))"
    rf"|(?P<mo_open>{MONTH}(?:\s+\d{{1,2}},?)?\s+(?P<mo_open_y>(?:19|20)\d{{2}})"
    rf"(?:\s*(?:{DASH}+|to)\s*(?:present|now)\b|\s*{DASH}+(?=$|[),;.])|{DASH}+(?=\s)))"
    rf"|(?P<sl_rng>\b\d{{1,2}}/(?P<sl_y1>(?:19|20)\d{{2}})\s*(?:{DASH}+|to)\s*"
    rf"(?:\d{{1,2}}/(?P<sl_y2>(?:19|20)\d{{2}})\b|(?P<sl_pres>present|now)\b))"
    rf"|(?P<btwn>\b(?:between|during)\s+(?P<btwn_y1>(?:19|20)\d{{2}})\s+and\s+(?P<btwn_y2>(?:19|20)\d{{2}})(?!\d))"
    rf"|(?P<since>\bsince\s+(?:{MONTH}\s+(?:\d{{1,2}},?\s+)?)?(?P<since_y>(?:19|20)\d{{2}})(?!\d))"
    rf"|(?P<yr_rng>(?<![\d$])(?P<yr_y1>(?:19|20)\d{{2}})\s*(?:{DASH}+|to)\s*(?P<yr_y2>(?:19|20)\d{{2}})(?!\d))"
    rf"|(?P<yr_yy>(?<![\d$])(?P<yy_y1>(?:19|20)\d{{2}})\s*{DASH}+\s*(?P<yy_y2>\d{{2}})(?![\d-]))"
    rf"|(?P<yr_open>(?<![\d$])(?P<yr_open_y>(?:19|20)\d{{2}})"
    rf"(?:\s*(?:{DASH}+|to)\s*(?:present|now)\b|\s*{DASH}+(?=$|[),;.])|{DASH}+(?=\s)))"
    rf"|(?P<iso>(?<![\d$])(?P<iso_y>(?:19|20)\d{{2}})-(?:0[1-9]|1[0-2])(?:-(?:0[1-9]|[12]\d|3[01]))?(?!\d))"
    rf"|(?P<yr>(?<![\d$])(?P<yr_only>(?:19|20)\d{{2}})(?!\d))",
    re.IGNORECASE,
)


def extract_date_exprs(text: str) -> list[str]:
    clean = URL_RE.sub("", text)
    out: list[str] = []
    for m in DATE_EXPR_RE.finditer(clean):
        if m.group("mo_open"):
            out.append(f"{m.group('mo_open_y')}-present")
        elif m.group("mo_rng"):
            y1, y2 = m.group("mo_y1"), m.group("mo_y2")
            out.append(y1 if y1 == y2 else f"{y1}-{y2}")
        elif m.group("sl_rng"):
            y1 = m.group("sl_y1")
            if m.group("sl_pres"):
                out.append(f"{y1}-present")
            else:
                y2 = m.group("sl_y2")
                out.append(y1 if y1 == y2 else f"{y1}-{y2}")
        elif m.group("btwn"):
            y1, y2 = m.group("btwn_y1"), m.group("btwn_y2")
            out.append(y1 if y1 == y2 else f"{y1}-{y2}")
        elif m.group("since"):
            out.append(f"{m.group('since_y')}-present")
        elif m.group("yr_open"):
            out.append(f"{m.group('yr_open_y')}-present")
        elif m.group("yr_rng"):
            y1, y2 = m.group("yr_y1"), m.group("yr_y2")
            out.append(y1 if y1 == y2 else f"{y1}-{y2}")
        elif m.group("yr_yy"):
            y1 = int(m.group("yy_y1"))
            yy = int(m.group("yy_y2"))
            y2 = (y1 // 100) * 100 + yy
            if y2 < y1:
                y2 += 100
            out.append(f"{y1}-{y2}" if y1 < y2 <= y1 + 50 else str(y1))
        elif m.group("iso"):
            out.append(m.group("iso_y"))
        elif m.group("yr"):
            out.append(m.group("yr_only"))
    return out


def minus_12_months(d: datetime.date) -> datetime.date:
    y = d.year - 1
    last_day = calendar.monthrange(y, d.month)[1]
    return datetime.date(y, d.month, min(d.day, last_day))


def load_pinned_date(base: Path) -> tuple[datetime.date | None, dict[str, int], dict[str, int]]:
    manifest = base / "manifest.tsv"
    if not manifest.is_file() or manifest.is_symlink():
        return None, {}, {}
    all_counts: dict[str, int] = {}
    ok_counts: dict[str, int] = {}
    try:
        raw_lines = manifest.read_text(encoding="utf-8").splitlines()
    except OSError:
        return None, {}, {}
    for ln in raw_lines:
        if not ln.strip():
            continue
        cols = ln.split("\t")
        if len(cols) < 5:
            return None, {}, {}
        m = STAMP_RE.fullmatch(cols[0].strip())
        if not m:
            return None, {}, {}
        day_s = m.group(1)
        try:
            datetime.date.fromisoformat(day_s)
        except ValueError:
            return None, {}, {}
        all_counts[day_s] = all_counts.get(day_s, 0) + 1
        if cols[4].strip() == "200":
            ok_counts[day_s] = ok_counts.get(day_s, 0) + 1
    if not ok_counts:
        return None, all_counts, ok_counts
    return datetime.date.fromisoformat(max(ok_counts.keys())), all_counts, ok_counts


def load_single_date_claims(base: Path, slug: str) -> set[str]:
    claims_path = base / slug / "claims.tsv"
    if not claims_path.is_file() or claims_path.is_symlink():
        return set()
    allowed: set[str] = set()
    for ln in claims_path.read_text(encoding="utf-8").splitlines():
        if not ln.strip() or ln.startswith("#"):
            continue
        parts = ln.split("\t")
        if len(parts) != 4:
            continue
        exprs = extract_date_exprs(parts[3])
        if len(exprs) == 1:
            allowed.add(exprs[0])
    return allowed


pinned, all_counts, ok_counts = load_pinned_date(ev_dir)
if pinned is None:
    print("FAIL dates: no pinned date")
    sys.exit(1)

cutoff = minus_12_months(pinned)
counts_desc = "; ".join(
    f"{d}: {all_counts[d]} rows ({ok_counts.get(d, 0)} ok200)" for d in sorted(all_counts)
)

per_file_lines: list[str] = []
hits: list[str] = []
total_checked = 0
total_failed = 0

for rel in rel_files:
    p = root / rel
    slug = p.stem
    allowed_exprs = load_single_date_claims(ev_dir, slug)
    lines = p.read_text(encoding="utf-8").splitlines()
    fm_end = -1
    if lines and lines[0].strip() == "---":
        for idx in range(1, len(lines)):
            if lines[idx].strip() == "---":
                fm_end = idx
                break

    recent_lines: set[int] = set()
    recent_start = -1
    if fm_end > 0:
        for idx in range(1, fm_end):
            if lines[idx].startswith("recent_signal_12mo:"):
                recent_start = idx
                recent_lines.add(idx)
                for j in range(idx + 1, fm_end):
                    if lines[j] and not lines[j].startswith((" ", "\t")):
                        break
                    recent_lines.add(j)
                break

    a_checked = a_failed = b_checked = b_failed = 0

    for idx, raw in enumerate(lines):
        if idx == 0 or idx == fm_end or idx in recent_lines:
            continue
        scan = raw
        if 0 < idx < fm_end:
            km = YAML_KEY_RE.match(raw)
            if km:
                scan = km.group(1)
        exprs = extract_date_exprs(scan)
        if not exprs:
            continue
        a_checked += 1
        missing = [e for e in exprs if e not in allowed_exprs]
        if missing:
            a_failed += 1
            hits.append(f"dates: FAIL {rel}:{idx + 1} [a] unmatched {', '.join(missing)}")

    if recent_start >= 0:
        items: list[tuple[int, int, list[str]]] = []
        cur_start = -1
        cur_buf: list[str] = []
        for idx in sorted(i for i in recent_lines if i > recent_start):
            ln = lines[idx]
            if re.match(r"^\s+-\s", ln):
                if cur_start >= 0:
                    items.append((cur_start, idx, cur_buf))
                cur_start = idx + 1
                cur_buf = [ln]
            elif cur_start >= 0:
                cur_buf.append(ln)
        if cur_start >= 0:
            last_idx = max(i for i in recent_lines if i > recent_start) + 1
            items.append((cur_start, last_idx, cur_buf))

        for s_line, e_line, buf in items:
            b_checked += 1
            dval = None
            for bl in buf:
                dm = re.match(r"^\s*(?:-\s+)?date:\s*(.*)$", bl)
                if dm:
                    dval = dm.group(1).strip().strip("'\"")
                    break
            span = f"{s_line}-{e_line}" if e_line > s_line else f"{s_line}"
            if not dval:
                b_failed += 1
                hits.append(f"dates: FAIL {rel}:{span} [b] undated item")
                continue
            m_full = re.fullmatch(r"(\d{4})-(\d{2})-(\d{2})", dval)
            m_mon = re.fullmatch(r"(\d{4})-(\d{2})", dval)
            if m_full:
                try:
                    dt = datetime.date(int(m_full.group(1)), int(m_full.group(2)), int(m_full.group(3)))
                except ValueError:
                    b_failed += 1
                    hits.append(f"dates: FAIL {rel}:{span} [b] invalid date {dval}")
                    continue
                earliest = latest = dt
            elif m_mon:
                yr, mo = int(m_mon.group(1)), int(m_mon.group(2))
                if not (1 <= mo <= 12):
                    b_failed += 1
                    hits.append(f"dates: FAIL {rel}:{span} [b] invalid month {dval}")
                    continue
                earliest = datetime.date(yr, mo, 1)
                latest = datetime.date(yr, mo, calendar.monthrange(yr, mo)[1])
            else:
                b_failed += 1
                hits.append(f"dates: FAIL {rel}:{span} [b] non-full/year-only date {dval}")
                continue
            if earliest < cutoff or latest > pinned:
                b_failed += 1
                hits.append(
                    f"dates: FAIL {rel}:{span} [b] out of window {dval} (cutoff {cutoff}..{pinned})"
                )

    f_checked = a_checked + b_checked
    f_failed = a_failed + b_failed
    total_checked += f_checked
    total_failed += f_failed
    per_file_lines.append(
        f"dates: {rel} checked={f_checked} failed={f_failed} (a={a_checked}/{a_failed} b={b_checked}/{b_failed})"
    )

if total_failed == 0:
    print("ok dates")
else:
    print(f"FAIL dates: {total_failed} of {total_checked} checked lines failed")
print(f"dates: pinned_date={pinned.isoformat()} ({counts_desc})")
for pl in per_file_lines:
    print(pl)
for h in hits:
    print(h)
sys.exit(1 if total_failed else 0)
PY
  )
  dates_rc=$?
  printf '%s\n' "$dates_out"
  if [ "$dates_rc" -ne 0 ]; then
    overall=1
  fi
fi

exit "$overall"
