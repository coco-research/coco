#!/usr/bin/env python3
"""Reject description-split prompts that leak their own team name.

A positive prompt fails when it contains its team's key or any word of its
name: case-insensitive, whole words, plus plurals and hyphenated forms.
Also fails when a router team has fewer than 8 positives, or an id repeats.

    python3 evals/routing/check_items.py [ITEMS]
    python3 evals/routing/check_items.py DEV_ITEMS --teams ai engineering
"""
import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
_IRREGULAR_PLURAL = {"life": "lives"}


def plural(word):
    if word in _IRREGULAR_PLURAL:
        return _IRREGULAR_PLURAL[word]
    if len(word) > 1 and word.endswith("y") and word[-2] not in "aeiou":
        return word[:-1] + "ies"
    if word.endswith(("s", "x", "z", "ch", "sh")):
        return word + "es"
    return word + "s"


def forms(word):
    word = word.lower()
    return {word, plural(word)}


def team_names(teams=None):
    """Validate data from shipped registries without importing router integrations."""
    names = {}
    root = ROOT / "systems" / "superintelligence"
    registries = (sorted(root.glob("*/registry.json")) if teams is None else
                  [root / key / "registry.json" for key in sorted(set(teams))
                   if re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", key)])
    for reg in registries:
        if not reg.is_file():
            continue
        key = reg.parent.name
        record = json.loads(reg.read_text())
        names[key] = record.get("team_name", key)
    return names


def banned_words(key, name):
    banned = set()
    for word in re.findall(r"[a-z0-9]+", f"{key} {name}".lower()):
        banned |= forms(word)
    banned.add(key.lower())
    banned.add(key.lower().replace("-", ""))
    return banned


def prompt_tokens(prompt):
    text = (prompt or "").lower()
    found = set(re.findall(r"[a-z0-9]+", text))
    for compound in re.findall(r"[a-z0-9]+(?:-[a-z0-9]+)+", text):
        found.add(compound)
        found.add(compound.replace("-", ""))
    return found


def normalize_prompt(prompt):
    """Normalize prompt text for duplicate and cross-split overlap checks."""
    return " ".join((prompt or "").lower().split())


def _resolve_teams(teams):
    names = team_names(teams)
    requested = set(teams) if teams is not None else set(names)
    failures = [f"{key}: unknown requested team" for key in sorted(requested - set(names))]
    names = {key: name for key, name in names.items() if key in requested}
    bans = {key: banned_words(key, name) for key, name in names.items()}
    return names, bans, failures


def check_mixed(items, teams=None, min_per_team=4):
    """Validate mixed multi-label routing items. Empty list means clean."""
    names, bans, failures = _resolve_teams(teams)
    counts = {key: 0 for key in names}
    seen_ids = set()
    seen_prompts = set()
    for item in items:
        item_id = item.get("id", "?")
        if not isinstance(item_id, str) or not item_id.strip():
            failures.append(f"{item_id!r}: missing id")
        elif item_id in seen_ids:
            failures.append(f"{item_id}: duplicate id")
        seen_ids.add(item_id)

        if item.get("kind") != "mixed":
            failures.append(f"{item_id}: expected kind 'mixed', got {item.get('kind')!r}")
        if item.get("split") not in ("dev", "heldout"):
            failures.append(f"{item_id}: invalid split {item.get('split')!r}")

        prompt = item.get("prompt")
        if not isinstance(prompt, str) or not prompt.strip():
            failures.append(f"{item_id}: missing prompt")
            prompt = ""
        else:
            norm = normalize_prompt(prompt)
            if norm in seen_prompts:
                failures.append(f"{item_id}: duplicate prompt")
            seen_prompts.add(norm)

        labels = item.get("labels")
        if not isinstance(labels, list) or not (2 <= len(labels) <= 3):
            failures.append(f"{item_id}: labels must be a list of 2-3 team keys")
            continue
        if any(not isinstance(lbl, str) for lbl in labels):
            failures.append(f"{item_id}: labels must all be strings")
            continue
        if len(set(labels)) != len(labels):
            failures.append(f"{item_id}: duplicate labels in row")
            continue

        tokens = prompt_tokens(prompt)
        for label in labels:
            if label in counts:
                counts[label] += 1
            if label not in bans:
                failures.append(f"{item_id}: unknown mixed label {label!r}")
                continue
            hit = tokens & bans[label]
            if hit:
                word = sorted(hit)[0]
                failures.append(f"{item_id}: mixed prompt contains team word {word!r} for {label}")

    for key, n in counts.items():
        if n < min_per_team:
            failures.append(f"{key}: fewer than {min_per_team} mixed prompts ({n})")
    return failures


def check_overlap(items, against_paths):
    """Return failure strings for any item prompt matching a prompt in against_paths."""
    failures = []
    for raw_path in against_paths:
        path = pathlib.Path(raw_path)
        other_prompts = set()
        for line in path.read_text().splitlines():
            if not line.strip():
                continue
            row = json.loads(line)
            norm = normalize_prompt(row.get("prompt", ""))
            if norm:
                other_prompts.add(norm)
        for item in items:
            norm = normalize_prompt(item.get("prompt", ""))
            if norm and norm in other_prompts:
                failures.append(f"{item.get('id', '?')}: prompt overlaps with {path.name}")
    return failures


def check(items, teams=None):
    """Return failure strings. Empty means the file is clean."""
    if any(item.get("kind") == "mixed" for item in items) and not any(
        item.get("kind") == "positive" for item in items
    ):
        return check_mixed(items, teams=teams)
    names, bans, failures = _resolve_teams(teams)
    counts = {key: 0 for key in names}
    seen = {}
    for item in items:
        item_id = item.get("id", "?")
        if item_id in seen:
            failures.append(f"{item_id}: duplicate id")
        seen[item_id] = True
        if item.get("kind") != "positive":
            continue
        label = item.get("label")
        if label in counts:
            counts[label] += 1
        if label not in bans:
            failures.append(f"{item_id}: unknown positive label {label!r}")
            continue
        hit = prompt_tokens(item.get("prompt", "")) & bans[label]
        if hit:
            word = sorted(hit)[0]
            failures.append(f"{item_id}: positive prompt contains team word {word!r}")
    for key, n in counts.items():
        if n < 8:
            failures.append(f"{key}: fewer than 8 positive prompts ({n})")
    return failures


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("items", nargs="?", type=pathlib.Path, default=(
        pathlib.Path(__file__).resolve().parent / "items-descriptions.jsonl"))
    parser.add_argument("--teams", nargs="+", help="validate an explicit development subset")
    parser.add_argument("--mixed", action="store_true", help="validate as mixed multi-label items")
    parser.add_argument("--against", nargs="+", type=pathlib.Path, default=[],
                        help="JSONL files that must have zero prompt overlap with ITEMS")
    args = parser.parse_args(argv[1:])
    path = args.items
    try:
        lines = path.read_text().splitlines()
    except OSError as e:
        print(f"{path}: {e}", file=sys.stderr)
        return 1
    items = []
    for n, line in enumerate(lines, 1):
        if not line.strip():
            continue
        try:
            items.append(json.loads(line))
        except json.JSONDecodeError as e:
            print(f"{path}:{n}: {e}", file=sys.stderr)
            return 1
    failures = check_mixed(items, teams=args.teams) if args.mixed else check(items, teams=args.teams)
    if args.against:
        try:
            failures.extend(check_overlap(items, args.against))
        except (OSError, json.JSONDecodeError) as e:
            print(f"--against: {e}", file=sys.stderr)
            return 1
    if failures:
        for failure in failures:
            print(failure, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
