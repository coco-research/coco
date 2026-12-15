"""Hermetic in-memory unit tests for community_pulse.py. Zero sockets, zero network."""

import contextlib, email.message, io, json, socket, threading, time
import datetime
import pathlib
import sys
import tempfile
import unittest
from unittest import mock
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import community_pulse as cp  # noqa: E402


class _Clock:
    def __init__(self, t=1000.0): self.t = float(t)
    def __call__(self): return self.t
    def step(self, dt): self.t += float(dt)


class _NoHTTP(urllib.request.HTTPHandler):
    def http_open(self, req): raise AssertionError(f"plain HTTP forbidden: {req.full_url}")


class _Resp:
    def __init__(self, status, chunks, headers=None, url="https://api.github.com/", on_read=None, on_close=None):
        self.status = self.code = status
        self.reason = self.msg = "OK" if 200 <= status < 300 else f"HTTP {status}"
        self._url, self._chunks, self._i, self._on_read, self._on_close = url, list(chunks), 0, on_read, on_close
        self.timeouts, self.read_sizes, self.headers = [], [], email.message.Message()
        for k, v in (headers or {}).items(): self.headers[k] = str(v)

    def info(self): return self.headers
    def geturl(self): return self._url
    def getcode(self): return self.status
    def settimeout(self, s): self.timeouts.append(s)
    def close(self):
        if self._on_close: self._on_close()
    def readline(self): return self.read()
    def __enter__(self): return self
    def __exit__(self, *a): return False

    def read(self, amt=None):
        self.read_sizes.append(amt)
        if self._on_read: self._on_read(self._i, amt)
        if self._i >= len(self._chunks): return b""
        c = self._chunks[self._i]
        if isinstance(c, BaseException): self._i += 1; raise c
        if amt and len(c) > amt:
            part, self._chunks[self._i] = c[:amt], c[amt:]
            return part
        self._i += 1
        return c


class _StubHTTPS(urllib.request.HTTPSHandler):
    def __init__(self, fn):
        super().__init__()
        self._fn, self.reqs = fn, []

    def https_open(self, req):
        self.reqs.append({"url": req.full_url, "headers": dict(req.header_items())})
        return self._fn(req)


def _opener(fn):
    h = _StubHTTPS(fn)
    return urllib.request.build_opener(urllib.request.ProxyHandler({}), cp._RefuseRedirects(), _NoHTTP(), h), h

def _jresp(payload, status=200, headers=None, on_read=None):
    return _Resp(status, [json.dumps(payload).encode("utf-8")], headers=headers, on_read=on_read)

def _repo(name, stars, pushed_at, desc="Repo", issues=0, url=None):
    return {"full_name": name, "description": desc, "stargazers_count": stars, "pushed_at": pushed_at,
            "open_issues_count": issues, "html_url": f"https://github.com/{name}" if url is None else url}


class CommunityPulseTests(unittest.TestCase):
    def setUp(self):
        self.now = datetime.datetime(2026, 12, 14, 12, 0, 0, tzinfo=datetime.timezone.utc)
        def _forbid(q): raise AssertionError(f"unexpected network call: {q.full_url}")
        self._forbid_op = _opener(_forbid)[0]

    def _payload(self):
        return {"items": [
            _repo("example/skills-alpha", 320, "2026-12-10T08:00:00Z", "Reusable agent skills kit", issues=999),
            _repo("example/skills-beta", 320, "2026-12-10T16:30:00Z", "Agent skills eval benchmarks", issues=1),
            _repo("example/skills-top", 500, "2026-12-01T10:00:00Z", "Top skills runtime", issues=0),
            _repo("example/stale-repo", 9000, "2026-11-14T11:59:59Z", "Stale project", issues=50),
            _repo("example/future-repo", 9500, "2027-01-01T00:00:00Z", "Future project", issues=50),
        ]}

    def _run_main(self, argv, opener=None):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.ExitStack() as s:
            s.enter_context(mock.patch.object(cp, "_build_opener", return_value=self._forbid_op if opener is None else opener))
            s.enter_context(mock.patch.object(cp, "_utc_now", return_value=self.now))
            s.enter_context(contextlib.redirect_stdout(out))
            s.enter_context(contextlib.redirect_stderr(err))
            rc = cp.main(argv)
        return rc, out.getvalue(), err.getvalue()

    def test_allowlist_redirects_headers_and_disabled_sources(self):
        self.assertEqual((cp.ALLOWED_HOSTS, cp.ALL_SOURCES), (frozenset({"api.github.com"}), ("github",)))
        self.assertTrue(cp.validate_url("https://api.github.com/search/repositories?q=test"))
        for bad in (
            "http://api.github.com/x", "https://www.reddit.com/search.json", "https://hn.algolia.com/api/v1/search",
            "https://evil.example/x", "https://api.github.com.evil.example/x", "https://u:p@api.github.com/x",
            "https://api.github.com:8443/x", "https://api.github.com/x\r\nY: 1", "",
        ):
            with self.assertRaises(cp.AllowlistError): cp.validate_url(bad)
        for src in ("reddit", "hn", "lobsters"):
            with self.assertRaises(ValueError): cp.run_scan("agent skills", sources=(src,), opener=self._forbid_op)
        for code in (301, 302, 303, 307, 308):
            op, h = _opener(lambda req, c=code: _Resp(c, [b""], {"Location": "https://evil.example/"}))
            with self.assertRaises(cp.AllowlistError) as ctx:
                cp.default_fetch_json("https://api.github.com/search/repositories?q=t", opener=op)
            self.assertIn(str(code), str(ctx.exception))
            self.assertEqual(len(h.reqs), 1)
        op, h = _opener(lambda req: _jresp({"items": []}))
        cp.default_fetch_json("https://api.github.com/search/repositories?q=t", opener=op)
        hdrs = {k.lower(): v for k, v in h.reqs[0]["headers"].items()}
        self.assertEqual((hdrs.get("user-agent"), hdrs.get("accept")), (cp.USER_AGENT, "application/json"))
        self.assertFalse({"authorization", "cookie"} & set(hdrs))
        with mock.patch.dict("os.environ", {"HTTPS_PROXY": "http://127.0.0.1:9", "HTTP_PROXY": "http://127.0.0.1:9"}):
            self.assertEqual([x for x in cp._build_opener().handlers if isinstance(x, urllib.request.ProxyHandler)], [])

    def test_ranking_comments_na_utc_bounds_and_limits(self):
        op, h = _opener(lambda req: _jresp(self._payload()))
        scan = cp.run_scan("agent skills", days=30, opener=op, now_utc=self.now)
        md = cp.format_markdown(scan)
        self.assertEqual((len(h.reqs), scan["errors"]), (1, {}))
        # 500 stars first; 320-star tie broken by newer UTC timestamp (beta 16:30Z > alpha 08:00Z), NOT open_issues_count
        self.assertEqual([r["title"].split(" — ")[0] for r in scan["results"]["github"]],
                         ["example/skills-top", "example/skills-beta", "example/skills-alpha"])
        self.assertTrue(all(r["comments"] is None for r in scan["results"]["github"]))
        self.assertTrue("stale-repo" not in md and "future-repo" not in md and "| 999 |" not in md)
        self.assertTrue("| 320 | n/a |" in md and "skills (3)" in md)

        ts_pl = {"items": [
            _repo("org/lower-ok", 10, "2026-12-07T12:00:00Z"), _repo("org/too-old", 99, "2026-12-07T11:59:59Z"),
            _repo("org/offset-ok", 20, "2026-12-10T01:30:00+05:30"), _repo("org/skew-ok", 15, "2026-12-14T12:04:00Z"),
            _repo("org/too-future", 99, "2026-12-14T12:06:00Z"),
        ]}
        self.assertTrue(all(it["date"] == "" for it in cp.parse_github(ts_pl)))
        rows = cp.run_scan("t", days=7, opener=_opener(lambda r: _jresp(ts_pl))[0], now_utc=self.now)["results"]["github"]
        self.assertEqual({r["title"].split(" — ")[0]: r["date"] for r in rows},
                         {"org/lower-ok": "2026-12-07", "org/offset-ok": "2026-12-09", "org/skew-ok": "2026-12-14"})
        # Valid out-of-window-only payload succeeds cleanly as empty (exit 0)
        rc0, out0, _ = self._run_main(["t"], _opener(lambda r: _jresp({"items": [_repo("org/old", 5, "2025-01-01T00:00:00Z")]}))[0])
        self.assertTrue(rc0 == 0 and "## GitHub (0)" in out0)

        self.assertEqual(len(cp.run_scan("agent skills", limit=2, opener=_opener(lambda r: _jresp(self._payload()))[0], now_utc=self.now)["results"]["github"]), 2)
        for bad_lim in (0, -1, True, False, 101):
            with self.assertRaises(ValueError): cp.run_scan("t", limit=bad_lim, opener=self._forbid_op)
        for bad_days in (0, -1, 31, True):
            with self.assertRaises(ValueError): cp.run_scan("t", days=bad_days, opener=self._forbid_op)
        op_cap, h_cap = _opener(lambda r: _jresp({"items": []}))
        with mock.patch.object(cp, "build_source_urls", return_value=[f"https://api.github.com/search/repositories?q={i}" for i in range(7)]):
            cp.run_scan("t", opener=op_cap, now_utc=self.now)
        self.assertEqual(len(h_cap.reqs), cp.MAX_REQUESTS_PER_SOURCE)

    def test_429_and_malformed_payloads_fail_closed(self):
        op429, h429 = _opener(lambda r: _Resp(429, [b"{}"]))
        scan = cp.run_scan("agent skills", opener=op429, now_utc=self.now)
        self.assertEqual(len(h429.reqs), 1)
        self.assertTrue("429" in scan["errors"]["github"] and "stopped without retry" in scan["errors"]["github"])
        self.assertIn("top themes: none", cp.format_markdown(scan))
        ts = "2026-12-10T00:00:00Z"
        for bad in (
            [], None, {}, {"items": "bad"}, {"items": ["bad"]},
            {"items": [_repo("   ", 1, ts)]}, {"items": [_repo("a/b", 1, None)]},
            {"items": [_repo("a/b", 1, "not-a-date")]}, {"items": [_repo("a/b", 1, "2026-12-10")]},
            {"items": [_repo("a/b", 1, "2026-12-10T12:00:00")]},
            {"items": [_repo("a/b", 1, "0001-01-01T00:00:00+05:00")]}, {"items": [_repo("a/b", 1, "9999-12-31T23:59:59-05:00")]},
            {"items": [_repo("a/b", True, ts)]}, {"items": [_repo("a/b", -1, ts)]},
            {"items": [_repo("a/b", "10", ts)]}, {"items": [_repo("a/b", 1.5, ts)]},
            {"items": [{"full_name": 123, "stargazers_count": 1, "pushed_at": ts}]},
            {"items": [{"full_name": "a/b", "description": ["x"], "stargazers_count": 1, "pushed_at": ts}]},
            {"items": [{"full_name": "a/b", "stargazers_count": 1, "pushed_at": 1700000000}]},
        ):
            res = cp.run_scan("t", opener=_opener(lambda r, b=bad: _jresp(b))[0], now_utc=self.now)
            self.assertTrue("github" in res["errors"] and res["results"]["github"] == [])
        # Malformed-only payload exits 1 (never empty exit 0); premature EOF against Content-Length fails cleanly
        self.assertEqual(self._run_main(["t"], _opener(lambda r: _jresp({"items": [_repo("   ", 1, ts)]}))[0])[0], 1)
        self.assertEqual(self._run_main(["t"], _opener(lambda r: _jresp({"items": [_repo("a/b", 1, "0001-01-01T00:00:00+05:00")]}))[0])[0], 1)
        rc_eof, out_eof, _ = self._run_main(["t"], _opener(lambda r: _Resp(200, [b'{"items":[]}'], {"Content-Length": "50"}))[0])
        self.assertTrue(rc_eof == 1 and "truncated response" in out_eof)
        self.assertEqual(cp.default_fetch_json("https://api.github.com/search/repositories?q=t", opener=_opener(lambda r: _Resp(200, [b'{"items":[]}'], {"Content-Length": "50", "Transfer-Encoding": "chunked"}))[0]), {"items": []})
        for bad_f in (float("nan"), float("inf")):
            with self.assertRaises(cp.PayloadError): cp.parse_github({"items": [_repo("a/b", bad_f, ts)]})
        for raw in (b'{"items":[{"full_name":"a/b","stargazers_count":NaN}]}', b'{"items":[', b"\xff\xfe"):
            self.assertIn("github", cp.run_scan("t", opener=_opener(lambda r, b=raw: _Resp(200, [b]))[0], now_utc=self.now)["errors"])

    def test_deadlines_run_ceiling_and_byte_cap(self):
        url = "https://api.github.com/search/repositories?q=s"
        c1, r1 = _Clock(100.0), []
        with self.assertRaises(cp.RequestTimeoutError):
            cp.default_fetch_json(url, 15.0, run_deadline=c1() + 115.0, clock=c1, opener=_opener(
                lambda q: (r1.append(_Resp(200, [b'{"items":', b" []", b"}"], on_read=lambda i, a: c1.step(6.0))), r1[-1])[1])[0])
        c2, r2 = _Clock(500.0), []
        with self.assertRaises(cp.RunBudgetError):
            cp.default_fetch_json(url, 15.0, run_deadline=c2() + 5.0, clock=c2, opener=_opener(
                lambda q: (r2.append(_Resp(200, [b'{"items":', b" []}"], on_read=lambda i, a: c2.step(3.0))), r2[-1])[1])[0])
        self.assertEqual((r1[0].timeouts, r2[0].timeouts), ([15.0, 9.0, 3.0], [5.0, 2.0]))
        op3, h3 = _opener(lambda q: _jresp({"items": []}))
        with self.assertRaises(cp.RunBudgetError):
            cp.default_fetch_json(url, 15.0, run_deadline=10.0, opener=op3, clock=_Clock(10.0))
        self.assertEqual(h3.reqs, [])
        c4, real_loads = _Clock(100.0), cp.json.loads
        with mock.patch.object(cp.json, "loads", side_effect=lambda *a, **kw: (c4.step(20.0), real_loads(*a, **kw))[1]):
            with self.assertRaises(cp.RequestTimeoutError):
                cp.default_fetch_json(url, 15.0, run_deadline=c4() + 115.0, opener=op3, clock=c4)
        self.assertIn("timed out", cp.run_scan("t", opener=_opener(lambda q: _Resp(200, [socket.timeout("timed out")]))[0], now_utc=self.now)["errors"]["github"])
        r_cl, r_st = _Resp(200, [b"{}"], {"Content-Length": "9999999"}), _Resp(200, [b"x" * 600, b"y" * 600, b"z" * 600])
        with self.assertRaises(cp.ResponseSizeError): cp.default_fetch_json(url, max_bytes=1024, opener=_opener(lambda q: r_cl)[0])
        with self.assertRaises(cp.ResponseSizeError): cp.default_fetch_json(url, max_bytes=1024, chunk_size=512, opener=_opener(lambda q: r_st)[0])
        self.assertTrue(r_cl.read_sizes == [] and all(sz is not None and sz <= 512 for sz in r_st.read_sizes))
        # Real elapsed-time daemon-thread cancellation: blocked open, blocked mid-body read, and stalled close
        ev, read_ev, entered_read, close_ev, close_hit = (
            threading.Event(), threading.Event(), threading.Event(), threading.Event(), threading.Event()
        )
        spawned, decoded, real_thread = [], [], cp.threading.Thread
        def _track_thread(*a, **kw):
            t = real_thread(*a, **kw)
            spawned.append(t)
            return t
        with mock.patch.object(cp.json, "loads", side_effect=lambda *a, **kw: decoded.append(1)):
            try:
                with mock.patch.object(cp.threading, "Thread", side_effect=_track_thread):
                    op_hang, _ = _opener(lambda q: (ev.wait(5.0), _jresp({"items": []}))[1])
                    t0 = time.monotonic()
                    with self.assertRaises(cp.RequestTimeoutError):
                        cp.default_fetch_json(url, timeout=0.15, run_deadline=t0 + 5.0, opener=op_hang)
                    self.assertLess(time.monotonic() - t0, 0.4)
                    t1 = time.monotonic()
                    with self.assertRaises(cp.RunBudgetError):
                        cp.default_fetch_json(url, timeout=5.0, run_deadline=t1 + 0.12, opener=op_hang)
                    self.assertLess(time.monotonic() - t1, 0.4)
                    # Blocked mid-body read + independently stalled resp.close()
                    op_mid, _ = _opener(lambda q: _Resp(
                        200, [b'{"items":', b" []}"],
                        on_read=lambda i, a: (entered_read.set(), read_ev.wait(5.0)) if i == 1 else None,
                        on_close=lambda: (close_hit.set(), close_ev.wait(5.0)),
                    ))
                    t2 = time.monotonic()
                    with self.assertRaises(cp.RequestTimeoutError):
                        cp.default_fetch_json(url, timeout=0.15, run_deadline=t2 + 5.0, opener=op_mid)
                    self.assertTrue(entered_read.is_set())
                    self.assertLess(time.monotonic() - t2, 0.4)
                    self.assertTrue(close_hit.wait(0.5))
            finally:
                ev.set(); read_ev.set(); close_ev.set()
                for t in spawned: t.join(timeout=1.0)
        self.assertTrue(all(not t.is_alive() for t in spawned) and decoded == [])
        # Post-ranking/theme run_deadline enforcement fails closed
        c5, real_themes = _Clock(100.0), cp.extract_top_themes
        with mock.patch.object(cp, "extract_top_themes", side_effect=lambda items: (c5.step(120.0), real_themes(items))[1]):
            scan_late = cp.run_scan("t", opener=_opener(lambda q: _jresp(self._payload()))[0], now_utc=self.now, clock=c5)
        self.assertTrue("github" in scan_late["errors"] and scan_late["results"]["github"] == [] and scan_late["themes"] == [])

    def test_inert_markdown_links_and_error_sanitization(self):
        pl = {"items": [
            _repo("evil/r|p", 42, "2026-12-10T10:00:00Z", "See https://bare.io www.bare.io a@b.io [x](https://e.io) *em* _it_ ~~del~~ `c` <b>\nL2\x00\x1b \\s", url="javascript:alert(1)"),
            _repo("evil/long", 10, "2026-12-10T09:00:00Z", "D " + ("A" * 260), url="https://github.com/other/repo"),
            _repo("good/ok", 5, "2026-12-10T08:00:00Z", "Normal", url="https://github.com/GOOD/OK"),
        ]}
        tlines = [ln for ln in cp.format_markdown(cp.run_scan("sec", opener=_opener(lambda q: _jresp(pl))[0], now_utc=self.now)).splitlines() if ln.startswith("| ")]
        self.assertEqual(len(tlines), 5)
        for tok in (r"evil/r\|p", "https&#58;//bare.io", "www&#46;bare.io", "a&#64;b.io", r"\[x\]\(https&#58;//e.io\)", r"\*em\*", r"\_it\_", r"\~\~del\~\~", r"\`c\`", r"\<b\>", r"\\s", "| (invalid link) |"):
            self.assertIn(tok, tlines[2])
        self.assertTrue("https://" not in tlines[2] and "www." not in tlines[2] and "\x00" not in tlines[2] and "\x1b" not in tlines[2])
        self.assertTrue("..." in tlines[3] and "| (invalid link) |" in tlines[3] and "| https://github.com/good/ok |" in tlines[4])
        for bad_u in ("https://[x", "https://github.com:443/good/ok", "https://GITHUB.COM/good/ok", "HTTPS://github.com/good/ok", "https://github.com/good/ok?", "https://example.org/good/ok", "http://github.com/good/ok", "https://github.com/good/ok?q=1", "https://github.com/good/ok#f", "https://github.com/other/ok"):
            self.assertEqual(cp._valid_link(bad_u, "good/ok"), "(invalid link)")
        err = cp._sanitize_error("bad\n<script>x</script>\r\n" + ("X" * 300))
        self.assertTrue("\n" not in err and "<" not in err and len(err) <= cp.MAX_ERROR_LEN)
        with mock.patch.object(cp.pathlib.Path, "write_text", side_effect=OSError("bad\npath\x1b[31m")):
            rc, _, serr = self._run_main(["t", "--out", "x.md"], _opener(lambda q: _jresp({"items": []}))[0])
        self.assertTrue(rc == 2 and "\n" not in serr.strip() and "\x1b" not in serr)
        # Argparse errors emit single-line sanitized stderr, empty stdout, exit 2
        for bad_cli in (["t", "--bad\nflag\x1b[31m"], ["t", "--days", "nope"]):
            rc, out, serr = self._run_main(bad_cli)
            self.assertTrue(rc == 2 and out == "" and serr.startswith("error: ") and "\n" not in serr.strip() and "\x1b" not in serr)

    def test_main_end_to_end_exit_codes_stdout_and_out_file(self):
        rc, out, err = self._run_main(["agent skills", "--days", "30", "--limit", "2", "--sources", "github"], _opener(lambda q: _jresp(self._payload()))[0])
        self.assertEqual((rc, err), (0, ""))
        self.assertTrue("## GitHub (2)" in out and "| 500 | n/a |" in out and "skills-alpha" not in out)
        with tempfile.TemporaryDirectory() as td:
            p, fp = pathlib.Path(td) / "pulse.md", pathlib.Path(td) / "fail.md"
            self.assertEqual(self._run_main(["agent skills", "--out", str(p)], _opener(lambda q: _jresp(self._payload()))[0])[:2], (0, ""))
            self.assertIn("## GitHub (3)", p.read_text(encoding="utf-8"))
            self.assertEqual(self._run_main(["agent skills", "--out", str(fp)], _opener(lambda q: _Resp(429, [b"{}"]))[0])[0], 1)
            self.assertIn("unavailable: HTTP 429 rate limited; stopped without retry", fp.read_text(encoding="utf-8"))
            rc, _, err = self._run_main(["agent skills", "--out", str(pathlib.Path(td) / "missing" / "x.md")], _opener(lambda q: _jresp({"items": []}))[0])
            self.assertTrue(rc == 2 and "error:" in err)
        rc, out, _ = self._run_main(["agent skills"], _opener(lambda q: _Resp(429, [b"{}"]))[0])
        self.assertTrue(rc == 1 and "top themes: none" in out)
        op_p, _ = _opener(lambda q: _Resp(429, [b"{}"]) if "sec" in q.full_url else _jresp(self._payload()))
        with contextlib.ExitStack() as s:
            s.enter_context(mock.patch.dict(cp.PARSERS, {"github_b": cp.parse_github}))
            s.enter_context(mock.patch.dict(cp.SOURCE_LABELS, {"github_b": "GitHub Secondary"}))
            s.enter_context(mock.patch.object(cp, "build_source_urls", side_effect=lambda src, t, d: [f"https://api.github.com/search/repositories?q={'sec' if src == 'github_b' else 'pri'}"]))
            rc, out, _ = self._run_main(["agent skills", "--sources", "github_b,github"], op_p)
        self.assertTrue(rc == 0 and "## GitHub Secondary (unavailable:" in out and "## GitHub (3)" in out)
        for bad in (["t", "--limit", "0"], ["t", "--limit", "-3"], ["t", "--days", "0"], ["t", "--days", "31"], ["t", "--sources", "reddit"], ["t", "--sources", "hn"], ["   "]):
            rc, out, err = self._run_main(bad)
            self.assertTrue(rc == 2 and out == "" and "error:" in err)


if __name__ == "__main__":
    unittest.main()
