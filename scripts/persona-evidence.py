#!/usr/bin/env python3
"""Verify persona claims, quotes, and URLs against a local fetch manifest.

Subcommands:
  evidence <dir> <slug> [--date YYYY-MM-DD]
  quotes   <dir> <slug> <persona.md> [--date YYYY-MM-DD]
  urls     <dir> <slug> <persona.md> [--date YYYY-MM-DD]
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import html
import os
from pathlib import Path
import re
import subprocess
import sys

PLAIN_NAME_RE = re.compile(r"^[A-Za-z0-9._-]+$")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")

CL = {
    "'": "['\u2018\u2019\u201a\u201b\u2032]",
    '"': '["\u201c\u201d\u201e\u2033]',
    "-": "[-\u2013\u2014\u2012\u2010\u2011\u2212]",
}

PDFKIT_JXA = (
    'function run(argv) { '
    'ObjC.import("PDFKit"); '
    'var d = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[0])); '
    'if (!d || d.isNil()) { return ""; } '
    'var s = d.string; '
    'return s && !s.isNil() ? ObjC.unwrap(s) : ""; '
    '}'
)


def validate_plain_name(value: str, kind: str) -> str:
    if not value or value in (".", "..") or not PLAIN_NAME_RE.fullmatch(value):
        raise SystemExit(f"error: invalid {kind}: {value!r}")
    return value


def validate_date(value: str | None) -> str:
    if value is None:
        return datetime.now(timezone.utc).strftime("%Y-%m-%d")
    if not DATE_RE.fullmatch(value):
        raise SystemExit(f"error: invalid --date (expected YYYY-MM-DD): {value!r}")
    try:
        datetime.strptime(value, "%Y-%m-%d")
    except ValueError as exc:
        raise SystemExit(f"error: invalid --date calendar value: {value!r}") from exc
    return value


def load_manifest(base_dir: Path, slug: str, target_date: str) -> tuple[dict[str, Path], dict[str, str]]:
    """Return (saved_200_paths_by_url, latest_status_by_url) for slug on target_date."""
    manifest = base_dir / "manifest.tsv"
    if not manifest.is_file():
        raise SystemExit(f"error: manifest not found: {manifest}")
    saved: dict[str, Path] = {}
    statuses: dict[str, str] = {}
    with manifest.open(encoding="utf-8") as fh:
        for row in fh:
            cols = row.rstrip("\r\n").split("\t")
            if len(cols) <= 4 or cols[1] != slug:
                continue
            if not (cols[0] == target_date or cols[0].startswith(target_date + "T")):
                continue
            fname, url, status = cols[2], cols[3], cols[4]
            statuses[url] = status
            if status == "200":
                validate_plain_name(fname, "manifest filename")
                saved[url] = base_dir / slug / fname
            else:
                saved.pop(url, None)
    return saved, statuses


def extract_pdf_text(path: Path) -> str | None:
    if os.environ.get("PERSONA_EVIDENCE_NO_PDFKIT"):
        print(f"PDF-TEXT-UNAVAILABLE: PDFKit disabled for {path}", file=sys.stderr)
        return None
    if sys.platform != "darwin":
        print(f"PDF-TEXT-UNAVAILABLE: PDFKit requires macOS for {path}", file=sys.stderr)
        return None
    try:
        proc = subprocess.run(
            ["osascript", "-l", "JavaScript", "-e", PDFKIT_JXA, "--", os.path.abspath(str(path))],
            capture_output=True,
            text=True,
            timeout=60,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        print(f"PDF-TEXT-UNAVAILABLE: osascript failed for {path}: {exc}", file=sys.stderr)
        return None
    if proc.returncode != 0 or not proc.stdout.strip():
        print(f"PDF-TEXT-UNAVAILABLE: could not extract text from {path}", file=sys.stderr)
        return None
    return proc.stdout


def extract_text(path: Path, mode: str, cache: dict[tuple[Path, str], str | None]) -> str | None:
    key = (path, mode)
    if key in cache:
        return cache[key]
    raw = path.read_bytes()
    if raw[:5] == b"%PDF-":
        pdf_text = extract_pdf_text(path)
        if pdf_text is None:
            cache[key] = None
            return None
        if mode == "quotes":
            out = " ".join(re.sub(r"-\s*\n\s*", "-", pdf_text).split())
        else:
            out = " ".join(pdf_text.split())
        cache[key] = out
        return out
    text = raw.decode("utf-8", "replace")
    if raw.lstrip()[:5] in (b"<?xml", b"<rss ", b"<feed"):
        text = re.sub(r"<!\[CDATA\[(.*?)\]\]>", lambda m: m.group(1), text, flags=re.S)
        text = html.unescape(re.sub(r"<[^<>]*>", " ", text))
        text = html.unescape(re.sub(r"<[^<>]*>", " ", text))
    else:
        if mode != "quotes":
            text = re.sub(r"(?is)<(script|style|noscript)[^>]*>.*?</\1>", " ", text)
        text = html.unescape(re.sub(r"<[^<>]*>", " ", text))
    out = " ".join(text.split())
    cache[key] = out
    return out


# ponytail: ceiling = \s* between words lets "in deed" match "indeed"; upgrade path = require \s+ between word tokens if false word-joins appear.
def needle_pattern(needle: str) -> str:
    out: list[str] = []
    seen_space = False
    for ch in needle.strip():
        if ch.isspace():
            if not seen_space:
                out.append(r"\s*")
                seen_space = True
            continue
        seen_space = False
        if ch in "'\u2018\u2019\u201a\u201b\u2032":
            out.append(CL["'"])
        elif ch in '"\u201c\u201d\u201e\u2033':
            out.append(CL['"'])
        elif ch in "-\u2013\u2014\u2012\u2010\u2011\u2212":
            out.append(CL["-"])
        elif ch == "\u2026":
            out.append(r"(?:\u2026|\.\.\.)")
        else:
            out.append(re.escape(ch))
    return "".join(out)


def cmd_evidence(base_dir: Path, slug: str, target_date: str) -> int:
    saved, _ = load_manifest(base_dir, slug, target_date)
    claims_path = base_dir / slug / "claims.tsv"
    if not claims_path.is_file():
        raise SystemExit(f"error: claims file not found: {claims_path}")
    cache: dict[tuple[Path, str], str | None] = {}
    rows: list[tuple[str, str, str, str, str]] = []
    bad = 0
    with claims_path.open(encoding="utf-8") as fh:
        for lineno, ln in enumerate(fh, 1):
            if not ln.strip() or ln.startswith("#"):
                continue
            parts = ln.rstrip("\r\n").split("\t")
            if len(parts) != 4:
                raise SystemExit(
                    f"error: malformed claims row at {claims_path}:{lineno} (expected 4 tab-separated fields, got {len(parts)})"
                )
            cid, claim, url, needle = parts
            page_path = saved.get(url)
            if page_path is None or not page_path.is_file():
                rows.append((cid, claim, url, "NOT-FETCHED-200", ""))
                bad += 1
                continue
            page_text = extract_text(page_path, "evidence", cache)
            if page_text is None:
                rows.append((cid, claim, url, "PDF-TEXT-UNAVAILABLE", ""))
                bad += 1
                continue
            pat = needle_pattern(needle)
            if not pat:
                rows.append((cid, claim, url, "MISSING", ""))
                bad += 1
                continue
            m_exact = re.search(pat, page_text)
            m = m_exact or re.search(pat, page_text, re.I)
            if m:
                status = "OK" if m_exact else "OK-CASE"
                rows.append((cid, claim, url, status, m.group(0)))
            else:
                rows.append((cid, claim, url, "MISSING", ""))
                bad += 1
    out_path = base_dir / slug / "evidence.tsv"
    with out_path.open("w", encoding="utf-8") as fh:
        fh.write("id\tclaim\turl\tstatus\tphrase copied from the saved page\n")
        for r in rows:
            fh.write("\t".join(r) + "\n")
    for r in rows:
        if r[3] != "OK":
            print(r[0], r[3], r[2], "|", r[1][:80])
    print(f"{slug}: {len(rows)} claims, {bad} missing -> {out_path}")
    return 1 if bad else 0


def cmd_quotes(base_dir: Path, slug: str, persona_path: Path, target_date: str) -> int:
    saved, _ = load_manifest(base_dir, slug, target_date)
    raw_md = persona_path.read_text(encoding="utf-8")
    if "\n---\n" not in raw_md:
        raise SystemExit(f"error: no frontmatter delimiter in {persona_path}")
    body = raw_md.split("\n---\n", 1)[1]
    cache: dict[tuple[Path, str], str | None] = {}
    bad = 0
    for ln in body.splitlines():
        qs = [
            m.group(1) if m.group(1) is not None else m.group(2)
            for m in re.finditer(r'"([^"]+)"|\u201c([^\u201d]+)\u201d', ln)
        ]
        if not qs:
            continue
        urls = re.findall(r"\]\((https?://[^)\s]+)\)", ln)
        for q in qs:
            hit_url: str | None = None
            pdf_unavail = False
            readable_checked = False
            for u in urls:
                page_path = saved.get(u)
                if page_path is None or not page_path.is_file():
                    continue
                page_text = extract_text(page_path, "quotes", cache)
                if page_text is None:
                    pdf_unavail = True
                    continue
                readable_checked = True
                if q in page_text:
                    hit_url = u
                    break
            if hit_url is not None:
                print("OK  ", q[:80], "|", hit_url)
            elif pdf_unavail and not readable_checked:
                print("PDF-TEXT-UNAVAILABLE", q[:80], "|", urls)
                bad += 1
            else:
                print("MISS", q[:80], "|", urls)
                bad += 1
    print("misses:", bad)
    return 1 if bad else 0


def cmd_urls(base_dir: Path, slug: str, persona_path: Path, target_date: str) -> int:
    _, statuses = load_manifest(base_dir, slug, target_date)
    text = persona_path.read_text(encoding="utf-8")
    urls: list[str] = []
    for u in re.findall(r'https?://[^\s"\'<>)\]]+', text):
        u = u.rstrip(".,;")
        if u not in urls:
            urls.append(u)
    bad = [u for u in urls if not u.startswith("https://") or statuses.get(u) != "200"]
    for u in bad:
        print("NOT-200-TODAY", statuses.get(u), u)
    print(f"{len(urls)} urls, {len(urls) - len(bad)} fetched 200 today, {len(bad)} not")
    return 1 if bad else 0


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="Verify persona evidence against local manifest.")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_ev = sub.add_parser("evidence", help="Verify claims.tsv and write evidence.tsv.")
    p_ev.add_argument("dir")
    p_ev.add_argument("slug")
    p_ev.add_argument("--date", default=None)

    p_q = sub.add_parser("quotes", help="Verify inline quotes in persona markdown.")
    p_q.add_argument("dir")
    p_q.add_argument("slug")
    p_q.add_argument("persona")
    p_q.add_argument("--date", default=None)

    p_u = sub.add_parser("urls", help="Verify all http/https URLs in persona markdown fetched 200 on date.")
    p_u.add_argument("dir")
    p_u.add_argument("slug")
    p_u.add_argument("persona")
    p_u.add_argument("--date", default=None)
    return ap


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    slug = validate_plain_name(args.slug, "slug")
    target_date = validate_date(args.date)
    base_dir = Path(args.dir)
    if args.cmd == "evidence":
        return cmd_evidence(base_dir, slug, target_date)
    if args.cmd == "quotes":
        return cmd_quotes(base_dir, slug, Path(args.persona), target_date)
    return cmd_urls(base_dir, slug, Path(args.persona), target_date)


if __name__ == "__main__":
    sys.exit(main())
