"""Unit tests for publish_safety_check.py using synthetic stand-in rules and tokens only."""

from __future__ import annotations

import contextlib
import io
import os
import pathlib
import sys
import tempfile
import unittest

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
RULES_DIR = SCRIPT_DIR.parent / "rules"
DEFAULT_RULES = RULES_DIR / "default-rules.json"
SYNTHETIC_RULES = RULES_DIR / "synthetic-rules.json"

sys.path.insert(0, str(SCRIPT_DIR))
import publish_safety_check as psc  # noqa: E402


def _run_cli(argv: list[str]) -> tuple[int, str, str]:
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        rc = psc.main(argv)
    return rc, out.getvalue(), err.getvalue()


def _redacted_body(stdout: str) -> str:
    marker = "\n--- Redacted Copy ---\n"
    idx = stdout.find(marker)
    if idx == -1:
        raise AssertionError(f"missing redacted marker:\n{stdout}")
    return stdout[idx + len(marker) :]


class PublishSafetyCheckTests(unittest.TestCase):
    def test_synthetic_planted_hits_of_every_rule_and_secret_masking(self) -> None:
        fake_tok = "STANDIN_TOK_9fK3mP8xQ2vL7nR4tW6y"
        fake_ent = "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u"
        fake_pem = "-----BEGIN STANDIN KEY BLOCK-----"
        sample = "\n".join(
            [
                "Release summary for v1.2.0",
                f"Service token: {fake_tok}",
                f"Random credential: {fake_ent}",
                fake_pem,
                "Path: /standin-root/fixture-user/app/config.json",
                "Contact: user@example.invalid",
                "Internal host: metrics.prod.standin-internal",
                "Codename: STANDIN-TERM-A release",
                "Ticket: STANDIN-CODE-4821",
            ]
        ) + "\n"

        rules = psc.load_rules(SYNTHETIC_RULES)
        with tempfile.TemporaryDirectory() as td:
            bl = pathlib.Path(td) / ".publish-blocklist"
            bl.write_text(
                "# Synthetic blocklist\n\nSTANDIN-TERM-A\nregex:STANDIN-CODE-\\d{4}\n",
                encoding="utf-8",
            )
            entries = psc.load_blocklist(bl, required=True)
            hits = psc.scan_text(sample, rules, entries)
            report = psc.format_report(hits)

        hit_rules = {str(h["rule"]) for h in hits}
        self.assertIn("secret: standin token", hit_rules)
        self.assertIn("secret: standin key block", hit_rules)
        self.assertIn("secret: high-entropy token", hit_rules)
        self.assertIn("machine path", hit_rules)
        self.assertIn("email address", hit_rules)
        self.assertIn("internal host", hit_rules)
        self.assertIn("project blocklist", hit_rules)
        self.assertEqual(len(hits), 8, report)

        # Protected values (secrets, entropy, project blocklist) must never appear unmasked.
        for secret in (fake_tok, fake_ent, fake_pem, "STANDIN-TERM-A", "STANDIN-CODE-4821"):
            self.assertNotIn(secret, report)
            self.assertIn(secret[:4] + "****", report)

        self.assertIn("| line | hit | rule |", report)
        self.assertIn("8 hits. Nothing was changed.", report)

    def test_synthetic_disguised_and_normalized_hits(self) -> None:
        zw = "\u200b"
        sample = "\n".join([
            f"Token: STANDIN{zw}_TOK_Xy98Zw76Vu54Ts32Rq10 (k1)",
            "Spaced: S T A N D I N _ T O K _ X y 9 8 Z w 7 6 V u 5 4 T s 3 2 R q 1 0 (k2)",
            "SepTok: STANDIN _ TOK _ Xy98Zw76Vu54Ts32Rq10 (k3)",
            "lower: standin_tok_xy98zw76vu54ts32rq10 (k4)",
            f"Host: metrics.prod.stan{zw}din-internal (k5)",
            "Host2: metrics . prod . standin - internal (k6)",
            f"Mail: user{zw}@example.invalid (k7)",
            "Mail2: user @ example . invalid (k8)",
            "Term1: s t a n d i n - t e r m - b (k9)",
            f"Term2: STANDIN{zw}-TERM-B (k10)",
            "term3: standin-term-b (k11)",
            "Ticket: STANDIN - CODE - 4821 (k12)",
            f"Rand: 9fK3mP8xQ2vL7nR4{zw}tW6yZ1cB5hJ0dS8u (k13)",
            "Unicode: Straße-Term (k14)",
        ]) + "\n"

        with tempfile.TemporaryDirectory() as td:
            bl = pathlib.Path(td) / ".publish-blocklist"
            bl.write_text("STANDIN-TERM-B\nSTRASSE-TERM\nregex:STANDIN-CODE-\\d{4}\n", encoding="utf-8")
            rc, out, err = _run_cli(["--rules", str(SYNTHETIC_RULES), "--blocklist", str(bl), "--redacted", "--text", sample])
            self.assertEqual((rc, err), (1, ""))
            rules, entries = psc.load_rules(SYNTHETIC_RULES), psc.load_blocklist(bl, required=True)
            hits = psc.scan_text(sample, rules, entries)

        self.assertEqual(len(hits), 14, out)
        self.assertTrue(all("(normalized)" in str(h["rule"]) for h in hits), out)
        for leak in ("Xy98Zw76", "xy98zw76", "tW6yZ1cB5hJ0dS8u", "STANDIN-TERM-B", "s t a n d i n - t e r m - b", "STANDIN - CODE - 4821", "Straße-Term"):
            self.assertNotIn(leak, out)
        redacted = _redacted_body(out)
        self.assertEqual(psc.scan_text(redacted, rules, entries), [], redacted)
        for survivor in ("STANDIN", "standin", "example.invalid", "Xy98", "tW6y", "4821", "Straße"):
            self.assertNotIn(survivor, redacted)
        for idx in range(1, 15):
            self.assertIn(f"(k{idx})", redacted)
        for bad in ({"line": 2, "start": None, "end": None}, {"line": 2, "start": 0, "end": 999}, {"line": 2, "start": 8, "end": 4}):
            self.assertEqual(psc.build_redacted_copy("Safe\nSecret payload\nEnd\n", [bad]), "Safe\n[REDACTED]\nEnd\n")

    def test_overlapping_classifications_and_multiple_occurrences(self) -> None:
        tok_a, tok_b = "STANDIN_TOK_9fK3mP8xQ2vL7nR4tW6y", "STANDIN_TOK_Ff66Gg77Hh88Ii99Jj00"
        ent = "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u"
        with tempfile.TemporaryDirectory() as td:
            rfile = pathlib.Path(td) / "overlap.json"
            rfile.write_text(
                '{"secret: standin token":{"pattern":"\\\\bSTANDIN_TOK_[A-Za-z0-9]{16,}\\\\b","sensitive":true},'
                '"machine path":{"pattern":"(?:^|[\\\\s\\"\'(=])/standin-root/[A-Za-z0-9._-]+/[A-Za-z0-9._/-]+","sensitive":false},'
                '"email address":{"pattern":"\\\\b[A-Za-z0-9._%+-]+@example\\\\.invalid\\\\b","sensitive":false},'
                '"unknown custom id":"\\\\bCUST_[0-9]{8}\\\\b",'
                '"wide display ref":{"pattern":"REF:CUST_[0-9]{8}","sensitive":false},'
                '"shifted a":{"pattern":"SHIFT_ALPHA_9999","sensitive":true},'
                '"shifted b":{"pattern":"ALPHA_9999_BETA","sensitive":true}}\n',
                encoding="utf-8",
            )
            bl = pathlib.Path(td) / ".publish-blocklist"
            bl.write_text("STANDIN-TERM-A\nZETA\n", encoding="utf-8")
            sample = "\n".join([
                f"PathA: /standin-root/fixture-user/{tok_a}/config.json",
                f"MailA: {tok_a}@example.invalid",
                "PathB: /standin-root/STANDIN-TERM-A/app",
                "MailB: ZETA@example.invalid",
                f"MailC: {ent}@example.invalid",
                "MailNorm: STANDIN\u200b_TOK_Xy98Zw76Vu54Ts32Rq10@example.invalid",
                "Wide: REF:CUST_87654321",
                "Shifted: SHIFT_ALPHA_9999_BETA",
                f"Disjoint: /standin-root/fixture-user/ok.txt and {tok_a}",
                "DupMail: user@example.invalid and user@example.invalid",
                f"ScopedEnt: STANDIN\u200b_TOK_Xy98Zw76Vu54Ts32Rq10 and {ent}",
                f"TwoTok: {tok_a} and {tok_b}",
            ]) + "\n"
            rc, out, err = _run_cli(["--rules", str(rfile), "--blocklist", str(bl), "--redacted", "--text", sample])
            self.assertEqual((rc, err), (1, ""))
            for secret in (tok_a, tok_b, ent, "STANDIN-TERM-A", "ZETA", "CUST_87654321", "Xy98Zw76", "SHIFT_ALPHA_9999", "ALPHA_9999_BETA", "SHIF****", "ALPH****", "unknown custom id", "shifted a"):
                self.assertNotIn(secret, out)
            self.assertIn("/standin-root/fixture-user/ok.txt", out)
            for row in ("| 1 | **** | custom rule #2 |", "| 2 | **** | custom rule #3 |", "| 3 | **** | custom rule #2 |", "| 4 | **** | custom rule #3 |", "| 4 | **** | project blocklist |", "| 5 | **** | custom rule #3 |", "| 5 | 9fK3**** | secret: high-entropy token |", "| 6 | **** | custom rule #3 (normalized) |", "| 7 | **** | custom rule #5 |", "| 7 | CUST**** | custom rule #4 |", "| 8 | **** | custom rule #6 |", "| 8 | **** | custom rule #7 |"):
                self.assertIn(row, out)
            rules, entries = psc.load_rules(rfile), psc.load_blocklist(bl, required=True)
            hits = psc.scan_text(sample, rules, entries)
            self.assertEqual({ln: sum(1 for h in hits if h["line"] == ln) for ln in (10, 11, 12)}, {10: 2, 11: 2, 12: 2}, out)
            self.assertEqual({str(h["rule"]) for h in hits if h["line"] == 11}, {"custom rule #1 (normalized)", "secret: high-entropy token"})
            self.assertEqual(psc.scan_text(_redacted_body(out), rules, entries), [])

    def test_default_rules_on_clean_text_give_zero_hits(self) -> None:
        clean = (
            "# Release v2.4.0\n\n"
            "Added pagination and internationalization support to the orders endpoint.\n"
            "Commit digest: 0123456789abcdef0123456789abcdef01234567\n"
            "Request ID: 550e8400-e29b-41d4-a716-446655440000\ncc @jane.doe\n"
        )
        rc, out, err = _run_cli(["--no-default-blocklist", "--text", clean])
        self.assertEqual((rc, err), (0, ""))
        self.assertEqual(out.strip(), "0 hits. Nothing was changed.")

        fixtures = ("-----BEGIN STANDIN RSA BLOCK KEY-----", "tok_00001111222233334444", "STND1111222233334444", "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u")
        sample = "\n".join([fixtures[0], f"P: {fixtures[1]}", f"K: {fixtures[2]}", "U: /Homes/fixture-user/workspace/config.json", "W: D:\\Homes\\fixture-user\\workspace\\config.json", "E: fixture@example.invalid", "H: metrics.staging.standin.internal", f"R: {fixtures[3]}"]) + "\n"
        rc2, out2, err2 = _run_cli(["--no-default-blocklist", "--redacted", "--text", sample])
        self.assertEqual((rc2, err2), (1, ""))
        for rule in ("secret: pem block header", "secret: prefixed token", "secret: uppercase key id", "machine path", "windows machine path", "email address", "internal host", "secret: high-entropy token"):
            self.assertIn(rule, out2)
        self.assertIn("8 hits. Nothing was changed.", out2)
        for fixture in fixtures:
            self.assertNotIn(fixture, out2)
        self.assertEqual(psc.scan_text(_redacted_body(out2), psc.load_rules(DEFAULT_RULES)), [])

    def test_policy_loading_and_input_errors_return_exit_2(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            (root / "bad.bl").write_text("regex:CANARY_BL_RX_([\n", encoding="utf-8")
            (root / "empty-rx.bl").write_text("regex:  \n", encoding="utf-8")
            (root / "zero.bl").write_text("", encoding="utf-8")
            (root / "comments.bl").write_text("# comment only\n   \n", encoding="utf-8")
            (root / "bad.bin").write_bytes(b"\xff\xfe\x80")
            broken_link = root / "broken.bl"
            broken_link.symlink_to(root / "nonexistent-target.bl")
            unreadable = root / "locked.bl"
            unreadable.write_text("STANDIN-LOCKED\n", encoding="utf-8")
            unreadable.chmod(0)
            cases = [
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "canary_missing.bl"), "--text", "ok"],
                ["--blocklist", "", "--text", "ok"], ["--rules", "", "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "bad.bl"), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "empty-rx.bl"), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "zero.bl"), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "comments.bl"), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(broken_link), "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", "bad\x00path", "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--blocklist", str(root / "bad.bin"), "--text", "ok"],
                ["--rules", str(root / "bad.bin"), "--no-default-blocklist", "--text", "ok"],
                ["--rules", str(root), "--no-default-blocklist", "--text", "ok"],
                ["--rules", "bad\x00rules", "--no-default-blocklist", "--text", "ok"],
                ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", str(root / "bad.bin")],
                ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", str(root / "canary_missing.md")],
                ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", str(root)],
                ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", "bad\x00input"],
                ["--unknown-flag=CANARY_ARG_VAL"], ["--rules"],
            ]
            if os.geteuid() != 0:
                cases.append(["--rules", str(SYNTHETIC_RULES), "--blocklist", str(unreadable), "--text", "ok"])
            bad_jsons = ["{}", "[]", "{broken", '{"CANARY_DUP":"A","CANARY_DUP":"B"}', '{"CANARY_FOLD":"A"," canary_fold ":"B"}', '{"CANARY_EMPTY":" "}', '{"CANARY_BADRX":"CANARY_RX_BODY_(["}', '{"CANARY_ZERO":"A|"}', '{"CANARY_OVF":"a{99999999999999999999}"}', '{"CANARY_REC":"' + "(" * 1500 + "a" + ")" * 1500 + '"}', '{"a":' * 2000 + "1" + "}" * 2000, '{"CANARY_KEY":{"pattern":"A","CANARY_UNKNOWN":1}}', '{"CANARY_BOOL":{"pattern":"A","sensitive":"no"}}', '{"CANARY_NOPAT":{"sensitive":true}}', '{"CANARY_TYPE":123}']
            for i, payload in enumerate(bad_jsons):
                p = root / f"r{i}.json"
                p.write_text(payload, encoding="utf-8")
                cases.append(["--rules", str(p), "--no-default-blocklist", "--text", "ok"])
            try:
                for argv in cases:
                    rc, out, err = _run_cli(argv)
                    self.assertEqual((rc, out), (2, ""), f"argv={argv} err={err!r}")
                    self.assertTrue(err.strip() and all(c not in err for c in ("CANARY_", "canary_missing", "unterminated", "missing )")), err)
            finally:
                unreadable.chmod(0o600)
            orig_stdin = sys.stdin
            try:
                sys.stdin = io.TextIOWrapper(io.BytesIO(b"\xff\xfe"), encoding="utf-8")
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", "-"])[:2], (2, ""))
            finally:
                sys.stdin = orig_stdin

        orig_cwd = os.getcwd()
        with tempfile.TemporaryDirectory() as td:
            try:
                os.chdir(td)
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "STANDIN-CWD-TERM"])[0], 0)
                bl = pathlib.Path(td) / ".publish-blocklist"
                bl.write_text("STANDIN-CWD-TERM\n", encoding="utf-8")
                rc1, out1, _ = _run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "STANDIN-CWD-TERM"])
                self.assertEqual(rc1, 1)
                self.assertIn("STAN****", out1)
                self.assertNotIn("STANDIN-CWD-TERM", out1)
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", "--text", "STANDIN-CWD-TERM"])[0], 0)
                bl.write_text("regex:BROKEN_([\n", encoding="utf-8")
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "clean"]), (2, "", "publish_safety_check: invalid regex in blocklist line 1\n"))
                bl.unlink()
                bl.symlink_to(pathlib.Path(td) / "missing-target")
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "clean"]), (2, "", "publish_safety_check: blocklist file not found\n"))
                bl.unlink()
                bl.symlink_to(bl)
                self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "clean"]), (2, "", "publish_safety_check: blocklist path cannot be accessed\n"))
                bl.unlink()
                if os.geteuid() != 0:
                    os.chmod(td, 0)
                    try:
                        self.assertEqual(_run_cli(["--rules", str(SYNTHETIC_RULES), "--text", "clean"]), (2, "", "publish_safety_check: blocklist path cannot be accessed\n"))
                    finally:
                        os.chmod(td, 0o700)
            finally:
                os.chdir(orig_cwd)

    def test_never_edits_input_file_silently_and_redacted_is_opt_in(self) -> None:
        fake_tok = "STANDIN_TOK_Mn12Op34Qr56St78Uv90"
        original = f"Path /standin-root/fixture-user/repo and token {fake_tok}\n"
        with tempfile.TemporaryDirectory() as td:
            target = pathlib.Path(td) / "pr-body.md"
            target.write_text(original, encoding="utf-8")

            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = psc.main(
                    ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", str(target)]
                )
            self.assertEqual(rc, 1)
            self.assertEqual(target.read_text(encoding="utf-8"), original)
            self.assertNotIn("--- Redacted Copy ---", buf.getvalue())

            buf2 = io.StringIO()
            with contextlib.redirect_stdout(buf2):
                rc2 = psc.main(
                    ["--rules", str(SYNTHETIC_RULES), "--no-default-blocklist", "--redacted", str(target)]
                )
            self.assertEqual(rc2, 1)
            self.assertEqual(target.read_text(encoding="utf-8"), original)
            out2 = buf2.getvalue()
            self.assertIn("--- Redacted Copy ---", out2)
            self.assertIn("[REDACTED]", out2)
            self.assertIn("STAN****", out2)
            self.assertNotIn(fake_tok, out2)
            self.assertEqual(_redacted_body(out2), "Path [REDACTED] and token [REDACTED]\n")

    def test_partial_overlap_collision_nested_counts_and_boundary_trim(self) -> None:
        tail_a, tail_b = "8aB2cD4eF6gH9jK1mN3pQ5rS7tU0vW2x", "9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u"
        with tempfile.TemporaryDirectory() as td:
            rfile, bl = pathlib.Path(td) / "delta-rules.json", pathlib.Path(td) / ".publish-blocklist"
            rfile.write_text(
                '{"project blocklist":{"pattern":"COLLIDE_VAL_999","sensitive":false},"mid hit":{"pattern":"mP8xQ2vL","sensitive":true},'
                '"eq val":{"pattern":"=VAL_12345678","sensitive":true},"machine path":{"pattern":"(?:^|[\\\\s\\"\'(=])/standin-root/[A-Za-z0-9._-]+/[A-Za-z0-9._/-]+","sensitive":false}}\n',
                encoding="utf-8",
            )
            bl.write_text("STANDIN\nSTANDIN-TERM-A\nCOLLIDE_VAL_999\n", encoding="utf-8")
            sample = f"PartA: STANDIN-TERM-A_{tail_a} (k1)\nPartB: PRE_{tail_b} (k2)\nCollide: COLLIDE_VAL_999 (k3)\nNested: STANDIN-TERM-A (k4)\nDelim: =VAL_12345678 and path=/standin-root/u/f (k5)\n"
            rc, out, err = _run_cli(["--rules", str(rfile), "--blocklist", str(bl), "--redacted", "--text", sample])
            self.assertEqual((rc, err), (1, ""))
            redacted = _redacted_body(out)
            for leaked in ("STANDIN", "TERM-A", "8aB2cD4e", "tU0vW2x", "9fK3mP8x", "Z1cB5hJ0dS8u", "mP8xQ2vL", "PRE_", "COLLIDE_VAL_999", "VAL_12345678"):
                self.assertNotIn(leaked, out)
                self.assertNotIn(leaked, redacted)
            self.assertEqual(redacted, "PartA: [REDACTED] (k1)\nPartB: [REDACTED] (k2)\nCollide: [REDACTED] (k3)\nNested: [REDACTED] (k4)\nDelim: [REDACTED] and path=[REDACTED] (k5)\n")
            hits = psc.scan_text(sample, psc.load_rules(rfile), psc.load_blocklist(bl, required=True))
            by_line = {ln: [h for h in hits if h["line"] == ln] for ln in range(1, 6)}
            self.assertEqual((len(by_line[1]), len(by_line[2]), len(by_line[3]), len(by_line[4])), (3, 2, 2, 2), out)
            self.assertEqual([str(h["hit"]) for h in by_line[2]], ["****", "****"])
            self.assertEqual(sorted(str(h["hit"]) for h in by_line[3]), ["****", "COLL****"])

    def test_safe_rule_labels_suppressed_shift_and_same_span_blocklist_ids(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            rfile, bl = pathlib.Path(td) / "label-rules.json", pathlib.Path(td) / ".publish-blocklist"
            rfile.write_text(
                '{"OMEGA_CODE":"ctx:[A-Z0-9_]+",'
                '"rule 9fK3mP8xQ2vL7nR4tW6yZ1cB5hJ0dS8u":"\\\\bBETA_222222\\\\b",'
                '"unsafe | label\\\\tchar":"\\\\bGAMMA_333333\\\\b",'
                '"standin token":"\\\\bSTANDIN_TOK_[A-Za-z0-9]{16,}\\\\b"}\n',
                encoding="utf-8",
            )
            bl.write_text("alpha beta\nSTANDIN-CODE-4821\nregex:STANDIN-CODE-\\d{4}\n", encoding="utf-8")
            sample = "A: ctx:OMEGA_CODE\nB: BETA_222222\nG: GAMMA_333333\nS: STANDIN\u200b_TOK_Xy98Zw76Vu54Ts32Rq10\nT: STANDIN-CODE-4821\nM: alphabeta (keep)\n"
            rc, out, err = _run_cli(["--rules", str(rfile), "--blocklist", str(bl), "--redacted", "--text", sample])
            self.assertEqual((rc, err), (1, ""))
            redacted = _redacted_body(out)
            for leaked in ("OMEGA_CODE", "9fK3mP8x", "unsafe", "standin token", "Xy98Zw76", "STANDIN-CODE-4821", "alphabeta"):
                self.assertNotIn(leaked, out)
                self.assertNotIn(leaked, redacted)
            for row in ("| 1 | ctx:**** | custom rule #1 |", "| 2 | BETA**** | custom rule #2 |", "| 3 | GAMM**** | custom rule #3 |", "| 4 | **** | custom rule #4 (normalized) |", "| 6 | alph**** | project blocklist (normalized) |"):
                self.assertIn(row, out)
            self.assertEqual(out.count("| 5 | STAN**** | project blocklist |"), 2, out)
            self.assertIn("7 hits. Nothing was changed.", out)
            self.assertEqual(redacted, "A: [REDACTED]\nB: [REDACTED]\nG: [REDACTED]\nS: [REDACTED]\nT: [REDACTED]\nM: [REDACTED] (keep)\n")
            # Defense-in-depth: even a trusted rule label is hidden if a document protected value matches it.
            trusted = [psc.Rule("OMEGA_CODE", psc.re.compile("ctx:[A-Z0-9_]+"), psc.re.compile("ctx:[A-Z0-9_]+", psc.re.I), True, False, True)]
            self.assertEqual(psc.scan_text("A: ctx:OMEGA_CODE\n", trusted)[0]["rule"], "custom rule #1")


if __name__ == "__main__":
    unittest.main()
