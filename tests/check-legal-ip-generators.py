#!/usr/bin/env python3
"""Fail if the four Legal & IP generators do not reproduce the committed files.

Copies systems/superintelligence to a temp dir, runs build_registry.py,
build_cells_generic.py, build_roster_md.py and build_skill.py for legal-ip in that
order, and fails on any difference from the committed tree (issue #570).
build_skill.py runs with its default team list after SKILL.md is removed from the
copy, so a default list without legal-ip fails too (issue #629).

Run from repo root: python3 tests/check-legal-ip-generators.py
"""
from __future__ import annotations

import filecmp
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SRC = Path(__file__).resolve().parents[1] / "systems" / "superintelligence"
TEAM = "legal-ip"
STEPS = [
    [f"{TEAM}/scripts/build_registry.py"],
    ["scripts/build_cells_generic.py", TEAM],
    ["scripts/build_roster_md.py", TEAM],
    # No team argument: the default team list must include legal-ip (#629).
    ["scripts/build_skill.py"],
]


def diff_trees(a: Path, b: Path) -> list[str]:
    out: list[str] = []
    cmp = filecmp.dircmp(a, b, ignore=["__pycache__"])
    out += [f"only in committed: {a / n}" for n in cmp.left_only]
    out += [f"only in generated: {b / n}" for n in cmp.right_only]
    out += [f"differs: {a / n}" for n in filecmp.cmpfiles(a, b, cmp.common_files, shallow=False)[1]]
    for sub in cmp.common_dirs:
        out += diff_trees(a / sub, b / sub)
    return out


def main() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp) / "superintelligence"
        shutil.copytree(SRC, work, ignore=shutil.ignore_patterns("__pycache__"))
        (work / TEAM / "SKILL.md").unlink()
        for step in STEPS:
            r = subprocess.run([sys.executable, str(work / step[0]), *step[1:]], capture_output=True, text=True)
            if r.returncode:
                print(f"FAIL: {' '.join(step)} exited {r.returncode}\n{r.stderr.strip()}")
                return 1
        diffs = diff_trees(SRC / TEAM, work / TEAM)
    if diffs:
        print(f"FAIL: generators do not reproduce committed {TEAM} files:")
        print("\n".join(f"  {d}" for d in diffs))
        return 1
    print(f"OK: generators reproduce committed {TEAM} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
