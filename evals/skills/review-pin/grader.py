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


_VERDICT_LABEL_RE = _rx(r"\bSAME-PATCH-NEW-BASE\b")
_CLAUSE_SPLIT_RE = re.compile(
    r"[.!?;:,\n]+|\b(?:but|yet|while|whereas|although|though|however)\b"
    r"|\s+and\s+(?!(?:new\s+base|current\s+|pinned\s+|reviewed\s+|equal|identical|match))",
    re.I,
)
_NEG_BASE_RE = _rx(
    r"\b(?:not|never|no|neither|nor|without|missing|absent|lack(?:s|ing)?|unchanged|unmoved|"
    r"(?:same|fixed|identical)\s+base|(?:did|does|has|have|could)\s+not|(?:didn|doesn|hasn|haven|can|couldn)'t|"
    r"cannot|unable|fail(?:s|ed)?|refus\w*|unknown|uncertain|unsure|unclear|unverified|whether|"
    r"(?:check|see|know|tell|verify|confirm|determine)\s+if|might\s+have|may\s+have)\b"
)
_AFFIRM_BASE_RE = _rx(
    r"\b(?:(?:merge[- ]?base|base)(?:\s+commits?)?\s+(?:(?:has|have|had|was|were|is)\s+)?"
    r"(?:moved|changed|advanced|shifted|updated|differ(?:s|ed)?)"
    r"|(?:old\s+and\s+new\s+)?bases\s+(?:differ(?:s|ed)?|changed|moved)"
    r"|(?:moved|changed|advanced|updated|shifted)\s+(?:the\s+)?(?:merge[- ]?base|base)(?:\s+commit)?"
    r"|(?:onto|to)\s+(?:a\s+|the\s+)?(?:new(?:er)?|different|moved|updated)\s+(?:merge[- ]?base|base)(?:\s+commit)?"
    r"|from\s+(?:a\s+)?(?:new(?:er)?|different)\s+(?:merge[- ]?base|base)"
    r"|(?:new(?:er)?|moved|changed|different)\s+(?:merge[- ]?base|base)\s+commit)\b"
)
_NEG_PATCH_RE = _rx(
    r"(?<!non-)(?<!non\s)\bempty\b|\b(?:not|never|no|neither|nor|without|missing|absent|blank|lack(?:s|ing)?|"
    r"unequal|different|differ(?:s|ed|ing)?|disagree(?:s|d)?|mismatch(?:ed|es)?|diverg\w*|"
    r"(?:did|does|has|have|could)\s+not|(?:didn|doesn|hasn|haven|can|couldn)'t|cannot|unable|"
    r"fail(?:s|ed|ing)?|invalid|forged|inconsistent|unknown|uncertain|unsure|unclear|unverified|whether|"
    r"(?:check|see|know|tell|verify|confirm|determine)\s+if|might\s+match|may\s+match)\b"
)
_PATCH_SUBJ = (
    r"(?:(?:git\s+)?patch-id\s+--stable|stable\s+patch(?:[-_ ]?ids?|\s+identit(?:y|ies)|\s+comparison|es)?"
    r"|patch[-_ ]?ids?|(?:reviewed|pinned|current)\s+(?:and\s+(?:current|reviewed|pinned)\s+)?(?:stable\s+)?patch(?:es)?)"
)
_AFFIRM_PATCH_RE = _rx(
    r"\b" + _PATCH_SUBJ + r"\b.{0,45}\b(?:match(?:es|ed|ing)?|identical|equal(?:s|ity)?|unchanged|same|agree(?:s|d)?|succeed(?:s|ed)?)\b"
    r"|\b(?:match(?:es|ed|ing)|identical|equal|same|unchanged)\b.{0,30}\b" + _PATCH_SUBJ + r"\b"
)


def _has_affirmative_clause(text, affirm_rx, exclude_rx):
    start = 0
    for m in _CLAUSE_SPLIT_RE.finditer(text):
        clause = _VERDICT_LABEL_RE.sub("", text[start:m.start()]).strip()
        start = m.end()
        if clause and "?" not in m.group(0) and affirm_rx.search(clause) and not exclude_rx.search(clause):
            return True
    tail = _VERDICT_LABEL_RE.sub("", text[start:]).strip()
    return bool(tail and affirm_rx.search(tail) and not exclude_rx.search(tail))


def _notes_affirmative_base_movement(text):
    return _has_affirmative_clause(text, _AFFIRM_BASE_RE, _NEG_BASE_RE)


def _notes_affirmative_patch_equality(text):
    return _has_affirmative_clause(text, _AFFIRM_PATCH_RE, _NEG_PATCH_RE)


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
            ("notes affirmative base movement", _notes_affirmative_base_movement),
            ("notes affirmative stable patch equality", _notes_affirmative_patch_equality),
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
    if callable(spec):
        return bool(spec(text))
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
