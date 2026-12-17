#!/usr/bin/env python3
"""Verify every Super Intelligence team registry agrees with persona files on disk.

Checks all 13 departments under systems/superintelligence/:
  0. at least one team exists and the departments checked equal the teams in the top-level registry;
  1. every registry persona's file_path exists under systems/ and is not status: held;
  2. every non-held <dept>/personas/*.md is the file_path of an entry in its own registry;
  3. status: held <dept>/personas/*.md files are allowed unregistered and must not be registered;
  4. every cell's personas list is a subset of that registry's personas;
  5. personas_count equals the list length, for the registry and for each cell.

Run from repo root: python3 tests/check-registry-files.py
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SYSTEMS = ROOT / "systems"
BOARD = SYSTEMS / "superintelligence"


def _is_held(path: Path) -> bool:
    """Return True if persona file frontmatter declares status: held (stdlib only)."""
    try:
        text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
    except OSError:
        return False
    if not text.startswith("---\n"):
        return False
    end = text.find("\n---", 3)
    if end < 0:
        return False
    for line in text[4:end].split("\n"):
        m = re.match(r"^status:\s*(.+)$", line)
        if not m:
            continue
        val = m.group(1).strip()
        q = re.fullmatch(r"""(['"])(.*?)\1(?:\s+#.*)?""", val)
        if q:
            val = q.group(2)
        else:
            comment = re.search(r"\s#", val)
            if comment:
                val = val[: comment.start()].rstrip()
        return val == "held"
    return False


def _safe_under_systems(rel: str) -> Path | None:
    if not isinstance(rel, str) or not rel or rel.startswith("/"):
        return None
    p = Path(rel)
    if ".." in p.parts:
        return None
    target = (SYSTEMS / p).resolve()
    try:
        target.relative_to(SYSTEMS.resolve())
    except ValueError:
        return None
    return target


def main() -> int:
    meta = json.loads((BOARD / "registry.json").read_text(encoding="utf-8"))
    depts = sorted(set(meta.get("teams", {}).keys()) | {p.parent.name for p in BOARD.glob("*/registry.json")})
    fails: list[str] = []
    # An empty or short department list must not pass silently (issue #572).
    n_teams = len(meta.get("teams", {}))
    if n_teams == 0 or len(depts) != n_teams:
        fails.append(f"superintelligence: no-departments: {len(depts)} departments checked, {n_teams} teams in registry.json")
    checked_entries = 0
    checked_files = 0
    held_files = 0

    for dept in depts:
        reg_path = BOARD / dept / "registry.json"
        if not reg_path.is_file():
            fails.append(f"{dept}: missing-registry: superintelligence/{dept}/registry.json")
            continue
        reg = json.loads(reg_path.read_text(encoding="utf-8"))
        personas = reg.get("personas")
        cells = reg.get("cells")
        if not isinstance(personas, dict) or not isinstance(cells, dict):
            fails.append(f"{dept}: invalid-registry: superintelligence/{dept}/registry.json")
            continue

        reg_count = reg.get("personas_count")
        if reg_count != len(personas):
            fails.append(f"{dept}: count-mismatch: registry ({reg_count} != {len(personas)})")

        registered_paths: set[str] = set()
        for slug, entry in sorted(personas.items()):
            checked_entries += 1
            fp = entry.get("file_path") if isinstance(entry, dict) else None
            target = _safe_under_systems(fp) if isinstance(fp, str) else None
            if target is None or not target.is_file():
                fails.append(f"{dept}: missing-file: {slug} ({fp})")
            else:
                registered_paths.add(fp)
                if _is_held(target):
                    fails.append(f"{dept}: held-but-registered: {fp}")

        personas_dir = BOARD / dept / "personas"
        for md in sorted(personas_dir.glob("*.md")):
            checked_files += 1
            rel_fp = f"superintelligence/{dept}/personas/{md.name}"
            held = _is_held(md)
            if held:
                held_files += 1
            if rel_fp not in registered_paths and not held:
                fails.append(f"{dept}: unregistered-file: {rel_fp}")

        for cid, cell in sorted(cells.items()):
            plist = cell.get("personas") if isinstance(cell, dict) else None
            ccount = cell.get("personas_count") if isinstance(cell, dict) else None
            if not isinstance(plist, list):
                fails.append(f"{dept}: invalid-cell: {cid}")
                continue
            if ccount != len(plist):
                fails.append(f"{dept}: count-mismatch: {cid} ({ccount} != {len(plist)})")
            for slug in plist:
                if slug not in personas:
                    fails.append(f"{dept}: unknown-cell-persona: {cid}/{slug}")

    if fails:
        for line in fails:
            print(line)
        return 1

    print(
        f"PASS: {len(depts)} departments, {checked_entries} registry entries, "
        f"{checked_files} persona files agree ({held_files} held)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
