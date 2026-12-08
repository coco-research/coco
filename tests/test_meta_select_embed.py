"""embed() stays on loopback: proxy env vars are ignored and a 302 is refused."""

import json
import math
import os
import socket
import sys
import threading
import unittest
import urllib.error
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "systems", "superintelligence", "scripts"))

import meta_select  # noqa: E402

_PROXY_KEYS = (
    "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY",
    "http_proxy", "https_proxy", "all_proxy",
    "NO_PROXY", "no_proxy",
)


def _start(handler):
    httpd = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    return httpd, thread


def _stop(httpd, thread):
    httpd.shutdown()
    httpd.server_close()
    thread.join(timeout=5)


def _reserve():
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.bind(("127.0.0.1", 0))
    return sock


class _Quiet(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        return

    def _read(self):
        n = int(self.headers.get("Content-Length", "0") or "0")
        if n:
            return self.rfile.read(n)
        return b""


def _embed_handler():
    class Handler(_Quiet):
        def do_POST(self):
            req = json.loads(self._read().decode() or "{}")
            data = [{"embedding": [float(i), 0.5]} for i, _ in enumerate(req.get("input") or [""])]
            body = json.dumps({"data": data}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    return Handler


def _redirect_handler(location):
    class Handler(_Quiet):
        def do_POST(self):
            self._read()
            self.send_response(302)
            self.send_header("Location", location)
            self.send_header("Content-Length", "0")
            self.end_headers()

    return Handler


def _sink_handler(hits):
    class Handler(_Quiet):
        def do_GET(self):
            hits.append(("GET", self.path))
            body = b'{"data":[{"embedding":[9]}]}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            self._read()
            hits.append(("POST", self.path))
            body = b'{"data":[{"embedding":[9]}]}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    return Handler


class EmbedLocalOpenerTest(unittest.TestCase):
    def setUp(self):
        self._old = {k: os.environ.get(k) for k in _PROXY_KEYS}
        self._servers = []
        self._socks = []

    def tearDown(self):
        for key, value in self._old.items():
            if value is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = value
        for sock in self._socks:
            sock.close()
        for httpd, thread in self._servers:
            _stop(httpd, thread)

    def _serve(self, handler):
        httpd, thread = _start(handler)
        self._servers.append((httpd, thread))
        return httpd

    def _dead_proxy(self):
        sock = _reserve()
        self._socks.append(sock)
        dead = f"http://127.0.0.1:{sock.getsockname()[1]}"
        for key in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"):
            os.environ[key] = dead
        os.environ["NO_PROXY"] = ""
        os.environ["no_proxy"] = ""

    def test_embed_ignores_proxy_env(self):
        httpd = self._serve(_embed_handler())
        self._dead_proxy()
        url = f"http://127.0.0.1:{httpd.server_address[1]}/v1/embeddings"
        with mock.patch.object(meta_select, "EMBED_URL", url):
            vecs = meta_select.embed(["ping", "pong"])
        self.assertEqual(vecs, [[0.0, 0.5], [1.0, 0.5]])

    def test_embed_refuses_redirect(self):
        hits = []
        sink = self._serve(_sink_handler(hits))
        location = f"http://127.0.0.1:{sink.server_address[1]}/v1/embeddings"
        httpd = self._serve(_redirect_handler(location))
        url = f"http://127.0.0.1:{httpd.server_address[1]}/v1/embeddings"
        with mock.patch.object(meta_select, "EMBED_URL", url):
            with self.assertRaises(urllib.error.HTTPError) as caught:
                meta_select.embed(["ping"])
        self.assertEqual(caught.exception.code, 302)
        self.assertEqual(hits, [])

    def test_select_embed_batches_per_team_cells_into_one_request(self):
        """Regression guard: selecting multiple teams with cells must send one batched
        embeddings request for all cells rather than one sequential request per team."""
        requests = []

        class CountingEmbedHandler(_Quiet):
            def do_POST(self):
                req = json.loads(self._read().decode() or "{}")
                inputs = req.get("input") or []
                requests.append(list(inputs))
                data = []
                for text in inputs:
                    if text == "multi-team prompt":
                        vec = [1.0, 0.0]
                    elif text.startswith("prof:"):
                        vec = [0.8, 0.6]
                    elif text.endswith(":high"):
                        vec = [0.95, 0.3122499]
                    elif text.endswith(":mid"):
                        vec = [0.7, 0.7141428]
                    else:
                        vec = [0.4, 0.9165151]
                    data.append({"embedding": vec})
                body = json.dumps({"data": data}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

        httpd = self._serve(CountingEmbedHandler)
        url = f"http://127.0.0.1:{httpd.server_address[1]}/v1/embeddings"
        profs = [
            (
                f"t{i}",
                f"t{i}-id",
                f"T{i}",
                f"prof:t{i}",
                {f"c{i}_low": f"cell:{i}:low", f"c{i}_high": f"cell:{i}:high", f"c{i}_mid": f"cell:{i}:mid"},
            )
            for i in range(4)
        ]
        with mock.patch.object(meta_select, "EMBED_URL", url):
            res = meta_select.select_embed("multi-team prompt", profs)

        # Exactly 2 HTTP calls: 1 for [prompt + team profiles], 1 batched for all 12 cells.
        # Sequential per-team calls would issue 1 + 4 = 5 requests and fail here.
        self.assertEqual(len(requests), 2)
        self.assertEqual(len(requests[0]), 5)
        self.assertEqual(len(requests[1]), 12)
        self.assertNotIn("multi-team prompt", requests[1])
        self.assertEqual(len(res["teams"]), 4)
        for i, team in enumerate(res["teams"]):
            self.assertEqual([c["cell"] for c in team["cells"]], [f"c{i}_high", f"c{i}_mid", f"c{i}_low"])


class SelectEmbedNearFallbackTest(unittest.TestCase):
    def _run_with_scores(self, team_scores, prompt="mixed question"):
        profs = [(k, f"{k}-id", k[:4].title(), f"prof:{k}", {}) for k in team_scores]

        def fake_embed(texts):
            out = []
            for t in texts:
                if t == prompt:
                    out.append([1.0, 0.0])
                elif t.startswith("prof:"):
                    s = team_scores[t[5:]]
                    out.append([s, math.sqrt(max(0.0, 1.0 - s * s))])
                else:
                    out.append([1.0, 0.0])
            return out

        with mock.patch.object(meta_select, "embed", side_effect=fake_embed):
            return meta_select.select_embed(prompt, profs)

    def test_near_floor_keeps_runners_up_within_near_capped_at_max_teams(self):
        # Top is 0.52 (< FLOOR 0.55); 5 teams are within NEAR=0.05 (0.52..0.471), 1 outside (0.46)
        res = self._run_with_scores({
            "t1": 0.520,
            "t2": 0.505,
            "t3": 0.490,
            "t4": 0.475,
            "t5": 0.471,
            "t6": 0.460,
        })
        self.assertEqual([t["team_key"] for t in res["teams"]], ["t1", "t2", "t3", "t4"])
        self.assertFalse(res["delegate"])

    def test_near_floor_drops_runner_up_outside_near(self):
        # Top is 0.52 (< FLOOR), second is 0.465 (gap 0.055 > NEAR 0.05) -> only 1 team
        res = self._run_with_scores({
            "t1": 0.520,
            "t2": 0.465,
            "t3": 0.400,
        })
        self.assertEqual([t["team_key"] for t in res["teams"]], ["t1"])
        self.assertFalse(res["delegate"])

    def test_near_floor_keeps_ties_at_top(self):
        res = self._run_with_scores({
            "t1": 0.500,
            "t2": 0.500,
            "t3": 0.410,
        })
        self.assertEqual([t["team_key"] for t in res["teams"]], ["t1", "t2"])
        self.assertFalse(res["delegate"])

    def test_floor_and_delegate_margin_unchanged_when_above_floor(self):
        # When >= 1 team clears FLOOR, runners-up below FLOOR are NOT kept even if within NEAR
        res = self._run_with_scores({
            "t1": 0.560,
            "t2": 0.540,
            "t3": 0.530,
        })
        self.assertEqual([t["team_key"] for t in res["teams"]], ["t1"])
        self.assertFalse(res["delegate"])

        # Clear lead >= DELEGATE_MARGIN (0.12) triggers delegate=True
        res_del = self._run_with_scores({
            "t1": 0.700,
            "t2": 0.570,
        })
        self.assertEqual([t["team_key"] for t in res_del["teams"]], ["t1", "t2"])
        self.assertTrue(res_del["delegate"])
        self.assertEqual(res_del["delegate_team"], "t1-id")


if __name__ == "__main__":
    unittest.main()
