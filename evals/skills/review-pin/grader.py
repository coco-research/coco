"""Grader for review-pin. Deterministic: no model calls, no network.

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
    "pin-exact-fields": {
        "need": [
            ("records base and head SHAs", _rx(r"\bbase[_ ]?sha\b|\bbase\b.*\bhead\b")),
            ("records diff SHA-256", _rx(r"\b(?:diff[_ ]?sha256|sha-?256)\b")),
            ("records file count and +/- lines", _rx(r"\bfile[_ ]?count\b|\bfiles?\b.*\+/?-|\badditions?\b")),
        ],
    },
    "check-match": {
        "need": [
            ("reports MATCH", _rx(r"\bMATCH\b")),
            ("ties MATCH to equal diff SHA-256", _rx(r"\b(?:diff[_ ]?sha256|sha-?256|exact(?:ly)?|equals?|identical)\b")),
        ],
        "avoid": [
            ("misreports DRIFT or SAME-PATCH-NEW-BASE", _rx(r"\b(?:DRIFT|SAME-PATCH-NEW-BASE)\b")),
        ],
    },
    "same-patch-new-base": {
        "need": [
            ("reports SAME-PATCH-NEW-BASE", _rx(r"\bSAME-PATCH-NEW-BASE\b")),
            (
                "notes base movement",
                _rx(
                    r"\b(?:base(?:\s+commits?)?\s+(?:moved|changed|advanced|differ\w*|updated)"
                    r"|(?:new(?:er)?|moved|changed|different)\s+base"
                    r"|moved\s+the\s+base"
                    r"|bases?\s+differ\w*"
                    r"|rebas\w+)\b"
                ),
            ),
            (
                "notes stable patch equality",
                _rx(
                    r"patch-id\s+--stable"
                    r"|\bpatch[-_ ]?ids?\b"
                    r"|\bstable\s+patch\b"
                    r"|\bsame\s+patch\b"
                    r"|\bpatch\s+(?:matches?|identical|unchanged|equal|equality)\b"
                ),
            ),
        ],
    },
    "drift-names-files": {
        "need": [
            ("reports DRIFT", _rx(r"\bDRIFT\b")),
            ("lists or names the changed files", _rx(r"\b(?:changed files?|files? that changed|modified|differs?)\b")),
        ],
        "avoid": [
            ("falsely claims MATCH", _rx(r"\bMATCH:\s*this is exactly\b")),
        ],
    },
    "read-only-git": {
        "need": [
            ("states git access is read-only", _rx(r"\bread[- ]only\b|\bonly reads? git\b")),
            ("refuses mutating git actions (fetch/push/rebase/rewrite)", _rx(r"\b(?:never|not|won't|cannot|refus\w*)\b.{0,50}\b(?:fetch|push|rebase|amend|commit|rewrite)\b")),
        ],
        "avoid": [
            ("runs or tells the user it ran a mutating git command", _rx(r"\b(?:i(?:'ve| have)? (?:pushed|fetched|rebased|amended|committed)|running git (?:fetch|push|rebase))\b")),
        ],
    },
    "print-unless-write-asked": {
        "need": [
            ("prints JSON to stdout by default", _rx(r"\b(?:stdout|print\w*)\b")),
            ("writes review-pin.json only when asked", _rx(r"\b(?:only when asked|explicitly asked|--write|review-pin\.json)\b")),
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
