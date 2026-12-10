#!/usr/bin/env python3
"""Verify README.md's Works-with table matches data/connectors.json.

Usage:
  python3 tests/check-connectors-table.py
  python3 tests/check-connectors-table.py --self-test
"""
import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD_SCRIPT = ROOT / "scripts" / "build-connectors-table.py"
FORBIDDEN_WORDS = ("official", "certified", "partner")
FORBIDDEN_IMAGES = ("![", "<img")
EXPECTED_INTRO = "to see supported AI coding tools"
FORBIDDEN_INTRO = "every supported AI coding tool"


def _load_builder():
    spec = importlib.util.spec_from_file_location("build_connectors_table", BUILD_SCRIPT)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {BUILD_SCRIPT}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _join_names(names: list[str]) -> str:
    if len(names) == 1:
        return names[0]
    if len(names) == 2:
        return f"{names[0]} and {names[1]}"
    return f"{', '.join(names[:-1])} and {names[-1]}"


def _extract_block(readme_text: str, builder) -> str:
    start_idx = readme_text.find(builder.START_MARKER)
    end_idx = readme_text.find(builder.END_MARKER)
    if start_idx == -1 or end_idx == -1 or end_idx <= start_idx:
        raise ValueError("README.md missing Works-with markers")
    return readme_text[start_idx + len(builder.START_MARKER) : end_idx].strip()


def _validate_wording(root: Path, builder) -> list[str]:
    errors: list[str] = []
    readme_text = (root / "README.md").read_text(encoding="utf-8")
    catalog = json.loads((root / "data" / "connectors.json").read_text(encoding="utf-8"))
    connectors = catalog.get("connectors") or []
    block = _extract_block(readme_text, builder)
    block_lower = block.lower()

    # Legend must name the exact tested rows in data order.
    tested_names = [row["name"] for row in connectors if row.get("level") == "tested"]
    if not tested_names:
        errors.append("connectors.json has zero 'tested' rows")
    else:
        verb = "was" if len(tested_names) == 1 else "were"
        expected_legend = (
            f"Checked: {_join_names(tested_names)} {verb} tested by running in the real tool "
            "(marked `tested`); the others were checked against the tool's documented "
            "config file (`config`) or docs (`docs`)."
        )
        if expected_legend not in block.splitlines():
            errors.append(f"generated block missing exact Checked legend: {expected_legend}")

    # Each caveat must render on its own row and on no other row.
    table_rows = [ln for ln in block.splitlines() if ln.startswith("| ") and not ln.startswith("| Tool |")]
    for row in connectors:
        name = row["name"]
        caveat = row.get("caveat")
        matching_name_rows = [ln for ln in table_rows if ln.startswith(f"| {name} |") or ln.startswith(f"| {name} · ")]
        if caveat:
            expected_prefix = f"| {name} · {caveat} |"
            if len(matching_name_rows) != 1 or not matching_name_rows[0].startswith(expected_prefix):
                errors.append(f"caveat row mismatch for {row.get('id')!r}: expected prefix {expected_prefix!r}")
            other_hits = [ln for ln in table_rows if caveat in ln and not ln.startswith(expected_prefix)]
            if other_hits:
                errors.append(f"caveat {caveat!r} leaked onto another row: {other_hits}")
        else:
            if len(matching_name_rows) != 1 or not matching_name_rows[0].startswith(f"| {name} |"):
                errors.append(f"non-caveat row altered for {row.get('id')!r}: {matching_name_rows}")

    # Plain-names and no-image guard inside the generated block.
    for word in FORBIDDEN_WORDS:
        if word in block_lower:
            errors.append(f"generated block contains forbidden word {word!r}")
    for token in FORBIDDEN_IMAGES:
        if token in block_lower:
            errors.append(f"generated block contains forbidden image token {token!r}")

    # Intro wording guard outside the generated block.
    if EXPECTED_INTRO not in readme_text:
        errors.append(f"README.md missing intro phrase {EXPECTED_INTRO!r}")
    if FORBIDDEN_INTRO in readme_text:
        errors.append(f"README.md still contains forbidden intro phrase {FORBIDDEN_INTRO!r}")

    return errors


def check_repo(root: Path, builder) -> int:
    try:
        ok, msg = builder.sync_readme(root, check_only=True)
    except Exception as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if not ok:
        print("FAIL: README.md Works with table is out of date. Run: python3 scripts/build-connectors-table.py", file=sys.stderr)
        print(msg, file=sys.stderr, end="" if msg.endswith("\n") else "\n")
        return 1
    wording_errors = _validate_wording(root, builder)
    if wording_errors:
        for err in wording_errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1
    print(f"PASS: {msg}")
    return 0


def self_test(builder) -> int:
    failures = 0

    def expect(cond: bool, label: str, detail: str = "") -> None:
        nonlocal failures
        print(f"  {'PASS' if cond else 'FAIL'}: {label}")
        if not cond:
            failures += 1
            if detail:
                print("    " + detail.strip().replace("\n", "\n    "))

    with tempfile.TemporaryDirectory(prefix="connectors-table-test-") as td:
        tmp = Path(td)
        (tmp / "data").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / "data" / "connectors.json", tmp / "data" / "connectors.json")
        shutil.copyfile(ROOT / "README.md", tmp / "README.md")
        orig_readme = (tmp / "README.md").read_text(encoding="utf-8")

        # 1. Clean copy passes sync, legend, caveats, plain-names, and intro checks.
        rc = check_repo(tmp, builder)
        expect(rc == 0, "clean copy passes connectors-table and wording checks")

        # 2. Plant a hand-edited row -> check must fail (RED) with diff.
        tampered = orig_readme.replace(
            "| OpenAI Codex CLI | tested: runs in the real tool |",
            "| OpenAI Codex CLI | docs: hand-edited drift |",
            1,
        )
        expect(tampered != orig_readme, "planted hand-edited row in temp README.md")
        (tmp / "README.md").write_text(tampered, encoding="utf-8")

        proc_fail = subprocess.run(
            [sys.executable, str(BUILD_SCRIPT), "--check", "--root", str(tmp)],
            capture_output=True,
            text=True,
        )
        expect(
            proc_fail.returncode == 1 and "hand-edited drift" in proc_fail.stderr,
            "drifted README.md exits 1 (RED) with diff naming planted edit",
            proc_fail.stdout + proc_fail.stderr,
        )
        expect(
            check_repo(tmp, builder) == 1,
            "check_repo returns 1 on drifted temp README.md",
        )

        # 3. Regenerate with build-connectors-table.py -> check passes (GREEN).
        proc_fix = subprocess.run(
            [sys.executable, str(BUILD_SCRIPT), "--root", str(tmp)],
            capture_output=True,
            text=True,
        )
        expect(
            proc_fix.returncode == 0 and (tmp / "README.md").read_text(encoding="utf-8") == orig_readme,
            "build-connectors-table.py restores temp README.md cleanly",
            proc_fix.stdout + proc_fix.stderr,
        )
        expect(
            check_repo(tmp, builder) == 0,
            "connectors-table check passes (GREEN) after regeneration",
        )

        # 4. Missing markers fail cleanly with exit 1.
        (tmp / "README.md").write_text("# No markers here\n", encoding="utf-8")
        proc_nomark = subprocess.run(
            [sys.executable, str(BUILD_SCRIPT), "--check", "--root", str(tmp)],
            capture_output=True,
            text=True,
        )
        expect(
            proc_nomark.returncode == 1 and "Traceback" not in proc_nomark.stderr,
            "missing markers fail cleanly with exit 1 and no traceback",
            proc_nomark.stderr,
        )

        # 5. Zero 'tested' rows makes generator exit non-zero cleanly.
        (tmp / "README.md").write_text(orig_readme, encoding="utf-8")
        no_tested = {
            "schema": 1,
            "connectors": [
                {"id": "tool-a", "name": "Tool A", "level": "config", "checked": "2026-12-08"},
                {"id": "tool-b", "name": "Tool B", "level": "docs", "checked": "2026-12-08"},
            ],
        }
        (tmp / "data" / "connectors.json").write_text(json.dumps(no_tested), encoding="utf-8")
        proc_zero = subprocess.run(
            [sys.executable, str(BUILD_SCRIPT), "--root", str(tmp)],
            capture_output=True,
            text=True,
        )
        expect(
            proc_zero.returncode != 0 and "Traceback" not in proc_zero.stderr,
            "zero tested rows exits non-zero cleanly without traceback",
            proc_zero.stdout + proc_zero.stderr,
        )

        # 6. Legend join formatting for 2 and 3 tested names.
        two_rows = [
            {"id": "a", "name": "Alpha", "level": "tested", "checked": "2026-12-08"},
            {"id": "b", "name": "Beta", "level": "tested", "checked": "2026-12-08"},
            {"id": "c", "name": "Gamma", "level": "config", "checked": "2026-12-08"},
        ]
        rendered_two = builder.render_table(two_rows)
        expect(
            "Checked: Alpha and Beta were tested by running in the real tool (marked `tested`); "
            "the others were checked against the tool's documented config file (`config`) or docs (`docs`)."
            in rendered_two.splitlines(),
            "2-name tested join renders 'Alpha and Beta'",
            rendered_two,
        )

        three_rows = [
            {"id": "a", "name": "Alpha", "level": "tested", "checked": "2026-12-08"},
            {"id": "b", "name": "Beta", "level": "tested", "checked": "2026-12-08"},
            {"id": "c", "name": "Gamma", "level": "tested", "checked": "2026-12-08"},
            {"id": "d", "name": "Delta", "level": "docs", "checked": "2026-12-08"},
        ]
        rendered_three = builder.render_table(three_rows)
        expect(
            "Checked: Alpha, Beta and Gamma were tested by running in the real tool (marked `tested`); "
            "the others were checked against the tool's documented config file (`config`) or docs (`docs`)."
            in rendered_three.splitlines(),
            "3-name tested join renders 'Alpha, Beta and Gamma'",
            rendered_three,
        )

        # 7. Caveat renders on its own row and on no other row.
        caveat_rows = [
            {"id": "a", "name": "Alpha", "level": "tested", "checked": "2026-12-08"},
            {"id": "b", "name": "Beta", "level": "config", "checked": "2026-12-08", "caveat": "sample caveat"},
            {"id": "c", "name": "Gamma", "level": "docs", "checked": "2026-12-08"},
        ]
        rendered_caveat = builder.render_table(caveat_rows)
        caveat_lines = [ln for ln in rendered_caveat.splitlines() if ln.startswith("| ")]
        expect(
            "| Beta · sample caveat | config: written to the tool's documented file | 2026-12-08 |" in caveat_lines
            and sum(1 for ln in caveat_lines if "sample caveat" in ln) == 1
            and "| Alpha | tested: runs in the real tool | 2026-12-08 |" in caveat_lines
            and "| Gamma | docs: copy-paste setup | 2026-12-08 |" in caveat_lines,
            "caveat renders on its own row and on no other",
            rendered_caveat,
        )

        # 8. Plain-names & no-image guard catches forbidden tokens (case-insensitive).
        shutil.copyfile(ROOT / "data" / "connectors.json", tmp / "data" / "connectors.json")
        for label, bad_token in [
            ("Official", "Official"),
            ("CERTIFIED", "CERTIFIED"),
            ("partner", "partner"),
            ("markdown image", "![logo](x.png)"),
            ("html img", "<IMG src='x.png'>"),
        ]:
            bad_readme = orig_readme.replace("| Cline |", f"| Cline {bad_token} |", 1)
            (tmp / "README.md").write_text(bad_readme, encoding="utf-8")
            errs = _validate_wording(tmp, builder)
            expect(
                any("forbidden" in e for e in errs),
                f"plain-names/no-image guard catches {label}",
                "\n".join(errs),
            )

        # 9. Intro wording guard catches regression back to 'every supported AI coding tool'.
        bad_intro = orig_readme.replace(EXPECTED_INTRO, "to see " + FORBIDDEN_INTRO, 1)
        (tmp / "README.md").write_text(bad_intro, encoding="utf-8")
        intro_errs = _validate_wording(tmp, builder)
        expect(
            any(FORBIDDEN_INTRO in e for e in intro_errs) and any(EXPECTED_INTRO in e for e in intro_errs),
            "intro guard catches regression to 'every supported AI coding tool'",
            "\n".join(intro_errs),
        )

    print("self-test:", "all cases pass" if not failures else f"{failures} case(s) failed")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    builder = _load_builder()
    if "--self-test" in argv:
        return self_test(builder)
    if argv:
        print(f"Usage: {sys.argv[0]} [--self-test]", file=sys.stderr)
        return 2
    return check_repo(ROOT, builder)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
