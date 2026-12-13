#!/usr/bin/env bash
# Hermetic Windows Git Bash / POSIX smoke check:
# installs Coco from the local git checkout into a throwaway HOME via install.sh,
# verifies the installed /SI front door and generated command surface, and runs
# meta_select.py offline once against a pricing/architecture prompt.
#
# Run from anywhere: bash tests/check-windows-gitbash-smoke.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# Keep host adapter locations and live user state completely isolated.
unset CLAUDECODE CLAUDE_HOME CURSOR_HOME CLINE_HOME ROO_CODE_HOME CONTINUE_HOME \
      HERMES_PROFILES AMAZON_Q_HOME GROK_HOME COPILOT_HOME WINDSURF_HOME \
      ZED_HOME PI_AGENT_HOME AGENTS_HOME COCO_HOME XDG_CONFIG_HOME APPDATA

export PYTHONUTF8=1
export PYTHONIOENCODING=utf-8
export COCO_NO_UPDATE_CHECK=1
export COCO_ROUTER_M0=0
# Loopback closed port forces deterministic offline keyword fallback without
# touching external hosts or any locally running embedding server.
export COCO_EMBED_URL="http://127.0.0.1:9/v1/embeddings"

# Resolve Python 3 cleanly on Windows Git Bash (where `python` may exist without
# `python3`, or `python3` may point to the Microsoft Store app-execution alias).
PY_BIN=""
for cand in python3 python; do
  if command -v "$cand" >/dev/null 2>&1 \
    && "$cand" -c "import sys; raise SystemExit(0 if sys.version_info[0] >= 3 else 1)" >/dev/null 2>&1; then
    PY_BIN="$(command -v "$cand")"
    break
  fi
done
[[ -n "$PY_BIN" ]] || fail "Python 3 interpreter not found on PATH"

# Ensure `python3` resolves for child shell scripts (`install.sh`, generators).
if ! python3 -c "import sys; raise SystemExit(0 if sys.version_info[0] >= 3 else 1)" >/dev/null 2>&1; then
  mkdir -p "$WORK/bin"
  cat >"$WORK/bin/python3" <<SHIM
#!/usr/bin/env bash
exec "$PY_BIN" "\$@"
SHIM
  chmod +x "$WORK/bin/python3"
  export PATH="$WORK/bin:$PATH"
fi

mkdir -p "$WORK/home" "$WORK/project"
install_log="$WORK/install.log"
if ! (cd "$WORK/project" && HOME="$WORK/home" bash "$ROOT/install.sh" --yes </dev/null >"$install_log" 2>&1); then
  tail -n 50 "$install_log" >&2 || true
  fail "install.sh --yes exited non-zero"
fi

agents_md="$WORK/project/AGENTS.md"
si_dir="$WORK/home/.coco/si-commands"

# Check file existence (-s) rather than -L because Git Bash `ln -s` may copy or symlink.
[[ -s "$agents_md" ]] || fail "expected non-empty $agents_md"
grep -q '^## Super Intelligence Commands$' "$agents_md" || fail "AGENTS.md missing Super Intelligence Commands section"
grep -q '^- `/SI` ' "$agents_md" || fail "AGENTS.md missing /SI front door listing"
grep -q '^- `/SI-Decide` ' "$agents_md" || fail "AGENTS.md missing /SI-Decide command listing"

doors=$(grep -c '^- \*\*[a-z-]*-super-intelligence\*\*' "$agents_md" || true)
[[ "$doors" -eq 13 ]] || fail "expected 13 *-super-intelligence front doors in AGENTS.md, found $doors"

for artifact in SI.md SI-Orchestrate.md SI-Decide.md; do
  [[ -s "$si_dir/$artifact" ]] || fail "missing or empty installed SI artifact: $si_dir/$artifact"
done

si_count=0
for f in "$si_dir"/SI.md "$si_dir"/SI-*.md; do
  [[ -f "$f" ]] || continue
  si_count=$((si_count + 1))
done
[[ "$si_count" -ge 342 ]] || fail "expected >= 342 SI command files in $si_dir, found $si_count"

route_json="$WORK/route.json"
route_err="$WORK/route.err"
if ! "$PY_BIN" "$ROOT/systems/superintelligence/scripts/meta_select.py" \
    -- "Should we price our enterprise API tier per-seat or usage-based?" \
    >"$route_json" 2>"$route_err"; then
  cat "$route_err" >&2 || true
  fail "meta_select.py exited non-zero"
fi

summary=$("$PY_BIN" - "$route_json" <<'PY'
import json, sys

data = json.loads(open(sys.argv[1], encoding="utf-8").read())
if data.get("method") != "keyword":
    sys.exit(f"unexpected routing method: {data.get('method')!r}")
teams = data.get("teams")
if not isinstance(teams, list) or not teams:
    sys.exit("router returned no teams")
for t in teams:
    if not t.get("team_id") or not t.get("short") or not isinstance(t.get("cells"), list):
        sys.exit(f"malformed team entry: {t!r}")
ids = [t["team_id"] for t in teams]
if not any(tid in ids for tid in ("gtm-super-intelligence", "finance-super-intelligence")):
    sys.exit(f"expected pricing-relevant team in {ids!r}")
print(f"method={data['method']} teams={','.join(t['short'] for t in teams)}")
PY
) || fail "router output validation failed"

echo "PASS: Windows Git Bash smoke ($doors front doors, $si_count SI commands, $summary)"
