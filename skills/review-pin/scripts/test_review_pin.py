"""Temp-repo unit tests for review_pin.py. Stdlib only, read-only on git."""

import contextlib
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import review_pin  # noqa: E402


def _run_git(repo, *args):
    subprocess.run(
        ["git", "-C", str(repo), *args],
        check=True,
        capture_output=True,
        text=True,
    )


def _init_repo(repo):
    _run_git(repo, "init", "-b", "main")
    _run_git(repo, "config", "user.name", "Test User")
    _run_git(repo, "config", "user.email", "test@example.com")
    (repo / "app.py").write_text("def greet():\n    return 'hello'\n", encoding="utf-8")
    (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
    _run_git(repo, "add", "app.py", "README.md")
    _run_git(repo, "commit", "-m", "initial")


class ReviewPinTests(unittest.TestCase):
    def test_match_drift_and_same_patch_new_base(self):
        with tempfile.TemporaryDirectory() as td:
            repo = pathlib.Path(td) / "repo"
            repo.mkdir()
            _init_repo(repo)

            # Create feature branch with a reviewed change
            _run_git(repo, "switch", "-c", "feature")
            (repo / "app.py").write_text(
                "def greet(name='world'):\n    return f'hello {name}'\n",
                encoding="utf-8",
            )
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: add name parameter")

            # Default pin prints JSON to stdout and does NOT write review-pin.json
            default_pin = repo / "review-pin.json"
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = review_pin.main(["pin", "--repo", str(repo), "--base", "main", "--head", "HEAD"])
            self.assertEqual(rc, 0)
            self.assertFalse(default_pin.exists())
            parsed = json.loads(buf.getvalue())
            self.assertEqual(parsed["file_count"], 1)
            self.assertEqual(parsed["files"], ["app.py"])
            self.assertEqual(parsed["additions"], 2)
            self.assertEqual(parsed["deletions"], 2)

            # Explicit --write saves pin file
            pin_file = pathlib.Path(td) / "review-pin.json"
            buf_w = io.StringIO()
            with contextlib.redirect_stdout(buf_w):
                rc_w = review_pin.main([
                    "pin", "--repo", str(repo), "--base", "main", "--head", "HEAD",
                    "--write", str(pin_file),
                ])
            self.assertEqual(rc_w, 0)
            self.assertTrue(pin_file.is_file())

            # 1. No change -> MATCH
            buf_m = io.StringIO()
            with contextlib.redirect_stdout(buf_m):
                rc_m = review_pin.main(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
            self.assertEqual(rc_m, 0, buf_m.getvalue())
            self.assertIn("MATCH:", buf_m.getvalue())

            # 2. Add a line -> DRIFT naming app.py
            feature_commit = subprocess.check_output(
                ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True
            ).strip()
            (repo / "app.py").write_text(
                "def greet(name='world'):\n    return f'hello {name}!'\n\n# extra\n",
                encoding="utf-8",
            )
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "chore: extra line")

            buf_d = io.StringIO()
            with contextlib.redirect_stdout(buf_d):
                rc_d = review_pin.main(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
            self.assertEqual(rc_d, 1, buf_d.getvalue())
            self.assertIn("DRIFT:", buf_d.getvalue())
            self.assertIn("app.py", buf_d.getvalue())

            # 3. Move the exact same patch onto a new base -> SAME-PATCH-NEW-BASE
            _run_git(repo, "switch", "main")
            (repo / "README.md").write_text("# Demo\n\nUpdated docs.\n", encoding="utf-8")
            _run_git(repo, "add", "README.md")
            _run_git(repo, "commit", "-m", "docs: update readme on main")
            _run_git(repo, "switch", "-c", "feature-rebased")
            _run_git(repo, "cherry-pick", feature_commit)

            buf_s = io.StringIO()
            with contextlib.redirect_stdout(buf_s):
                rc_s = review_pin.main(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
            self.assertEqual(rc_s, 2, buf_s.getvalue())
            self.assertIn("SAME-PATCH-NEW-BASE:", buf_s.getvalue())


if __name__ == "__main__":
    unittest.main()
