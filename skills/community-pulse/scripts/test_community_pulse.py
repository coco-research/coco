"""Hermetic stub-HTTP unit tests for community_pulse.py. Zero network calls."""

import datetime
import http.server
import pathlib
import sys
import tempfile
import threading
import unittest
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import community_pulse as cp  # noqa: E402


class CommunityPulseTests(unittest.TestCase):
    def setUp(self):
        self.now = datetime.datetime(2026, 12, 14, 12, 0, 0, tzinfo=datetime.timezone.utc)

    def _fixtures(self):
        recent_ts = int(datetime.datetime(2026, 12, 5, 10, 0, tzinfo=datetime.timezone.utc).timestamp())
        old_ts = int(datetime.datetime(2026, 9, 1, 10, 0, tzinfo=datetime.timezone.utc).timestamp())
        return {
            "www.reddit.com": {
                "data": {
                    "children": [
                        {
                            "data": {
                                "title": "Agent skills catalog ideas",
                                "permalink": "/r/LocalLLaMA/comments/abc123/agent_skills/",
                                "created_utc": recent_ts,
                                "score": 95,
                                "num_comments": 40,
                            }
                        },
                        {
                            "data": {
                                "title": "Old skills thread",
                                "permalink": "/r/LocalLLaMA/comments/old999/old/",
                                "created_utc": old_ts,
                                "score": 999,
                                "num_comments": 500,
                            }
                        },
                    ]
                }
            },
            "hn.algolia.com": {
                "hits": [
                    {
                        "title": "Show HN: Agent skills evaluation harness",
                        "url": "https://example.org/skills-eval",
                        "objectID": "42001",
                        "created_at": "2026-12-08T15:00:00Z",
                        "points": 412,
                        "num_comments": 188,
                    },
                    {
                        "title": "Ancient HN story",
                        "url": "https://example.org/old",
                        "objectID": "10001",
                        "created_at": "2026-08-01T15:00:00Z",
                        "points": 900,
                        "num_comments": 400,
                    },
                ]
            },
            "api.github.com": {
                "items": [
                    {
                        "full_name": "example/agent-skills-kit",
                        "description": "Reusable agent skills and eval sets",
                        "html_url": "https://github.com/example/agent-skills-kit",
                        "pushed_at": "2026-12-10T08:00:00Z",
                        "stargazers_count": 320,
                        "open_issues_count": 14,
                    },
                    {
                        "full_name": "example/stale-repo",
                        "description": "Stale project",
                        "html_url": "https://github.com/example/stale-repo",
                        "pushed_at": "2025-11-01T08:00:00Z",
                        "stargazers_count": 5000,
                        "open_issues_count": 200,
                    },
                ]
            },
        }

    def test_parsers_date_filter_local_ranking_and_markdown_output(self):
        fixtures = self._fixtures()
        seen_urls = []

        def stub_fetch(url, timeout):
            self.assertEqual(timeout, 15)
            seen_urls.append(url)
            for host, payload in fixtures.items():
                if f"https://{host}/" in url:
                    return payload
            raise AssertionError(f"unexpected url: {url}")

        scan = cp.run_scan("agent skills", days=30, fetcher=stub_fetch, now_utc=self.now)
        md = cp.format_markdown(scan)

        self.assertEqual(len(seen_urls), 3)
        self.assertEqual(len(scan["results"]["reddit"]), 1)
        self.assertEqual(len(scan["results"]["hn"]), 1)
        self.assertEqual(len(scan["results"]["github"]), 1)
        self.assertEqual(scan["errors"], {})
        # Old rows filtered out despite higher scores
        self.assertNotIn("Old skills thread", md)
        self.assertNotIn("Ancient HN story", md)
        self.assertNotIn("stale-repo", md)
        self.assertIn("| title | link | date | score | comments |", md)
        self.assertIn("## Hacker News (1)", md)
        self.assertIn("top themes:", md)
        self.assertIn("skills (3)", md)

    def test_allowlist_refuses_other_hosts_and_non_https(self):
        for bad in (
            "http://www.reddit.com/search.json",
            "https://evil.example/search.json",
            "https://reddit.com.evil.example/search.json",
            "https://user:pass@api.github.com/search/repositories",
        ):
            with self.assertRaises(cp.AllowlistError):
                cp.validate_url(bad)

    def test_redirect_refusal_on_local_stub_server(self):
        class RedirectHandler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                self.send_response(302)
                self.send_header("Location", "https://evil.example/steal")
                self.end_headers()

            def log_message(self, fmt, *args):
                return

        httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RedirectHandler)
        thread = threading.Thread(target=httpd.serve_forever, daemon=True)
        thread.start()
        try:
            opener = cp._build_opener()
            url = f"http://127.0.0.1:{httpd.server_address[1]}/probe"
            with self.assertRaises(cp.AllowlistError):
                opener.open(urllib.request.Request(url), timeout=5)
        finally:
            httpd.shutdown()
            httpd.server_close()
            thread.join(timeout=5)

    def test_429_stops_source_without_retry_and_other_sources_continue(self):
        fixtures = self._fixtures()
        calls = {"reddit": 0, "hn": 0, "github": 0}

        def stub_fetch(url, timeout):
            if "www.reddit.com" in url:
                calls["reddit"] += 1
                raise cp.RateLimitError("HTTP 429 rate limited")
            if "hn.algolia.com" in url:
                calls["hn"] += 1
                return fixtures["hn.algolia.com"]
            if "api.github.com" in url:
                calls["github"] += 1
                return fixtures["api.github.com"]
            raise AssertionError(url)

        scan = cp.run_scan("agent skills", days=30, fetcher=stub_fetch, now_utc=self.now)
        md = cp.format_markdown(scan)

        self.assertEqual(calls, {"reddit": 1, "hn": 1, "github": 1})
        self.assertIn("reddit", scan["errors"])
        self.assertIn("429", scan["errors"]["reddit"])
        self.assertIn("## Reddit (unavailable:", md)
        self.assertEqual(len(scan["results"]["hn"]), 1)
        self.assertEqual(len(scan["results"]["github"]), 1)

    def test_days_validation_and_explicit_out_write_only(self):
        with self.assertRaises(ValueError):
            cp.run_scan("agent skills", days=31)
        with self.assertRaises(ValueError):
            cp.run_scan("agent skills", days=0)
        with tempfile.TemporaryDirectory() as td:
            out_file = pathlib.Path(td) / "pulse.md"
            md = cp.format_markdown(
                cp.run_scan("agent skills", days=7, sources=("hn",), fetcher=lambda u, t: self._fixtures()["hn.algolia.com"], now_utc=self.now)
            )
            out_file.write_text(md + "\n", encoding="utf-8")
            self.assertIn("## Hacker News (1)", out_file.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
