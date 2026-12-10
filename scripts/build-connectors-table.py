#!/usr/bin/env python3
"""Generate the README.md 'Works with' connector table from data/connectors.json.

Replaces the block between <!-- coco:works-with-start --> and
<!-- coco:works-with-end --> in README.md.

Usage:
  python3 scripts/build-connectors-table.py [--check] [--root <dir>]
"""
import argparse
import difflib
import json
import sys
from pathlib import Path

START_MARKER = "<!-- coco:works-with-start -->"
END_MARKER = "<!-- coco:works-with-end -->"

LEVEL_DESCRIPTIONS = {
    "tested": "tested: runs in the real tool",
    "config": "config: written to the tool's documented file",
    "docs": "docs: copy-paste setup",
}


def _cell(value: str) -> str:
    return str(value).replace("|", "\\|").strip()


def _join_names(names: list[str]) -> str:
    if len(names) == 1:
        return names[0]
    if len(names) == 2:
        return f"{names[0]} and {names[1]}"
    return f"{', '.join(names[:-1])} and {names[-1]}"


def render_table(connectors: list[dict]) -> str:
    """Render the Markdown table matching FRAME 705 from connector rows."""
    lines = [
        "| Tool | How Coco connects | Checked |",
        "|---|---|---|",
    ]
    tested_names: list[str] = []
    for row in connectors:
        cid = row.get("id", "<unknown>")
        name = row.get("name")
        level = row.get("level")
        checked = row.get("checked")
        caveat = row.get("caveat")
        if not name:
            raise ValueError(f"connector {cid!r} missing 'name'")
        if level not in LEVEL_DESCRIPTIONS:
            raise ValueError(f"connector {cid!r} has unknown level {level!r}")
        if not checked:
            raise ValueError(f"connector {cid!r} missing 'checked'")
        if caveat is not None and not isinstance(caveat, str):
            raise ValueError(f"connector {cid!r} has non-string 'caveat'")
        tool_name = _cell(name)
        if level == "tested":
            tested_names.append(tool_name)
        tool_cell = f"{tool_name} · {_cell(caveat)}" if caveat and caveat.strip() else tool_name
        lines.append(f"| {tool_cell} | {_cell(LEVEL_DESCRIPTIONS[level])} | {_cell(checked)} |")
    if not tested_names:
        raise ValueError("connectors catalog must include at least one row with level 'tested'")
    verb = "was" if len(tested_names) == 1 else "were"
    legend = (
        f"Checked: {_join_names(tested_names)} {verb} tested by running in the real tool "
        "(marked `tested`); the others were checked against the tool's documented "
        "config file (`config`) or docs (`docs`)."
    )
    lines.append("")
    lines.append(legend)
    return "\n".join(lines)


def replace_marked_block(readme_text: str, table_md: str) -> str:
    """Replace the marked Works-with block in README.md with table_md."""
    start_idx = readme_text.find(START_MARKER)
    end_idx = readme_text.find(END_MARKER)
    if start_idx == -1 or end_idx == -1 or end_idx <= start_idx:
        raise ValueError(f"README.md must contain {START_MARKER!r} before {END_MARKER!r}")
    if readme_text.find(START_MARKER, start_idx + len(START_MARKER)) != -1:
        raise ValueError(f"README.md contains duplicate {START_MARKER!r}")
    if readme_text.find(END_MARKER, end_idx + len(END_MARKER)) != -1:
        raise ValueError(f"README.md contains duplicate {END_MARKER!r}")
    before = readme_text[: start_idx + len(START_MARKER)]
    after = readme_text[end_idx:]
    return f"{before}\n{table_md}\n{after}"


def sync_readme(root: Path, check_only: bool = False) -> tuple[bool, str]:
    """Verify or rewrite the README.md Works-with table from data/connectors.json."""
    catalog_path = root / "data" / "connectors.json"
    readme_path = root / "README.md"
    data = json.loads(catalog_path.read_text(encoding="utf-8"))
    connectors = data.get("connectors")
    if not isinstance(connectors, list) or not connectors:
        raise ValueError(f"{catalog_path} is missing a non-empty 'connectors' array")
    table_md = render_table(connectors)
    current = readme_path.read_text(encoding="utf-8")
    updated = replace_marked_block(current, table_md)
    if current == updated:
        return True, f"works-with table ok ({len(connectors)} connectors)"
    if check_only:
        diff = "".join(
            difflib.unified_diff(
                current.splitlines(keepends=True),
                updated.splitlines(keepends=True),
                fromfile="README.md (current)",
                tofile="README.md (expected)",
            )
        )
        return False, diff
    readme_path.write_text(updated, encoding="utf-8")
    return True, f"updated README.md Works with table ({len(connectors)} connectors)"


def default_root() -> Path:
    cwd = Path.cwd()
    if (cwd / "data" / "connectors.json").is_file() and (cwd / "README.md").is_file():
        return cwd
    return Path(__file__).resolve().parent.parent


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Build or check README.md Works-with table.")
    parser.add_argument("--check", action="store_true", help="Exit 1 if README.md differs from generated table.")
    parser.add_argument("--root", type=Path, default=None, help="Repository root containing data/connectors.json and README.md.")
    args = parser.parse_args(argv)
    root = args.root.resolve() if args.root else default_root()
    try:
        ok, msg = sync_readme(root, check_only=args.check)
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if not ok:
        print("FAIL: README.md Works with table is out of date. Run: python3 scripts/build-connectors-table.py", file=sys.stderr)
        print(msg, file=sys.stderr, end="" if msg.endswith("\n") else "\n")
        return 1
    print(msg)
    return 0


if __name__ == "__main__":
    sys.exit(main())
