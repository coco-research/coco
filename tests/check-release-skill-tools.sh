#!/usr/bin/env bash
# Structural and security verification for release-skill-tools.yml and release-please.yml.
# Compatible with bash 3.2 and bash 5. Zero network calls, zero Cargo builds.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)

REL_WF="$ROOT/.github/workflows/release-skill-tools.yml"
RP_WF="$ROOT/.github/workflows/release-please.yml"

fail() { echo "FAIL: $*" >&2; exit 1; }

[[ -f "$REL_WF" ]] || fail "missing $REL_WF"
[[ -f "$RP_WF" ]] || fail "missing $RP_WF"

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

REL_JSON=$(load_yaml_json "$REL_WF") || fail "invalid YAML in $REL_WF"
RP_JSON=$(load_yaml_json "$RP_WF") || fail "invalid YAML in $RP_WF"

REL_JSON="$REL_JSON" RP_JSON="$RP_JSON" python3 - "$REL_WF" <<'PY'
import json
import os
import pathlib
import re
import sys

rel_path = pathlib.Path(sys.argv[1])
rel_text = rel_path.read_text(encoding="utf-8")
rel = json.loads(os.environ["REL_JSON"])
rp = json.loads(os.environ["RP_JSON"])

def get_on(doc):
    # YAML 1.1 parsers map bare `on:` to boolean True ("true" after JSON stringify).
    return doc.get("on") if "on" in doc else doc.get("true")

on_block = get_on(rel)
assert isinstance(on_block, dict), "release-skill-tools.yml missing `on:` mapping"

wc = on_block.get("workflow_call", {}).get("inputs", {}).get("tag_name")
assert isinstance(wc, dict) and wc.get("required") is True and wc.get("type") == "string", (
    "workflow_call must define required string input tag_name"
)

wd = on_block.get("workflow_dispatch", {}).get("inputs", {}).get("tag")
assert isinstance(wd, dict) and wd.get("required") is True and wd.get("type") == "string", (
    "workflow_dispatch must define required string input tag"
)

forbidden_cache = "swatinem/" + "rust-cache"
assert forbidden_cache not in rel_text, "release-skill-tools.yml must not reference rust-cache action"

sha_re = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")
jobs = rel.get("jobs")
assert isinstance(jobs, dict) and jobs, "release-skill-tools.yml missing jobs"

top_perms = rel.get("permissions")
assert top_perms == {"contents": "read"}, f"top-level permissions must be contents: read, got {top_perms!r}"

uses_count = 0
write_jobs = []
build_runs = []
release_runs = []
for jname, job in jobs.items():
    assert isinstance(job, dict), f"job {jname} must be a mapping"
    perms = job.get("permissions")
    if isinstance(perms, dict) and perms.get("contents") == "write":
        write_jobs.append(jname)
        assert perms == {"contents": "write"}, f"job {jname} permissions too broad: {perms!r}"
    else:
        assert perms == {"contents": "read"}, f"job {jname} must declare contents: read, got {perms!r}"
    for step in job.get("steps", []):
        if "uses" in step:
            uses_count += 1
            ref = step["uses"]
            assert sha_re.match(ref), f"action not pinned to 40-char SHA: {ref!r}"
            if ref.startswith("actions/checkout@"):
                cw = step.get("with", {})
                assert cw.get("persist-credentials") is False, "actions/checkout must set persist-credentials: false"
                assert cw.get("ref") == "${{ inputs.tag_name || inputs.tag }}", "actions/checkout must pin ref to release tag"
        if "run" in step:
            if jname in write_jobs:
                release_runs.append(step["run"])
            else:
                build_runs.append(step["run"])

assert uses_count >= 3, f"expected checkout, upload-artifact, and download-artifact uses:, got {uses_count}"
assert len(write_jobs) == 1, f"contents: write must be scoped to exactly one release job, got {write_jobs!r}"
release_job = jobs[write_jobs[0]]
assert release_job.get("needs"), "release job must depend on build job via needs"

expected_targets = {
    "aarch64-apple-darwin": "macos-latest",
    "x86_64-apple-darwin": "macos-latest",
    "x86_64-unknown-linux-gnu": "ubuntu-latest",
    "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
}
found_targets = {}
for jname, job in jobs.items():
    if jname in write_jobs:
        continue
    for entry in job.get("strategy", {}).get("matrix", {}).get("include", []):
        found_targets[entry["target"]] = entry["os"]
assert found_targets == expected_targets, f"matrix mismatch: {found_targets!r} != {expected_targets!r}"
assert "macos-13" not in rel_text, "must not use retired macos-13 runner"

build_blob = "\n".join(build_runs)
for needle in ("cargo build --release --locked --offline", "-p coco-skill-tools", "coco-skill-tools-${TARGET}"):
    assert needle in build_blob, f"build steps missing {needle!r}"

rel_blob = "\n".join(release_runs)
for needle in (
    "^v[0-9]+\\.[0-9]+\\.[0-9]+([.-][0-9A-Za-z.-]+)?$",
    "sha256sum",
    "coco-skill-tools-SHA256SUMS",
    "gh release upload",
    "--clobber",
):
    assert needle in rel_blob, f"release steps missing {needle!r}"

assert "GH_TOKEN: ${{ github.token }}" in rel_text, "release upload must use github.token via GH_TOKEN"
assert "GH_REPO: ${{ github.repository }}" in rel_text, "release upload must pass GH_REPO for checkout-less job"
low = rel_text.lower()
assert "transport" in low and "integrity" in low and "sha256sums" in low, (
    "release-skill-tools.yml must document same-release SHA256SUMS transport-integrity trust boundary"
)

# Verify caller wiring in release-please.yml.
rp_jobs = rp.get("jobs", {})
rp_out = rp_jobs.get("release-please", {}).get("outputs", {})
assert rp_out.get("tag_name") == "${{ steps.release.outputs.tag_name }}", (
    f"release-please must export tag_name output, got {rp_out!r}"
)
caller = rp_jobs.get("release-skill-tools")
assert isinstance(caller, dict), "release-please.yml missing release-skill-tools job"
assert caller.get("needs") == "release-please", "caller job must need release-please"
assert caller.get("if") == "needs.release-please.outputs.release_created == 'true'", "caller job missing release_created guard"
assert caller.get("uses") == "./.github/workflows/release-skill-tools.yml", "caller job uses wrong reusable workflow"
assert caller.get("with", {}).get("tag_name") == "${{ needs.release-please.outputs.tag_name }}", (
    "caller job must forward tag_name output"
)
assert caller.get("permissions") == {"contents": "write"}, (
    f"caller job permissions must be contents: write only, got {caller.get('permissions')!r}"
)

print("PASS: release-skill-tools workflow and release-please caller checks passed")
PY
