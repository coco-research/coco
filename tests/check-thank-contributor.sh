#!/usr/bin/env bash
# Structural and security checks for .github/workflows/thank-contributor.yml.
# Compatible with bash 3.2 and bash 5. Zero network calls, zero Cargo builds.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
WF="$ROOT/.github/workflows/thank-contributor.yml"

fail() { echo "FAIL: $*" >&2; exit 1; }

[[ -f "$WF" ]] || fail "missing $WF"

load_yaml_json() {
  local path="$1"
  if python3 -c "import yaml" >/dev/null 2>&1; then
    python3 -c 'import json, sys, yaml; print(json.dumps(yaml.safe_load(open(sys.argv[1], encoding="utf-8"))))' "$path"
  elif command -v ruby >/dev/null 2>&1; then
    ruby -ryaml -rjson -e '
      def norm(v)
        case v
        when Hash then v.each_with_object({}) { |(k, val), h| h[k.to_s] = norm(val) }
        when Array then v.map { |x| norm(x) }
        else v
        end
      end
      puts JSON.generate(norm(YAML.safe_load(File.read(ARGV[0]))))
    ' "$path"
  else
    fail "need python3 PyYAML or ruby YAML parser"
  fi
}

WF_JSON=$(load_yaml_json "$WF") || fail "invalid YAML in $WF"

WF_JSON="$WF_JSON" python3 - "$WF" <<'PY'
import json
import os
import pathlib
import re
import subprocess
import sys

wf_text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
doc = json.loads(os.environ["WF_JSON"])
assert isinstance(doc, dict), "workflow must parse to a mapping"

assert "\u2014" not in wf_text and "\u2013" not in wf_text, "em/en dash forbidden"
assert not re.search(r"github\.event\.pull_request\.(title|body|head\b)", wf_text), (
    "untrusted pull_request metadata referenced in workflow"
)

on_block = doc.get("on") if "on" in doc else doc.get("true")
assert isinstance(on_block, dict), "missing on: mapping"
assert on_block == {"pull_request_target": {"types": ["closed"]}}, (
    f"trigger must be strictly pull_request_target types [closed], got {on_block!r}"
)

assert doc.get("permissions") == {"contents": "read"}, (
    f"top-level permissions must be contents: read, got {doc.get('permissions')!r}"
)

jobs = doc.get("jobs")
assert isinstance(jobs, dict) and len(jobs) == 1, f"expected 1 job, got {jobs!r}"
jname, job = next(iter(jobs.items()))
assert isinstance(job, dict), f"job {jname} must be a mapping"
assert job.get("runs-on") == "ubuntu-latest", f"unexpected runs-on: {job.get('runs-on')!r}"

expected_if = (
    "github.event.pull_request.merged == true"
    " && github.event.pull_request.user.type == 'User'"
    " && !contains(fromJSON('[\"coco-research\",\"cococyracto\"]'), github.event.pull_request.user.login)"
)
actual_if = " ".join(str(job.get("if", "")).split())
assert actual_if == expected_if, f"job if guard mismatch: {actual_if!r}"

job_perms = job.get("permissions")
assert job_perms == {"pull-requests": "write"}, (
    f"job permissions must be strictly pull-requests: write, got {job_perms!r}"
)

steps = job.get("steps")
assert isinstance(steps, list) and steps, "job missing steps"
env_all = dict(job.get("env") or {})
run_parts = []
for step in steps:
    assert "uses" not in step, f"uses: step forbidden (zero checkout/actions): {step.get('uses')!r}"
    if isinstance(step.get("env"), dict):
        env_all.update(step["env"])
    if "run" in step:
        run_text = step["run"]
        assert "${{" not in run_text, "expression interpolation forbidden inside run:"
        run_parts.append(run_text)

expected_env = {
    "PR_NUMBER": "${{ github.event.pull_request.number }}",
    "PR_AUTHOR": "${{ github.event.pull_request.user.login }}",
    "GH_REPO": "${{ github.repository }}",
    "GH_TOKEN": "${{ github.token }}",
}
for key, val in expected_env.items():
    assert env_all.get(key) == val, f"env {key} must be {val!r}, got {env_all.get(key)!r}"

run_blob = "\n".join(run_parts)
num_re = "^[0-9]+$"
author_re = "^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$"
marker = "<!-- coco-contributor-thank-you -->"
assert num_re in run_blob, f"missing PR_NUMBER regex {num_re!r}"
assert author_re in run_blob, f"missing PR_AUTHOR regex {author_re!r}"
assert "gh api --paginate" in run_blob, "missing paginated gh api idempotency read"
assert marker in run_blob, f"missing idempotency marker {marker!r}"
assert "Thanks for contributing, @${PR_AUTHOR}!" in run_blob, (
    "comment body must tag validated @${PR_AUTHOR}"
)
post_match = re.search(
    r"gh\s+api[^\n]*(--method\s+POST|-X\s+POST)[^\n]*issues/\$\{PR_NUMBER\}/comments",
    run_blob,
)
assert post_match, "missing POST to repos/${GH_REPO}/issues/${PR_NUMBER}/comments"
get_pos = run_blob.find("gh api --paginate")
assert get_pos < post_match.start(), "idempotency check must precede POST"
assert run_blob.find(num_re) < get_pos and run_blob.find(author_re) < get_pos, (
    "env regex validation must precede gh api calls"
)

# Verify exact PR_AUTHOR regex positively and negatively in both Python and bash.
positives = ("a", "ab", "jay23606", "XAE-A-Xii")
negatives = ("-bad", "bad-", "bad_user", "bad name", "", "a" * 40)
py_re = re.compile(author_re)
bash_bin = os.environ.get("BASH_BIN", "/bin/bash")
for sample in positives:
    assert py_re.fullmatch(sample), f"python regex rejected valid login {sample!r}"
    rc = subprocess.run([bash_bin, "-c", '[[ "$1" =~ $2 ]]', "_", sample, author_re]).returncode
    assert rc == 0, f"bash regex rejected valid login {sample!r}"
for sample in negatives:
    assert not py_re.fullmatch(sample), f"python regex accepted invalid login {sample!r}"
    rc = subprocess.run([bash_bin, "-c", '[[ "$1" =~ $2 ]]', "_", sample, author_re]).returncode
    assert rc != 0, f"bash regex accepted invalid login {sample!r}"

low = wf_text.lower()
for term in ("revolutionary", "game-changing", "best-in-class", "world-class", "supercharge", "guaranteed"):
    assert term not in low, f"marketing term forbidden: {term!r}"

print("PASS: thank-contributor workflow checks passed")
PY
