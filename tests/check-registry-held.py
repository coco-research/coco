#!/usr/bin/env python3
"""Verify tests/check-registry-files.py rules for status: held vs active personas.

Copies the SI registry and persona files into a temporary directory and checks:
  1. a status: held file that is unregistered -> check-registry-files.py passes (rc=0);
  2. a status: held file listed in a registry -> check-registry-files.py fails (rc!=0, held-but-registered);
  3. an active (non-held) file that is unregistered -> check-registry-files.py fails (rc!=0, unregistered-file).

Run from repo root: python3 tests/check-registry-held.py
"""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CHECK_SRC = ROOT / "tests" / "check-registry-files.py"
BOARD_SRC = ROOT / "systems" / "superintelligence"


def copy_board(tmp: Path) -> Path:
    (tmp / "tests").mkdir(parents=True, exist_ok=True)
    check_dst = tmp / "tests" / "check-registry-files.py"
    shutil.copyfile(CHECK_SRC, check_dst)

    board_dst = tmp / "systems" / "superintelligence"
    board_dst.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(BOARD_SRC / "registry.json", board_dst / "registry.json")

    for reg in sorted(BOARD_SRC.glob("*/registry.json")):
        dept = reg.parent.name
        dept_dst = board_dst / dept
        personas_dst = dept_dst / "personas"
        personas_dst.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(reg, dept_dst / "registry.json")
        for md in sorted((reg.parent / "personas").glob("*.md")):
            shutil.copyfile(md, personas_dst / md.name)
    return check_dst


def run_check(check_path: Path) -> tuple[int, str]:
    proc = subprocess.run(
        [sys.executable, str(check_path)],
        capture_output=True,
        text=True,
    )
    return proc.returncode, (proc.stdout + proc.stderr).strip()


def write_persona(path: Path, slug: str, status: str) -> None:
    path.write_text(
        "---\n"
        f"slug: {slug}\n"
        "real_name: Fixture Person\n"
        f"status: {status}\n"
        "---\n\n"
        "# Fixture Person\n",
        encoding="utf-8",
    )


def main() -> int:
    failures = 0

    def expect(ok: bool, what: str, detail: str = "") -> None:
        nonlocal failures
        print(f"  {'PASS' if ok else 'FAIL'}: {what}")
        if not ok:
            failures += 1
            if detail:
                print("    " + detail.replace("\n", "\n    "))

    with tempfile.TemporaryDirectory(prefix="registry-held-") as td:
        tmp = Path(td)
        check_path = copy_board(tmp)
        gtm_dir = tmp / "systems" / "superintelligence" / "gtm"
        reg_path = gtm_dir / "registry.json"
        orig_reg = reg_path.read_text(encoding="utf-8")

        # Baseline: real board with unregistered held files passes.
        rc, out = run_check(check_path)
        expect(rc == 0 and out.startswith("PASS:"), "baseline board passes with held files unregistered", out)

        # Case 1: planted status: held file unregistered -> PASS (rc=0).
        held_file = gtm_dir / "personas" / "fixture-held.md"
        write_persona(held_file, "fixture-held", "held")
        rc, out = run_check(check_path)
        expect(rc == 0 and out.startswith("PASS:"), "unregistered status: held file passes (rc=0)", out)

        # Case 2: status: held file listed in registry -> FAIL (rc!=0, held-but-registered).
        reg = json.loads(orig_reg)
        reg["personas"]["fixture-held"] = {
            "slug": "fixture-held",
            "real_name": "Fixture Person",
            "cell": "brand-strategy",
            "file_path": "superintelligence/gtm/personas/fixture-held.md",
        }
        reg["personas_count"] = len(reg["personas"])
        reg_path.write_text(json.dumps(reg, indent=2), encoding="utf-8")
        rc, out = run_check(check_path)
        expect(
            rc != 0 and "gtm: held-but-registered: superintelligence/gtm/personas/fixture-held.md" in out,
            "registered status: held file fails with held-but-registered",
            out,
        )

        # Restore registry and remove held fixture; plant active unregistered file.
        reg_path.write_text(orig_reg, encoding="utf-8")
        held_file.unlink()

        # Case 3: active (non-held) file unregistered -> FAIL (rc!=0, unregistered-file).
        active_file = gtm_dir / "personas" / "fixture-active.md"
        write_persona(active_file, "fixture-active", "active")
        rc, out = run_check(check_path)
        expect(
            rc != 0 and "gtm: unregistered-file: superintelligence/gtm/personas/fixture-active.md" in out,
            "unregistered status: active file fails with unregistered-file",
            out,
        )

    print("check-registry-held:", "all passed" if not failures else f"{failures} failed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
