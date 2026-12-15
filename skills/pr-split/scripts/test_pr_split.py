"""Temp-repo unit tests for pr_split.py. Stdlib only, read-only on git."""

import contextlib
import io
import os
import pathlib
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pr_split  # noqa: E402


def _git(repo, *args):
    return subprocess.check_output(
        ["git", "-C", str(repo), *args],
        stderr=subprocess.DEVNULL,
        text=True,
    ).strip()


def _init_repo(repo):
    _git(repo, "init", "-b", "main")
    _git(repo, "config", "user.name", "Test User")
    _git(repo, "config", "user.email", "test@example.com")
    (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
    _git(repo, "add", "README.md")
    _git(repo, "commit", "-m", "initial")


def _snap(repo):
    idx = repo / ".git" / "index"
    idx_meta = (idx.stat().st_mtime_ns, idx.read_bytes()) if idx.exists() else None
    with tempfile.TemporaryDirectory() as td:
        tmp_idx = pathlib.Path(td) / "index"
        if idx.exists():
            shutil.copy2(idx, tmp_idx)
        env = {"GIT_INDEX_FILE": str(tmp_idx)}
        keys = ("PATH", "HOME", "TMPDIR", "LANG", "LC_ALL", "XDG_CONFIG_HOME", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_NOSYSTEM")
        if sys.platform == "win32":
            keys += ("SystemRoot", "TEMP", "TMP", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA")
        for key in keys:
            val = os.getenv(key)
            if val is not None:
                env[key] = val
        raw = lambda *a: subprocess.check_output(["git", "--no-optional-locks", "-C", str(repo), *a], stderr=subprocess.DEVNULL, env=env)
        return (idx_meta, raw("status", "--porcelain", "--untracked-files=all"), raw("diff", "--cached"), raw("diff"), raw("branch", "--list"), raw("rev-parse", "HEAD"))


def _parse_cmd_steps(out):
    cmds = []
    for line in out.splitlines():
        if line.strip().startswith("git "):
            try:
                cmds.append([shlex.split(part) for part in line.split("&&")])
            except ValueError as exc:
                raise AssertionError(f"malformed shell command {line!r}: {exc}") from exc
    return cmds


def _cli(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            rc = pr_split.main(list(argv))
        except SystemExit as exc:
            rc = exc.code if isinstance(exc.code, int) else 1
    return rc, out.getvalue(), err.getvalue()


def _write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content) if isinstance(content, bytes) else path.write_text(content, encoding="utf-8")


def _new_repo(td, branch=None):
    repo = pathlib.Path(td) / "repo"
    repo.mkdir()
    _init_repo(repo)
    if branch:
        _git(repo, "switch", "-c", branch)
    return repo


def _commit_all(repo, msg):
    _git(repo, "add", ".")
    _git(repo, "commit", "-m", msg)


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
            snap_before = _snap(repo)

            stats, base_ref, head_ref = pr_split.collect_diff_stats(repo, "main..feature")
            plan = pr_split.plan_splits(stats, cap=130, repo=repo, head_ref=head_ref)
            slices = plan["slices"]
            rendered = pr_split.format_plan(plan, base_ref, head_ref)

            self.assertEqual(plan["blocked"], [])
            self.assertGreaterEqual(len(slices), 3, rendered)
            for sl in slices:
                self.assertLessEqual(sl["total"], 130, f"slice over cap: {sl}")

            # Every test must be in the same slice as its implementation
            slice_for = {f["path"]: sl["index"] for sl in slices for f in sl["files"]}
            self.assertEqual(slice_for["src/tokenizer.py"], slice_for["tests/test_tokenizer.py"])
            self.assertEqual(slice_for["src/parser.py"], slice_for["tests/test_parser.py"])
            # Generated Cargo.lock must be in the same slice as Cargo.toml
            self.assertEqual(slice_for["Cargo.toml"], slice_for["Cargo.lock"])
            # Parser depends on tokenizer and stacks on tokenizer's branch
            tok_idx = slice_for["src/tokenizer.py"]
            tok_sl = next(sl for sl in slices if sl["index"] == tok_idx)
            parser_sl = next(sl for sl in slices if sl["index"] == slice_for["src/parser.py"])
            self.assertIn(tok_idx, parser_sl["depends_on"])

            # Commands printed with immutable SHAs, literal pathspecs, and stacked prerequisite base, not run
            head_sha = _git(repo, "rev-parse", "feature")
            steps_all = _parse_cmd_steps(rendered)
            self.assertIn(f"git switch -c split/{parser_sl['index']}-{parser_sl['slug']} split/{tok_sl['index']}-{tok_sl['slug']}", rendered)
            self.assertTrue(any(s[:4] == ["git", "--literal-pathspecs", "checkout", head_sha] for cmd in steps_all for s in cmd))
            self.assertIn("git commit -m", rendered)
            self.assertEqual(_snap(repo), snap_before)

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
            snap_before = _snap(repo)

            rc, out, _ = _cli("--repo", str(repo), "main..huge")
            self.assertEqual(rc, pr_split.EXIT_BLOCKED)
            self.assertIn("[BLOCKED: OVER CAP]", out)
            self.assertIn("monolith.py", out)
            self.assertIn("exceeds --cap 400", out)
            self.assertIn("Git commands suppressed", out)
            self.assertNotIn("git switch -c", out)
            self.assertNotIn("git checkout", out)
            self.assertEqual(big_file.read_text(encoding="utf-8"), big_text)
            self.assertEqual(_snap(repo), snap_before)

    def test_over_cap_indivisible_pairs_blocked_exit_2(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td, "pair")
            _write(repo / "src/worker.py", "\n".join(f"W_{i} = {i}" for i in range(80)) + "\n")
            _write(repo / "tests/test_worker.py", "\n".join(f"T_{i} = {i}" for i in range(60)) + "\n")
            _commit_all(repo, "impl+test over cap")
            rc, out, _ = _cli("--repo", str(repo), "--cap", "100", "main..pair")
            self.assertEqual(rc, pr_split.EXIT_BLOCKED)
            self.assertIn("Indivisible group", out)
            self.assertIn("even though each member file fits individually", out)
            self.assertTrue("git switch -c" not in out and "git checkout" not in out)

            _git(repo, "switch", "-c", "genpair", "main")
            _write(repo / "Cargo.toml", "\n".join(f"# d{i}" for i in range(55)) + "\n")
            _write(repo / "Cargo.lock", "\n".join(f"# l{i}" for i in range(75)) + "\n")
            _commit_all(repo, "trigger+gen over cap")
            rc2, out2, _ = _cli("--repo", str(repo), "--cap", "100", "main..genpair")
            self.assertEqual(rc2, pr_split.EXIT_BLOCKED)
            self.assertIn("[BLOCKED: OVER CAP]", out2)
            self.assertNotIn("git switch -c", out2)

    def test_package_scoped_pairing_deps_ambiguity_and_unpaired(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td, "pkgs")
            for p in ("a", "b"):
                _write(repo / f"packages/{p}/Cargo.toml", f"[package]\nname = '{p}'\n")
                _write(repo / f"packages/{p}/Cargo.lock", f"# lock {p}\n")
                _write(repo / f"packages/{p}/src/util.py", f"VAL = '{p}'\n")
                _write(repo / f"packages/{p}/tests/test_util.py", f"assert '{p}'\n")
            _write(repo / "packages/b/src/app.py", "import util\n" + "\n".join(f"B_{i}={i}" for i in range(25)) + "\n")
            _write(repo / "packages/c/sub1/dup.py", "X = 1\n")
            _write(repo / "packages/c/sub2/dup.py", "X = 2\n")
            _write(repo / "packages/c/tests/test_dup.py", "assert True\n")
            _write(repo / "packages/c/runner.py", "import dup\n")
            _write(repo / "packages/d/tests/test_util.py", "assert True\n")
            _write(repo / "packages/d/Cargo.lock", "# orphan lock\n")
            _write(repo / "docs/asset-counts.json", '{"skills": 23}\n')
            _commit_all(repo, "multi-pkg")

            stats, _, head = pr_split.collect_diff_stats(repo, "main..pkgs")
            plan = pr_split.plan_splits(stats, cap=40, repo=repo, head_ref=head)
            sfor = {f["path"]: sl["index"] for sl in plan["slices"] for f in sl["files"]}
            self.assertEqual(sfor["packages/a/src/util.py"], sfor["packages/a/tests/test_util.py"])
            self.assertEqual(sfor["packages/b/src/util.py"], sfor["packages/b/tests/test_util.py"])
            self.assertNotEqual(sfor["packages/a/src/util.py"], sfor["packages/b/src/util.py"])
            self.assertEqual(sfor["packages/a/Cargo.toml"], sfor["packages/a/Cargo.lock"])
            self.assertEqual(sfor["packages/b/Cargo.toml"], sfor["packages/b/Cargo.lock"])
            self.assertNotEqual(sfor["packages/a/src/util.py"], sfor["packages/d/tests/test_util.py"])
            self.assertNotEqual(sfor["packages/a/Cargo.toml"], sfor["packages/d/Cargo.lock"])
            app_sl = next(sl for sl in plan["slices"] if sl["index"] == sfor["packages/b/src/app.py"])
            self.assertNotIn(sfor["packages/a/src/util.py"], app_sl["depends_on"])
            notes = "\n".join(plan["notes"])
            self.assertIn("Ambiguous test target for packages/c/tests/test_dup.py", notes)
            self.assertIn("Ambiguous dependency in packages/c/runner.py referencing duplicate stem 'dup'", notes)
            self.assertIn("Unpaired test file packages/d/tests/test_util.py", notes)
            self.assertIn("Unpaired generated file packages/d/Cargo.lock", notes)
            self.assertIn("Unpaired generated file docs/asset-counts.json", notes)
            self.assertEqual(next(sl for sl in plan["slices"] if sl["index"] == sfor["docs/asset-counts.json"])["kind"], "generated")

    def test_dependency_cycles_feasible_and_over_cap(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td, "cycle")
            _write(repo / "src/alpha.py", "import beta\n" + "\n".join(f"A_{i}={i}" for i in range(55)) + "\n")
            _write(repo / "src/beta.py", "import alpha\n" + "\n".join(f"B_{i}={i}" for i in range(55)) + "\n")
            _write(repo / "src/consumer.py", "import alpha\n" + "\n".join(f"C_{i}={i}" for i in range(20)) + "\n")
            _commit_all(repo, "cycle")

            rc_ok, out_ok, _ = _cli("--repo", str(repo), "--cap", "140", "main..cycle")
            self.assertEqual(rc_ok, pr_split.EXIT_OK)
            self.assertIn("[cycle: alpha, beta]", out_ok)
            self.assertIn("git switch -c split/", out_ok)
            stats, _, head = pr_split.collect_diff_stats(repo, "main..cycle")
            plan_ok = pr_split.plan_splits(stats, cap=140, repo=repo, head_ref=head)
            sfor = {f["path"]: sl["index"] for sl in plan_ok["slices"] for f in sl["files"]}
            self.assertEqual(sfor["src/alpha.py"], sfor["src/beta.py"])
            self.assertIn(sfor["src/alpha.py"], next(sl for sl in plan_ok["slices"] if sl["index"] == sfor["src/consumer.py"])["depends_on"])

            rc_blk, out_blk, _ = _cli("--repo", str(repo), "--cap", "80", "main..cycle")
            self.assertEqual(rc_blk, pr_split.EXIT_BLOCKED)
            self.assertIn("[cycle: alpha, beta] [BLOCKED: OVER CAP]", out_blk)
            self.assertIn("Break the cycle manually", out_blk)
            self.assertNotIn("git switch -c", out_blk)

    def test_renames_deletions_binary_and_diamond_prerequisites(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td)
            _write(repo / "src/legacy.py", "\n".join(f"L_{i}={i}" for i in range(15)) + "\n")
            _write(repo / "src/obsolete.py", "\n".join(f"O_{i}={i}" for i in range(30)) + "\n")
            _commit_all(repo, "base")

            _git(repo, "switch", "-c", "refactor")
            _git(repo, "mv", "src/legacy.py", "src/modern.py")
            _write(repo / "src/modern.py", "\n".join(f"L_{i}={i}" for i in range(15)) + "\n" + "\n".join(f"M_{i}={i}" for i in range(10)) + "\n")
            _git(repo, "rm", "src/obsolete.py")
            _write(repo / "assets/icon.png", b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x01")
            _write(repo / "src/base_a.py", "\n".join(f"A_{i}={i}" for i in range(25)) + "\n")
            _write(repo / "src/base_b.py", "\n".join(f"B_{i}={i}" for i in range(25)) + "\n")
            _write(repo / "src/facade.py", "import base_a\nimport base_b\n" + "\n".join(f"F_{i}={i}" for i in range(20)) + "\n")
            _write(repo / "src/entrypoint.py", "import facade\n" + "\n".join(f"E_{i}={i}" for i in range(20)) + "\n")
            _commit_all(repo, "refactor")
            snap_before = _snap(repo)

            rc, out, _ = _cli("--repo", str(repo), "--cap", "35", "main..refactor")
            self.assertEqual(rc, pr_split.EXIT_OK)
            head_sha = _git(repo, "rev-parse", "refactor")
            cmd_steps = _parse_cmd_steps(out)
            self.assertIn("src/legacy.py -> src/modern.py [R]", out)
            self.assertTrue(
                any(
                    ["git", "--literal-pathspecs", "rm", "--", "src/legacy.py"] in steps
                    and ["git", "--literal-pathspecs", "checkout", head_sha, "--", "src/modern.py"] in steps
                    for steps in cmd_steps
                )
            )
            self.assertIn("src/obsolete.py [D]", out)
            self.assertTrue(any(["git", "--literal-pathspecs", "rm", "--", "src/obsolete.py"] in steps for steps in cmd_steps))
            for steps in cmd_steps:
                for step in steps:
                    if len(step) >= 3 and step[2] == "checkout":
                        self.assertNotIn("src/obsolete.py", step)
            self.assertIn("assets/icon.png (binary (size unknown))", out)
            self.assertIn("1 binary (size unknown)", out)
            # Diamond merge slice (facade) AND its transitive descendant (entrypoint) withhold commands
            self.assertIn("multiple independent prerequisites", out)
            self.assertIn("depends on withheld slice(s)", out)
            all_tokens = [tok for steps in cmd_steps for step in steps for tok in step]
            self.assertNotIn("src/facade.py", all_tokens)
            self.assertNotIn("src/entrypoint.py", all_tokens)
            self.assertFalse(any("facade" in tok or "entrypoint" in tok for tok in all_tokens))
            self.assertEqual(_snap(repo), snap_before)

    def test_working_tree_withholds_commands_discloses_untracked_and_preserves_state(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td)
            _write(repo / "src/alpha.py", "A = 1\n")
            _write(repo / "src/beta.py", "B = 1\n")
            _commit_all(repo, "base")
            _write(repo / "src/alpha.py", "A = 2\nA2 = 3\n")
            _git(repo, "add", "src/alpha.py")
            _write(repo / "src/beta.py", "B = 2\nB2 = 3\n")
            _write(repo / "untracked_notes.py", "U = 1\n")
            # Bump a tracked file mtime without modifying bytes to catch any index stat refresh
            st_readme = (repo / "README.md").stat()
            os.utime(repo / "README.md", (st_readme.st_atime + 60, st_readme.st_mtime + 60))
            snap_before = _snap(repo)

            rc, out, _ = _cli("--repo", str(repo), "--working-tree", "--cap", "100")
            self.assertEqual(rc, pr_split.EXIT_OK)
            self.assertIn("Git commands withheld (--working-tree mode)", out)
            self.assertTrue("git switch -c" not in out and "git add" not in out)
            self.assertIn("Excluded untracked files", out)
            self.assertIn("untracked_notes.py", out)
            self.assertEqual(_snap(repo), snap_before)

    def test_safe_dependency_reads_refuse_symlinks_invalid_utf8_and_oversized(self):
        with tempfile.TemporaryDirectory() as td:
            outside = pathlib.Path(td) / "outside.py"
            _write(outside, "import target\n")
            repo = _new_repo(td)
            _write(repo / "src/target.py", "T = 1\n")
            _write(repo / "src/link_in_tree.py", "P = 1\n")
            _write(repo / "src/corrupt.py", "C = 1\n")
            _commit_all(repo, "base")

            (repo / "src/link_in_tree.py").unlink()
            os.symlink(str(outside), str(repo / "src/link_in_tree.py"))
            _write(repo / "src/corrupt.py", b"import target\nBAD = '\xff\xfe\xfd'\n")
            _write(repo / "src/target.py", "T = 2\n")
            snap_wt = _snap(repo)

            rc_wt, out_wt, _ = _cli("--repo", str(repo), "--working-tree", "--cap", "200")
            self.assertEqual(rc_wt, pr_split.EXIT_OK)
            self.assertIn("Unknown dependencies for src/link_in_tree.py: symlink skipped", out_wt)
            self.assertIn("Unknown dependencies for src/corrupt.py: invalid UTF-8", out_wt)
            self.assertEqual(_snap(repo), snap_wt)

            stats_wt, _, head_wt = pr_split.collect_diff_stats(repo, working_tree=True)
            for sl in pr_split.plan_splits(stats_wt, cap=1, repo=repo, head_ref=head_wt)["slices"]:
                self.assertEqual(sl["depends_on"], [])

            _git(repo, "switch", "-c", "unsafe")
            _commit_all(repo, "unsafe")
            rc_cm, out_cm, _ = _cli("--repo", str(repo), "--cap", "200", "main..unsafe")
            self.assertEqual(rc_cm, pr_split.EXIT_OK)
            self.assertIn("Unknown dependencies for src/link_in_tree.py: symlink skipped", out_cm)
            self.assertIn("Unknown dependencies for src/corrupt.py: invalid UTF-8", out_cm)

            with mock.patch.object(pr_split, "MAX_DEP_READ_BYTES", 4):
                self.assertIn("exceeds 4-byte read limit", pr_split._read_text_for_deps(repo, "unsafe", "src/target.py")[1])
                self.assertIn("exceeds 4-byte read limit", pr_split._read_text_for_deps(repo, "WORKTREE", "src/target.py")[1])

            # Intermediate symlink directory refused via dir_fd + O_NOFOLLOW traversal
            out_dir = pathlib.Path(td) / "out_dir"
            _write(out_dir / "leak.py", "import target\n")
            os.symlink(str(out_dir), str(repo / "src" / "dirlink"))
            self.assertIn("symlink skipped", pr_split._read_text_for_deps(repo, "WORKTREE", "src/dirlink/leak.py")[1])

            # Commit-mode ls-tree rejects multi-entry or path-mismatched output
            with mock.patch.object(pr_split, "_git_bytes", return_value=b"100644 blob abc 4\tsrc/other.py\x00"):
                self.assertIn("path mismatch", pr_split._read_text_for_deps(repo, "unsafe", "src/target.py")[1])
            with mock.patch.object(pr_split, "_git_bytes", return_value=b"100644 blob a 4\tsrc/target.py\x00100644 blob b 4\tsrc/target.py\x00"):
                self.assertIn("single exact git tree entry", pr_split._read_text_for_deps(repo, "unsafe", "src/target.py")[1])

    def test_relative_and_three_dot_immutable_commands_execute_cleanly_in_isolation(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td)
            base_sha = _git(repo, "rev-parse", "HEAD")
            _git(repo, "switch", "-c", "topic")
            _write(repo / "src/alpha.py", "\n".join(f"A_{i}={i}" for i in range(30)) + "\n")
            _commit_all(repo, "add alpha")
            _write(repo / "src/beta.py", "import alpha\n" + "\n".join(f"B_{i}={i}" for i in range(30)) + "\n")
            _write(repo / "src/gamma.py", "\n".join(f"G_{i}={i}" for i in range(30)) + "\n")
            _commit_all(repo, "add beta and gamma")
            topic_sha = _git(repo, "rev-parse", "HEAD")
            _git(repo, "switch", "main")
            _write(repo / "main_only.py", "M = 1\n")
            _commit_all(repo, "advance main")
            _git(repo, "switch", "topic")

            # 3-dot aligns comparison and printed base to unique merge-base (not moved main)
            rc3, out3, _ = _cli("--repo", str(repo), "--cap", "40", "main...topic")
            self.assertEqual(rc3, pr_split.EXIT_OK)
            steps3 = _parse_cmd_steps(out3)
            self.assertEqual(len(steps3), 3)
            self.assertIn(base_sha, steps3[0][0])
            self.assertNotIn("main", steps3[0][0])

            # Relative HEAD~2..HEAD resolves immutable SHAs and executes cleanly in a fresh clone
            rc_rel, out_rel, _ = _cli("--repo", str(repo), "--cap", "40", "HEAD~2..HEAD")
            self.assertEqual(rc_rel, pr_split.EXIT_OK)
            self.assertNotIn("HEAD~2", out_rel)
            steps_rel = _parse_cmd_steps(out_rel)
            co_steps = [s for cmd in steps_rel for s in cmd if s[:3] == ["git", "--literal-pathspecs", "checkout"]]
            self.assertEqual(len(co_steps), 3)
            self.assertTrue(all(s[3] == topic_sha for s in co_steps))

            clone = pathlib.Path(td) / "clone"
            subprocess.check_call(["git", "clone", str(repo), str(clone)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            _git(clone, "config", "user.name", "Test User")
            _git(clone, "config", "user.email", "test@example.com")
            for cmd in steps_rel:
                for step in cmd:
                    subprocess.check_call(step, cwd=str(clone), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            # Slice 1 (alpha): only alpha; Slice 2 (beta, stacked): alpha+beta; Slice 3 (gamma, independent): only gamma
            b1, b2, b3 = [cmd[0][3] for cmd in steps_rel]
            self.assertEqual(_git(clone, "diff", "--name-only", f"{base_sha}..{b1}").splitlines(), ["src/alpha.py"])
            self.assertEqual(sorted(_git(clone, "diff", "--name-only", f"{base_sha}..{b2}").splitlines()), ["src/alpha.py", "src/beta.py"])
            self.assertEqual(_git(clone, "diff", "--name-only", f"{base_sha}..{b3}").splitlines(), ["src/gamma.py"])

    def test_inconsistent_diff_inventory_strict_numstat_and_unpaired_generated(self):
        with self.assertRaisesRegex(RuntimeError, "missing --numstat"):
            pr_split._merge_diff_inventories([], [{"status": "M", "raw_status": "M", "path": "a.py", "old_path": None}])
        with self.assertRaisesRegex(RuntimeError, "missing --name-status"):
            pr_split._merge_diff_inventories([{"path": "a.py", "old_path": None, "add": 1, "del": 0, "total": 1, "binary": False}], [])
        # Strict numstat: reject short/malformed records and arbitrary non-numeric pairs; accept exact -\t- as binary
        with self.assertRaisesRegex(RuntimeError, "malformed --numstat"):
            pr_split._parse_z_diff(b"short_malformed_record\x00")
        for bad in (b"-\t5\ta.py\x00", b"5\t-\ta.py\x00", b"abc\tdef\ta.py\x00"):
            with self.assertRaisesRegex(RuntimeError, "malformed --numstat"):
                pr_split._parse_z_diff(bad)
        bin_rec = pr_split._parse_z_diff(b"-\t-\tassets/img.png\x00")
        self.assertEqual(len(bin_rec), 1)
        self.assertTrue(bin_rec[0]["binary"])

        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td, "lone-gen")
            _write(repo / "README.md", "# Demo\nUnrelated doc line\n")
            _write(repo / "docs/asset-counts.json", "\n".join(f'"{i}": {i}' for i in range(70)) + "\n")
            _write(repo / "docs/delivered-counts.json", "\n".join(f'"{i}": {i}' for i in range(70)) + "\n")
            _commit_all(repo, "doc and two unrelated large count files")
            stats, _, head = pr_split.collect_diff_stats(repo, "main..lone-gen")
            plan = pr_split.plan_splits(stats, cap=100, repo=repo, head_ref=head)
            self.assertFalse(plan["is_blocked"])
            sfor = {f["path"]: sl["index"] for sl in plan["slices"] for f in sl["files"]}
            self.assertNotEqual(sfor["README.md"], sfor["docs/asset-counts.json"])
            self.assertNotEqual(sfor["docs/asset-counts.json"], sfor["docs/delivered-counts.json"])
            self.assertIn("Unpaired generated file docs/asset-counts.json", "\n".join(plan["notes"]))

            # Manifest lookup failure is reported explicitly and marks scope uncertain
            _, udirs, mnotes = pr_split._detect_manifest_dirs([{"path": "sub/a.py"}], repo=repo, head_ref="nonexistent-ref")
            self.assertIn("sub", udirs)
            self.assertTrue(any("Package manifest lookup failed" in n for n in mnotes))

    def test_inaccessible_worktree_manifest_surfaces_uncertainty_and_withholds_pairing(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td)
            _write(repo / "sub_sym/util.py", "U = 1\n")
            _write(repo / "sub_perm/helper.py", "H = 1\n")
            _write(repo / "tests/test_util.py", "assert True\n")
            _write(repo / "tests/test_helper.py", "assert True\n")
            _write(repo / "src/caller.py", "C = 1\n")
            _commit_all(repo, "base")

            # Untracked broken symlink manifest + unreadable chmod 000 manifest in worktree
            os.symlink("/nonexistent/cargo_manifest", str(repo / "sub_sym/Cargo.toml"))
            perm_manifest = repo / "sub_perm/Cargo.toml"
            _write(perm_manifest, "[package]\nname = 'p'\n")
            os.chmod(perm_manifest, 0o000)
            try:
                _write(repo / "sub_sym/util.py", "U = 2\n")
                _write(repo / "sub_perm/helper.py", "H = 2\n")
                _write(repo / "tests/test_util.py", "assert 1 == 1\n")
                _write(repo / "tests/test_helper.py", "assert 2 == 2\n")
                _write(repo / "src/caller.py", "import util\nimport helper\nC = 2\n")

                stats, _, head = pr_split.collect_diff_stats(repo, working_tree=True)
                plan = pr_split.plan_splits(stats, cap=100, repo=repo, head_ref=head)
                notes = "\n".join(plan["notes"])
                self.assertIn("Uncertain package scope for sub_sym", notes)
                if os.geteuid() != 0:
                    self.assertIn("Uncertain package scope for sub_perm", notes)
                sfor = {f["path"]: sl["index"] for sl in plan["slices"] for f in sl["files"]}
                self.assertNotEqual(sfor["sub_sym/util.py"], sfor["tests/test_util.py"])
                self.assertNotEqual(sfor["sub_sym/util.py"], sfor["src/caller.py"])
                if os.geteuid() != 0:
                    self.assertNotEqual(sfor["sub_perm/helper.py"], sfor["tests/test_helper.py"])
                caller_sl = next(sl for sl in plan["slices"] if sl["index"] == sfor["src/caller.py"])
                self.assertEqual(caller_sl["depends_on"], [])
            finally:
                os.chmod(perm_manifest, 0o644)

    def test_invalid_cap_and_cli_errors_return_exit_1(self):
        with tempfile.TemporaryDirectory() as td:
            repo = _new_repo(td)
            rc1, _, err1 = _cli("--repo", str(repo), "--cap", "0", "--working-tree")
            self.assertEqual(rc1, pr_split.EXIT_ERROR)
            self.assertIn("positive integer", err1)
            rc2, _, err2 = _cli("--unknown-flag")
            self.assertEqual(rc2, pr_split.EXIT_ERROR)
            self.assertIn("unrecognized arguments", err2)


if __name__ == "__main__":
    unittest.main()
