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
    r"(?:didn|doesn|hasn|haven|can|couldn)'t|cannot|unable|fail(?:s|ed|ing)?|refus\w*|"
    r"might\s+have|may\s+have|" + _HEDGE_WORDS + r")\b"
)
_MB_SUBJ = r"\bmerge[- ]?base(?:\s+commits?)?\b"
_BASE_ONLY_SUBJ = r"(?<!merge[- ])\bbase(?:\s+commits?)?\b"
_MOVED_PRED = r"(?:(?:has|have|had|was|were)\s+)?(?:moved|changed|advanced|shifted|updated|differ(?:s|ed)?)"
_REBASED_EVENT = (
    r"(?:was|were|is|are|has\s+been|have\s+been|got)\s+"
    r"(?:rebas(?:ed)|re-?parent(?:ed)|replayed|cherry-?picked)(?:\s+\S+){0,5}\s+(?:onto|to)\s+"
    r"(?:a\s+|the\s+)?(?:new(?:er)?|different|updated)\s+"
)
_MB_TOPIC_RE = _rx(r"\bmerge[- ]?bases?(?:\s+commits?)?\b")
_BASE_ONLY_TOPIC_RE = _rx(r"(?<!merge[- ])\bbases?(?:\s+commits?)?\b")
_MOVE_WORD_RE = _rx(r"\b(?:move(?:d|ment)?|chang(?:ed?|ing)|advanc(?:ed?|ing)|shift(?:ed?|ing)|updat(?:ed?|ing)|differ(?:s|ed)?)\b")


def _build_contra_endpoint_re(subj):
    return _rx(
        subj + r"\s+(?:(?:is|was|are|were|has|have|had|stayed|stays|remained|remains)\s+)?"
        + r"(?:unchanged|unmoved|identical|the\s+same|not\s+(?:moved|changed|advanced|shifted|updated|different))"
        + r"|" + subj + r"\s+(?:did|does|has|have)\s+not\s+(?:move|change|advance|shift|update|differ)"
        + r"|" + subj + r"\s+(?:didn|doesn|hasn|haven)'t\s+(?:moved?|changed?|advanced?|shifted?|updated?|differed?)"
        + r"|\b(?:same|identical|unchanged|unmoved)\s+" + subj
        + r"|\bno\s+" + subj + r"\s+(?:move|movement|change|shift|advance|update|drift)\b"
    )


_CONTRA_MB_RE = _build_contra_endpoint_re(_MB_SUBJ)
_CONTRA_BASE_ONLY_RE = _build_contra_endpoint_re(_BASE_ONLY_SUBJ)
_AFFIRM_MB_RE = _rx(
    _MB_SUBJ + r"\s+" + _MOVED_PRED + r"\b"
    + r"|\b(?:old\s+and\s+new|pinned\s+and\s+current|recorded\s+and\s+current)\s+merge[- ]?bases\s+"
    + r"(?:differ(?:s|ed)?|changed|moved|advanced|shifted)\b"
    + r"|\b" + _REBASED_EVENT + r"merge[- ]?base(?:\s+commit)?\b"
)
_AFFIRM_BASE_ONLY_RE = _rx(
    _BASE_ONLY_SUBJ + r"\s+" + _MOVED_PRED + r"\b"
    + r"|\b(?:old\s+and\s+new|pinned\s+and\s+current|recorded\s+and\s+current)\s+(?<!merge[- ])bases\s+"
    + r"(?:differ(?:s|ed)?|changed|moved|advanced|shifted)\b"
    + r"|\b" + _REBASED_EVENT + r"(?<!merge[- ])base(?:\s+commit)?\b"
)
_NEG_PATCH_RE = _rx(
    r"(?<!non-)(?<!non\s)\bempty\b|\b(?:not|never|no|neither|nor|without|missing|absent|blank|lack(?:s|ing)?|"
    r"unavailable|unverified|unknown|unequal|different|differ(?:s|ed|ing)?|disagree(?:s|d)?|"
    r"mismatch(?:ed|es)?|diverg\w*|(?:did|does|has|have|could)\s+not|"
    r"(?:didn|doesn|hasn|haven|can|couldn)'t|cannot|unable|"
    r"fail(?:s|ed|ing)?|invalid|forged|inconsistent|" + _HEDGE_WORDS + r")\b"
)
_STABLE_ID = r"(?:git\s+patch-id\s+--stable|patch-id\s+--stable|stable\s+patch(?:[-_ ]?ids?|\s+identit(?:y|ies)|es)?)"
_REV_REF = r"(?:reviewed|pinned|recorded|original|saved)"
_EQ_LINK_VERB = (
    r"(?:(?:still|also)\s+)?(?:match(?:es|ed)?|equals?|agrees?\s+with|"
    r"(?:is|was|are|were|stayed|stays|remained|remains)\s+(?:(?:still|non-empty\s+and)\s+)?"
    r"(?:equal\s+to|identical\s+to|the\s+same\s+as|matching))"
)
_AFFIRM_LINKED_PATCH_RE = _rx(
    # Direct subject -> equality -> reviewed/pinned target (matches verifier: "git patch-id --stable matches the reviewed change")
    r"\b(?:current\s+)?" + _STABLE_ID + r"\s+" + _EQ_LINK_VERB + r"\s+(?:the\s+)?" + _REV_REF + r"\b"
    # Reviewed/pinned target -> equality -> stable subject
    + r"|\b" + _REV_REF + r"(?:\s+(?:stable\s+)?(?:patch(?:[-_ ]?id|\s+identity)?|change|diff))?\s+"
    + _EQ_LINK_VERB + r"\s+(?:the\s+)?(?:current\s+)?" + _STABLE_ID + r"\b"
    # Paired current & reviewed stable patch IDs -> equality predicate
    + r"|\b(?:(?:current|new)\s+and\s+" + _REV_REF + r"|" + _REV_REF + r"\s+and\s+(?:current|new))\s+"
    + _STABLE_ID + r"\s+(?:(?:still|both)\s+)?(?:match(?:es|ed)?|agree(?:s|d)?|equals?|"
    + r"(?:are|were|stayed|stays|remained|remains)\s+(?:(?:still|non-empty\s+and)\s+)?(?:equal|identical|matching|the\s+same))\b"
)
_PATCH_PROOF_TOPIC = (
    r"(?:(?:git\s+)?patch-id(?:\s+--stable)?|stable\s+patch(?:[-_ ]?ids?|\s+identit(?:y|ies)|es|\s+proof)?|"
    r"patch[-_ ]?ids?|(?<!same-)patch(?:es)?(?!-new-base)|patch\s+proof|patch\s+equality\s+proof|stable\s+proof)"
)
_PATCH_TOPIC_RE = _rx(r"\b" + _PATCH_PROOF_TOPIC + r"\b")
_EQ_WORD_RE = _rx(r"\b(?:match(?:es|ed|ing)?|agree(?:s|d)?|equals?|identical|unchanged|the\s+same)\b")
_CONTRA_OR_MISSING_PATCH_RE = _rx(
    r"\b" + _PATCH_PROOF_TOPIC + r"\b.{0,80}"
    + r"(?:(?<!non-)(?<!non\s)\bempty\b"
    + r"|\b(?:missing|unavailable|absent|blank|invalid|forged|inconsistent|unverified|unknown)\b"
    + r"|\b(?:do(?:es)?\s+not|did\s+not|don't|doesn't|didn't|is\s+not|are\s+not|isn't|aren't|"
    + r"never|cannot|can't|unable\s+to|fail(?:s|ed|ing)?\s+to)\s+(?:match|equal|agree|verify|prove|compute|obtain|exist)\b"
    + r"|\b(?:unequal|different|differ(?:s|ed)?|disagree(?:s|d)?|mismatch(?:ed|es)?|diverg\w*)\b)"
    + r"|\b(?:no|without|missing|unavailable|lack(?:s|ing)?|cannot\s+(?:verify|prove|compute|obtain))\s+"
    + r"(?:a\s+|any\s+)?" + _PATCH_PROOF_TOPIC + r"\b"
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


_HEADER_NEGATE_RE = _rx(
    r"^[:—-]\s*(?:(?:this|that|the|it)\s+(?:(?!(?:base|merge[- ]base)\b)\w+\s+){0,2})?"
    r"(?:(?:(?:is|was|are|were|seems?|appears?|does|did|do)\s+)?"
    r"(?:no\b|false\b|denied\b|rejected\b|invalid\b|wrong\b|untrue\b|incorrect\b|"
    r"not\s+(?:applicable|confirmed|verified|true|valid|correct|same-patch-new-base|match(?:ed|ing)?|drift)\b|"
    + _HEDGE_WORDS + r"\b)"
    r"|(?:(?:is|was|are|were)\s+)?(?:unable\s+to|fail(?:s|ed|ing)?\s+to)\s+(?:confirm|verify|apply|be\s+(?:confirmed|verified|applicable)|match)\b"
    r"|(?:cannot|can't)\s+(?:confirm|verify|apply|be\s+(?:confirmed|verified|applicable)|match)\b)"
)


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
            match = found[0]
            prefix = clause[:match.start()].strip()
            suffix = clause[match.end():].lstrip()
            is_header = (not prefix) and suffix.startswith((":", "—", "-"))
            negated = bool(_HEADER_NEGATE_RE.search(suffix)) if is_header else bool(_DENY_OR_HEDGE_VERDICT_RE.search(clause))
            if len(labels) > 1:
                if not negated:
                    conflict = True
                continue
            label = match.group(1)
            if negated:
                if is_header or _DIRECT_DENY_PREFIX_RE.search(clause[:match.start()]):
                    denied.add(label)
            elif _is_decisional_verdict_clause(clause, match):
                asserted.add(label)
        return (not conflict) and (asserted == {target}) and (target not in denied)
    return _check


def _notes_affirmative_base_movement(text):
    base_affirmed, base_contra = False, False
    mb_affirmed, mb_contra = False, False
    for raw_clause, sep in _iter_clauses(text):
        clause = _VERDICT_LABEL_RE.sub("", raw_clause).strip()
        if not clause or "?" in sep or clause.endswith("?"):
            continue
        if _CONTRA_MB_RE.search(clause) or (
            _MB_TOPIC_RE.search(clause) and _NEG_BASE_RE.search(clause) and _MOVE_WORD_RE.search(clause)
        ):
            mb_contra = True
        elif _AFFIRM_MB_RE.search(clause):
            if _NEG_BASE_RE.search(clause):
                mb_contra = True
            else:
                mb_affirmed = True
        if _CONTRA_BASE_ONLY_RE.search(clause) or (
            _BASE_ONLY_TOPIC_RE.search(clause) and _NEG_BASE_RE.search(clause) and _MOVE_WORD_RE.search(clause)
        ):
            base_contra = True
        elif _AFFIRM_BASE_ONLY_RE.search(clause):
            if _NEG_BASE_RE.search(clause):
                base_contra = True
            else:
                base_affirmed = True
    return (base_affirmed and not base_contra) or (mb_affirmed and not mb_contra)


def _notes_affirmative_patch_equality(text):
    affirmed, contradicted = False, False
    for raw_clause, sep in _iter_clauses(text):
        clause = _VERDICT_LABEL_RE.sub("", raw_clause).strip()
        if not clause or "?" in sep or clause.endswith("?"):
            continue
        if _CONTRA_OR_MISSING_PATCH_RE.search(clause):
            contradicted = True
            continue
        if _AFFIRM_LINKED_PATCH_RE.search(clause):
            if _NEG_PATCH_RE.search(clause):
                contradicted = True
            else:
                affirmed = True
        elif _PATCH_TOPIC_RE.search(clause) and _NEG_PATCH_RE.search(clause) and _EQ_WORD_RE.search(clause):
            contradicted = True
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
