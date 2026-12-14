"""Temp-repo unit tests for pr_split.py. Stdlib only, read-only on git."""

import contextlib
import io
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pr_split  # noqa: E402


def _git(repo, *args):
    return subprocess.check_output(
        ["git", "-C", str(repo), *args],
        text=True,
    ).strip()


def _init_repo(repo):
    _git(repo, "init", "-b", "main")
    _git(repo, "config", "user.name", "Test User")
    _git(repo, "config", "user.email", "test@example.com")
    (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
    _git(repo, "add", "README.md")
    _git(repo, "commit", "-m", "initial")


class PrSplitTests(unittest.TestCase):
    def test_splits_over_cap_keeping_tests_with_code_and_generated_with_trigger(self):
        with tempfile.TemporaryDirectory() as td:
            repo = pathlib.Path(td) / "repo"
            repo.mkdir()
            _init_repo(repo)
            _git(repo, "switch", "-c", "feature")

            (repo / "src").mkdir()
            (repo / "tests").mkdir()
            # 1. tokenizer (~70 lines) + test_tokenizer (~30 lines) = 100 <= cap 130
            tok_lines = "\n".join(f"TOK_{i} = {i}" for i in range(68)) + "\ndef tokenize(s): return s.split()\n"
            (repo / "src" / "tokenizer.py").write_text(tok_lines, encoding="utf-8")
            tok_test = "\n".join(f"# test line {i}" for i in range(28)) + "\nassert True\n"
            (repo / "tests" / "test_tokenizer.py").write_text(tok_test, encoding="utf-8")

            # 2. parser (imports tokenizer, ~75 lines) + test_parser (~30 lines) = 105 <= cap 130
            parser_lines = "import tokenizer\n" + "\n".join(f"P_{i} = {i}" for i in range(73)) + "\n"
            (repo / "src" / "parser.py").write_text(parser_lines, encoding="utf-8")
            parser_test = "\n".join(f"# parser test {i}" for i in range(28)) + "\nassert True\n"
            (repo / "tests" / "test_parser.py").write_text(parser_test, encoding="utf-8")

            # 3. manifest + generated lockfile (~25 + ~40 = 65 <= cap 130)
            (repo / "Cargo.toml").write_text("\n".join(f"# dep {i}" for i in range(25)) + "\n", encoding="utf-8")
            (repo / "Cargo.lock").write_text("\n".join(f"# lock {i}" for i in range(40)) + "\n", encoding="utf-8")

            # 4. docs (~20 lines)
            (repo / "README.md").write_text("# Demo\n" + "\n".join(f"Doc {i}" for i in range(20)) + "\n", encoding="utf-8")

            _git(repo, "add", ".")
            _git(repo, "commit", "-m", "big feature")
            branches_before = _git(repo, "branch", "--list")

            stats, base_ref, head_ref = pr_split.collect_diff_stats(repo, "main..feature")
            slices, warnings = pr_split.plan_splits(stats, cap=130, repo=repo, head_ref=head_ref)
            rendered = pr_split.format_plan(slices, warnings, base_ref, head_ref)

            self.assertEqual(warnings, [])
            self.assertGreaterEqual(len(slices), 3, rendered)
            for sl in slices:
                self.assertLessEqual(sl["total"], 130, f"slice over cap: {sl}")

            # Every test must be in the same slice as its implementation
            slice_for = {f["path"]: sl["index"] for sl in slices for f in sl["files"]}
            self.assertEqual(slice_for["src/tokenizer.py"], slice_for["tests/test_tokenizer.py"])
            self.assertEqual(slice_for["src/parser.py"], slice_for["tests/test_parser.py"])
            # Generated Cargo.lock must be in the same slice as Cargo.toml
            self.assertEqual(slice_for["Cargo.toml"], slice_for["Cargo.lock"])
            # Parser depends on tokenizer
            tok_idx = slice_for["src/tokenizer.py"]
            parser_sl = next(sl for sl in slices if sl["index"] == slice_for["src/parser.py"])
            self.assertIn(tok_idx, parser_sl["depends_on"])

            # Commands printed, not run
            self.assertIn("git switch -c split/", rendered)
            self.assertIn("git checkout feature --", rendered)
            self.assertEqual(_git(repo, "branch", "--list"), branches_before)

    def test_single_oversized_file_is_flagged_not_split_silently(self):
        with tempfile.TemporaryDirectory() as td:
            repo = pathlib.Path(td) / "repo"
            repo.mkdir()
            _init_repo(repo)
            _git(repo, "switch", "-c", "huge")
            big_text = "\n".join(f"x_{i} = {i}" for i in range(450)) + "\n"
            big_file = repo / "monolith.py"
            big_file.write_text(big_text, encoding="utf-8")
            _git(repo, "add", "monolith.py")
            _git(repo, "commit", "-m", "add monolith")

            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = pr_split.main(["--repo", str(repo), "main..huge"])
            self.assertEqual(rc, 0)
            out = buf.getvalue()
            self.assertIn("Oversized single-file warnings", out)
            self.assertIn("monolith.py", out)
            self.assertIn("exceeds --cap 400", out)
            self.assertEqual(big_file.read_text(encoding="utf-8"), big_text)


if __name__ == "__main__":
    unittest.main()
