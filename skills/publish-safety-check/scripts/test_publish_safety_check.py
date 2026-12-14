"""Unit tests for publish_safety_check.py using synthetic stand-in rules and tokens only."""

from __future__ import annotations

import contextlib
import io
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
            entries = psc.load_blocklist(bl)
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

        # Secret masking: full secret values must never appear in report output
        for secret in (fake_tok, fake_ent, fake_pem):
            self.assertNotIn(secret, report)
            self.assertIn(secret[:4] + "****", report)

        self.assertIn("| line | hit | rule |", report)
        self.assertIn("8 hits. Nothing was changed.", report)

    def test_synthetic_disguised_and_normalized_hits(self) -> None:
        zw = "\u200b"
        disguised_tok = f"STANDIN{zw}_TOK_Xy98Zw76Vu54Ts32Rq10"
        sample = "\n".join(
            [
                f"Token: {disguised_tok}",
                f"Host: metrics.prod.stan{zw}din-internal",
                f"Mail: user{zw}@example.invalid",
                "Term1: s t a n d i n - t e r m - b",
                f"Term2: STANDIN{zw}-TERM-B",
            ]
        ) + "\n"

        rules = psc.load_rules(SYNTHETIC_RULES)
        entries = [("literal", "STANDIN-TERM-B", None)]
        hits = psc.scan_text(sample, rules, entries)
        report = psc.format_report(hits)

        self.assertEqual(len(hits), 5, report)
        self.assertTrue(all("(normalized)" in str(h["rule"]) for h in hits), report)
        self.assertNotIn("Xy98Zw76", report)
        self.assertIn("stan****", report)

    def test_default_rules_on_clean_text_give_zero_hits(self) -> None:
        clean = (
            "# Release v2.4.0\n\n"
            "Added pagination support to the orders endpoint and improved error messages.\n"
            "Commit digest: 0123456789abcdef0123456789abcdef01234567\n"
            "Request ID: 550e8400-e29b-41d4-a716-446655440000\n"
        )
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = psc.main(["--rules", str(DEFAULT_RULES), "--no-default-blocklist", "--text", clean])
        self.assertEqual(rc, 0)
        self.assertEqual(buf.getvalue().strip(), "0 hits. Nothing was changed.")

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


if __name__ == "__main__":
    unittest.main()
