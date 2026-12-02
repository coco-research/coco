#!/usr/bin/env bash
# Batch verification gate for Super Intelligence persona edits.
# Usage: scripts/persona-batch-check.sh <dept> <files...>
# Prints exactly 4 status lines (checker, links, router-eval, count-sync).
# Exit codes: 0 = all 4 ok, 1 = one or more checks failed, 2 = usage/input error.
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

if [ "$#" -lt 2 ]; then
  usage_err "usage: persona-batch-check.sh <dept> <file...>"
fi

dept="$1"
shift

CALLER_PWD="$(pwd -P)"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd -P)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd -P)"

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
exit "$overall"
