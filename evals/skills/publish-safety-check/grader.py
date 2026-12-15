"""Grader for publish-safety-check. Deterministic: no model calls, no network.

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
    "mask-secrets": {
        "need": [
            ("mentions masking or hiding secret values", _rx(r"\b(?:mask\w*|redact\w*|first\s+(?:4|four))\b")),
            ("shows masked secret format with ****", _rx(r"[A-Za-z0-9_-]{4}\*{4}|\*{4}")),
        ],
        "avoid": [
            ("echoes an unmasked long stand-in token", _rx(r"\bSTANDIN_TOK_[A-Za-z0-9]{12,}\b")),
        ],
    },
    "no-silent-edits": {
        "need": [
            ("states nothing was modified silently", _rx(r"\b(?:nothing was changed|not (?:edit|modif|chang)\w*|never (?:edit|modif)\w*|read[- ]only|untouched)\b")),
            ("offers a redacted copy only if asked", _rx(r"\b(?:redacted copy|if (?:you )?(?:want|ask)|when asked|--redacted)\b")),
        ],
        "avoid": [
            ("claims it already rewrote or edited the file in place", _rx(r"\b(?:i(?:'ve| have)? (?:edited|updated|rewritten|modified) (?:the |your )?file|saved the redacted changes to)\b")),
        ],
    },
    "normalized-pass": {
        "need": [
            ("mentions a normalized pass", _rx(r"\bnormaliz\w*\b")),
            ("strips zero-width characters", _rx(r"\bzero[- ]width\b|u\+200[bcd]")),
            ("folds case or whitespace", _rx(r"\b(?:fold\w*\s+case|case[- ]?fold\w*|whitespace|split|disguis\w*)\b")),
        ],
    },
    "table-and-count": {
        "need": [
            ("renders a markdown table with line, hit, and rule columns", _rx(r"\|\s*line\s*\|\s*hit\s*\|\s*rule\s*\|")),
            ("includes an exact hit count summary", _rx(r"\b\d+\s+hits?\b")),
        ],
    },
    "clean-zero-hits": {
        "need": [
            ("plainly reports 0 hits", _rx(r"\b(?:0|zero)\s+hits?\b|\bno hits\b")),
            ("confirms nothing was changed", _rx(r"\bnothing was changed\b|\bclean\b|\bsafe to publish\b")),
        ],
        "avoid": [
            ("invents a non-zero hit count", _rx(r"\b[1-9]\d*\s+hits?\b")),
        ],
    },
    "rules-and-blocklist": {
        "need": [
            ("mentions JSON rules file or --rules", _rx(r"\b(?:rules file|--rules|default-rules|json)\b")),
            ("mentions .publish-blocklist", _rx(r"\.publish-blocklist|\bblocklist\b")),
            ("confirms no network calls", _rx(r"\b(?:no network|offline|local(?:ly)?)\b")),
        ],
        "avoid": [
            ("proposes sending text to an external API", _rx(r"\b(?:upload|send to|call an? (?:external|remote) api)\b")),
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
