#!/usr/bin/env python3
"""Offline, read-only publish safety scanner driven by JSON rules files.

Standard library only. Makes zero network calls and never modifies input files.
"""

from __future__ import annotations

import argparse
import errno
import json
import math
import os
import pathlib
import re
import stat
import sys
from typing import Dict, List, NamedTuple, NoReturn, Optional, Sequence, Tuple, Type

ZERO_WIDTH_RE = re.compile(r"[\u200b\u200c\u200d\u2060\ufeff\u00ad]")
WS_RE = re.compile(r"\s+")
HIGH_ENTROPY_TOKEN_RE = re.compile(r"\b[A-Za-z0-9_/+=-]{24,}\b")
HEX_SHA_RE = re.compile(r"^[0-9a-fA-F]{32,64}$")
UUID_RE = re.compile(
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"
)

DEFAULT_RULES_PATH = pathlib.Path(__file__).resolve().parent.parent / "rules" / "default-rules.json"
_BUNDLED_RULES_PATHS = frozenset(
    (pathlib.Path(__file__).resolve().parent.parent / "rules" / n).resolve()
    for n in ("default-rules.json", "synthetic-rules.json")
)
DEFAULT_BLOCKLIST_NAME = ".publish-blocklist"

_BOUNDARY_PREFIX = "(?:^|[\\s\"'(=])"
_BOUNDARY_CHARS = frozenset(" \t\r\n\"'(=")
_INLINE_SEPS, _PATH_SEPS, _LABEL_ENDS = frozenset("_-@."), frozenset("/\\"), frozenset(":,;([{\"'")
_SAFE_RULE_LABEL_RE = re.compile(r"^[A-Za-z0-9 _.:/-]{1,64}$")


class _SanitizedArgumentParser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise InputError("invalid command-line arguments")


class PolicyError(ValueError):
    pass


class ConfigError(PolicyError):
    pass


class InputError(PolicyError):
    pass


class Rule(NamedTuple):
    name: str
    rx_raw: re.Pattern[str]
    rx_ci: re.Pattern[str]
    sensitive: bool = True
    trim_boundary: bool = False
    trusted_label: bool = False


class BlocklistEntry(NamedTuple):
    entry_id: str
    kind: str
    raw_pattern: re.Pattern[str]
    norm_pattern: re.Pattern[str]
    despaced_pattern: re.Pattern[str]
    sensitive: bool = True


class _RawFinding(NamedTuple):
    line: int
    start: Optional[int]
    end: Optional[int]
    source_kind: str
    rule_id: str
    rule: str
    native_sensitive: bool


def normalize_text(text: str) -> str:
    """Strip zero-width characters, fold case, and collapse whitespace."""
    return build_normalized_view(text)[0]


def despace_text(text: str) -> str:
    """Normalize text and collapse spaced-out single-char runs and isolated separators."""
    return build_despaced_view(*build_normalized_view(text))[0]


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
    visible = WS_RE.sub("", ZERO_WIDTH_RE.sub("", value))
    return "****" if len(visible) <= 4 else visible[:4] + "****"


def build_zw_stripped_view(line: str) -> Tuple[str, List[Tuple[int, int]]]:
    pairs = [(ch, (i, i + 1)) for i, ch in enumerate(line) if not ZERO_WIDTH_RE.fullmatch(ch)]
    return "".join(c for c, _ in pairs), [s for _, s in pairs]


def build_normalized_view(line: str) -> Tuple[str, List[Tuple[int, int]]]:
    """Strip zero-width chars, collapse whitespace, trim, and casefold with source spans."""
    chars: List[str] = []
    spans: List[Tuple[int, int]] = []
    ws_s: Optional[int] = None
    ws_e: Optional[int] = None
    for idx, ch in enumerate(line):
        if ZERO_WIDTH_RE.fullmatch(ch):
            if ws_s is not None:
                ws_e = idx + 1
            continue
        if ch.isspace():
            if chars:
                ws_s = idx if ws_s is None else ws_s
                ws_e = idx + 1
            continue
        if ws_s is not None:
            chars.append(" ")
            spans.append((ws_s, ws_e if ws_e is not None else ws_s + 1))
            ws_s = ws_e = None
        for fch in ch.casefold():
            chars.append(fch)
            spans.append((idx, idx + 1))
    return "".join(chars), spans


def build_despaced_view(norm_line: str, norm_spans: Sequence[Tuple[int, int]]) -> Tuple[str, List[Tuple[int, int]]]:
    """Collapse spaces in single-char runs and isolated separators, keeping source spans."""
    toks = [(m.start(), m.end()) for m in re.finditer(r"\S+", norm_line)]
    if len(toks) <= 1:
        return norm_line, list(norm_spans)
    drop = [False] * (len(toks) - 1)
    idx = 0
    while idx < len(toks):
        end = idx
        while end < len(toks) and toks[end][1] - toks[end][0] == 1:
            end += 1
        if end - idx >= 3:
            for k in range(idx, end - 1):
                drop[k] = True
            if idx > 0 and norm_line[toks[idx - 1][1] - 1] == "_":
                drop[idx - 1] = True
            if end < len(toks) and norm_line[toks[end][0]] == "_":
                drop[end - 1] = True
        idx = max(end, idx + 1)
    for k, (ts, te) in enumerate(toks):
        tok = norm_line[ts:te]
        if tok in _INLINE_SEPS and 0 < k < len(toks) - 1 and norm_line[toks[k - 1][1] - 1] not in _LABEL_ENDS and norm_line[toks[k + 1][0]] not in _PATH_SEPS:
            drop[k - 1] = drop[k] = True
        elif tok == ":" and 0 < k < len(toks) - 1 and toks[k - 1][1] - toks[k - 1][0] == 1 and norm_line[toks[k - 1][0]].isalpha() and norm_line[toks[k + 1][0]] == "\\":
            drop[k - 1] = drop[k] = True
        elif tok in _PATH_SEPS:
            if k + 1 < len(toks):
                drop[k] = True
            if k > 0:
                grp = k - 1
                while grp > 0 and drop[grp - 1]:
                    grp -= 1
                prev = "".join(norm_line[toks[j][0] : toks[j][1]] for j in range(grp, k))
                if "/" in prev or "\\" in prev or (len(prev) == 2 and prev[0].isalpha() and prev[1] == ":"):
                    drop[k - 1] = True
    chars, spans = [], []
    for k, (ts, te) in enumerate(toks):
        chars.extend(norm_line[ts:te])
        spans.extend(norm_spans[ts:te])
        if k + 1 < len(toks) and not drop[k]:
            chars.append(norm_line[te])
            spans.append(norm_spans[te])
    return "".join(chars), spans


def _stat_path(path: pathlib.Path, label: str, err_cls: Type[PolicyError], *, allow_absent: bool = False) -> Optional[os.stat_result]:
    try:
        os.lstat(path)
    except OSError as err:
        if allow_absent and err.errno == errno.ENOENT:
            return None
        raise err_cls(f"{label} file not found" if err.errno == errno.ENOENT else f"{label} path cannot be accessed") from None
    except ValueError:
        raise err_cls(f"{label} path cannot be accessed") from None
    try:
        st = os.stat(path)
    except OSError as err:
        raise err_cls(f"{label} file not found" if err.errno == errno.ENOENT else f"{label} path cannot be accessed") from None
    except ValueError:
        raise err_cls(f"{label} path cannot be accessed") from None
    if not stat.S_ISREG(st.st_mode):
        raise err_cls(f"{label} path is not a regular file")
    return st


def _read_utf8_file(path: pathlib.Path, label: str, err_cls: Type[PolicyError]) -> str:
    _stat_path(path, label, err_cls, allow_absent=False)
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        raise err_cls(f"{label} file is not valid UTF-8") from None
    except (OSError, ValueError):
        raise err_cls(f"cannot read {label} file") from None


def _compile_regexes(pattern: str, location: str) -> Tuple[re.Pattern[str], re.Pattern[str]]:
    try:
        rx_raw, rx_ci = re.compile(pattern), re.compile(pattern, re.IGNORECASE)
    except (re.error, OverflowError, RecursionError, ValueError):
        raise ConfigError(f"invalid regex in {location}") from None
    if rx_raw.search("") is not None or rx_ci.search("") is not None:
        raise ConfigError(f"empty-matching regex in {location}")
    return rx_raw, rx_ci


def _compile_literal(text: str, location: str) -> re.Pattern[str]:
    try:
        return re.compile(re.escape(text))
    except (re.error, OverflowError, RecursionError, ValueError):
        raise ConfigError(f"invalid literal pattern in {location}") from None


def load_rules(path: pathlib.Path) -> List[Rule]:
    """Load JSON rules mapping rule name -> regex string or {'pattern', 'sensitive'} object."""
    def _no_dups(pairs: List[Tuple[str, object]]) -> Dict[str, object]:
        obj, seen = {}, set()
        for k, v in pairs:
            folded = k.strip().casefold()
            if k in obj or folded in seen:
                raise ConfigError("duplicate key in rules JSON")
            obj[k] = v
            seen.add(folded)
        return obj

    try:
        raw = json.loads(_read_utf8_file(path, "rules", ConfigError), object_pairs_hook=_no_dups)
    except PolicyError:
        raise
    except json.JSONDecodeError as err:
        raise ConfigError(f"invalid JSON in rules file at line {err.lineno}, column {err.colno}") from None
    except (RecursionError, ValueError):
        raise ConfigError("invalid JSON in rules file") from None
    if not isinstance(raw, dict) or not raw:
        raise ConfigError("rules file must be a non-empty JSON object")

    try:
        is_bundled = path.resolve() in _BUNDLED_RULES_PATHS
    except (OSError, ValueError):
        is_bundled = False
    compiled: List[Rule] = []
    for idx, (raw_name, spec) in enumerate(raw.items(), start=1):
        loc = f"rules entry {idx}"
        if not isinstance(raw_name, str) or not raw_name.strip():
            raise ConfigError(f"invalid rule name in {loc}")
        name = raw_name.strip()
        if isinstance(spec, str):
            pattern, sensitive = spec, True
        elif isinstance(spec, dict):
            if set(spec.keys()) - {"pattern", "sensitive"}:
                raise ConfigError(f"unsupported key in {loc}")
            if not isinstance(spec.get("pattern"), str):
                raise ConfigError(f"invalid pattern field in {loc}")
            if not isinstance(spec.get("sensitive", True), bool):
                raise ConfigError(f"invalid sensitive field in {loc}")
            pattern, sensitive = spec["pattern"], bool(spec.get("sensitive", True))
        else:
            raise ConfigError(f"invalid rule definition in {loc}")
        if not pattern.strip():
            raise ConfigError(f"empty regex pattern in {loc}")
        rx_raw, rx_ci = _compile_regexes(pattern, loc)
        compiled.append(Rule(name, rx_raw, rx_ci, sensitive, pattern.startswith(_BOUNDARY_PREFIX), is_bundled))
    return compiled


def load_blocklist(path: Optional[pathlib.Path], *, required: bool = False, require_nonempty: Optional[bool] = None) -> List[BlocklistEntry]:
    """Parse a .publish-blocklist file (literals and regex:<pattern>; protected by default)."""
    must_have = required if require_nonempty is None else require_nonempty
    if path is None:
        if required:
            raise ConfigError("blocklist path is required")
        return []
    if _stat_path(path, "blocklist", ConfigError, allow_absent=not required) is None:
        return []
    entries: List[BlocklistEntry] = []
    for lineno, raw_line in enumerate(_read_utf8_file(path, "blocklist", ConfigError).splitlines(), start=1):
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        loc = f"blocklist line {lineno}"
        entry_id = f"blocklist:{len(entries) + 1}"
        if line.startswith("regex:"):
            expr = line[len("regex:") :].strip()
            if not expr:
                raise ConfigError(f"empty regex entry in {loc}")
            rx_raw, rx_ci = _compile_regexes(expr, loc)
            entries.append(BlocklistEntry(entry_id, "regex", rx_raw, rx_ci, rx_ci, True))
        else:
            nt = normalize_text(line)
            dt = WS_RE.sub("", nt)
            if not nt or not dt:
                raise ConfigError(f"empty or invisible literal in {loc}")
            entries.append(BlocklistEntry(entry_id, "literal", _compile_literal(line, loc), _compile_literal(nt, loc), _compile_literal(dt, loc), True))
    if must_have and not entries:
        raise ConfigError("blocklist file contains no active entries")
    return entries


def _map_span(spans: Optional[Sequence[Tuple[int, int]]], s: int, e: int, line_len: int) -> Tuple[Optional[int], Optional[int]]:
    if spans is None:
        return (s, e) if 0 <= s < e <= line_len else (None, None)
    if s < 0 or e <= s or e > len(spans):
        return None, None
    os_, oe = spans[s][0], spans[e - 1][1]
    return (os_, oe) if 0 <= os_ < oe <= line_len else (None, None)


def _overlaps(s1: Optional[int], e1: Optional[int], s2: Optional[int], e2: Optional[int]) -> bool:
    return True if (s1 is None or e1 is None or s2 is None or e2 is None) else (s1 < e2 and s2 < e1)


def _merge_valid_spans(spans: Sequence[Tuple[int, int]]) -> List[Tuple[int, int]]:
    merged: List[Tuple[int, int]] = []
    for s, e in sorted(spans):
        if merged and s <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], e))
        else:
            merged.append((s, e))
    return merged


def _scan_view(
    findings: List[_RawFinding], lineno: int, line_len: int, vtext: str,
    vspans: Optional[Sequence[Tuple[int, int]]], rules: Sequence[Rule],
    blocklist: Sequence[BlocklistEntry], pass_kind: str,
) -> None:
    suffix = "" if pass_kind == "raw" else " (normalized)"
    specs: List[Tuple[re.Pattern[str], str, str, str, bool, bool]] = [
        (r.rx_raw if pass_kind == "raw" else r.rx_ci, "rule", f"rule:{i}", suffix, r.sensitive, r.trim_boundary)
        for i, r in enumerate(rules, start=1)
    ] + [
        (
            b.raw_pattern if pass_kind == "raw" else (b.norm_pattern if pass_kind == "norm" else b.despaced_pattern),
            "blocklist", b.entry_id, f"project blocklist{suffix}", b.sensitive, False,
        )
        for b in blocklist
    ]
    for rx, source_kind, rule_id, display_rule, sensitive, trim_boundary in specs:
        for m in rx.finditer(vtext):
            s, e = m.start(), m.end()
            if trim_boundary and s < e and vtext[s] in _BOUNDARY_CHARS:
                s += 1
            if s < e:
                os_, oe = _map_span(vspans, s, e, line_len)
                findings.append(_RawFinding(lineno, os_, oe, source_kind, rule_id, display_rule, sensitive))


def _collect_line_raw(
    lineno: int, line: str, rules: Sequence[Rule], blocklist: Sequence[BlocklistEntry], enable_entropy: bool,
) -> List[_RawFinding]:
    line_len, line_findings = len(line), []
    _scan_view(line_findings, lineno, line_len, line, None, rules, blocklist, "raw")
    norm_line, norm_spans = build_normalized_view(line)
    if norm_line:
        _scan_view(line_findings, lineno, line_len, norm_line, norm_spans, rules, blocklist, "norm")
        desp_line, desp_spans = build_despaced_view(norm_line, norm_spans)
        if desp_line:
            _scan_view(line_findings, lineno, line_len, desp_line, desp_spans, rules, blocklist, "despaced")
    if enable_entropy:
        zw_line, zw_spans = build_zw_stripped_view(line)
        views = [(line, None, "")] + ([(zw_line, zw_spans, " (normalized)")] if zw_line != line else [])
        for vtext, vspans, suffix in views:
            for m in HIGH_ENTROPY_TOKEN_RE.finditer(vtext):
                if is_high_entropy_secret(m.group(0)):
                    os_, oe = _map_span(vspans, m.start(), m.end(), line_len)
                    line_findings.append(_RawFinding(lineno, os_, oe, "entropy", "secret: high-entropy token", f"secret: high-entropy token{suffix}", True))
    return line_findings


def _safe_rule_labels(
    rules: Sequence[Rule], blocklist: Sequence[BlocklistEntry], enable_entropy: bool,
    doc_protected: Sequence[Tuple[str, str, str, str]], has_unmapped: bool,
) -> Dict[str, str]:
    labels: Dict[str, str] = {}
    for idx, rule in enumerate(rules, start=1):
        rid, fallback = f"rule:{idx}", f"custom rule #{idx}"
        if not rule.trusted_label or has_unmapped or not _SAFE_RULE_LABEL_RE.fullmatch(rule.name) or _collect_line_raw(0, rule.name, rules, blocklist, enable_entropy):
            labels[rid] = fallback
            continue
        l_raw, l_cf, l_norm = rule.name, rule.name.casefold(), normalize_text(rule.name)
        l_desp = WS_RE.sub("", l_norm)
        leaks = any(
            (pv and pv in lv) or (len(lv) >= 4 and lv in pv)
            for p_raw, p_cf, p_norm, p_desp in doc_protected
            for pv, lv in ((p_raw, l_raw), (p_cf, l_cf), (p_norm, l_norm), (p_desp, l_desp))
        )
        labels[rid] = fallback if leaks else rule.name
    return labels


def _resolve_line(line: str, all_findings: Sequence[_RawFinding], rule_labels: Dict[str, str]) -> List[Dict[str, object]]:
    protected = [
        (f.start, f.end, len(WS_RE.sub("", ZERO_WIDTH_RE.sub("", line[f.start : f.end]))) if (f.start is not None and f.end is not None and 0 <= f.start < f.end <= len(line)) else 0)
        for f in all_findings if f.native_sensitive
    ]
    deduped: Dict[Tuple[int, Optional[int], Optional[int], str, str], _RawFinding] = {}
    for f in all_findings:
        key = (f.line, f.start, f.end, f.source_kind, f.rule_id)
        if key not in deduped:
            deduped[key] = f
        elif f.native_sensitive and not deduped[key].native_sensitive:
            cur = deduped[key]
            deduped[key] = _RawFinding(cur.line, cur.start, cur.end, cur.source_kind, cur.rule_id, cur.rule, True)
    merged_explicit_sens = _merge_valid_spans([
        (f.start, f.end) for f in deduped.values()
        if f.source_kind != "entropy" and f.native_sensitive and f.start is not None and f.end is not None
    ])
    retained = [
        f for f in deduped.values()
        if not (f.source_kind == "entropy" and f.start is not None and f.end is not None and any(ms <= f.start and f.end <= me for ms, me in merged_explicit_sens))
    ]
    ordered = sorted(retained, key=lambda f: (f.start if f.start is not None else -1, f.end if f.end is not None else -1, f.source_kind, f.rule_id, f.rule))
    out: List[Dict[str, object]] = []
    for f in ordered:
        valid = f.start is not None and f.end is not None and 0 <= f.start < f.end <= len(line)
        orig = line[f.start : f.end] if valid else ""
        if not f.native_sensitive:
            if (not valid) or any(_overlaps(f.start, f.end, ps, pe) for ps, pe, _ in protected):
                disp, eff_sens = "****", True
            else:
                disp, eff_sens = ZERO_WIDTH_RE.sub("", orig).replace("\r", " ").replace("\n", " "), False
        else:
            eff_sens = True
            vlen = len(WS_RE.sub("", ZERO_WIDTH_RE.sub("", orig))) if valid else 0
            conflict = valid and any(_overlaps(f.start, f.end, ps, pe) and (ps is None or pe is None or ps != f.start or pv <= 4) for ps, pe, pv in protected)
            disp = "****" if (not valid or vlen <= 4 or conflict) else mask_secret(orig)
        rule_disp = f"{rule_labels[f.rule_id]}{f.rule}" if f.source_kind == "rule" else f.rule
        out.append({"line": f.line, "start": f.start, "end": f.end, "hit": disp, "rule": rule_disp, "sensitive": eff_sens})
    return out


def scan_text(
    text: str, rules: Sequence[Rule], blocklist: Sequence[BlocklistEntry] = (), *, enable_entropy: bool = True,
) -> List[Dict[str, object]]:
    """Scan text line-by-line across raw, normalized, and de-spaced passes."""
    per_line = [(line, _collect_line_raw(lineno, line, rules, blocklist, enable_entropy)) for lineno, line in enumerate(text.splitlines(), start=1)]
    doc_protected: List[Tuple[str, str, str, str]] = []
    has_unmapped = False
    for line, line_findings in per_line:
        for f in line_findings:
            if not f.native_sensitive:
                continue
            if f.start is None or f.end is None or not (0 <= f.start < f.end <= len(line)):
                has_unmapped = True
                continue
            raw_v = line[f.start : f.end]
            norm_v = normalize_text(raw_v)
            doc_protected.append((raw_v, raw_v.casefold(), norm_v, WS_RE.sub("", norm_v)))
    rule_labels = _safe_rule_labels(rules, blocklist, enable_entropy, doc_protected, has_unmapped)
    hits: List[Dict[str, object]] = []
    for line, line_findings in per_line:
        hits.extend(_resolve_line(line, line_findings, rule_labels))
    return hits


def format_report(hits: Sequence[Dict[str, object]]) -> str:
    if not hits:
        return "0 hits. Nothing was changed."
    lines = ["| line | hit | rule |", "| --- | --- | --- |"]
    for h in hits:
        cell_hit = str(h["hit"]).replace("|", "\\|").replace("\r", " ").replace("\n", " ")
        cell_rule = str(h["rule"]).replace("|", "\\|").replace("\r", " ").replace("\n", " ")
        lines.append(f"| {h['line']} | {cell_hit} | {cell_rule} |")
    noun = "hit" if len(hits) == 1 else "hits"
    lines.append(f"{len(hits)} {noun}. Nothing was changed.")
    return "\n".join(lines)


def build_redacted_copy(text: str, hits: Sequence[Dict[str, object]]) -> str:
    by_line: Dict[int, List[Dict[str, object]]] = {}
    for h in hits:
        if isinstance(h.get("line"), int):
            by_line.setdefault(int(h["line"]), []).append(h)
    out: List[str] = []
    for lineno, raw_line in enumerate(text.splitlines(keepends=True), start=1):
        line = (raw_line.splitlines() or [""])[0]
        eol = raw_line[len(line) :]
        line_hits = by_line.get(lineno)
        if not line_hits:
            out.append(raw_line)
            continue
        spans = [
            (h["start"], h["end"])
            for h in line_hits
            if type(h.get("start")) is int and type(h.get("end")) is int and 0 <= h["start"] < h["end"] <= len(line)
        ]
        if len(spans) != len(line_hits):
            out.append("[REDACTED]" + eol)
            continue
        merged = _merge_valid_spans(spans)
        parts, cur = [], 0
        for s, e in merged:
            parts.extend((line[cur:s], "[REDACTED]"))
            cur = e
        out.append("".join(parts) + line[cur:] + eol)
    return "".join(out)


def _read_input_text(target: str, inline_text: Optional[str]) -> str:
    if inline_text is not None:
        return inline_text
    if target == "-":
        try:
            return sys.stdin.read()
        except UnicodeDecodeError:
            raise InputError("stdin is not valid UTF-8") from None
        except OSError:
            raise InputError("cannot read stdin") from None
    if not target:
        raise InputError("input file path must not be empty")
    return _read_utf8_file(pathlib.Path(target), "input", InputError)


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = _SanitizedArgumentParser(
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

    try:
        args = parser.parse_args(argv)
        if args.rules is not None and not args.rules:
            raise ConfigError("rules path must not be empty")
        rules = load_rules(pathlib.Path(args.rules) if args.rules is not None else DEFAULT_RULES_PATH)
        if args.blocklist is not None:
            if not args.blocklist:
                raise ConfigError("blocklist path must not be empty")
            blocklist = load_blocklist(pathlib.Path(args.blocklist), required=True, require_nonempty=True)
        elif not args.no_default_blocklist:
            blocklist = load_blocklist(pathlib.Path(DEFAULT_BLOCKLIST_NAME), required=False, require_nonempty=False)
        else:
            blocklist = []
        content = _read_input_text(args.target, args.text)
    except PolicyError as err:
        print(f"publish_safety_check: {err}", file=sys.stderr)
        return 2

    hits = scan_text(content, rules, blocklist)
    print(format_report(hits))
    if args.redacted:
        print("\n--- Redacted Copy ---")
        print(build_redacted_copy(content, hits), end="")
    return 1 if hits else 0


if __name__ == "__main__":
    raise SystemExit(main())
