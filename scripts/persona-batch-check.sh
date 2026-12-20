#!/usr/bin/env bash
# Batch verification gate for Super Intelligence persona edits.
# Usage: scripts/persona-batch-check.sh [--evidence-dir <dir>] <dept> <files...>
# Prints 4 status lines (checker, links, router-eval, count-sync), plus dates and carry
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
import locale
import re
import sys
import unicodedata
import urllib.parse
from pathlib import Path

for _loc in ("C.UTF-8", "en_US.UTF-8", "UTF-8"):
    try:
        locale.setlocale(locale.LC_CTYPE, _loc)
        break
    except locale.Error:
        continue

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
                    if lines[j].startswith("#"):
                        continue
                    if lines[j] and not lines[j].startswith((" ", "\t")) and not re.match(r"^-(?:\s|$)", lines[j]):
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
            if re.match(r"^\s*-(?:\s|$)", ln):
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

# Check (c): carry — verifies <slug>/carries.tsv spans against claims.tsv and persona lines
VALID_CARRY_KINDS = ("authorship", "credit", "role", "dated-title", "other")
PERSON_FAIL_KINDS = {"authorship", "credit"}
PERSON_WARN_KINDS = {"role"}
FOOTER_KINDS = {"authorship", "credit"}
OWN_PAGE_RULE4_KINDS = frozenset({"cv", "site", "profile"})
OWN_PAGE_RULE6_KINDS = frozenset({"cv", "site", "profile", "author"})
# ponytail: ceiling = a third-party page with a bounded cv/vita/vitae/resume token anywhere in the path counts as a CV (fail closed); upgrade path = check only the last path segment if a batch shows real false positives.
CV_PATH_RE = re.compile(r"(^|[^a-z])(cv|vita|vitae|resume)([^a-z]|$)")
SEG_EXT_RE = re.compile(r"\.(?:html?|php|aspx?|pdf|docx)$")
PROFILE_SEGMENTS = frozenset({
    "people", "person", "faculty", "profile", "profiles",
    "team", "our-team", "staff", "expert", "experts",
    "directory", "bio", "bios",
})
AUTHOR_SEGMENTS = frozenset({"author", "authors"})
FOOTER_RE = re.compile(r"\u00a9|\(c\)|copyright|all\s+rights\s+reserved", re.IGNORECASE)
NAME_SUFFIXES = {"jr", "sr", "ii", "iii"}
WORD_RE = re.compile(r"[^\W\d_]+(?:-[^\W\d_]+)*", re.UNICODE)
RULE5_STOP_WORDS = (
    "from",
    "been",
    "current",
    "currently",
    "serving",
    "served",
    "elected",
    "since",
    "until",
    "present",
    "with",
    "that",
    "this",
    "where",
    "when",
    "while",
    "during",
    "between",
    "starting",
    "also",
    "were",
    "have",
    "held",
    "into",
    "after",
    "before",
    "through",
    "there",
    "their",
    "they",
    "them",
    "being",
    "having",
    "what",
    "which",
    "whose",
    "whom",
    "position",
    "time",
    "honor",
)
RULE5_STOP_SET = frozenset(RULE5_STOP_WORDS)
ABBREV_END_RE = re.compile(
    r"(?:^|\s)(?:[A-Z]|(?:[A-Za-z]{1,2}\.){1,}[A-Za-z]{1,2}|Dr|Prof|Mr|Mrs|Ms|Jr|Sr|St|No|Vol|al|Inc|Ltd|vs|etc)\.$",
    re.IGNORECASE,
)


def norm_ws(s: str) -> str:
    return re.sub(r"\s+", " ", s).strip()


def fold_diacritics(s: str) -> str:
    nfkd = unicodedata.normalize("NFKD", s)
    return "".join(ch for ch in nfkd if not unicodedata.combining(ch)).casefold()


def extract_name_parts(lines: list[str], fm_end: int) -> tuple[str | None, str | None]:
    if fm_end <= 0:
        return None, None
    for idx in range(1, fm_end):
        m = re.match(r"^\s*real_name\s*:\s*(.*)$", lines[idx])
        if m:
            val = m.group(1).strip()
            if len(val) >= 2 and val[0] == val[-1] and val[0] in ("'", '"'):
                val = val[1:-1].strip()
            tokens = [t.strip(",.;:") for t in val.split() if t.strip(",.;:")]
            while len(tokens) > 1 and tokens[-1].casefold() in NAME_SUFFIXES:
                tokens.pop()
            if not tokens:
                return None, None
            given = tokens[0] if len(tokens) > 1 else None
            return given, tokens[-1]
    return None, None


def extract_surname(lines: list[str], fm_end: int) -> str | None:
    return extract_name_parts(lines, fm_end)[1]


def prefix_matches_given(prefix: str, given_clean: str) -> bool:
    if prefix == "":
        return True
    if not given_clean:
        return False
    g_init = given_clean[0]
    if prefix == given_clean or prefix == g_init:
        return True
    if (
        len(prefix) == len(given_clean) + 1
        and prefix.startswith(given_clean)
        and prefix[-1].isalpha()
    ):
        return True
    return len(prefix) == 2 and prefix.startswith(g_init) and prefix[-1].isalpha()


def segment_matches_surname(clean_seg: str, given_clean: str, surname_fold: str) -> bool:
    if not clean_seg.endswith(surname_fold):
        return False
    prefix = clean_seg[: len(clean_seg) - len(surname_fold)]
    if prefix == "" or not prefix[-1].isalpha():
        return True
    p_clean = prefix.replace("-", "").replace("_", "")
    return prefix_matches_given(p_clean, given_clean)


def own_page_kind(url: str, given_name: str | None, surname: str | None) -> str | None:
    try:
        parsed = urllib.parse.urlsplit(url.strip())
        path = fold_diacritics(parsed.path or "")
        host = fold_diacritics(parsed.hostname or "")
    except ValueError:
        return "malformed"
    if CV_PATH_RE.search(path):
        return "cv"
    if not surname:
        return None
    surname_fold = fold_diacritics(surname)
    given_clean = (
        fold_diacritics(given_name).replace("-", "").replace("_", "")
        if given_name
        else ""
    )
    surname_clean = surname_fold.replace("-", "")
    if host and surname_clean:
        for raw_label in host.split("."):
            if not raw_label or raw_label == "www":
                continue
            label = raw_label.replace("-", "")
            if not label.endswith(surname_clean):
                continue
            prefix = label[: len(label) - len(surname_clean)]
            if prefix_matches_given(prefix, given_clean):
                return "site"
    segs = [s for s in path.split("/") if s]
    saw_profile = False
    saw_author = False
    for seg in segs:
        clean_seg = SEG_EXT_RE.sub("", seg)
        if segment_matches_surname(clean_seg, given_clean, surname_fold):
            if saw_profile:
                return "profile"
            if saw_author:
                return "author"
        if clean_seg in PROFILE_SEGMENTS:
            saw_profile = True
        if clean_seg in AUTHOR_SEGMENTS:
            saw_author = True
    return None


def extract_name_tokens(lines: list[str], fm_end: int) -> frozenset[str]:
    if fm_end <= 0:
        return frozenset()
    for idx in range(1, fm_end):
        m = re.match(r"^\s*real_name\s*:\s*(.*)$", lines[idx])
        if m:
            val = m.group(1).strip()
            if len(val) >= 2 and val[0] == val[-1] and val[0] in ("'", '"'):
                val = val[1:-1].strip()
            return frozenset(fold_diacritics(t) for t in WORD_RE.findall(val))
    return frozenset()


def surname_in_span(surname: str, span: str) -> bool:
    s_norm = fold_diacritics(surname)
    t_norm = fold_diacritics(span)
    pat = re.compile(
        rf"(?<!\w){re.escape(s_norm)}(?:['\u2019]s|['\u2019])?(?!\w)",
        re.UNICODE,
    )
    return pat.search(t_norm) is not None


def extract_title_words(span: str, name_tokens: frozenset[str] = frozenset()) -> list[str]:
    rest = DATE_EXPR_RE.sub(" ", span)
    out: list[str] = []
    for raw_tok in WORD_RE.findall(rest):
        if len(raw_tok) >= 4 or (len(raw_tok) == 3 and raw_tok.isupper()):
            cf = fold_diacritics(raw_tok)
            if cf not in RULE5_STOP_SET and cf not in name_tokens and raw_tok != "III":
                out.append(cf)
    return list(dict.fromkeys(out))


def extract_line_words(text: str) -> list[str]:
    clean = URL_RE.sub(" ", text)
    return list(dict.fromkeys(fold_diacritics(t) for t in WORD_RE.findall(clean)))


def word_matches(span_w: str, line_w: str) -> bool:
    if span_w == line_w:
        return True
    run = 0
    for ca, cb in zip(span_w, line_w):
        if ca == cb:
            run += 1
        else:
            break
    shorter = min(len(span_w), len(line_w))
    return run >= 6 and (shorter - run) <= 3


def word_in_line(span_w: str, line_words: list[str]) -> bool:
    return any(word_matches(span_w, lw) for lw in line_words)


def split_sentences(text: str) -> list[str]:
    parts = re.split(r"(?<=[.!?])\s+(?=[A-Z0-9\"'(])", text)
    merged: list[str] = []
    for part in parts:
        if merged and ABBREV_END_RE.search(merged[-1]):
            merged[-1] = merged[-1] + " " + part
        else:
            merged.append(part)
    return merged


def load_claims_rows(base: Path, slug: str) -> tuple[bool, list[tuple[str, str, str]], list[tuple[int, str]]]:
    claims_path = base / slug / "claims.tsv"
    if not claims_path.is_file() or claims_path.is_symlink():
        return False, [], []
    rows: list[tuple[str, str, str]] = []
    malformed: list[tuple[int, str]] = []
    for lineno, ln in enumerate(claims_path.read_text(encoding="utf-8").splitlines(), start=1):
        if not ln.strip() or ln.startswith("#"):
            continue
        parts = ln.split("\t")
        if len(parts) != 4:
            rid = parts[0].strip() if parts and parts[0].strip() else "-"
            malformed.append((lineno, rid))
            continue
        rows.append((parts[0].strip(), parts[2].strip(), parts[3]))
    return True, rows, malformed


def load_carries_lines(base: Path, slug: str) -> tuple[bool, list[tuple[int, list[str]]]]:
    carries_path = base / slug / "carries.tsv"
    if not carries_path.is_file() or carries_path.is_symlink():
        return False, []
    parsed: list[tuple[int, list[str]]] = []
    for lineno, ln in enumerate(carries_path.read_text(encoding="utf-8").splitlines(), start=1):
        if not ln.strip() or ln.startswith("#"):
            continue
        parsed.append((lineno, ln.split("\t")))
    return True, parsed


carry_per_file: list[str] = []
carry_hits: list[str] = []
carry_warns: list[str] = []
carry_total_checked = 0
carry_total_failed = 0
carry_total_role_warns = 0

for rel in rel_files:
    p = root / rel
    slug = p.stem
    lines = p.read_text(encoding="utf-8").splitlines()
    fm_end = -1
    if lines and lines[0].strip() == "---":
        for idx in range(1, len(lines)):
            if lines[idx].strip() == "---":
                fm_end = idx
                break
    affil_lines: set[int] = set()
    affil_key_lines: set[int] = set()
    if fm_end > 0:
        for idx in range(1, fm_end):
            if lines[idx].startswith(("affiliations_2026:", "past_affiliations:")):
                affil_lines.add(idx)
                affil_key_lines.add(idx)
                for j in range(idx + 1, fm_end):
                    if lines[j] and not lines[j].startswith((" ", "\t")):
                        break
                    if lines[j].strip():
                        affil_lines.add(j)

    claims_ok, claim_rows, malformed_claims = load_claims_rows(ev_dir, slug)
    carries_ok, carry_lines = load_carries_lines(ev_dir, slug)
    kind_counts = {k: 0 for k in VALID_CARRY_KINDS}
    unknown_count = 0
    missing_count = 0
    f_spans_checked = 0
    f_carry_failed = 0
    f_role_warns = 0

    if not claims_ok:
        f_carry_failed += 1
        carry_hits.append(f"carry: FAIL {rel}:- [rule 1] row=- missing claims.tsv")
    else:
        for lineno, rid in malformed_claims:
            f_carry_failed += 1
            carry_hits.append(
                f"carry: FAIL {rel}:- [rule 1] row={rid} malformed claims.tsv line {lineno}"
            )
        claims_map = {cid: quote for cid, _url, quote in claim_rows}
        carries_by_id: dict[str, list[tuple[str, str]]] = {}
        malformed_carries_ids: set[str] = set()
        if carries_ok:
            for lineno, parts in carry_lines:
                if len(parts) != 3:
                    f_carry_failed += 1
                    rid = parts[0].strip() if parts and parts[0].strip() else "-"
                    if rid != "-":
                        malformed_carries_ids.add(rid)
                    carry_hits.append(
                        f"carry: FAIL {rel}:- [rule 1] row={rid} malformed carries.tsv line {lineno}"
                    )
                    continue
                cid, kind, span = parts[0].strip(), parts[1].strip(), parts[2]
                if cid not in claims_map:
                    f_carry_failed += 1
                    carry_hits.append(
                        f"carry: FAIL {rel}:- [rule 1] row={cid} carries row id not in claims.tsv"
                    )
                    continue
                carries_by_id.setdefault(cid, []).append((kind, span))

        given_name, surname = extract_name_parts(lines, fm_end)
        name_tokens = extract_name_tokens(lines, fm_end)
        dated_title_by_expr: dict[str, list[tuple[str, str, bool]]] = {}

        for cid, claim_url, quote in claim_rows:
            entries = carries_by_id.get(cid, [])
            if not entries:
                if cid in malformed_carries_ids:
                    continue
                missing_count += 1
                f_carry_failed += 1
                carry_hits.append(f"carry: FAIL {rel}:- [rule 1] row={cid} missing carries.tsv line")
                continue

            seen_kinds: set[str] = set()
            for kind, span in entries:
                if kind not in VALID_CARRY_KINDS:
                    unknown_count += 1
                    f_carry_failed += 1
                    carry_hits.append(f"carry: FAIL {rel}:- [rule 1] row={cid} unknown kind {kind!r}")
                    continue
                if kind not in seen_kinds:
                    kind_counts[kind] += 1
                    seen_kinds.add(kind)
                if kind == "other":
                    continue

                f_spans_checked += 1
                n_span = norm_ws(span)
                n_quote = norm_ws(quote)
                span_verbatim_ok = True

                # Rule 2: non-empty, non-NONE, verbatim substring (whitespace collapsed, case counts)
                if not n_span or n_span == "NONE":
                    span_verbatim_ok = False
                    f_carry_failed += 1
                    carry_hits.append(f"carry: FAIL {rel}:- [rule 2] row={cid} {kind} empty or NONE span")
                elif n_span not in n_quote:
                    span_verbatim_ok = False
                    f_carry_failed += 1
                    carry_hits.append(f"carry: FAIL {rel}:- [rule 2] row={cid} {kind} span not verbatim in quote")

                # Rule 3: footer/copyright rule on authorship and credit
                if kind in FOOTER_KINDS:
                    if FOOTER_RE.search(quote) or (n_span not in ("", "NONE") and FOOTER_RE.search(span)):
                        f_carry_failed += 1
                        carry_hits.append(
                            f"carry: FAIL {rel}:- [rule 3] row={cid} {kind} footer/copyright marker"
                        )

                # Rule 4: surname + own-page rules (FAIL on authorship/credit; report-only WARN on role)
                row_own_kind = (
                    own_page_kind(claim_url, given_name, surname)
                    if (kind in PERSON_FAIL_KINDS or kind == "dated-title")
                    else None
                )
                if kind in PERSON_FAIL_KINDS:
                    if n_span not in ("", "NONE"):
                        if not surname:
                            f_carry_failed += 1
                            carry_hits.append(f"carry: FAIL {rel}:1 [rule 4] row={cid} missing real_name")
                        elif not surname_in_span(surname, n_span):
                            f_carry_failed += 1
                            carry_hits.append(
                                f"carry: FAIL {rel}:- [rule 4] row={cid} {kind} span missing surname {surname}"
                            )
                    if row_own_kind == "malformed":
                        f_carry_failed += 1
                        carry_hits.append(
                            f"carry: FAIL {rel}:- [rule 4] row={cid} {kind} malformed url"
                        )
                    elif row_own_kind in OWN_PAGE_RULE4_KINDS:
                        f_carry_failed += 1
                        carry_hits.append(
                            f"carry: FAIL {rel}:- [rule 4] row={cid} {kind} on own page ({row_own_kind})"
                        )
                elif kind in PERSON_WARN_KINDS and n_span not in ("", "NONE"):
                    if not surname:
                        f_role_warns += 1
                        carry_warns.append(
                            f"carry: WARN {rel}:1 [rule 4] row={cid} role span missing surname -"
                        )
                    elif not surname_in_span(surname, n_span):
                        f_role_warns += 1
                        carry_warns.append(
                            f"carry: WARN {rel}:- [rule 4] row={cid} role span missing surname {surname}"
                        )

                # Rule 6: dated-title may not rest on own page (cv, site, profile, author)
                if kind == "dated-title":
                    if row_own_kind == "malformed":
                        f_carry_failed += 1
                        carry_hits.append(
                            f"carry: FAIL {rel}:- [rule 6] row={cid} dated-title malformed url"
                        )
                    elif row_own_kind in OWN_PAGE_RULE6_KINDS:
                        f_carry_failed += 1
                        carry_hits.append(
                            f"carry: FAIL {rel}:- [rule 6] row={cid} dated-title on own page ({row_own_kind})"
                        )
                    for de in dict.fromkeys(extract_date_exprs(quote)):
                        dated_title_by_expr.setdefault(de, []).append((cid, n_span, span_verbatim_ok))

        # Rule 5: dated-title tie on affiliations_2026/past_affiliations lines and title-word body sentences
        if dated_title_by_expr:
            for idx in sorted(affil_lines):
                scan = lines[idx]
                if idx in affil_key_lines:
                    km = YAML_KEY_RE.match(scan)
                    if km:
                        scan = km.group(1)
                line_exprs = extract_date_exprs(scan)
                if not line_exprs:
                    continue
                line_words = extract_line_words(scan)
                for expr in dict.fromkeys(line_exprs):
                    cands = dated_title_by_expr.get(expr)
                    if not cands:
                        continue
                    if not any(ok_verb for _cid, _ns, ok_verb in cands):
                        continue
                    f_spans_checked += 1
                    matched = False
                    for _cid, n_span, ok_verb in cands:
                        if not ok_verb:
                            continue
                        if expr not in extract_date_exprs(n_span):
                            continue
                        req_words = extract_title_words(n_span, name_tokens)
                        if req_words and all(word_in_line(w, line_words) for w in req_words):
                            matched = True
                            break
                    if not matched:
                        f_carry_failed += 1
                        rids = ",".join(dict.fromkeys(c[0] for c in cands))
                        carry_hits.append(
                            f"carry: FAIL {rel}:{idx + 1} [rule 5] row={rids} dated-title tie failed for {expr}"
                        )

            body_start = fm_end + 1 if fm_end >= 0 else 0
            for idx in range(body_start, len(lines)):
                raw = lines[idx].strip()
                if not raw:
                    continue
                for sent in split_sentences(raw):
                    sent_exprs = extract_date_exprs(sent)
                    if not sent_exprs:
                        continue
                    sent_words = extract_line_words(sent)
                    for expr in dict.fromkeys(sent_exprs):
                        cands = dated_title_by_expr.get(expr)
                        if not cands:
                            continue
                        # Scan-set gate: sentence must share at least min(2, len(tws)) title words with a matching row's span
                        in_scan_set = False
                        for _cid, n_span, ok_verb in cands:
                            if not ok_verb:
                                continue
                            tws = extract_title_words(n_span, name_tokens)
                            if tws and sum(1 for w in tws if word_in_line(w, sent_words)) >= min(2, len(tws)):
                                in_scan_set = True
                                break
                        if not in_scan_set:
                            continue
                        f_spans_checked += 1
                        matched = False
                        for _cid, n_span, ok_verb in cands:
                            if not ok_verb:
                                continue
                            if expr not in extract_date_exprs(n_span):
                                continue
                            req_words = extract_title_words(n_span, name_tokens)
                            if req_words and all(word_in_line(w, sent_words) for w in req_words):
                                matched = True
                                break
                        if not matched:
                            f_carry_failed += 1
                            rids = ",".join(dict.fromkeys(c[0] for c in cands))
                            carry_hits.append(
                                f"carry: FAIL {rel}:{idx + 1} [rule 5] row={rids} dated-title tie failed for {expr}"
                            )

    carry_total_checked += f_spans_checked
    carry_total_failed += f_carry_failed
    carry_total_role_warns += f_role_warns
    kinds_str = ",".join(f"{k}:{kind_counts[k]}" for k in VALID_CARRY_KINDS)
    carry_per_file.append(
        f"carry: {rel} kinds={kinds_str},missing:{missing_count},unknown:{unknown_count} "
        f"spans_checked={f_spans_checked} failed={f_carry_failed} role_warns={f_role_warns}"
    )

if carry_total_failed == 0:
    print("ok carry")
else:
    print(f"FAIL carry: {carry_total_failed} of {carry_total_checked} checked spans failed")
print(f"carry: role_warns={carry_total_role_warns}")
for cpl in carry_per_file:
    print(cpl)
for ch in carry_hits:
    print(ch)
for cw in carry_warns:
    print(cw)

sys.exit(1 if (total_failed or carry_total_failed) else 0)
PY
  )
  dates_rc=$?
  printf '%s\n' "$dates_out"
  if [ "$dates_rc" -ne 0 ]; then
    overall=1
  fi
fi

exit "$overall"
