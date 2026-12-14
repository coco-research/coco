#!/usr/bin/env python3
"""Offline, read-only publish safety scanner driven by JSON rules files.

Standard library only. Makes zero network calls and never modifies input files.
"""

from __future__ import annotations

import argparse
import json
import math
import pathlib
import re
import sys
from typing import Dict, List, Optional, Sequence, Tuple

ZERO_WIDTH_RE = re.compile(r"[\u200b\u200c\u200d\u2060\ufeff\u00ad]")
WS_RE = re.compile(r"\s+")
HIGH_ENTROPY_TOKEN_RE = re.compile(r"\b[A-Za-z0-9_/+=-]{24,}\b")
HEX_SHA_RE = re.compile(r"^[0-9a-fA-F]{32,64}$")
UUID_RE = re.compile(
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"
)

DEFAULT_RULES_PATH = pathlib.Path(__file__).resolve().parent.parent / "rules" / "default-rules.json"


def normalize_text(text: str) -> str:
    """Strip zero-width characters, fold case, and collapse whitespace."""
    cleaned = ZERO_WIDTH_RE.sub("", text)
    cleaned = WS_RE.sub(" ", cleaned).strip().casefold()
    return cleaned


def compact_text(text: str) -> str:
    """Strip zero-width characters and all whitespace, folding case."""
    return WS_RE.sub("", ZERO_WIDTH_RE.sub("", text)).casefold()


def shannon_entropy(token: str) -> float:
    if not token:
        return 0.0
    counts: Dict[str, int] = {}
    for ch in token:
        counts[ch] = counts.get(ch, 0) + 1
    length = float(len(token))
    return -sum((c / length) * math.log2(c / length) for c in counts.values())


def is_high_entropy_secret(token: str) -> bool:
    if len(token) < 24 or HEX_SHA_RE.match(token) or UUID_RE.match(token):
        return False
    classes = sum(
        1
        for pred in (
            any(c.islower() for c in token),
            any(c.isupper() for c in token),
            any(c.isdigit() for c in token),
        )
        if pred
    )
    return classes >= 3 and shannon_entropy(token) >= 3.8


def mask_secret(value: str) -> str:
    stripped = value.strip()
    if len(stripped) <= 4:
        return "****"
    return stripped[:4] + "****"


def is_secret_rule(rule_name: str) -> bool:
    return rule_name.casefold().startswith("secret")


def load_rules(path: pathlib.Path) -> List[Tuple[str, re.Pattern[str], re.Pattern[str]]]:
    """Load JSON rules file mapping rule name -> regex string."""
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict):
        raise ValueError(f"rules file must be a JSON object mapping rule name to regex: {path}")
    compiled: List[Tuple[str, re.Pattern[str], re.Pattern[str]]] = []
    for name, pattern in raw.items():
        if not isinstance(name, str) or not isinstance(pattern, str) or not name.strip() or not pattern.strip():
            raise ValueError(f"invalid rule entry in {path}: {name!r}")
        compiled.append((name.strip(), re.compile(pattern), re.compile(pattern, re.IGNORECASE)))
    return compiled


def load_blocklist(path: Optional[pathlib.Path]) -> List[Tuple[str, str, Optional[re.Pattern[str]]]]:
    """Parse a .publish-blocklist file (literals and regex:<pattern>; # comments ignored)."""
    if path is None or not path.is_file():
        return []
    entries: List[Tuple[str, str, Optional[re.Pattern[str]]]] = []
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("regex:"):
            expr = line[len("regex:") :].strip()
            if expr:
                entries.append(("regex", expr, re.compile(expr, re.IGNORECASE)))
        else:
            entries.append(("literal", line, None))
    return entries


def _clean_match(raw: str) -> str:
    return raw.strip().lstrip("\"'(= ")


def scan_text(
    text: str,
    rules: Sequence[Tuple[str, re.Pattern[str], re.Pattern[str]]],
    blocklist: Sequence[Tuple[str, str, Optional[re.Pattern[str]]]] = (),
    *,
    enable_entropy: bool = True,
) -> List[Dict[str, object]]:
    """Scan text line-by-line with raw and normalized passes."""
    hits: List[Dict[str, object]] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        seen_raw: set[Tuple[str, str]] = set()
        raw_secret_spans: List[Tuple[int, int]] = []

        # 1. Raw pass over JSON rules
        for rule_name, rx_raw, _rx_ci in rules:
            for m in rx_raw.finditer(line):
                val = _clean_match(m.group(0))
                if not val:
                    continue
                secret = is_secret_rule(rule_name)
                if secret:
                    raw_secret_spans.append(m.span())
                disp = mask_secret(val) if secret else val
                key = (rule_name, val.casefold())
                if key not in seen_raw:
                    seen_raw.add(key)
                    hits.append(
                        {"line": lineno, "hit": disp, "raw": val, "rule": rule_name, "secret": secret}
                    )

        # 2. High-entropy secret token check (raw)
        if enable_entropy:
            for m in HIGH_ENTROPY_TOKEN_RE.finditer(line):
                val = m.group(0)
                if any(s <= m.start() and m.end() <= e for s, e in raw_secret_spans):
                    continue
                if is_high_entropy_secret(val):
                    key = ("secret: high-entropy token", val.casefold())
                    if key not in seen_raw:
                        seen_raw.add(key)
                        hits.append(
                            {
                                "line": lineno,
                                "hit": mask_secret(val),
                                "raw": val,
                                "rule": "secret: high-entropy token",
                                "secret": True,
                            }
                        )

        # 3. Raw pass over project blocklist
        for kind, raw_term, compiled in blocklist:
            if kind == "regex" and compiled is not None:
                for m in compiled.finditer(line):
                    val = m.group(0)
                    key = ("project blocklist", val.casefold())
                    if key not in seen_raw:
                        seen_raw.add(key)
                        hits.append(
                            {"line": lineno, "hit": val, "raw": val, "rule": "project blocklist", "secret": False}
                        )
            elif kind == "literal":
                if raw_term in line:
                    key = ("project blocklist", raw_term.casefold())
                    if key not in seen_raw:
                        seen_raw.add(key)
                        hits.append(
                            {
                                "line": lineno,
                                "hit": raw_term,
                                "raw": raw_term,
                                "rule": "project blocklist",
                                "secret": False,
                            }
                        )

        # 4. Normalized pass (strip zero-width chars, fold case & whitespace)
        norm_line = normalize_text(line)
        comp_line = compact_text(line)
        has_obfuscation = (ZERO_WIDTH_RE.search(line) is not None) or (norm_line != line.casefold())

        if has_obfuscation or line != norm_line:
            norm_secret_hit = False
            for rule_name, _rx_raw, rx_ci in rules:
                for m in rx_ci.finditer(norm_line):
                    val = _clean_match(m.group(0))
                    if not val:
                        continue
                    key = (rule_name, val.casefold())
                    if key in seen_raw:
                        continue
                    seen_raw.add(key)
                    secret = is_secret_rule(rule_name)
                    if secret:
                        norm_secret_hit = True
                    disp = mask_secret(val) if secret else val
                    hits.append(
                        {
                            "line": lineno,
                            "hit": disp,
                            "raw": val,
                            "rule": f"{rule_name} (normalized)",
                            "secret": secret,
                        }
                    )

            if norm_secret_hit:
                # Deduplicate any raw high-entropy fragment on this line superseded by a normalized secret hit
                hits = [
                    h
                    for h in hits
                    if not (h["line"] == lineno and h["rule"] == "secret: high-entropy token")
                ]

            for kind, raw_term, compiled in blocklist:
                if kind == "literal":
                    norm_term = normalize_text(raw_term)
                    comp_term = compact_text(raw_term)
                    key = ("project blocklist", raw_term.casefold())
                    if key not in seen_raw and (
                        (norm_term and norm_term in norm_line) or (comp_term and comp_term in comp_line)
                    ):
                        seen_raw.add(key)
                        hits.append(
                            {
                                "line": lineno,
                                "hit": raw_term,
                                "raw": raw_term,
                                "rule": "project blocklist (normalized)",
                                "secret": False,
                            }
                        )
                elif kind == "regex" and compiled is not None:
                    for m in compiled.finditer(norm_line):
                        val = m.group(0)
                        key = ("project blocklist", val.casefold())
                        if key not in seen_raw:
                            seen_raw.add(key)
                            hits.append(
                                {
                                    "line": lineno,
                                    "hit": val,
                                    "raw": val,
                                    "rule": "project blocklist (normalized)",
                                    "secret": False,
                                }
                            )

    return hits


def format_report(hits: Sequence[Dict[str, object]]) -> str:
    if not hits:
        return "0 hits. Nothing was changed."
    lines = ["| line | hit | rule |", "| --- | --- | --- |"]
    for h in hits:
        cell_hit = str(h["hit"]).replace("|", "\\|")
        cell_rule = str(h["rule"]).replace("|", "\\|")
        lines.append(f"| {h['line']} | {cell_hit} | {cell_rule} |")
    noun = "hit" if len(hits) == 1 else "hits"
    lines.append(f"{len(hits)} {noun}. Nothing was changed.")
    return "\n".join(lines)


def build_redacted_copy(text: str, hits: Sequence[Dict[str, object]]) -> str:
    by_line: Dict[int, List[Dict[str, object]]] = {}
    for h in hits:
        by_line.setdefault(int(h["line"]), []).append(h)
    out_lines: List[str] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        updated = line
        for h in by_line.get(lineno, ()):
            raw_val = str(h["raw"])
            replacement = str(h["hit"]) if h["secret"] else "[REDACTED]"
            if raw_val and raw_val in updated:
                updated = updated.replace(raw_val, replacement)
            elif raw_val:
                # Normalized / obfuscated match
                stripped = ZERO_WIDTH_RE.sub("", updated)
                if raw_val in stripped.casefold():
                    updated = "[REDACTED]"
        out_lines.append(updated)
    return "\n".join(out_lines) + ("\n" if text.endswith("\n") else "")


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        prog="publish_safety_check",
        description="Offline, read-only scanner for public-bound text using JSON rules.",
    )
    parser.add_argument("target", nargs="?", default="-", help="File path to scan, or '-' for stdin")
    parser.add_argument("--text", default=None, help="Inline text to scan instead of reading a file")
    parser.add_argument(
        "--rules",
        default=None,
        help="Path to JSON rules file (rule name -> regex). Defaults to bundled default-rules.json.",
    )
    parser.add_argument("--blocklist", default=None, help="Path to .publish-blocklist file")
    parser.add_argument("--no-default-blocklist", action="store_true", help="Ignore ./.publish-blocklist")
    parser.add_argument("--redacted", action="store_true", help="Print a redacted copy to stdout (source untouched)")
    args = parser.parse_args(argv)

    rules_path = pathlib.Path(args.rules) if args.rules else DEFAULT_RULES_PATH
    if not rules_path.is_file():
        print(f"publish_safety_check: rules file not found: {rules_path}", file=sys.stderr)
        return 2
    try:
        rules = load_rules(rules_path)
    except (OSError, ValueError) as err:
        print(f"publish_safety_check: {err}", file=sys.stderr)
        return 2

    if args.text is not None:
        content = args.text
    elif args.target == "-":
        content = sys.stdin.read()
    else:
        target_path = pathlib.Path(args.target)
        if not target_path.is_file():
            print(f"publish_safety_check: file not found: {target_path}", file=sys.stderr)
            return 2
        content = target_path.read_text(encoding="utf-8")

    bl_path: Optional[pathlib.Path] = None
    if args.blocklist:
        bl_path = pathlib.Path(args.blocklist)
    elif not args.no_default_blocklist:
        candidate = pathlib.Path(".publish-blocklist")
        if candidate.is_file():
            bl_path = candidate

    blocklist = load_blocklist(bl_path)
    hits = scan_text(content, rules, blocklist)
    print(format_report(hits))
    if args.redacted:
        print("\n--- Redacted Copy ---")
        print(build_redacted_copy(content, hits), end="")
    return 1 if hits else 0


if __name__ == "__main__":
    raise SystemExit(main())
