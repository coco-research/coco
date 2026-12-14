#!/usr/bin/env python3
"""Keyless topic scanner over a closed HTTPS allowlist. Python stdlib only.

Inspired by mvanhorn/last30days-skill (MIT); implemented independently with
no copied code, no subprocess calls, no credential reads, no cookies, no
auth headers, no cache, and local-only ranking.
"""

import argparse
import collections
import datetime
import json
import pathlib
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ALLOWED_HOSTS = frozenset({
    "www.reddit.com",
    "hn.algolia.com",
    "api.github.com",
})
ALL_SOURCES = ("reddit", "hn", "github")
USER_AGENT = "community-pulse/0.1"
REQUEST_TIMEOUT_SECS = 15
MAX_REQUESTS_PER_SOURCE = 5
MAX_RUN_SECS = 115.0  # strictly under 2 minutes total
MAX_DAYS = 30
DEFAULT_LIMIT = 15

STOP_WORDS = frozenset({
    "a", "an", "and", "are", "as", "at", "be", "been", "being", "but", "by",
    "can", "do", "does", "for", "from", "get", "has", "have", "how", "i", "in",
    "into", "is", "it", "its", "just", "make", "more", "my", "new", "no", "not",
    "now", "of", "on", "one", "or", "our", "out", "over", "show", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "this", "to", "up", "us", "use", "using", "via", "was", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "you", "your",
    "hn", "ask", "tell", "open", "source", "github", "reddit", "http", "https",
})


class AllowlistError(Exception):
    """Raised when a URL scheme, host, or redirect violates the closed allowlist."""


class RateLimitError(Exception):
    """Raised on HTTP 429 so the caller stops that source with zero retries."""


class _RefuseRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise AllowlistError(f"redirect refused ({code}) to {newurl}")


def validate_url(url):
    """Enforce HTTPS and the closed 3-host allowlist with no userinfo."""
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme != "https":
        raise AllowlistError(f"non-https scheme refused: {parsed.scheme!r}")
    if parsed.username or parsed.password:
        raise AllowlistError("embedded URL credentials refused")
    host = (parsed.hostname or "").lower()
    if host not in ALLOWED_HOSTS:
        raise AllowlistError(f"host not in allowlist: {host!r}")
    return url


def _build_opener():
    # ProxyHandler({}) prevents proxy-env leakage; no cookie processor; no redirects.
    return urllib.request.build_opener(
        urllib.request.ProxyHandler({}),
        _RefuseRedirects(),
    )


def default_fetch_json(url, timeout=REQUEST_TIMEOUT_SECS):
    """Fetch JSON over HTTPS from an allowlisted host with generic User-Agent only."""
    validate_url(url)
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": USER_AGENT,
            "Accept": "application/json",
        },
        method="GET",
    )
    opener = _build_opener()
    try:
        with opener.open(req, timeout=timeout) as resp:
            status = getattr(resp, "status", 200)
            if status == 429:
                raise RateLimitError("HTTP 429 rate limited")
            if status < 200 or status >= 300:
                raise RuntimeError(f"HTTP {status}")
            raw = resp.read()
    except urllib.error.HTTPError as exc:
        if exc.code == 429:
            raise RateLimitError("HTTP 429 rate limited") from exc
        if 300 <= exc.code < 400:
            raise AllowlistError(f"redirect refused ({exc.code})") from exc
        raise RuntimeError(f"HTTP {exc.code}") from exc
    except urllib.error.URLError as exc:
        raise RuntimeError(f"network error: {exc.reason}") from exc
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise RuntimeError(f"invalid JSON: {exc}") from exc


def _epoch_to_iso_date(ts):
    try:
        dt = datetime.datetime.fromtimestamp(float(ts), tz=datetime.timezone.utc)
        return dt.strftime("%Y-%m-%d")
    except (TypeError, ValueError, OSError):
        return ""


def _iso_to_date(text):
    if not isinstance(text, str) or len(text) < 10:
        return ""
    candidate = text[:10]
    try:
        datetime.date.fromisoformat(candidate)
        return candidate
    except ValueError:
        return ""


def parse_reddit(payload):
    items = []
    children = ((payload or {}).get("data") or {}).get("children") or []
    for child in children:
        data = (child or {}).get("data") or {}
        title = (data.get("title") or "").strip()
        if not title:
            continue
        permalink = data.get("permalink") or ""
        link = f"https://www.reddit.com{permalink}" if permalink.startswith("/") else (data.get("url") or "")
        items.append({
            "title": title,
            "link": link,
            "date": _epoch_to_iso_date(data.get("created_utc")),
            "score": int(data.get("score") or data.get("ups") or 0),
            "comments": int(data.get("num_comments") or 0),
        })
    return items


def parse_hn(payload):
    items = []
    for hit in (payload or {}).get("hits") or []:
        title = (hit.get("title") or hit.get("story_title") or "").strip()
        if not title:
            continue
        obj_id = hit.get("objectID") or ""
        link = (hit.get("url") or "").strip() or (
            f"https://news.ycombinator.com/item?id={obj_id}" if obj_id else ""
        )
        date_str = _iso_to_date(hit.get("created_at")) or _epoch_to_iso_date(hit.get("created_at_i"))
        items.append({
            "title": title,
            "link": link,
            "date": date_str,
            "score": int(hit.get("points") or 0),
            "comments": int(hit.get("num_comments") or 0),
        })
    return items


def parse_github(payload):
    items = []
    for repo in (payload or {}).get("items") or []:
        name = (repo.get("full_name") or "").strip()
        if not name:
            continue
        desc = (repo.get("description") or "").strip()
        title = f"{name} — {desc}" if desc else name
        date_str = _iso_to_date(repo.get("pushed_at")) or _iso_to_date(repo.get("updated_at"))
        items.append({
            "title": title,
            "link": (repo.get("html_url") or "").strip(),
            "date": date_str,
            "score": int(repo.get("stargazers_count") or 0),
            "comments": int(repo.get("open_issues_count") or 0),
        })
    return items


def filter_and_rank(items, cutoff_date, limit=DEFAULT_LIMIT):
    """Filter by date >= cutoff_date and rank locally by score, comments, recency."""
    cutoff_iso = cutoff_date.isoformat()
    kept = [it for it in items if it.get("date") and it["date"] >= cutoff_iso]
    kept.sort(
        key=lambda it: (it.get("score", 0), it.get("comments", 0), it.get("date", "")),
        reverse=True,
    )
    return kept[:limit]


def extract_top_themes(all_items, top_n=5):
    """Extract top recurring keywords from titles with stop words removed."""
    counts = collections.Counter()
    for it in all_items:
        words = re.findall(r"[a-z][a-z0-9-]{2,}", (it.get("title") or "").lower())
        seen_in_title = set()
        for w in words:
            w = w.strip("-")
            if len(w) < 3 or w in STOP_WORDS or w in seen_in_title:
                continue
            seen_in_title.add(w)
            counts[w] += 1
    ranked = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    return ranked[:top_n]


def build_source_urls(source, topic, cutoff_date, cutoff_epoch):
    q = urllib.parse.quote(topic)
    if source == "reddit":
        return [f"https://www.reddit.com/search.json?q={q}&sort=top&t=month&limit=25"]
    if source == "hn":
        return [
            f"https://hn.algolia.com/api/v1/search?query={q}&tags=story"
            f"&numericFilters=created_at_i>{int(cutoff_epoch)}&hitsPerPage=25"
        ]
    if source == "github":
        gh_q = urllib.parse.quote(f"{topic} pushed:>={cutoff_date.isoformat()}")
        return [
            f"https://api.github.com/search/repositories?q={gh_q}&sort=stars&order=desc&per_page=25"
        ]
    raise ValueError(f"unknown source: {source!r}")


PARSERS = {
    "reddit": parse_reddit,
    "hn": parse_hn,
    "github": parse_github,
}

SOURCE_LABELS = {
    "reddit": "Reddit",
    "hn": "Hacker News",
    "github": "GitHub",
}


def run_scan(
    topic,
    days=30,
    sources=ALL_SOURCES,
    limit=DEFAULT_LIMIT,
    fetcher=None,
    now_utc=None,
    max_run_secs=MAX_RUN_SECS,
):
    """Run keyless scan across chosen sources. Fails closed per source."""
    if not topic or not topic.strip():
        raise ValueError("topic must be non-empty")
    if days < 1 or days > MAX_DAYS:
        raise ValueError(f"--days must be between 1 and {MAX_DAYS}")
    chosen = []
    for src in sources:
        s = src.strip().lower()
        if not s:
            continue
        if s not in PARSERS:
            raise ValueError(f"unknown source {s!r}; expected one of {', '.join(ALL_SOURCES)}")
        if s not in chosen:
            chosen.append(s)
    if not chosen:
        raise ValueError("at least one source must be selected")

    now = now_utc or datetime.datetime.now(datetime.timezone.utc)
    cutoff_dt = now - datetime.timedelta(days=days)
    cutoff_date = cutoff_dt.date()
    cutoff_epoch = cutoff_dt.timestamp()
    fetch = fetcher or default_fetch_json
    started = time.monotonic()

    results = {}
    errors = {}
    for src in chosen:
        urls = build_source_urls(src, topic.strip(), cutoff_date, cutoff_epoch)
        if len(urls) > MAX_REQUESTS_PER_SOURCE:
            urls = urls[:MAX_REQUESTS_PER_SOURCE]
        raw_items = []
        req_count = 0
        src_error = None
        for url in urls:
            if time.monotonic() - started >= max_run_secs:
                src_error = "run time budget exceeded (<2m)"
                break
            if req_count >= MAX_REQUESTS_PER_SOURCE:
                break
            req_count += 1
            try:
                validate_url(url)
                payload = fetch(url, REQUEST_TIMEOUT_SECS)
                raw_items.extend(PARSERS[src](payload))
            except RateLimitError as exc:
                # Stop this source immediately on HTTP 429 with zero retries
                src_error = f"{exc}; stopped without retry"
                break
            except (AllowlistError, RuntimeError, ValueError) as exc:
                src_error = str(exc)
                break
        if src_error is not None:
            errors[src] = src_error
            results[src] = []
        else:
            results[src] = filter_and_rank(raw_items, cutoff_date, limit=limit)

    all_items = [it for src in chosen for it in results.get(src, ())]
    themes = extract_top_themes(all_items)
    return {
        "topic": topic.strip(),
        "days": days,
        "sources": chosen,
        "results": results,
        "errors": errors,
        "themes": themes,
    }


def _esc(text):
    return str(text).replace("|", "\\|").replace("\r", "").replace("\n", " ").strip()


def format_markdown(scan):
    lines = []
    for src in scan["sources"]:
        label = SOURCE_LABELS[src]
        if src in scan["errors"]:
            lines.append(f"## {label} (unavailable: {scan['errors'][src]})")
            lines.append("")
            continue
        rows = scan["results"][src]
        lines.append(f"## {label} ({len(rows)})")
        lines.append("| title | link | date | score | comments |")
        lines.append("| --- | --- | --- | --- | --- |")
        for it in rows:
            lines.append(
                f"| {_esc(it['title'])} | {_esc(it['link'])} | {_esc(it['date'])} "
                f"| {it['score']} | {it['comments']} |"
            )
        lines.append("")

    if scan["themes"]:
        theme_str = ", ".join(f"{word} ({cnt})" for word, cnt in scan["themes"])
    else:
        theme_str = "none"
    lines.append(f"top themes: {theme_str}")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Keyless community pulse scanner across Reddit, Hacker News, and GitHub."
    )
    ap.add_argument("topic", help="Topic query string.")
    ap.add_argument("--days", type=int, default=30, help="Lookback window in days (1-30, default 30).")
    ap.add_argument(
        "--sources",
        default="reddit,hn,github",
        help="Comma-separated sources from reddit,hn,github (default: reddit,hn,github).",
    )
    ap.add_argument("--limit", type=int, default=DEFAULT_LIMIT, help="Max rows per source table.")
    ap.add_argument("--out", default=None, help="Optional output file path (otherwise stdout only).")
    args = ap.parse_args(argv)

    try:
        src_list = [s for s in args.sources.split(",") if s.strip()]
        scan = run_scan(args.topic, days=args.days, sources=src_list, limit=args.limit)
        rendered = format_markdown(scan) + "\n"
        if args.out:
            pathlib.Path(args.out).write_text(rendered, encoding="utf-8")
        else:
            print(rendered, end="")
        return 0
    except (ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
