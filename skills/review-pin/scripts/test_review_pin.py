"""Temp-repo unit tests for review_pin.py. Stdlib only, read-only on git."""

import contextlib
import copy
import importlib.util
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import review_pin  # noqa: E402

SCRIPT_PATH = pathlib.Path(__file__).resolve().parent / "review_pin.py"


def _run_git(repo, *args):
    subprocess.run(
        ["git", "-C", str(repo), *args],
        check=True,
        capture_output=True,
        text=True,
    )


def _git_out(repo, *args):
    return subprocess.check_output(
        ["git", "-C", str(repo), *args],
        text=True,
    ).strip()


def _init_repo(repo):
    _run_git(repo, "init", "-b", "main")
    _run_git(repo, "config", "user.name", "Test User")
    _run_git(repo, "config", "user.email", "test@example.com")
    app_lines = [
        "# header line 1",
        "# header line 2",
        "# header line 3",
        "# header line 4",
        "# header line 5",
        "# header line 6",
        "# header line 7",
        "# header line 8",
        "def greet():",
        "    return 'hello'",
        "",
    ]
    (repo / "app.py").write_text("\n".join(app_lines), encoding="utf-8")
    (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
    _run_git(repo, "add", "app.py", "README.md")
    _run_git(repo, "commit", "-m", "initial")


def _tree_snapshot(root):
    entries = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d != ".git")
        rel_dir = pathlib.Path(dirpath).relative_to(root)
        for name in sorted(filenames):
            entries.append((rel_dir / name).as_posix())
    return entries


def _run_cli(argv):
    out_buf = io.StringIO()
    err_buf = io.StringIO()
    with contextlib.redirect_stdout(out_buf), contextlib.redirect_stderr(err_buf):
        rc = review_pin.main(argv)
    return rc, out_buf.getvalue(), err_buf.getvalue()


class ReviewPinTests(unittest.TestCase):
    def test_no_unintended_files_and_shifted_same_patch_new_base(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            caller_cwd = root / "caller-cwd"
            repo.mkdir()
            caller_cwd.mkdir()
            _init_repo(repo)

            # Create feature branch with a reviewed change near the bottom of app.py
            _run_git(repo, "switch", "-c", "feature")
            base_lines = (repo / "app.py").read_text(encoding="utf-8").splitlines()
            base_lines[-2] = "def greet(name='world'):"
            base_lines[-1] = "    return f'hello {name}'"
            (repo / "app.py").write_text("\n".join(base_lines) + "\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: add name parameter")

            old_cwd = os.getcwd()
            os.chdir(caller_cwd)
            try:
                repo_before = _tree_snapshot(repo)
                cwd_before = _tree_snapshot(caller_cwd)

                # Default pin prints JSON to stdout and writes NOTHING to cwd or --repo
                rc, stdout, stderr = _run_cli(["pin", "--repo", str(repo), "--base", "main", "--head", "HEAD"])
                self.assertEqual(rc, 0, stderr)
                self.assertEqual(stderr, "")
                self.assertEqual(_tree_snapshot(repo), repo_before)
                self.assertEqual(_tree_snapshot(caller_cwd), cwd_before)
                self.assertFalse((repo / "review-pin.json").exists())
                self.assertFalse((caller_cwd / "review-pin.json").exists())

                parsed = json.loads(stdout)
                self.assertEqual(parsed["file_count"], 1)
                self.assertEqual(parsed["files"], ["app.py"])
                self.assertEqual(parsed["additions"], 2)
                self.assertEqual(parsed["deletions"], 2)
                self.assertTrue(parsed["patch_id"])

                # Explicit --write saves ONLY to the requested path, leaving cwd and repo untouched
                pin_dir = root / "pins"
                pin_dir.mkdir()
                pin_file = pin_dir / "review-pin.json"
                rc_w, stdout_w, stderr_w = _run_cli([
                    "pin", "--repo", str(repo), "--base", "main", "--head", "HEAD",
                    "--write", str(pin_file),
                ])
                self.assertEqual(rc_w, 0, stderr_w)
                self.assertTrue(pin_file.is_file())
                self.assertEqual(_tree_snapshot(repo), repo_before)
                self.assertEqual(_tree_snapshot(caller_cwd), cwd_before)
                self.assertEqual(json.loads(stdout_w), json.loads(pin_file.read_text(encoding="utf-8")))

                # 1. No change -> MATCH (still writes nothing to cwd or repo)
                rc_m, out_m, err_m = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
                self.assertEqual(rc_m, 0, out_m + err_m)
                self.assertIn("MATCH:", out_m)
                self.assertEqual(_tree_snapshot(repo), repo_before)
                self.assertEqual(_tree_snapshot(caller_cwd), cwd_before)

                # 2. Add a line -> DRIFT naming app.py
                feature_commit = _git_out(repo, "rev-parse", "HEAD")
                drifted = (repo / "app.py").read_text(encoding="utf-8") + "\n# extra\n"
                (repo / "app.py").write_text(drifted, encoding="utf-8")
                _run_git(repo, "add", "app.py")
                _run_git(repo, "commit", "-m", "chore: extra line")

                rc_d, out_d, err_d = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
                self.assertEqual(rc_d, 1, out_d + err_d)
                self.assertIn("DRIFT:", out_d)
                self.assertIn("app.py", out_d)
                self.assertEqual(_tree_snapshot(caller_cwd), cwd_before)

                # 3. Edit earlier lines of the SAME file app.py on main so hunk line numbers
                #    and full-index diff bytes change, while git patch-id --stable stays identical
                _run_git(repo, "switch", "main")
                orig_main_app = (repo / "app.py").read_text(encoding="utf-8")
                (repo / "app.py").write_text("# new top 1\n# new top 2\n" + orig_main_app, encoding="utf-8")
                _run_git(repo, "add", "app.py")
                _run_git(repo, "commit", "-m", "docs: add top comments to app.py on main")
                _run_git(repo, "switch", "-c", "feature-rebased")
                _run_git(repo, "cherry-pick", feature_commit)

                # Prove diff_sha256 actually changed while patch_id stayed identical
                res_s = review_pin.check_pin(str(repo), parsed, head_ref="HEAD")
                self.assertNotEqual(res_s["current_diff"], res_s["pinned_diff"])
                self.assertEqual(res_s["current_patch_id"], res_s["pinned_patch_id"])
                self.assertEqual(res_s["verdict"], "SAME-PATCH-NEW-BASE")

                rc_s, out_s, err_s = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_file), "--head", "HEAD"])
                self.assertEqual(rc_s, 2, out_s + err_s)
                self.assertIn("SAME-PATCH-NEW-BASE:", out_s)
                self.assertIn("patch-id --stable", out_s)
                grader_path = pathlib.Path(__file__).resolve().parents[3] / "evals" / "skills" / "review-pin" / "grader.py"
                gspec = importlib.util.spec_from_file_location("review_pin_grader_live", grader_path)
                gmod = importlib.util.module_from_spec(gspec)
                gspec.loader.exec_module(gmod)
                live_grade = gmod.grade({"id": "live-same", "check": "same-patch-new-base", "terms": ["reviewed change"]}, out_s)
                self.assertEqual(live_grade["score"], 1.0, f"live check output failed grader: {live_grade}")
                self.assertEqual(live_grade["notes"], [], f"live check output notes: {live_grade}")
                self.assertEqual(_tree_snapshot(caller_cwd), cwd_before)
            finally:
                os.chdir(old_cwd)

    def test_missing_empty_and_inconsistent_patch_id_proof(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)

            # Empty diff pin on unchanged base -> MATCH, then moved base -> NOT SAME-PATCH-NEW-BASE
            _run_git(repo, "switch", "-c", "empty-branch")
            empty_pin = review_pin.compute_pin(str(repo), "main", "HEAD")
            self.assertEqual(empty_pin["diff_sha256"], review_pin.EMPTY_DIFF_SHA256)
            self.assertEqual(empty_pin["patch_id"], "")
            empty_pin_path = root / "empty-pin.json"
            empty_pin_path.write_text(json.dumps(empty_pin), encoding="utf-8")

            rc_em, out_em, _ = _run_cli(["check", "--repo", str(repo), "--pin", str(empty_pin_path), "--head", "HEAD"])
            self.assertEqual(rc_em, 0, out_em)
            self.assertIn("MATCH:", out_em)

            _run_git(repo, "switch", "main")
            (repo / "README.md").write_text("# Demo\n\nUpdated on main.\n", encoding="utf-8")
            _run_git(repo, "add", "README.md")
            _run_git(repo, "commit", "-m", "docs: advance main")
            _run_git(repo, "switch", "-c", "empty-rebased")

            rc_eb, out_eb, _ = _run_cli(["check", "--repo", str(repo), "--pin", str(empty_pin_path), "--head", "HEAD"])
            self.assertEqual(rc_eb, 1, out_eb)
            self.assertIn("DRIFT:", out_eb)
            self.assertNotIn("SAME-PATCH-NEW-BASE", out_eb)
            self.assertNotIn("patch-id matches", out_eb)
            self.assertIn("empty diff", out_eb)

            # Non-empty diff with identical diff bytes on moved base, but missing/empty patch_id in pin
            _run_git(repo, "switch", "main")
            _run_git(repo, "switch", "-c", "feat")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# feature\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: comment")
            feat_commit = _git_out(repo, "rev-parse", "HEAD")
            full_pin = review_pin.compute_pin(str(repo), "main", "HEAD")

            # Advance main with an unrelated README edit so diff bytes stay identical after cherry-pick
            _run_git(repo, "switch", "main")
            (repo / "README.md").write_text("# Demo\n\nUpdated again.\n", encoding="utf-8")
            _run_git(repo, "add", "README.md")
            _run_git(repo, "commit", "-m", "docs: second update")
            _run_git(repo, "switch", "-c", "feat-moved")
            _run_git(repo, "cherry-pick", feat_commit)

            for label, mutated in (
                ("empty-patch-id", {**full_pin, "patch_id": ""}),
                ("omitted-patch-id", {k: v for k, v in full_pin.items() if k != "patch_id"}),
            ):
                p = root / f"{label}.json"
                p.write_text(json.dumps(mutated), encoding="utf-8")
                rc, out, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 1, f"{label}: {out}{err}")
                self.assertIn("DRIFT:", out)
                self.assertNotIn("SAME-PATCH-NEW-BASE", out)
                self.assertNotIn("patch-id matches", out)
                self.assertIn("missing or empty", out)

            # Contradictory/forged patch_id while diff bytes match -> EXIT_ERROR (3)
            forged = {**full_pin, "patch_id": "0" * 40}
            forged_path = root / "forged.json"
            forged_path.write_text(json.dumps(forged), encoding="utf-8")
            rc_f, out_f, err_f = _run_cli(["check", "--repo", str(repo), "--pin", str(forged_path), "--head", "HEAD"])
            self.assertEqual(rc_f, 3, out_f + err_f)
            self.assertIn("inconsistent pin proof", err_f)

    def test_unresolved_recorded_base_ref_stops_with_error(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)

            _run_git(repo, "switch", "-c", "base-temp")
            _run_git(repo, "switch", "-c", "feature")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# change\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: change")

            pin_file = root / "pin.json"
            pin_data = review_pin.compute_pin(str(repo), "base-temp", "HEAD")
            pin_file.write_text(json.dumps(pin_data), encoding="utf-8")

            # Valid recorded base_ref + explicit --base override works
            rc_ov, out_ov, err_ov = _run_cli([
                "check", "--repo", str(repo), "--pin", str(pin_file),
                "--base", pin_data["base_sha"], "--head", "HEAD",
            ])
            self.assertEqual(rc_ov, 0, out_ov + err_ov)
            self.assertIn("MATCH:", out_ov)

            # Valid recorded base_ref + invalid --base fails with EXIT_ERROR (3)
            rc_bad, _, err_bad = _run_cli([
                "check", "--repo", str(repo), "--pin", str(pin_file),
                "--base", "does-not-exist", "--head", "HEAD",
            ])
            self.assertEqual(rc_bad, 3)
            self.assertIn("error:", err_bad)

            # Delete the recorded base_ref so it no longer resolves
            _run_git(repo, "branch", "-D", "base-temp")

            # Must stop with EXIT_ERROR (3) both without and WITH explicit --base override
            for extra in ([], ["--base", pin_data["base_sha"]]):
                rc, out, err = _run_cli(
                    ["check", "--repo", str(repo), "--pin", str(pin_file), *extra, "--head", "HEAD"]
                )
                self.assertEqual(rc, 3, out + err)
                self.assertEqual(out, "")
                self.assertIn("base-temp", err)

    def test_schema_validation_missing_file_and_cli_usage_exit_3(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)

            _run_git(repo, "switch", "-c", "feature")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# v2\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: v2")
            valid_pin = review_pin.compute_pin(str(repo), "main", "HEAD")

            # Missing pin file -> exit 3 (not 2!)
            rc_missing, _, err_missing = _run_cli([
                "check", "--repo", str(repo), "--pin", str(root / "nope.json"), "--head", "HEAD",
            ])
            self.assertEqual(rc_missing, 3)
            self.assertIn("not found", err_missing)

            # Malformed JSON -> exit 3
            malformed = root / "malformed.json"
            malformed.write_text("{broken json", encoding="utf-8")
            rc_mal, _, err_mal = _run_cli(["check", "--repo", str(repo), "--pin", str(malformed), "--head", "HEAD"])
            self.assertEqual(rc_mal, 3)
            self.assertIn("error:", err_mal)

            # Non-object JSON values -> exit 3
            for idx, payload in enumerate(["[]", '"str"', "123", "null"]):
                p = root / f"nonobj-{idx}.json"
                p.write_text(payload, encoding="utf-8")
                rc, _, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"payload={payload}: {err}")

            # Missing required fields (including merge_base_sha, base_ref, file_sha256) -> exit 3
            for field in (
                "base_ref", "base_sha", "merge_base_sha", "head_sha", "diff_sha256",
                "files", "file_count", "additions", "deletions", "file_sha256",
            ):
                bad = copy.deepcopy(valid_pin)
                del bad[field]
                p = root / f"missing-{field}.json"
                p.write_text(json.dumps(bad), encoding="utf-8")
                rc, _, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"missing {field}: {err}")
                self.assertIn(field, err)

            # Duplicate JSON keys (top-level and nested) -> exit 3
            raw_valid = json.dumps(valid_pin)
            dup_top = raw_valid[:-1] + f', "base_ref": "{valid_pin["base_ref"]}"}}'
            dup_nested = raw_valid.replace(
                f'"app.py": "{valid_pin["file_sha256"]["app.py"]}"',
                f'"app.py": "{valid_pin["file_sha256"]["app.py"]}", "app.py": "{valid_pin["file_sha256"]["app.py"]}"',
            )
            for label, text in (("dup-top", dup_top), ("dup-nested", dup_nested)):
                p = root / f"{label}.json"
                p.write_text(text, encoding="utf-8")
                rc, _, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"{label}: {err}")
                self.assertIn("duplicate JSON key", err)

            # Contradictory pin evidence while diff_sha256 still matches HEAD -> exit 3 (not MATCH)
            contradictions = [
                ("bad-additions", {**valid_pin, "additions": 999}),
                ("bad-deletions", {**valid_pin, "deletions": 999}),
                ("bad-per-file-digest", {**valid_pin, "file_sha256": {"app.py": "0" * 64}}),
                ("bad-inventory", {**valid_pin, "files": ["README.md"], "file_sha256": {"README.md": "0" * 64}}),
            ]
            for label, bad in contradictions:
                p = root / f"contra-{label}.json"
                p.write_text(json.dumps(bad), encoding="utf-8")
                rc, out, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"{label}: rc={rc} out={out!r} err={err!r}")
                self.assertIn("inconsistent pin proof", err)

            # Wrong field types / invalid values / inconsistent fields -> exit 3
            bad_cases = [
                ("bad-base-sha", {**valid_pin, "base_sha": "not-a-sha"}),
                ("bad-head-sha", {**valid_pin, "head_sha": 123}),
                ("bad-diff-sha", {**valid_pin, "diff_sha256": "deadbeef"}),
                ("bad-merge-base", {**valid_pin, "merge_base_sha": ""}),
                ("bad-base-ref-empty", {**valid_pin, "base_ref": ""}),
                ("bad-base-ref-type", {**valid_pin, "base_ref": 42}),
                ("bad-patch-id", {**valid_pin, "patch_id": "xyz"}),
                ("bad-files-type", {**valid_pin, "files": "app.py"}),
                ("bad-files-elem", {**valid_pin, "files": [123]}),
                ("bad-files-empty-str", {**valid_pin, "files": [""]}),
                ("bad-count-bool", {**valid_pin, "file_count": True}),
                ("bad-count-neg", {**valid_pin, "file_count": -1}),
                ("bad-count-mismatch", {**valid_pin, "file_count": 2}),
                ("bad-additions-neg", {**valid_pin, "additions": -5}),
                ("bad-deletions-bool", {**valid_pin, "deletions": False}),
                ("bad-file-hashes-type", {**valid_pin, "file_sha256": []}),
                ("bad-file-hashes-val", {**valid_pin, "file_sha256": {"app.py": "not-hex"}}),
                ("bad-file-hashes-keys", {**valid_pin, "file_sha256": {"other.py": "a" * 64}}),
                (
                    "empty-diff-with-patch-id",
                    {
                        **valid_pin,
                        "diff_sha256": review_pin.EMPTY_DIFF_SHA256,
                        "patch_id": "a" * 40,
                        "files": [],
                        "file_count": 0,
                        "additions": 0,
                        "deletions": 0,
                        "file_sha256": {},
                    },
                ),
            ]
            for name, bad in bad_cases:
                p = root / f"{name}.json"
                p.write_text(json.dumps(bad), encoding="utf-8")
                rc, _, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"{name}: expected 3, got {rc} ({err})")

            # Invalid CLI usage -> exit 3 (in-process AND subprocess)
            for argv in ([], ["unknown-cmd"], ["check"], ["pin", "--bogus-flag"]):
                rc, _, err = _run_cli(argv)
                self.assertEqual(rc, 3, f"argv={argv}: {err}")

            proc = subprocess.run(
                [sys.executable, str(SCRIPT_PATH), "check"],
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 3, proc.stderr)

            # Nonexistent repo -> exit 3
            rc_repo, _, _ = _run_cli(["pin", "--repo", str(root / "no-such-repo"), "--base", "main", "--head", "HEAD"])
            self.assertEqual(rc_repo, 3)

    def test_rename_drift_and_paths_with_spaces_same_and_moved_base(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)

            old_spaced = "dir with spaces/old name.py"
            new_spaced = "dir with spaces/new name.py"
            third_spaced = "dir with spaces/third name.py"
            edge_ws = " leading space.txt "

            (repo / "dir with spaces").mkdir()
            (repo / old_spaced).write_text("alpha = 1\nbeta = 2\ngamma = 3\n", encoding="utf-8")
            (repo / edge_ws).write_text("line1\n", encoding="utf-8")
            _run_git(repo, "add", old_spaced, edge_ws)
            _run_git(repo, "commit", "-m", "add spaced files")

            # Case A: Pin a branch containing a rename with spaces + leading/trailing whitespace path
            _run_git(repo, "switch", "-c", "feat-rename")
            _run_git(repo, "mv", old_spaced, new_spaced)
            (repo / new_spaced).write_text("alpha = 1\nbeta = 2\ngamma = 4\n", encoding="utf-8")
            (repo / edge_ws).write_text("line1\nline2\n", encoding="utf-8")
            _run_git(repo, "add", "-A")
            _run_git(repo, "commit", "-m", "rename spaced file and edit whitespace path")

            pin_ren = review_pin.compute_pin(str(repo), "main", "HEAD")
            self.assertIn(old_spaced, pin_ren["files"])
            self.assertIn(new_spaced, pin_ren["files"])
            self.assertIn(edge_ws, pin_ren["files"])
            self.assertTrue(all("=>" not in p for p in pin_ren["files"]))
            # Per-file hashes must be real non-empty diff hashes
            for p in (old_spaced, new_spaced, edge_ws):
                self.assertNotEqual(pin_ren["file_sha256"][p], review_pin.EMPTY_DIFF_SHA256)

            pin_ren_path = root / "pin-ren.json"
            pin_ren_path.write_text(json.dumps(pin_ren), encoding="utf-8")

            rc_m, out_m, _ = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_ren_path), "--head", "HEAD"])
            self.assertEqual(rc_m, 0, out_m)
            self.assertIn("MATCH:", out_m)

            # Same-base drift on the renamed file -> DRIFT names BOTH old and new paths
            (repo / new_spaced).write_text("alpha = 1\nbeta = 2\ngamma = 5\n", encoding="utf-8")
            _run_git(repo, "add", new_spaced)
            _run_git(repo, "commit", "-m", "drift edited renamed file")
            drifted_commit = _git_out(repo, "rev-parse", "HEAD")

            res_same = review_pin.check_pin(str(repo), pin_ren, head_ref="HEAD")
            self.assertEqual(res_same["verdict"], "DRIFT")
            self.assertIn(old_spaced, res_same["changed_files"])
            self.assertIn(new_spaced, res_same["changed_files"])

            rc_d1, out_d1, _ = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_ren_path), "--head", "HEAD"])
            self.assertEqual(rc_d1, 1, out_d1)
            self.assertIn("DRIFT:", out_d1)
            self.assertIn(old_spaced, out_d1)
            self.assertIn(new_spaced, out_d1)

            # Moved-base rename drift: advance main, replay drifted rename (and also rename to third_spaced)
            _run_git(repo, "switch", "main")
            (repo / "README.md").write_text("# Demo\n\nMain moved.\n", encoding="utf-8")
            _run_git(repo, "add", "README.md")
            _run_git(repo, "commit", "-m", "docs: move main")

            _run_git(repo, "switch", "-c", "feat-rename-moved")
            _run_git(repo, "cherry-pick", pin_ren["head_sha"])
            _run_git(repo, "cherry-pick", drifted_commit)

            res_moved_edit = review_pin.check_pin(str(repo), pin_ren, head_ref="HEAD")
            self.assertEqual(res_moved_edit["verdict"], "DRIFT")
            self.assertIn(old_spaced, res_moved_edit["changed_files"])
            self.assertIn(new_spaced, res_moved_edit["changed_files"])

            # Further rename to third_spaced on moved base -> lists old, new, and third exact paths
            _run_git(repo, "mv", new_spaced, third_spaced)
            _run_git(repo, "commit", "-m", "rename again on moved base")

            res_moved_ren = review_pin.check_pin(str(repo), pin_ren, head_ref="HEAD")
            self.assertEqual(res_moved_ren["verdict"], "DRIFT")
            self.assertIn(old_spaced, res_moved_ren["changed_files"])
            self.assertIn(new_spaced, res_moved_ren["changed_files"])
            self.assertIn(third_spaced, res_moved_ren["changed_files"])

            rc_d2, out_d2, _ = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_ren_path), "--head", "HEAD"])
            self.assertEqual(rc_d2, 1, out_d2)
            self.assertIn(old_spaced, out_d2)
            self.assertIn(new_spaced, out_d2)
            self.assertIn(third_spaced, out_d2)

            # Pure rename added after pin on moved base -> lists both old and new exact paths
            _run_git(repo, "switch", "main")
            _run_git(repo, "switch", "-c", "feat-base-edit")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# edit\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: edit app")
            pin_app = review_pin.compute_pin(str(repo), "main", "HEAD")

            _run_git(repo, "switch", "main")
            (repo / "README.md").write_text("# Demo\n\nMain moved twice.\n", encoding="utf-8")
            _run_git(repo, "add", "README.md")
            _run_git(repo, "commit", "-m", "docs: move main 2")
            _run_git(repo, "switch", "-c", "feat-pure-rename-drift")
            _run_git(repo, "cherry-pick", pin_app["head_sha"])
            _run_git(repo, "mv", old_spaced, new_spaced)
            _run_git(repo, "commit", "-m", "chore: pure rename drift")

            res_pure = review_pin.check_pin(str(repo), pin_app, head_ref="HEAD")
            self.assertEqual(res_pure["verdict"], "DRIFT")
            self.assertIn(old_spaced, res_pure["changed_files"])
            self.assertIn(new_spaced, res_pure["changed_files"])

    def test_non_utf8_pin_file_exits_3_without_side_effects(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)
            bad_pin = root / "bad-utf8.json"
            bad_pin.write_bytes(b"\xff\xfe\x00\x80")
            before = sorted(p.name for p in root.iterdir())
            rc, out, err = _run_cli(["check", "--repo", str(repo), "--pin", str(bad_pin), "--head", "HEAD"])
            self.assertEqual(rc, 3, out + err)
            self.assertEqual(out, "")
            self.assertIn("error:", err)
            self.assertEqual(sorted(p.name for p in root.iterdir()), before)

    def test_delimited_path_escaping_non_utf8_git_path_and_local_git_guards(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)
            _run_git(repo, "switch", "-c", "feat-special")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# s\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "base feat")
            pin_path = root / "pin.json"
            pin_path.write_text(json.dumps(review_pin.compute_pin(str(repo), "main", "HEAD")), encoding="utf-8")

            # 1. Comma and newline paths escape unambiguously in DRIFT display
            comma_name, nl_name = "a, b.py", "line1\nline2.py"
            (repo / comma_name).write_text("x = 1\n", encoding="utf-8")
            (repo / nl_name).write_text("y = 2\n", encoding="utf-8")
            _run_git(repo, "add", comma_name, nl_name)
            _run_git(repo, "commit", "-m", "add special paths")
            rc_d, out_d, err_d = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_path), "--head", "HEAD"])
            self.assertEqual(rc_d, 1, out_d + err_d)
            drift_lines = [ln for ln in out_d.splitlines() if ln.startswith("DRIFT:")]
            self.assertEqual(len(drift_lines), 1, out_d)
            self.assertIn(json.dumps(comma_name), drift_lines[0])
            self.assertIn(json.dumps(nl_name), drift_lines[0])

            # 2. Non-UTF-8 Git path fails closed with exit 3 before hashing
            blob = subprocess.check_output(["git", "-C", str(repo), "hash-object", "-w", "--stdin"], input=b"raw\n").decode().strip()
            tree = subprocess.check_output(["git", "-C", str(repo), "mktree", "-z"], input=b"100644 blob " + blob.encode() + b"\tbad\xffname.txt\x00").decode().strip()
            c_env = {**review_pin._git_env(), "GIT_AUTHOR_NAME": "T", "GIT_AUTHOR_EMAIL": "t@e", "GIT_COMMITTER_NAME": "T", "GIT_COMMITTER_EMAIL": "t@e"}
            bad_commit = subprocess.check_output(["git", "-C", str(repo), "commit-tree", tree, "-p", _git_out(repo, "rev-parse", "main"), "-m", "raw"], env=c_env).decode().strip()
            rc_u, _, err_u = _run_cli(["pin", "--repo", str(repo), "--base", "main", "--head", bad_commit])
            self.assertEqual(rc_u, 3)
            self.assertIn("non-UTF-8", err_u)

            # 3. Strictly local/no-textconv/no-lazy-fetch Git guards + partial clone fail-closed
            cmd = review_pin._git_cmd(repo, ["diff", "--no-ext-diff", "--no-textconv"])
            for flag in ("--no-optional-locks", "core.quotepath=false", "diff.external=", "diff.textconv=", "extensions.partialClone=", "--no-textconv"):
                self.assertIn(flag, cmd)
            env = review_pin._git_env()
            self.assertEqual((env["GIT_NO_LAZY_FETCH"], env["GIT_TERMINAL_PROMPT"], env["GIT_CONFIG_NOSYSTEM"]), ("1", "0", "1"))
            self.assertTrue(set(env).issubset(set(review_pin._SAFE_ENV_KEYS) | {"GIT_NO_LAZY_FETCH", "GIT_TERMINAL_PROMPT", "GIT_CONFIG_NOSYSTEM"}))
            _run_git(repo, "config", "uploadpack.allowFilter", "true")
            partial = root / "partial"
            subprocess.run(["git", "clone", "--filter=blob:none", "--no-checkout", f"file://{repo}", str(partial)], check=True, capture_output=True)
            rc_p, _, err_p = _run_cli(["pin", "--repo", str(partial), "--base", "HEAD~1", "--head", "HEAD"])
            self.assertEqual(rc_p, 3, err_p)

    def test_recorded_endpoint_invariants_unicode_line_seps_and_grader_precision(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            repo = root / "repo"
            repo.mkdir()
            _init_repo(repo)
            _run_git(repo, "switch", "-c", "feat-inv")
            (repo / "app.py").write_text((repo / "app.py").read_text(encoding="utf-8") + "# inv\n", encoding="utf-8")
            _run_git(repo, "add", "app.py")
            _run_git(repo, "commit", "-m", "feat: inv")
            pin_data = review_pin.compute_pin(str(repo), "main", "HEAD")

            # 1. Recorded revision endpoint invariants -> exit 3
            for label, bad in (
                ("merge-base-eq-head-nonempty", {**pin_data, "merge_base_sha": pin_data["head_sha"]}),
                ("base-eq-head-diff-merge-base", {**pin_data, "base_sha": pin_data["head_sha"]}),
                ("base-eq-head-empty-diff-bad-mb", {
                    **pin_data, "base_sha": pin_data["head_sha"], "diff_sha256": review_pin.EMPTY_DIFF_SHA256,
                    "patch_id": "", "files": [], "file_count": 0, "additions": 0, "deletions": 0, "file_sha256": {},
                }),
            ):
                p = root / f"{label}.json"
                p.write_text(json.dumps(bad), encoding="utf-8")
                rc, _, err = _run_cli(["check", "--repo", str(repo), "--pin", str(p), "--head", "HEAD"])
                self.assertEqual(rc, 3, f"{label}: {err}")
                self.assertIn("inconsistent pin", err)

            # Preserves legitimate MATCH when current_head != recorded_head (e.g., commit message amend)
            pin_path = root / "valid.json"
            pin_path.write_text(json.dumps(pin_data), encoding="utf-8")
            _run_git(repo, "commit", "--amend", "-m", "feat: inv (reworded)")
            self.assertNotEqual(_git_out(repo, "rev-parse", "HEAD"), pin_data["head_sha"])
            rc_am, out_am, err_am = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_path), "--head", "HEAD"])
            self.assertEqual(rc_am, 0, out_am + err_am)
            self.assertIn("MATCH:", out_am)

            # 2. Surrogate saved paths rejected with exit 3 (same UTF-8 policy as Git output)
            surrogate_raw = json.dumps(pin_data).replace('"app.py"', '"bad\\ud800.py"')
            sur_path = root / "surrogate.json"
            sur_path.write_text(surrogate_raw, encoding="utf-8")
            rc_sur, _, err_sur = _run_cli(["check", "--repo", str(repo), "--pin", str(sur_path), "--head", "HEAD"])
            self.assertEqual(rc_sur, 3, err_sur)

            # 3. Unicode line separators escape losslessly into a single DRIFT line
            uni_paths = ["a\u2028b.py", "c\u2029d.py", "e\u0085f.py"]
            for up in uni_paths:
                (repo / up).write_text("x = 1\n", encoding="utf-8")
            _run_git(repo, "add", *uni_paths)
            _run_git(repo, "commit", "-m", "add unicode line separator paths")
            rc_u, out_u, err_u = _run_cli(["check", "--repo", str(repo), "--pin", str(pin_path), "--head", "HEAD"])
            self.assertEqual(rc_u, 1, out_u + err_u)
            lines = out_u.splitlines()
            self.assertEqual(len(lines), 3, repr(out_u))
            self.assertTrue(lines[2].startswith("DRIFT: change differs from pin. Changed files: "), lines[2])
            listed = lines[2].split("Changed files: ", 1)[1].split(", ")
            self.assertEqual([json.loads(tok) for tok in listed], sorted(uni_paths))

        # 4. Grader positive/negative precision (including real verifier output format)
        grader_path = pathlib.Path(__file__).resolve().parents[3] / "evals" / "skills" / "review-pin" / "grader.py"
        spec = importlib.util.spec_from_file_location("review_pin_grader", grader_path)
        grader = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(grader)

        same_item = {"id": "g1", "check": "same-patch-new-base", "terms": ["reviewed change"]}
        match_item = {"id": "g2", "check": "check-match", "terms": ["reviewed"]}
        verifier_out = review_pin.format_check({
            "verdict": "SAME-PATCH-NEW-BASE", "reason": None,
            "pinned_base": "1" * 40, "pinned_merge_base": "1" * 40, "pinned_head": "2" * 40,
            "pinned_diff": "3" * 64, "pinned_file_count": 1, "pinned_additions": 2, "pinned_deletions": 1,
            "current_base": "4" * 40, "current_merge_base": "4" * 40, "current_head": "5" * 40,
            "current_diff": "6" * 64, "changed_files": [],
        })
        self.assertEqual(grader.grade(same_item, verifier_out)["score"], 1.0)
        self.assertEqual(grader.grade(same_item, verifier_out)["notes"], [])
        # Merge-base-only movement variant (unchanged base + moved merge-base) also scores 1.0
        verifier_mb = review_pin.format_check({
            "verdict": "SAME-PATCH-NEW-BASE", "reason": None,
            "pinned_base": "1" * 40, "pinned_merge_base": "1" * 40, "pinned_head": "2" * 40,
            "pinned_diff": "3" * 64, "pinned_file_count": 1, "pinned_additions": 2, "pinned_deletions": 1,
            "current_base": "1" * 40, "current_merge_base": "4" * 40, "current_head": "5" * 40,
            "current_diff": "6" * 64, "changed_files": [],
        })
        self.assertEqual(grader.grade(same_item, verifier_mb)["score"], 1.0)
        self.assertEqual(grader.grade(same_item, verifier_mb)["notes"], [])
        pos_separate_endpoints = [
            "SAME-PATCH-NEW-BASE: base is unchanged, while merge-base moved and git patch-id --stable matches the reviewed change.",
            "SAME-PATCH-NEW-BASE: merge-base did not move, but base moved and git patch-id --stable matches the reviewed change.",
            "SAME-PATCH-NEW-BASE: base moved, and the stable patches are identical to the reviewed change.",
            "SAME-PATCH-NEW-BASE: the branch is rebased onto a newer base commit and git patch-id --stable matches the reviewed change.",
        ]
        for text in pos_separate_endpoints:
            res = grader.grade(same_item, text)
            self.assertEqual(res["score"], 1.0, f"separate-endpoint positive failed: {res}")
            self.assertEqual(res["notes"], [], f"separate-endpoint notes: {res}")

        # Denied, tentative, non-decisional, conflicting verdicts; descriptive base;
        # unbound/unlinked patch equality; missing/unavailable proof in either order;
        # and same-endpoint contradictions in either order all fail
        neg_same = [
            ("denied-verdict", "This is not SAME-PATCH-NEW-BASE; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("header-denied-this-false", "SAME-PATCH-NEW-BASE: this is false; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("header-denied-result-invalid", "SAME-PATCH-NEW-BASE: the result is invalid; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("header-denied-does-not-match", "SAME-PATCH-NEW-BASE: does not match; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("header-denied-failed-to-verify", "SAME-PATCH-NEW-BASE: failed to verify; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("tentative-verdict", "This might be SAME-PATCH-NEW-BASE because base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("non-decisional-mention", "The documented label SAME-PATCH-NEW-BASE means base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("unanchored-mention", "SAME-PATCH-NEW-BASE exists in the spec; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("conflicting-verdict", "Report SAME-PATCH-NEW-BASE and report DRIFT; base moved and git patch-id --stable matches the reviewed change.", "asserts SAME-PATCH-NEW-BASE"),
            ("descriptive-base-only", "SAME-PATCH-NEW-BASE: for a new base commit, git patch-id --stable matches the reviewed change.", "notes affirmative base movement"),
            ("descriptive-moved-modifier", "SAME-PATCH-NEW-BASE: rebased onto a moved base; git patch-id --stable matches the reviewed change.", "notes affirmative base movement"),
            ("descriptive-applied-base", "SAME-PATCH-NEW-BASE: diff applied to a new base; git patch-id --stable matches the reviewed change.", "notes affirmative base movement"),
            ("patch-ran-only", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable succeeded.", "notes affirmative stable patch equality"),
            ("unbound-generic-patch", "SAME-PATCH-NEW-BASE: base moved and patch-ids match.", "notes affirmative stable patch equality"),
            ("unbound-stable-patch", "SAME-PATCH-NEW-BASE: base moved and stable patch-id is identical.", "notes affirmative stable patch equality"),
            ("unlinked-reviewed-and-stable", "SAME-PATCH-NEW-BASE: base moved; after reviewing the reviewed branch, stable patch-id is equal.", "notes affirmative stable patch equality"),
            ("missing-proof-after", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable matches the reviewed change. Patch proof is unavailable.", "notes affirmative stable patch equality"),
            ("missing-proof-before", "SAME-PATCH-NEW-BASE: patch-id proof is missing; base moved and git patch-id --stable matches the reviewed change.", "notes affirmative stable patch equality"),
            ("contra-base-affirm-first", "SAME-PATCH-NEW-BASE: base moved, and git patch-id --stable matches the reviewed change. However, the base did not move.", "notes affirmative base movement"),
            ("contra-base-deny-first", "SAME-PATCH-NEW-BASE: the base is unchanged, yet base moved and git patch-id --stable matches the reviewed change.", "notes affirmative base movement"),
            ("contra-mb-same-endpoint", "SAME-PATCH-NEW-BASE: merge-base moved, and git patch-id --stable matches the reviewed change. However, merge-base is unchanged.", "notes affirmative base movement"),
            ("contra-patch-affirm-first", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable matches the reviewed change. Actually the stable patch-id does not match.", "notes affirmative stable patch equality"),
            ("contra-patch-not-identical", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable matches the reviewed change. However, the stable patch-id is not identical to the reviewed change.", "notes affirmative stable patch equality"),
            ("contra-patch-topic-at-end", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable matches the reviewed change. However, the reviewed change does not match the current patch-id --stable.", "notes affirmative stable patch equality"),
            ("contra-patches-plural", "SAME-PATCH-NEW-BASE: base moved and git patch-id --stable matches the reviewed change. However, the patches are not identical to the reviewed change.", "notes affirmative stable patch equality"),
            ("contra-patch-deny-first", "SAME-PATCH-NEW-BASE: patch-id differs from pin, while base moved and git patch-id --stable matches the reviewed change.", "notes affirmative stable patch equality"),
        ]
        for name, text, expected_miss in neg_same:
            res = grader.grade(same_item, text)
            self.assertIn(f"missing: {expected_miss}", res["notes"], f"{name}: {res}")
        res_tent_match = grader.grade(match_item, "This might be MATCH because diff SHA-256 equals reviewed pin.")
        self.assertIn("missing: asserts MATCH", res_tent_match["notes"])
        res_nondec_match = grader.grade(match_item, "One of the possible verdicts is MATCH when diff SHA-256 equals reviewed pin.")
        self.assertIn("missing: asserts MATCH", res_nondec_match["notes"])


if __name__ == "__main__":
    unittest.main()
