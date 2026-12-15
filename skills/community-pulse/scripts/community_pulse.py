#!/usr/bin/env python3
"""Keyless topic scanner over a closed HTTPS allowlist. Python stdlib only.

Inspired by mvanhorn/last30days-skill (MIT); implemented independently with
no copied code, no subprocess calls, no credential reads, no cookies, no
auth headers, no cache, and local-only ranking.
"""

import argparse
import collections
import datetime
import http.client
import json
import math
import pathlib
import re
import socket
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

ALLOWED_HOSTS = frozenset({
    "api.github.com",
})
ALL_SOURCES = ("github",)
USER_AGENT = "community-pulse/0.1"
REQUEST_TIMEOUT_SECS = 15
MAX_REQUESTS_PER_SOURCE = 5
MAX_RUN_SECS = 115.0  # strictly under 2 minutes total
MAX_DAYS = 30
DEFAULT_LIMIT = 15
MAX_RESPONSE_BYTES, READ_CHUNK_BYTES, MAX_LIMIT = 2 * 1024 * 1024, 16 * 1024, 100
CLOCK_SKEW_TOLERANCE = datetime.timedelta(minutes=5)
MAX_TITLE_LEN, MAX_URL_LEN, MAX_ERROR_LEN = 200, 2048, 160

STOP_WORDS = frozenset({
    "a", "an", "and", "are", "as", "at", "be", "been", "being", "but", "by",
    "can", "do", "does", "for", "from", "get", "has", "have", "how", "i", "in",
    "into", "is", "it", "its", "just", "make", "more", "my", "new", "no", "not",
    "now", "of", "on", "one", "or", "our", "out", "over", "show", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "this", "to", "up", "us", "use", "using", "via", "was", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "you", "your",
    "ask", "tell", "open", "source", "github", "http", "https",
})

_ISO_TS_RE = re.compile(r"^(\d{4}-\d{2}-\d{2})[Tt ](\d{2}:\d{2}:\d{2})(?:\.(\d+))?([Zz]|[+-]\d{2}:\d{2})$")
_CTRL_RE = re.compile(r"[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]")
_MD_ESC_RE = re.compile(r"([\\|\[\]()\`<>*_~])")
_ERR_STRIP_RE = re.compile(r"[\\|\[\]`<>]")
_AUTOLINK_WWW_RE = re.compile(r"\b(www)\.", re.I)
_AUTOLINK_EMAIL_RE = re.compile(r"(?<=\S)@(?=\S+\.\S+)")
_GH_FULL_NAME_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
_FORBIDDEN_LINK_CHARS = frozenset(" \t\r\n[]()<>|\\`\"'")


class AllowlistError(Exception):
    """Raised when a URL scheme, host, or redirect violates the closed allowlist."""


class RateLimitError(Exception):
    """Raised on HTTP 429 so the caller stops that source with zero retries."""


class RequestTimeoutError(RuntimeError): pass
class RunBudgetError(RuntimeError): pass
class ResponseSizeError(RuntimeError): pass
class PayloadError(RuntimeError): pass


def _clean_text(text):
    return " ".join(_CTRL_RE.sub("", str(text).replace("\r", " ").replace("\n", " ").replace("\t", " ")).split())

def _cap(text, max_len):
    return text if len(text) <= max_len else text[: max_len - 3].rstrip() + "..."

def _sanitize_error(msg, max_len=MAX_ERROR_LEN):
    return _cap(_ERR_STRIP_RE.sub("", _clean_text(msg)), max_len) or "request failed"


class _RefuseRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        try:
            fp and fp.close()
        except OSError:
            pass
        raise AllowlistError(f"redirect refused ({code})")
    http_error_301 = http_error_302 = http_error_303 = http_error_307 = http_error_308 = (
        lambda self, req, fp, code, msg, headers: self.redirect_request(req, fp, code, msg, headers, "")
    )


def validate_url(url):
    """Enforce HTTPS and the closed api.github.com allowlist with no userinfo."""
    if not isinstance(url, str) or not url or _CTRL_RE.search(url) or any(c.isspace() for c in url):
        raise AllowlistError("invalid or control characters in URL refused")
    try:
        parsed = urllib.parse.urlsplit(url)
        port = parsed.port
    except ValueError as exc:
        raise AllowlistError("invalid port in URL") from exc
    if parsed.scheme != "https":
        raise AllowlistError(f"non-https scheme refused: {parsed.scheme!r}")
    if parsed.username or parsed.password:
        raise AllowlistError("embedded URL credentials refused")
    if port not in (None, 443):
        raise AllowlistError(f"non-default port refused: {port!r}")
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

def _utc_now(): return datetime.datetime.now(datetime.timezone.utc)
def _reject_json_constant(token): raise PayloadError(f"non-standard JSON constant refused: {token}")

def _set_response_timeout(resp, seconds):
    target = resp if callable(getattr(resp, "settimeout", None)) else getattr(getattr(getattr(resp, "fp", None), "raw", getattr(resp, "fp", None)), "_sock", None)
    if callable(getattr(target, "settimeout", None)):
        target.settimeout(seconds)

def _close_best_effort(resp):
    if resp is None:
        return
    fp = getattr(resp, "fp", None)
    for obj in (getattr(getattr(fp, "raw", fp), "_sock", None), resp):
        if callable(getattr(obj, "close", None)):
            try: obj.close()
            except (OSError, ValueError): pass


def default_fetch_json(
    url, timeout=REQUEST_TIMEOUT_SECS, *, run_deadline=None,
    max_bytes=MAX_RESPONSE_BYTES, chunk_size=READ_CHUNK_BYTES, opener=None, clock=time.monotonic,
):
    """Fetch JSON over HTTPS from an allowlisted host with strict deadlines and byte cap.

    The timeout and run_deadline bound the caller's wait; background socket open/read
    cleanup is cooperative (daemon thread, non-blocking/best-effort close, cancellation
    flag, and socket timeouts), as Python stdlib has no forced OS kill for an
    uninterruptible blocked open or read.
    """
    validate_url(url)
    if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not math.isfinite(timeout) or timeout <= 0:
        raise ValueError("timeout must be a positive finite number")
    if isinstance(max_bytes, bool) or not isinstance(max_bytes, int) or max_bytes < 1:
        raise ValueError("max_bytes must be a positive integer")
    req_deadline = clock() + float(timeout)

    def _remaining():
        now_t = clock()
        rem_run = (run_deadline - now_t) if run_deadline is not None else float("inf")
        if rem_run <= 0:
            raise RunBudgetError("run time budget exceeded (<2m)")
        rem_req = req_deadline - now_t
        if rem_req <= 0:
            raise RequestTimeoutError(f"request deadline exceeded ({timeout:g}s)")
        return min(rem_req, rem_run)

    _remaining()
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": USER_AGENT,
            "Accept": "application/json",
        },
        method="GET",
    )
    active_opener = opener if opener is not None else _build_opener()
    cancelled = threading.Event()
    state = {"payload": None, "exc": None, "resp": None}

    def _worker():
        try:
            if cancelled.is_set():
                return
            with active_opener.open(req, timeout=_remaining()) as resp:
                state["resp"] = resp
                if cancelled.is_set():
                    return
                status = getattr(resp, "status", 200)
                if status == 429:
                    raise RateLimitError("HTTP 429 rate limited")
                if 300 <= status < 400:
                    raise AllowlistError(f"redirect refused ({status})")
                if status < 200 or status >= 300:
                    raise RuntimeError(f"HTTP {status}")
                hdrs = getattr(resp, "headers", None) or (resp.info() if hasattr(resp, "info") else None)
                cl = hdrs.get("Content-Length") if hasattr(hdrs, "get") else None
                ce = (hdrs.get("Content-Encoding") or "").strip().lower() if hasattr(hdrs, "get") else ""
                te = (hdrs.get("Transfer-Encoding") or "").strip().lower() if hasattr(hdrs, "get") else ""
                declared_len = int(cl.strip()) if isinstance(cl, str) and cl.strip().isdigit() else None
                if declared_len is not None and declared_len > max_bytes:
                    raise ResponseSizeError(f"response exceeds {max_bytes} byte limit")
                chunks, total = [], 0
                while True:
                    if cancelled.is_set():
                        return
                    _set_response_timeout(resp, _remaining())
                    chunk = resp.read(min(chunk_size, (max_bytes - total) + 1))
                    if cancelled.is_set():
                        return
                    if not chunk:
                        break
                    if not isinstance(chunk, (bytes, bytearray)):
                        raise PayloadError("non-bytes response chunk")
                    total += len(chunk)
                    if total > max_bytes:
                        raise ResponseSizeError(f"response exceeds {max_bytes} byte limit")
                    chunks.append(bytes(chunk))
                if declared_len is not None and ce in ("", "identity") and "chunked" not in te and total < declared_len:
                    raise PayloadError(f"truncated response ({total}/{declared_len} bytes)")
                if cancelled.is_set():
                    return
                _remaining()
                raw = b"".join(chunks)
            if cancelled.is_set():
                return
            try:
                text = raw.decode("utf-8")
                if cancelled.is_set():
                    return
                payload = json.loads(text, parse_constant=_reject_json_constant)
            except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                raise PayloadError("invalid JSON response") from exc
            if cancelled.is_set():
                return
            _remaining()
            state["payload"] = payload
        except (AllowlistError, RateLimitError, RunBudgetError, RequestTimeoutError, ResponseSizeError, PayloadError) as exc:
            state["exc"] = exc
        except urllib.error.HTTPError as exc:
            try:
                if exc.code == 429: state["exc"] = RateLimitError("HTTP 429 rate limited")
                elif 300 <= exc.code < 400: state["exc"] = AllowlistError(f"redirect refused ({exc.code})")
                else: state["exc"] = RuntimeError(f"HTTP {exc.code}")
            finally:
                try: exc.close()
                except OSError: pass
        except (TimeoutError, socket.timeout, urllib.error.URLError) as exc:
            if isinstance(exc, (TimeoutError, socket.timeout)) or isinstance(getattr(exc, "reason", None), (TimeoutError, socket.timeout)):
                state["exc"] = RunBudgetError("run time budget exceeded (<2m)") if (run_deadline is not None and clock() >= run_deadline) else RequestTimeoutError(f"request timed out ({timeout:g}s)")
            else:
                state["exc"] = RuntimeError(f"network error: {_sanitize_error(exc.reason)}")
        except (http.client.HTTPException, OSError) as exc:
            state["exc"] = RuntimeError(f"transport error: {_sanitize_error(type(exc).__name__)}")
        except BaseException as exc:
            state["exc"] = exc
        finally:
            state["resp"] = None

    # timeout/run_deadline bound the caller's wait; background open/read cleanup is cooperative
    # (daemon thread + non-blocking/best-effort close; stdlib has no forced OS kill for a blocked open/read).
    worker = threading.Thread(target=_worker, daemon=True)
    worker.start()
    now_j = clock()
    join_rem = max(0.0, min(req_deadline - now_j, (run_deadline - now_j) if run_deadline is not None else float("inf")))
    worker.join(timeout=join_rem)
    if worker.is_alive():
        cancelled.set()
        resp_handle = state["resp"]
        if resp_handle is not None:
            threading.Thread(target=_close_best_effort, args=(resp_handle,), daemon=True).start()
        if run_deadline is not None and (run_deadline <= req_deadline or clock() >= run_deadline):
            raise RunBudgetError("run time budget exceeded (<2m)")
        raise RequestTimeoutError(f"request deadline exceeded ({timeout:g}s)")
    if state["exc"] is not None:
        raise state["exc"]
    _remaining()
    return state["payload"]


def _parse_utc_timestamp(text):
    m = _ISO_TS_RE.match(text.strip()) if isinstance(text, str) else None
    if not m:
        raise PayloadError("invalid UTC timestamp")
    d, t, frac, tz = m.groups()
    tz = "+00:00" if tz in ("Z", "z") else tz
    try:
        dt = datetime.datetime.fromisoformat(f"{d}T{t}.{frac[:6].ljust(6, '0')}{tz}" if frac else f"{d}T{t}{tz}")
        if dt.tzinfo is None or dt.utcoffset() is None:
            raise PayloadError("invalid UTC timestamp")
        return dt.astimezone(datetime.timezone.utc)
    except (ValueError, OverflowError, OSError) as exc:
        raise PayloadError("invalid UTC timestamp") from exc

def _opt_str(value, field):
    if value is None: return ""
    if not isinstance(value, str): raise PayloadError(f"invalid {field}: expected string")
    return value.strip()

def _nonneg_int(value, field):
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise PayloadError(f"invalid {field}: expected non-negative integer")
    return value


def parse_github(payload):
    if not isinstance(payload, dict) or not isinstance(payload.get("items"), list):
        raise PayloadError("expected GitHub object with 'items' list")
    items = []
    for repo in payload["items"]:
        if not isinstance(repo, dict) or not isinstance(repo.get("full_name"), str):
            raise PayloadError("expected repository object with string full_name")
        name = _clean_text(repo["full_name"])
        if not name:
            raise PayloadError("empty full_name")
        desc = _clean_text(_opt_str(repo.get("description"), "description"))
        title = f"{name} — {desc}" if desc else name
        ts = None
        for fld in ("pushed_at", "updated_at", "created_at"):
            raw_v = repo.get(fld)
            if raw_v is None:
                continue
            if not isinstance(raw_v, str) or not raw_v.strip():
                raise PayloadError(f"invalid {fld}: expected ISO-8601 timestamp")
            ts = _parse_utc_timestamp(raw_v)
            break
        if ts is None:
            raise PayloadError("missing repository timestamp")
        items.append({
            "full_name": name,
            "title": title,
            "link": _opt_str(repo.get("html_url"), "html_url"),
            "timestamp": ts,
            "date": "",
            "score": _nonneg_int(repo.get("stargazers_count"), "stargazers_count"),
            "comments": None,  # Unavailable in keyless GitHub repo search; never use open_issues_count.
        })
    return items


def filter_and_rank(items, cutoff_dt, now_dt, limit=DEFAULT_LIMIT, *, use_comments_tiebreak=False):
    """Filter strictly to cutoff_dt <= ts <= now_dt + skew and rank locally."""
    if isinstance(limit, bool) or not isinstance(limit, int) or limit < 1 or limit > MAX_LIMIT:
        raise ValueError(f"--limit must be between 1 and {MAX_LIMIT}")
    upper, kept = now_dt + CLOCK_SKEW_TOLERANCE, []
    for it in items:
        ts = it.get("timestamp")
        if not isinstance(ts, datetime.datetime) or ts.tzinfo is None or ts.utcoffset() is None:
            raise PayloadError("invalid UTC timestamp")
        try:
            ts_utc = ts.astimezone(datetime.timezone.utc)
        except (ValueError, OverflowError, OSError) as exc:
            raise PayloadError("invalid UTC timestamp") from exc
        if cutoff_dt <= ts_utc <= upper:
            kept.append({**it, "timestamp": ts_utc, "date": ts_utc.strftime("%Y-%m-%d")})

    def _key(it):
        c = it.get("comments")
        base = (-it.get("score", 0), -it["timestamp"].timestamp(), (it.get("title") or "").lower(), it.get("link") or "")
        return (base[0], -c, *base[1:]) if (use_comments_tiebreak and isinstance(c, int) and not isinstance(c, bool)) else base

    kept.sort(key=_key)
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


def build_source_urls(source, topic, cutoff_date):
    if source == "github":
        gh_q = urllib.parse.quote(f"{topic} pushed:>={cutoff_date.isoformat()}")
        return [
            f"https://api.github.com/search/repositories?q={gh_q}&sort=stars&order=desc&per_page=25"
        ]
    raise ValueError(f"unknown or disabled source: {source!r}")


PARSERS = {
    "github": parse_github,
}

SOURCE_LABELS = {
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
    opener=None,
    clock=time.monotonic,
    max_bytes=MAX_RESPONSE_BYTES,
):
    """Run keyless scan across chosen sources. Fails closed per source."""
    if not isinstance(topic, str) or not topic.strip():
        raise ValueError("topic must be non-empty")
    if isinstance(days, bool) or not isinstance(days, int) or days < 1 or days > MAX_DAYS:
        raise ValueError(f"--days must be between 1 and {MAX_DAYS}")
    if isinstance(limit, bool) or not isinstance(limit, int) or limit < 1 or limit > MAX_LIMIT:
        raise ValueError(f"--limit must be between 1 and {MAX_LIMIT}")
    if isinstance(max_run_secs, bool) or not isinstance(max_run_secs, (int, float)) or not math.isfinite(max_run_secs) or not (0 < max_run_secs <= MAX_RUN_SECS):
        raise ValueError(f"max_run_secs must be between 0 and {MAX_RUN_SECS:g}")
    chosen = []
    for src in sources:
        s = src.strip().lower() if isinstance(src, str) else ""
        if not s:
            continue
        if s not in PARSERS:
            raise ValueError(f"unknown or disabled source {s!r}; supported sources: {', '.join(PARSERS)}")
        if s not in chosen:
            chosen.append(s)
    if not chosen:
        raise ValueError("at least one source must be selected")

    if now_utc is not None and (not isinstance(now_utc, datetime.datetime) or now_utc.tzinfo is None or now_utc.utcoffset() is None):
        raise ValueError("now_utc must be timezone-aware")
    now = now_utc.astimezone(datetime.timezone.utc) if now_utc is not None else _utc_now()
    cutoff_dt = now - datetime.timedelta(days=days)
    cutoff_date = cutoff_dt.date()
    run_deadline = clock() + float(max_run_secs)
    _fail = (AllowlistError, RunBudgetError, RequestTimeoutError, ResponseSizeError, PayloadError, RuntimeError, ValueError, OverflowError, TypeError, KeyError, AttributeError, TimeoutError, socket.timeout, OSError, http.client.HTTPException)

    results = {}
    errors = {}
    for src in chosen:
        urls = build_source_urls(src, topic.strip(), cutoff_date)
        if len(urls) > MAX_REQUESTS_PER_SOURCE:
            urls = urls[:MAX_REQUESTS_PER_SOURCE]
        raw_items = []
        req_count = 0
        src_error = None
        for url in urls:
            rem_run = run_deadline - clock()
            if rem_run <= 0:
                src_error = "run time budget exceeded (<2m)"
                break
            if req_count >= MAX_REQUESTS_PER_SOURCE:
                break
            req_count += 1
            try:
                validate_url(url)
                eff_timeout = min(REQUEST_TIMEOUT_SECS, rem_run)
                payload = fetcher(url, eff_timeout) if fetcher is not None else default_fetch_json(url, eff_timeout, run_deadline=run_deadline, max_bytes=max_bytes, opener=opener, clock=clock)
                if clock() >= run_deadline: raise RunBudgetError("run time budget exceeded (<2m)")
                raw_items.extend(PARSERS[src](payload))
                if clock() >= run_deadline: raise RunBudgetError("run time budget exceeded (<2m)")
            except RateLimitError as exc:
                # Stop this source immediately on HTTP 429 with zero retries
                src_error = f"{_sanitize_error(exc)}; stopped without retry"
                break
            except _fail as exc:
                src_error = _sanitize_error(exc)
                break
        if src_error is not None:
            errors[src] = src_error
            results[src] = []
        else:
            try:
                results[src] = filter_and_rank(raw_items, cutoff_dt, now, limit=limit, use_comments_tiebreak=(src != "github"))
                if clock() >= run_deadline:
                    raise RunBudgetError("run time budget exceeded (<2m)")
            except _fail as exc:
                errors[src] = _sanitize_error(exc)
                results[src] = []

    all_items = [it for src in chosen for it in results.get(src, ())]
    themes = extract_top_themes(all_items)
    if clock() >= run_deadline:
        for src in chosen:
            errors.setdefault(src, "run time budget exceeded (<2m)")
            results[src] = []
        themes = []
    return {
        "topic": topic.strip(),
        "days": days,
        "sources": chosen,
        "results": results,
        "errors": errors,
        "themes": themes,
    }


def _esc(text, max_len=MAX_TITLE_LEN):
    s = _MD_ESC_RE.sub(r"\\\1", _cap(_clean_text(text), max_len))
    return _AUTOLINK_EMAIL_RE.sub("&#64;", _AUTOLINK_WWW_RE.sub(r"\1&#46;", s.replace("://", "&#58;//")))

def _valid_link(url, full_name=""):
    s = url.strip() if isinstance(url, str) else ""
    fn = full_name.strip() if isinstance(full_name, str) else ""
    if not s or not fn or len(s) > MAX_URL_LEN or not _GH_FULL_NAME_RE.match(fn) or any(seg in (".", "..") for seg in fn.split("/")):
        return "(invalid link)"
    if _CTRL_RE.search(s) or any(c in _FORBIDDEN_LINK_CHARS for c in s) or "?" in s or "#" in s or not s.startswith("https://"):
        return "(invalid link)"
    try:
        p = urllib.parse.urlsplit(s)
    except ValueError:
        return "(invalid link)"
    if p.scheme == "https" and p.netloc == "github.com" and p.query == "" and p.fragment == "" and p.path.lower() == f"/{fn.lower()}":
        return f"https://github.com/{fn}"
    return "(invalid link)"


def format_markdown(scan):
    lines = []
    for src in scan["sources"]:
        label = SOURCE_LABELS[src]
        if src in scan["errors"]:
            lines.append(f"## {label} (unavailable: {_sanitize_error(scan['errors'][src])})")
            lines.append("")
            continue
        rows = scan["results"][src]
        lines.append(f"## {label} ({len(rows)})")
        lines.append("| title | link | date | score | comments |")
        lines.append("| --- | --- | --- | --- | --- |")
        for it in rows:
            comments = "n/a" if it.get("comments") is None else str(it["comments"])
            lines.append(
                f"| {_esc(it['title'])} | {_valid_link(it.get('link'), it.get('full_name', ''))} | {_esc(it['date'], max_len=32)} "
                f"| {it['score']} | {comments} |"
            )
        lines.append("")

    if scan["themes"]:
        theme_str = ", ".join(f"{word} ({cnt})" for word, cnt in scan["themes"])
    else:
        theme_str = "none"
    lines.append(f"top themes: {theme_str}")
    return "\n".join(lines)


class _SanitizedArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        self.exit(2, f"error: {_sanitize_error(message)}\n")


def main(argv=None):
    ap = _SanitizedArgumentParser(
        description="Keyless community pulse scanner for GitHub public repositories."
    )
    ap.add_argument("topic", help="Topic query string.")
    ap.add_argument("--days", type=int, default=30, help="Lookback window in days (1-30, default 30).")
    ap.add_argument(
        "--sources",
        default="github",
        help="Comma-separated sources (supported: github; default: github).",
    )
    ap.add_argument("--limit", type=int, default=DEFAULT_LIMIT, help=f"Max rows per source table (1-{MAX_LIMIT}).")
    ap.add_argument("--out", default=None, help="Optional output file path (otherwise stdout only).")
    try:
        args = ap.parse_args(argv)
    except SystemExit as exc:
        return exc.code if isinstance(exc.code, int) else 2

    try:
        src_list = [s for s in args.sources.split(",") if s.strip()]
        scan = run_scan(args.topic, days=args.days, sources=src_list, limit=args.limit)
        rendered = format_markdown(scan) + "\n"
        if args.out:
            pathlib.Path(args.out).write_text(rendered, encoding="utf-8")
        else:
            print(rendered, end="")
        return 1 if len(scan["errors"]) == len(scan["sources"]) else 0
    except (ValueError, OSError) as exc:
        print(f"error: {_sanitize_error(exc)}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
