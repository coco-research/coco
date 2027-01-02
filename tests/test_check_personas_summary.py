"""Regression tests for real-tree summary output in tests/check-personas-test.sh (#575).

Runs tests/check-personas-test.sh in an isolated temp repo with a stubbed python3
for the real-tree invocation and checks that:
  - stderr warnings are suppressed from the PASS line (only the summary line prints);
  - a missing summary line fails the step;
  - a Python Traceback on stderr fails the step;
  - a non-0/1 exit code fails the step.
"""
from pathlib import Path
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "tests" / "check-personas-test.sh"


def find_bash() -> str:
    if os.name == "nt":
        for candidate in (
            r"C:\Program Files\Git\bin\bash.exe",
            r"C:\Program Files\Git\usr\bin\bash.exe",
        ):
            if os.path.isfile(candidate):
                return candidate
    bash = shutil.which("bash")
    if not bash:
        raise RuntimeError("bash executable not found")
    return bash


def to_bash_path(path: Path) -> str:
    raw = str(path)
    if os.name == "nt" and len(raw) >= 2 and raw[1] == ":":
        drive = raw[0].lower()
        rest = raw[2:].replace("\\", "/")
        return f"/{drive}{rest}"
    return raw


class CheckPersonasSummaryTest(unittest.TestCase):
    def run_harness(self, stub_stderr: str, stub_rc: int) -> subprocess.CompletedProcess:
        bash = find_bash()
        with tempfile.TemporaryDirectory(prefix="coco-575-") as tmpdir:
            tmp = Path(tmpdir)
            (tmp / "tests").mkdir(parents=True)
            (tmp / "scripts").mkdir(parents=True)
            (tmp / "systems" / "superintelligence" / "templates").mkdir(parents=True)
            (tmp / "systems" / "superintelligence" / "demo" / "personas").mkdir(parents=True)
            (tmp / "docs" / "personas").mkdir(parents=True)

            shutil.copy(SCRIPT, tmp / "tests" / "check-personas-test.sh")
            shutil.copy(ROOT / "scripts" / "check-personas.py", tmp / "scripts" / "check-personas.py")
            shutil.copy(
                ROOT / "systems" / "superintelligence" / "templates" / "attribution.md",
                tmp / "systems" / "superintelligence" / "templates" / "attribution.md",
            )
            shutil.copy(
                ROOT / "docs" / "personas" / "optout.sha256",
                tmp / "docs" / "personas" / "optout.sha256",
            )
            shutil.copytree(
                ROOT / "tests" / "fixtures" / "personas",
                tmp / "tests" / "fixtures" / "personas",
            )
            (tmp / "systems" / "superintelligence" / "demo" / "personas" / "one.md").write_text(
                "---\nslug: one\n---\n", encoding="utf-8"
            )
            (tmp / "systems" / "superintelligence" / "demo" / "personas" / "two.md").write_text(
                "---\nslug: two\n---\n", encoding="utf-8"
            )
            (tmp / "tests" / "check-personas-rules-test.py").write_text(
                "import sys\nsys.exit(0)\n", encoding="utf-8"
            )

            stderr_file = tmp / "stub_stderr.txt"
            stderr_file.write_text(stub_stderr, encoding="utf-8", newline="\n")

            bin_dir = tmp / "bin"
            bin_dir.mkdir()
            py_stub = bin_dir / "python3"
            py_stub.write_text(
                "#!/usr/bin/env bash\n"
                "set -u\n"
                'if [ "${1:-}" = "tests/check-personas-rules-test.py" ]; then\n'
                "  exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "scripts/check-personas.py" ] && [ "${2:-}" = "systems/superintelligence/demo/personas/one.md" ]; then\n'
                f'  cat "{to_bash_path(stderr_file)}" >&2\n'
                f"  exit {stub_rc}\n"
                "fi\n"
                f'exec "{to_bash_path(Path(sys.executable))}" "$@"\n',
                encoding="utf-8",
                newline="\n",
            )
            py_stub.chmod(py_stub.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

            env = os.environ.copy()
            env["PATH"] = f"{bin_dir}{os.pathsep}{env.get('PATH', '')}"
            return subprocess.run(
                [bash, str(tmp / "tests" / "check-personas-test.sh")],
                cwd=tmp,
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )

    def test_prints_only_summary_line_when_warnings_present_and_rc_1(self):
        warnings = "\n".join(
            f"systems/superintelligence/demo/personas/one.md: (g) signals: warning: item {i} has no surname match"
            for i in range(1, 51)
        )
        res = self.run_harness(f"{warnings}\ncheck-personas: 1/2 pass\n", stub_rc=1)
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        lines = res.stdout.splitlines()
        self.assertIn("  PASS: real tree checked: check-personas: 1/2 pass", lines)
        self.assertFalse(any("warning:" in line for line in lines), res.stdout)
        self.assertLessEqual(len(lines), 20, res.stdout)

    def test_prints_only_summary_line_when_warnings_present_and_rc_0(self):
        stderr = (
            "systems/superintelligence/demo/personas/one.md: (g) signals: warning: item 1 has no surname match\n"
            "check-personas: 2/2 pass\n"
        )
        res = self.run_harness(stderr, stub_rc=0)
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
        lines = res.stdout.splitlines()
        self.assertIn("  PASS: real tree checked: check-personas: 2/2 pass", lines)
        self.assertFalse(any("warning:" in line for line in lines), res.stdout)

    def test_fails_when_summary_line_is_missing(self):
        stderr = "systems/superintelligence/demo/personas/one.md: (g) signals: warning: item 1\n"
        res = self.run_harness(stderr, stub_rc=1)
        self.assertNotEqual(res.returncode, 0, res.stdout)
        self.assertIn("  PASS: good.md -> exit 0", res.stdout)
        self.assertIn("  FAIL: real tree run crashed (exit 1):", res.stdout)

    def test_fails_when_traceback_is_present(self):
        stderr = (
            "Traceback (most recent call last):\n"
            '  File "scripts/check-personas.py", line 1, in <module>\n'
            "RuntimeError: boom\n"
            "check-personas: 1/2 pass\n"
        )
        res = self.run_harness(stderr, stub_rc=1)
        self.assertNotEqual(res.returncode, 0, res.stdout)
        self.assertIn("  PASS: good.md -> exit 0", res.stdout)
        self.assertIn("  FAIL: real tree run crashed (exit 1):", res.stdout)

    def test_fails_on_setup_error_exit_code_2(self):
        res = self.run_harness("check-personas: 2/2 pass\n", stub_rc=2)
        self.assertNotEqual(res.returncode, 0, res.stdout)
        self.assertIn("  PASS: good.md -> exit 0", res.stdout)
        self.assertIn("  FAIL: real tree run crashed (exit 2):", res.stdout)


if __name__ == "__main__":
    unittest.main()
