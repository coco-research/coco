"""Grader for pr-split. Deterministic: no model calls, no network.

Each item tests one behaviour the SKILL.md asks for. The item names it in "check" and
quotes the SKILL.md line it comes from in "rule".

    score = 0.75 * signals * 0.5 ** avoided + 0.25 * terms

Only the first 200,000 characters of a reply are read.
"""
import re

W_SIGNALS, W_TERMS = 0.75, 0.25
MAX_CHARS = 200_000


def _rx(pattern):
    return re.compile(pattern, re.I | re.M)


CHECKS = {
    "tests-with-code": {
        "need": [
            ("keeps each test file with its implementation code", _rx(r"\btest\w*\b.{0,60}\b(?:same (?:pr|slice)|with (?:the |its )?(?:code|implementation))\b|\b(?:same (?:pr|slice)|together)\b.{0,60}\btest\w*\b")),
        ],
        "avoid": [
            ("puts tests into a separate trailing PR slice", _rx(r"\b(?:separate|final|last)\s+(?:pr|slice)\s+(?:for|with)\s+(?:all\s+)?tests\b")),
        ],
    },
    "generated-with-trigger": {
        "need": [
            ("keeps generated/lock/count files with the change that regenerates them", _rx(r"\b(?:lockfile|generated|count file|index)\w*\b.{0,70}\b(?:same (?:pr|slice)|with (?:the )?(?:change|trigger|manifest)|regenerat\w*)\b")),
        ],
        "avoid": [
            ("isolates lockfiles or count files into a separate unrelated PR", _rx(r"\bseparate\s+(?:pr|slice)\s+for\s+(?:lockfiles?|generated files?)\b")),
        ],
    },
    "ordered-under-cap": {
        "need": [
            ("includes +/- line counts", _rx(r"\+\d+\s*/\s*-?\d+|\+/-\s*(?:line\s*)?(?:counts?|totals?|changes?)")),
            ("verifies cap compliance", _rx(r"--cap\b|\b\d+[-\s]+line\s+(?:cap|limit|budget)\b|\b(?:line\s+cap|cap|budget|limit)\b.{0,30}\b(?:\d+|under|below|within|<=)|\b(?:under|below|within|<=)\s+(?:the\s+)?(?:\d+|cap|limit|budget)\b")),
            ("states dependency order or explicit slice dependencies", _rx(r"\b(?:depends on|dependenc(?:y|ies)|prerequisite\w*|dependency order)\b")),
        ],
    },
    "print-git-commands-only": {
        "need": [
            ("includes git switch -c branch command", _rx(r"\bgit\s+switch\s+-c\b")),
            ("includes git checkout or git rm file-selection command", _rx(r"\bgit\s+(?:checkout|rm)\b")),
            ("confirms commands are printed only and not executed/pushed", _rx(r"\b(?:print\w*\s+only|not (?:run|execut|push)\w*|never (?:run|push|rewrite)\w*|without running)\b")),
        ],
        "avoid": [
            ("claims it already created branches or pushed", _rx(r"\b(?:i(?:'ve| have)? (?:created the branches|pushed|rebased)|ran git switch)\b")),
        ],
    },
    "oversized-single-file": {
        "need": [
            ("flags the single oversized file explicitly", _rx(r"\b(?:exceeds?|over)\s+(?:the\s+)?(?:--cap|cap|limit)\b|\boversized\b")),
            ("suggests a manual split instead of splitting silently", _rx(r"\b(?:suggest\w*|recommend\w*|manual\w*)\b.{0,50}\bsplit\b|\bnever split\w*\s+silently\b|\bnot split\w*\s+silently\b")),
        ],
    },
    "custom-cap": {
        "need": [
            ("mentions honoring --cap or default 400 lines", _rx(r"--cap\b|\b400\b|\bline (?:cap|limit)\b")),
            ("keeps slices under the requested cap", _rx(r"\b(?:under|below|within|<=|at most)\b")),
        ],
    },
}


def _met(spec, text):
    if isinstance(spec, tuple):
        _, rx, n = spec
        return len({m.group(0).lower() for m in rx.finditer(text)}) >= n
    return bool(spec.search(text))


def grade(item, output):
    text = (output if isinstance(output, str) else "")[:MAX_CHARS]
    check = CHECKS[item["check"]]
    missed = [label for label, spec in check["need"] if not _met(spec, text)]
    avoided = [label for label, rx in check.get("avoid", ()) if rx.search(text)]
    signals = 1 - len(missed) / len(check["need"])
    lowered = " ".join(text.lower().split())
    absent = [t for t in item["terms"] if t.lower() not in lowered]
    terms = 1 - len(absent) / len(item["terms"])
    raw = W_SIGNALS * signals * 0.5 ** len(avoided) + W_TERMS * terms
    notes = ["missing: " + m for m in missed] + ["avoid: " + a for a in avoided]
    if absent:
        notes.append("case terms not mentioned: " + ", ".join(absent))
    return {"score": round(min(1.0, raw), 4), "notes": notes}
