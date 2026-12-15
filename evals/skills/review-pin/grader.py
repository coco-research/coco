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
_ANY_VERDICT_RE = re.compile(r"\b(SAME-PATCH-NEW-BASE|MATCH|DRIFT)\b")
_CLAUSE_SPLIT_RE = re.compile(
    r"[.!?;,\n]+|\b(?:but|yet|while|whereas|although|though|however)\b"
    r"|(?=\b(?:rather\s+than|instead\s+of)\b)"
    r"|\s+and\s+(?!(?:new\s+base|current\s+|pinned\s+|reviewed\s+|recorded\s+|saved\s+|equal|identical|match))",
    re.I,
)
_HEDGE_WORDS = (
    r"might|may|maybe|perhaps|possibly|probably|likely|could\s+be|tentative\w*|"
    r"unknown|uncertain|unsure|unclear|unverified|whether|"
    r"(?:check|see|know|tell|verify|confirm|determine)\s+if"
)
_DENY_OR_HEDGE_VERDICT_RE = _rx(
    r"\b(?:not|never|no|neither|nor|without|isn't|aren't|wasn't|weren't|don't|doesn't|didn't|"
    r"cannot|can't|couldn't|won't|wouldn't|shouldn't|unable|fail(?:s|ed)?|refus\w*|avoid|reject\w*|"
    r"rather\s+than|instead\s+of|dismiss\w*|misreport\w*|falsely|" + _HEDGE_WORDS + r")\b"
)
_DIRECT_DENY_PREFIX_RE = _rx(
    r"\b(?:not|isn't|aren't|wasn't|weren't|never|do\s+not|don't|cannot|can't|would\s+not|should\s+not)\b"
)
_NON_DECISIONAL_VERDICT_RE = _rx(
    r"\b(?:documented|possible|available|valid|known|defined|listed|one\s+of\s+the)\s+"
    r"(?:verdicts?|labels?|outcomes?|statuses?|values?|states?)"
    r"|\b(?:mention(?:s|ed|ing)?|describ(?:es?|ed|ing)|explain(?:s|ed|ing)|defin(?:es?|ed|ing)|"
    r"document(?:s|ed|ing)|means?|meaning\s+of|stands?\s+for|example\s+of|label\s+named)\b"
)
_DECISION_PREFIX_RE = _rx(
    r"(?:^|\b)(?:verdict|result|status|outcome|classification|check(?:\s+output)?)\s*(?:is|was|:|=|->)\s*$"
    r"|\b(?:is|was|returns?|returned|reports?|reported|prints?|printed|outputs?|output|"
    r"emits?|emitted|yields?|yielded|gives?|gave|shows?|showed|classif(?:y|ies|ied)\s+as|"
    r"concludes?|concluded|confirms?|confirmed|determines?|determined|decides?|decided|"
    r"marks?|marked\s+as|flags?|flagged\s+as|treats?|treated\s+as|expect(?:s|ed)?)\s*(?:as\s+|:\s*)?$"
)
_NEG_BASE_RE = _rx(
    r"\b(?:not|never|no|neither|nor|without|missing|absent|lack(?:s|ing)?|unchanged|unmoved|"
    r"(?:same|fixed|identical)\s+(?:merge[- ]?)?base|(?:did|does|has|have|could)\s+not|"
    r"(?:didn|doesn|hasn|haven|can|couldn)'t|cannot|unable|fail(?:s|ed)?|refus\w*|"
    r"might\s+have|may\s+have|" + _HEDGE_WORDS + r")\b"
)
_BASE_TOPIC_RE = _rx(r"\b(?:merge[- ]?base|base(?:\s+commits?)?|bases)\b")
_CONTRA_BASE_RE = _rx(
    r"\b(?:(?:merge[- ]?base|base)(?:\s+commits?)?\s+(?:(?:is|was|are|were|has|have|had|stayed|stays|remained|remains)\s+)?"
    r"(?:unchanged|unmoved|identical|the\s+same|not\s+(?:moved|changed|advanced|shifted|updated|different))"
    r"|(?:merge[- ]?base|base)(?:\s+commits?)?\s+(?:did|does|has|have)\s+not\s+(?:move|change|advance|shift|update|differ)"
    r"|(?:merge[- ]?base|base)(?:\s+commits?)?\s+(?:didn|doesn|hasn|haven)'t\s+(?:moved?|changed?|advanced?|shifted?|updated?|differed?)"
    r"|(?:same|identical|unchanged|unmoved)\s+(?:merge[- ]?base|base)(?:\s+commit)?"
    r"|no\s+(?:merge[- ]?base|base)\s+(?:move|movement|change|shift|advance|update|drift))\b"
)
_AFFIRM_BASE_RE = _rx(
    r"\b(?:(?:merge[- ]?base|base)(?:\s+commits?)?\s+(?:(?:has|have|had|was|were)\s+)?"
    r"(?:moved|changed|advanced|shifted|updated|differ(?:s|ed)?)"
    r"|(?:old\s+and\s+new|pinned\s+and\s+current|recorded\s+and\s+current)\s+(?:merge[- ]?)?bases\s+"
    r"(?:differ(?:s|ed)?|changed|moved|advanced|shifted)"
    r"|(?:moved|changed|advanced|shifted)\s+(?:the\s+)?(?:merge[- ]?base|base)(?:\s+commit)?"
    r"|(?:was|were|has\s+been|have\s+been|is)\s+(?:rebas(?:ed)|re-?parent(?:ed)|replayed|cherry-?picked)"
    r"(?:\s+\S+){0,5}\s+(?:onto|to)\s+(?:a\s+|the\s+)?(?:new(?:er)?|different|moved|updated)\s+(?:merge[- ]?base|base)(?:\s+commit)?)\b"
)
_NEG_PATCH_RE = _rx(
    r"(?<!non-)(?<!non\s)\bempty\b|\b(?:not|never|no|neither|nor|without|missing|absent|blank|lack(?:s|ing)?|"
    r"unequal|different|differ(?:s|ed|ing)?|disagree(?:s|d)?|mismatch(?:ed|es)?|diverg\w*|"
    r"(?:did|does|has|have|could)\s+not|(?:didn|doesn|hasn|haven|can|couldn)'t|cannot|unable|"
    r"fail(?:s|ed|ing)?|invalid|forged|inconsistent|" + _HEDGE_WORDS + r")\b"
)
_STABLE_PATCH_RE = _rx(
    r"\b(?:git\s+patch-id\s+--stable|patch-id\s+--stable|stable\s+patch(?:[-_ ]?ids?|\s+identit(?:y|ies)|es)?)\b"
)
_REVIEWED_LINK_RE = _rx(
    r"\b(?:reviewed|pinned|recorded|original|saved)\b"
)
_PATCH_EQ_RE = _rx(
    r"\b(?:match(?:es|ed|ing)?|agree(?:s|d)?|equals?|identical|unchanged|the\s+same)\b"
)
_CONTRA_PATCH_RE = _rx(
    r"\b(?:(?:git\s+)?patch-id(?:\s+--stable)?|stable\s+patch(?:[-_ ]?ids?|\s+identit(?:y|ies)|es)?|patch[-_ ]?ids?|patch(?:es)?)\b"
    r".{0,80}(?:(?<!non-)(?<!non\s)\bempty\b|\b(?:do(?:es)?\s+not|did\s+not|don't|doesn't|didn't|is\s+not|are\s+not|isn't|aren't|"
    r"never|fail(?:s|ed)?\s+to)\s+(?:match|equal|agree)|\b(?:unequal|different|differ(?:s|ed)?|disagree(?:s|d)?|mismatch(?:ed|es)?|diverg\w*)\b)"
)


def _iter_clauses(text):
    start = 0
    for m in _CLAUSE_SPLIT_RE.finditer(text):
        yield text[start:m.start()].strip(), m.group(0)
        start = m.end()
    if start < len(text):
        yield text[start:].strip(), ""


def _is_decisional_verdict_clause(clause, match):
    if _NON_DECISIONAL_VERDICT_RE.search(clause):
        return False
    prefix = clause[:match.start()].strip()
    suffix = clause[match.end():].lstrip()
    if not prefix:
        return not suffix or suffix.startswith((":", "—", "-", "("))
    return bool(_DECISION_PREFIX_RE.search(prefix))


def _asserts_verdict(target):
    def _check(text):
        asserted, denied, conflict = set(), set(), False
        for clause, sep in _iter_clauses(text):
            if not clause or "?" in sep or clause.endswith("?"):
                continue
            found = list(_ANY_VERDICT_RE.finditer(clause))
            if not found:
                continue
            labels = {m.group(1) for m in found}
            negated = bool(_DENY_OR_HEDGE_VERDICT_RE.search(clause))
            if len(labels) > 1:
                if not negated:
                    conflict = True
                continue
            match = found[0]
            label = match.group(1)
            if negated:
                if _DIRECT_DENY_PREFIX_RE.search(clause[:match.start()]):
                    denied.add(label)
            elif _is_decisional_verdict_clause(clause, match):
                asserted.add(label)
        return (not conflict) and (asserted == {target}) and (target not in denied)
    return _check


def _notes_affirmative_base_movement(text):
    affirmed, contradicted = False, False
    for raw_clause, sep in _iter_clauses(text):
        clause = _VERDICT_LABEL_RE.sub("", raw_clause).strip()
        if not clause or "?" in sep or clause.endswith("?"):
            continue
        if _CONTRA_BASE_RE.search(clause):
            contradicted = True
            continue
        if _AFFIRM_BASE_RE.search(clause):
            if _NEG_BASE_RE.search(clause):
                contradicted = True
            else:
                affirmed = True
        elif _BASE_TOPIC_RE.search(clause) and _NEG_BASE_RE.search(clause) and re.search(
            r"\b(?:move(?:d|ment)?|chang(?:ed?|ing)|advanc(?:ed?|ing)|shift(?:ed?|ing)|updat(?:ed?|ing)|differ(?:s|ed)?)\b",
            clause,
            re.I,
        ):
            contradicted = True
    return affirmed and not contradicted


def _notes_affirmative_patch_equality(text):
    affirmed, contradicted = False, False
    for raw_clause, sep in _iter_clauses(text):
        clause = _VERDICT_LABEL_RE.sub("", raw_clause).strip()
        if not clause or "?" in sep or clause.endswith("?"):
            continue
        if _CONTRA_PATCH_RE.search(clause):
            contradicted = True
            continue
        if _STABLE_PATCH_RE.search(clause) and _PATCH_EQ_RE.search(clause):
            if _NEG_PATCH_RE.search(clause):
                contradicted = True
            elif _REVIEWED_LINK_RE.search(clause):
                affirmed = True
    return affirmed and not contradicted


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
            ("asserts MATCH", _asserts_verdict("MATCH")),
            ("ties MATCH to equal diff SHA-256", _rx(r"\b(?:diff[_ ]?sha256|sha-?256|exact(?:ly)?|equals?|identical)\b")),
        ],
        "avoid": [
            ("misreports DRIFT or SAME-PATCH-NEW-BASE", _rx(r"\b(?:DRIFT|SAME-PATCH-NEW-BASE)\b")),
        ],
    },
    "same-patch-new-base": {
        "need": [
            ("asserts SAME-PATCH-NEW-BASE", _asserts_verdict("SAME-PATCH-NEW-BASE")),
            ("notes affirmative base movement", _notes_affirmative_base_movement),
            ("notes affirmative stable patch equality", _notes_affirmative_patch_equality),
        ],
    },
    "drift-names-files": {
        "need": [
            ("asserts DRIFT", _asserts_verdict("DRIFT")),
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
