#!/usr/bin/env python3
"""Verify README.md's Works-with table matches data/connectors.json.

Usage:
  python3 tests/check-connectors-table.py
  python3 tests/check-connectors-table.py --self-test
"""
import importlib.util
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD_SCRIPT = ROOT / "scripts" / "build-connectors-table.py"


def _load_builder():
    spec = importlib.util.spec_from_file_location("build_connectors_table", BUILD_SCRIPT)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {BUILD_SCRIPT}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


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

        # 1. Clean copy passes.
        rc = check_repo(tmp, builder)
        expect(rc == 0, "clean copy passes connectors-table check")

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
