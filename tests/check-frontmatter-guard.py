#!/usr/bin/env python3
"""Regression tests for .github/workflows/lint-frontmatter.yml.

Extracts the exact `Validate frontmatter` Python script from the workflow file
and runs it against the live repository and synthetic fixture repositories so
parser bypasses, scope drift, malformed inputs, and workflow trigger gaps fail
loudly.

Run from repo root:
  python3 tests/check-frontmatter-guard.py
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

import yaml

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "lint-frontmatter.yml"
DEFAULT_BUNDLES_SCRIPT = (
    "#!/usr/bin/env bash\n"
    "DEFAULT_BUNDLES=(gsd brain cognee hyperframes superintelligence m0)\n"
)
DEFAULT_VENDOR_LOCK = [
    {"name": "Vendored", "paths": ["skills/vendored-demo/**"]},
]
REQUIRED_TRIGGER_PATHS = (
    "skills/**/SKILL.md",
    "systems/**/SKILL.md",
    "adapters/*/skills/**/SKILL.md",
    "adapters/*/manifest.json",
    "adapters/*/install.sh",
    "data/vendor-lock.json",
    "scripts/installable-bundles.sh",
    ".github/workflows/lint-frontmatter.yml",
    "tests/check-frontmatter-guard.py",
)
VALID_SKILL = (
    "---\n"
    "name: alpha\n"
    "description: Single-line description.\n"
    "---\n"
    "\n"
    "# Alpha\n"
)


def load_workflow() -> dict:
    return yaml.safe_load(WORKFLOW_PATH.read_text(encoding="utf-8"))


def extract_validator_script(workflow: dict) -> str:
    steps = workflow["jobs"]["lint"]["steps"]
    for step in steps:
        if step.get("name") == "Validate frontmatter":
            run = step["run"]
            match = re.search(r"python3 <<'PY'\n(.*)\nPY\s*$", run, re.S)
            if not match:
                raise AssertionError("Could not extract Python heredoc from Validate frontmatter step")
            return match.group(1)
    raise AssertionError("Validate frontmatter step not found in lint-frontmatter.yml")


def run_validator(script: str, root: pathlib.Path) -> subprocess.CompletedProcess[str]:
    env = dict(os.environ)
    env["COCO_LINT_ROOT"] = str(root)
    return subprocess.run(
        [sys.executable, "-c", script],
        cwd=str(root),
        env=env,
        capture_output=True,
        text=True,
    )


def make_fixture(
    base: pathlib.Path,
    name: str,
    files: dict[str, str | bytes],
    *,
    include_vendor_lock: bool = True,
    include_bundles: bool = True,
    optional_dirs: bool = True,
) -> pathlib.Path:
    root = base / name
    root.mkdir(parents=True)
    if include_vendor_lock:
        lock_path = root / "data" / "vendor-lock.json"
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        lock_path.write_text(json.dumps(DEFAULT_VENDOR_LOCK), encoding="utf-8")
    if include_bundles:
        bundles_path = root / "scripts" / "installable-bundles.sh"
        bundles_path.parent.mkdir(parents=True, exist_ok=True)
        bundles_path.write_text(DEFAULT_BUNDLES_SCRIPT, encoding="utf-8")
    if optional_dirs:
        (root / "agents").mkdir(exist_ok=True)
        (root / "commands").mkdir(exist_ok=True)
    for rel, content in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, bytes):
            path.write_bytes(content)
        else:
            path.write_text(content, encoding="utf-8")
    return root


def check_trigger_coverage(workflow: dict, failures: list[str]) -> None:
    on_block = workflow.get("on")
    if on_block is None:
        # PyYAML 1.1 parses the bare YAML key `on` as boolean True.
        on_block = workflow.get(True)
    if not isinstance(on_block, dict):
        failures.append("trigger: missing `on` mapping in lint-frontmatter.yml")
        return
    pr_block = on_block.get("pull_request") or {}
    paths = set(pr_block.get("paths") or [])
    missing = [p for p in REQUIRED_TRIGGER_PATHS if p not in paths]
    if missing:
        failures.append(f"trigger: on.pull_request.paths missing {missing}")
    steps = workflow["jobs"]["lint"]["steps"]
    runs_guard = any("tests/check-frontmatter-guard.py" in (s.get("run") or "") for s in steps)
    if not runs_guard:
        failures.append("workflow: no step runs tests/check-frontmatter-guard.py")


def expect_pass(
    label: str,
    script: str,
    root: pathlib.Path,
    failures: list[str],
) -> None:
    proc = run_validator(script, root)
    output = proc.stdout + proc.stderr
    if proc.returncode != 0 or "All frontmatter valid." not in proc.stdout:
        failures.append(f"{label}: expected exit 0, got {proc.returncode}: {output.strip()[:400]}")


def expect_fail(
    label: str,
    script: str,
    root: pathlib.Path,
    expected_terms: tuple[str, ...],
    failures: list[str],
) -> None:
    proc = run_validator(script, root)
    output = proc.stdout + proc.stderr
    if "Traceback (most recent call last)" in output:
        failures.append(f"{label}: crashed with traceback: {output.strip()[:400]}")
        return
    if proc.returncode == 0:
        failures.append(f"{label}: expected failure containing {expected_terms}, got exit 0")
        return
    lower = output.lower()
    if not any(term.lower() in lower for term in expected_terms):
        failures.append(
            f"{label}: failed without expected message {expected_terms}: {output.strip()[:400]}"
        )


def skill_doc(body: str) -> str:
    return f"---\n{body}---\n\n# Demo\n"


def main() -> int:
    workflow = load_workflow()
    script = extract_validator_script(workflow)
    failures: list[str] = []

    check_trigger_coverage(workflow, failures)
    expect_pass("live_repo", script, REPO_ROOT, failures)

    with tempfile.TemporaryDirectory(prefix="coco-fm-guard-") as tmp:
        base = pathlib.Path(tmp)

        pass_cases: list[tuple[str, dict[str, str | bytes], dict]] = [
            (
                "valid_crlf_and_inline_dashes",
                {
                    "skills/alpha/SKILL.md": (
                        b"---\r\n"
                        b"name: alpha\r\n"
                        b'description: "Single --- line."\r\n'
                        b"domain: ops\r\n"
                        b"supports: [claude-code]\r\n"
                        b"---\r\n\r\n# Alpha\r\n"
                    )
                },
                {},
            ),
            (
                "valid_vendor_locked_block_scalar",
                {
                    "skills/vendored-demo/SKILL.md": skill_doc(
                        "name: vendored-demo\ndescription: |\n  line1\n  line2\n"
                    )
                },
                {},
            ),
            (
                "valid_opt_in_reverse_skill_duplicate",
                {
                    "skills/alpha/SKILL.md": VALID_SKILL,
                    "systems/reverse-skill/skills/alpha/SKILL.md": VALID_SKILL,
                },
                {},
            ),
            (
                "valid_separate_adapter_same_name",
                {
                    "adapters/cursor/skills/helper/SKILL.md": skill_doc(
                        "name: helper\ndescription: Cursor helper.\n"
                    ),
                    "adapters/windsurf/skills/helper/SKILL.md": skill_doc(
                        "name: helper\ndescription: Windsurf helper.\n"
                    ),
                },
                {},
            ),
            (
                "valid_team_skill_single_line",
                {
                    "systems/superintelligence/demo-team/SKILL.md": skill_doc(
                        'name: demo-team\ndescription: Team entry.\nlast_updated: "2026-01-01"\n'
                    )
                },
                {},
            ),
            (
                "valid_missing_optional_dirs",
                {"skills/alpha/SKILL.md": VALID_SKILL},
                {"optional_dirs": False},
            ),
            (
                "valid_large_body_small_frontmatter",
                {
                    "skills/alpha/SKILL.md": VALID_SKILL + ("x" * 300_000) + "\n"
                },
                {},
            ),
        ]
        for label, files, opts in pass_cases:
            root = make_fixture(base, label, files, **opts)
            expect_pass(label, script, root, failures)

        fail_cases: list[tuple[str, dict[str, str | bytes], tuple[str, ...], dict]] = [
            (
                "double_quoted_key_block_scalar",
                {"skills/a/SKILL.md": skill_doc('name: a\n"description": |\n  hello\n')},
                ("single-line",),
                {},
            ),
            (
                "single_quoted_key_block_scalar",
                {"skills/a/SKILL.md": skill_doc("name: a\n'description': >\n  hello\n")},
                ("single-line",),
                {},
            ),
            (
                "spaced_key_block_scalar",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription : |\n  hello\n")},
                ("single-line",),
                {},
            ),
            (
                "unicode_escaped_key_block_scalar",
                {"skills/a/SKILL.md": skill_doc('name: a\n"\\u0064escription": |\n  hello\n')},
                ("single-line",),
                {},
            ),
            (
                "alias_block_scalar",
                {"skills/a/SKILL.md": skill_doc("tmp: &a |\n  hello\nname: a\ndescription: *a\n")},
                ("single-line",),
                {},
            ),
            (
                "dup_desc_single_and_block",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: ok\ndescription: |\n  bad\n")},
                ("duplicate",),
                {},
            ),
            (
                "dup_desc_quoted_and_plain",
                {"skills/a/SKILL.md": skill_doc('name: a\ndescription: one\n"description": two\n')},
                ("duplicate",),
                {},
            ),
            (
                "dup_name_key",
                {"skills/a/SKILL.md": skill_doc("name: one\n'name': two\ndescription: ok\n")},
                ("duplicate",),
                {},
            ),
            (
                "dup_agent_key",
                {"agents/a.md": skill_doc("name: one\nname: two\ndescription: ok\n")},
                ("duplicate",),
                {},
            ),
            (
                "merge_key_bypass",
                {
                    "skills/a/SKILL.md": skill_doc(
                        "_base: &b\n  description: |\n    hidden\nname: a\n<<: *b\n"
                    )
                },
                ("merge", "non-string", "single-line"),
                {},
            ),
            (
                "plain_folded_multiline",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: first line\n  second line\n")},
                ("single-line",),
                {},
            ),
            (
                "double_quoted_multiline",
                {"skills/a/SKILL.md": skill_doc('name: a\ndescription: "first\nsecond"\n')},
                ("single-line",),
                {},
            ),
            (
                "single_quoted_multiline",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: 'first\nsecond'\n")},
                ("single-line",),
                {},
            ),
            (
                "double_quoted_escaped_newline",
                {"skills/a/SKILL.md": skill_doc('name: a\ndescription: "first\\nsecond"\n')},
                ("single-line",),
                {},
            ),
            (
                "non_string_description",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: 42\n")},
                ("description",),
                {},
            ),
            (
                "empty_description",
                {"skills/a/SKILL.md": skill_doc('name: a\ndescription: "   "\n')},
                ("description",),
                {},
            ),
            (
                "name_int",
                {"skills/a/SKILL.md": skill_doc("name: 123\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "name_bool_true",
                {"skills/a/SKILL.md": skill_doc("name: true\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "name_bool_yes",
                {"skills/a/SKILL.md": skill_doc("name: yes\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "name_list",
                {"skills/a/SKILL.md": skill_doc("name: [a]\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "name_null",
                {"skills/a/SKILL.md": skill_doc("name: null\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "name_empty",
                {"skills/a/SKILL.md": skill_doc('name: ""\ndescription: ok\n')},
                ("name",),
                {},
            ),
            (
                "agent_name_int",
                {"agents/a.md": skill_doc("name: 123\ndescription: ok\n")},
                ("name",),
                {},
            ),
            (
                "dup_default_bundle_skill_name",
                {
                    "skills/alpha/SKILL.md": VALID_SKILL,
                    "systems/brain/skills/alpha/SKILL.md": VALID_SKILL,
                },
                ("duplicate default skill name",),
                {},
            ),
            (
                "dup_team_skill_name",
                {
                    "skills/alpha/SKILL.md": VALID_SKILL,
                    "systems/superintelligence/demo-team/SKILL.md": skill_doc(
                        'name: alpha\ndescription: Team entry.\nlast_updated: "2026-01-01"\n'
                    ),
                },
                ("duplicate default skill name",),
                {},
            ),
            (
                "dup_adapter_vs_default_name",
                {
                    "skills/alpha/SKILL.md": VALID_SKILL,
                    "adapters/cursor/skills/alpha/SKILL.md": VALID_SKILL,
                },
                ("duplicate",),
                {},
            ),
            (
                "dup_within_same_adapter",
                {
                    "adapters/cursor/skills/one/SKILL.md": skill_doc(
                        "name: helper\ndescription: First.\n"
                    ),
                    "adapters/cursor/skills/two/SKILL.md": skill_doc(
                        "name: helper\ndescription: Second.\n"
                    ),
                },
                ("duplicate",),
                {},
            ),
            (
                "team_skill_block_scalar",
                {
                    "systems/superintelligence/demo-team/SKILL.md": skill_doc(
                        'name: demo-team\ndescription: |\n  multi\nlast_updated: "2026-01-01"\n'
                    )
                },
                ("single-line",),
                {},
            ),
            (
                "invalid_utf8_in_frontmatter",
                {"skills/bad/SKILL.md": b"---\nname: bad\ndescription: \xff\n---\n"},
                ("utf-8",),
                {},
            ),
            (
                "invalid_utf8_in_body",
                {"skills/bad/SKILL.md": b"---\nname: bad\ndescription: ok\n---\nbody \xff\n"},
                ("utf-8",),
                {},
            ),
            (
                "oversized_frontmatter_closed",
                {
                    "skills/big/SKILL.md": skill_doc(
                        "name: big\ndescription: " + ("a" * 270_000) + "\n"
                    )
                },
                ("exceeds", "oversized", "too large"),
                {},
            ),
            (
                "oversized_frontmatter_unclosed",
                {"skills/big/SKILL.md": "---\nname: big\ndescription: " + ("a" * 270_000)},
                ("exceeds", "oversized", "too large"),
                {},
            ),
            (
                "missing_opening_delimiter",
                {"skills/a/SKILL.md": "name: a\ndescription: ok\n"},
                ("frontmatter",),
                {},
            ),
            (
                "missing_closing_delimiter",
                {"skills/a/SKILL.md": "---\nname: a\ndescription: ok\n"},
                ("frontmatter",),
                {},
            ),
            (
                "inline_dashes_not_closing",
                {"skills/a/SKILL.md": "---\nname: a\ndescription: foo --- bar\n"},
                ("frontmatter",),
                {},
            ),
            (
                "non_mapping_yaml",
                {"skills/a/SKILL.md": "---\n- a\n- b\n---\n"},
                ("mapping",),
                {},
            ),
            (
                "non_scalar_key",
                {"skills/a/SKILL.md": "---\n? [a, b]\n: c\n---\n"},
                ("key",),
                {},
            ),
            (
                "missing_installable_bundles",
                {"skills/alpha/SKILL.md": VALID_SKILL},
                ("installable-bundles",),
                {"include_bundles": False},
            ),
            (
                "missing_vendor_lock",
                {"skills/alpha/SKILL.md": VALID_SKILL},
                ("vendor-lock",),
                {"include_vendor_lock": False},
            ),
            (
                "invalid_domain",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: ok\ndomain: bogus\n")},
                ("unknown domain",),
                {},
            ),
            (
                "invalid_supports",
                {
                    "skills/a/SKILL.md": skill_doc(
                        "name: a\ndescription: ok\nsupports: [not-an-adapter]\n"
                    )
                },
                ("unknown adapter",),
                {},
            ),
            (
                "empty_frontmatter_body_spoof",
                {"skills/a/SKILL.md": "---\n---\nname: a\ndescription: ok\n---\n"},
                ("mapping",),
                {},
            ),
            (
                "vendor_lock_paths_string_not_list",
                {
                    "data/vendor-lock.json": json.dumps([{"paths": "skills/vendored-demo/**"}]),
                    "skills/a/SKILL.md": VALID_SKILL,
                },
                ("list of strings",),
                {},
            ),
            (
                "quoted_default_bundles_still_deduped",
                {
                    "scripts/installable-bundles.sh": 'DEFAULT_BUNDLES=("brain" "superintelligence")\n',
                    "skills/dup/SKILL.md": skill_doc("name: dup\ndescription: first\n"),
                    "systems/brain/skills/dup/SKILL.md": skill_doc("name: dup\ndescription: second\n"),
                },
                ("duplicate default skill name",),
                {},
            ),
            (
                "nul_byte_in_frontmatter_no_traceback",
                {"skills/a/SKILL.md": b"---\nname: a\ndescription: bad\x00byte\n---\n"},
                ("YAML parse error",),
                {},
            ),
            (
                "invalid_yaml_date_no_traceback",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: ok\nlast_updated: 2026-02-30\n")},
                ("YAML parse error",),
                {},
            ),
            (
                "unicode_line_separator_escapes",
                {"skills/a/SKILL.md": skill_doc('name: a\ndescription: "line1\\Lline2"\n')},
                ("multiline",),
                {},
            ),
            (
                "bundles_comment_with_paren_still_deduped",
                {
                    "scripts/installable-bundles.sh": (
                        "DEFAULT_BUNDLES=(\n"
                        "  brain # core (required)\n"
                        "  gsd\n"
                        ")\n"
                    ),
                    "skills/dup/SKILL.md": skill_doc("name: dup\ndescription: first\n"),
                    "systems/gsd/skills/dup/SKILL.md": skill_doc("name: dup\ndescription: second\n"),
                },
                ("duplicate default skill name",),
                {},
            ),
            (
                "explicit_bool_tag_no_traceback",
                {"skills/a/SKILL.md": skill_doc("name: a\ndescription: !!bool maybe\n")},
                ("YAML parse error",),
                {},
            ),
        ]
        for label, files, terms, opts in fail_cases:
            root = make_fixture(base, label, files, **opts)
            expect_fail(label, script, root, terms, failures)

    if failures:
        print(f"FAIL: {len(failures)} frontmatter guard check(s) failed:")
        for item in failures:
            print(f"  - {item}")
        return 1

    print(f"PASS: all frontmatter guard checks passed ({len(pass_cases) + 1} pass, {len(fail_cases)} fail cases).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
