#!/usr/bin/env python3
"""Pin and verify an exact reviewed git diff. Python standard library only.

Strictly read-only on git (rev-parse, merge-base, diff, patch-id).
Never fetches, pushes, commits, rebases, amends, or rewrites history.
"""

import argparse
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys

EXIT_MATCH = 0
EXIT_DRIFT = 1
EXIT_SAME_PATCH_NEW_BASE = 2
EXIT_ERROR = 3

EMPTY_DIFF_SHA256 = hashlib.sha256(b"").hexdigest()
_COMMIT_HEX_RE = re.compile(r"^[0-9a-fA-F]{40}$|^[0-9a-fA-F]{64}$")
_SHA256_HEX_RE = re.compile(r"^[0-9a-fA-F]{64}$")


class _CliError(Exception):
    """Raised on CLI argument errors so error exit status stays distinct."""


class _PinArgumentParser(argparse.ArgumentParser):
    def error(self, message):
        self.print_usage(sys.stderr)
        raise _CliError(f"{self.prog}: error: {message}")


def _git_cmd(repo, args):
    return [
        "git", "--no-optional-locks", "--literal-pathspecs", "-C", str(repo),
        "-c", "core.quotepath=false", "-c", "diff.external=", "-c", "diff.textconv=",
        "-c", "fetch.negotiationAlgorithm=noop", "-c", "extensions.partialClone=",
        *args,
    ]


_SAFE_ENV_KEYS = ("PATH", "HOME", "TMPDIR", "LANG", "LC_ALL")


def _git_env():
    env = {k: os.getenv(k) for k in _SAFE_ENV_KEYS if os.getenv(k) is not None}
    env["GIT_TERMINAL_PROMPT"] = "0"
    env["GIT_NO_LAZY_FETCH"] = "1"
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    return env


def _git(repo, args, input_bytes=None):
    proc = subprocess.run(
        _git_cmd(repo, args),
        input=input_bytes,
        env=_git_env(),
        capture_output=True,
    )
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip()
        raise RuntimeError(f"git {' '.join(args)} failed: {err}")
    return proc.stdout


def _decode_git_paths(raw_bytes, context):
    try:
        return raw_bytes.decode("utf-8", "strict")
    except UnicodeDecodeError as exc:
        raise ValueError(f"unsupported non-UTF-8 path in {context}") from exc


def _rev_parse(repo, ref):
    if not isinstance(ref, str) or not ref.strip() or ref.startswith("-"):
        raise ValueError(f"invalid git ref: {ref!r}")
    return _git(repo, ["rev-parse", "--verify", f"{ref}^{{commit}}"]).decode("utf-8").strip().lower()


def _try_rev_parse(repo, ref):
    if not isinstance(ref, str) or not ref.strip() or ref.startswith("-"):
        return None
    proc = subprocess.run(
        _git_cmd(repo, ["rev-parse", "--verify", f"{ref}^{{commit}}"]),
        env=_git_env(),
        capture_output=True,
    )
    if proc.returncode != 0:
        return None
    return proc.stdout.decode("utf-8").strip().lower()


def _diff_full_index(repo, base_sha, head_sha):
    return _git(
        repo,
        ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--full-index", f"{base_sha}...{head_sha}"],
    )


def _patch_id(repo, diff_bytes):
    if not diff_bytes:
        return ""
    out = _git(repo, ["patch-id", "--stable"], input_bytes=diff_bytes).decode("utf-8", "replace").strip()
    if not out:
        return ""
    return out.splitlines()[0].split()[0].lower()


def _numstat(repo, base_sha, head_sha):
    raw = _git(
        repo,
        ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--numstat", "-z", f"{base_sha}...{head_sha}"],
    )
    out = _decode_git_paths(raw, "git diff --numstat -z")
    records = []
    files = []
    seen = set()
    additions = 0
    deletions = 0
    if not out:
        return records, files, additions, deletions

    tokens = out.split("\x00")
    i = 0
    while i < len(tokens):
        tok = tokens[i]
        i += 1
        if tok == "":
            continue
        parts = tok.split("\t", 2)
        if len(parts) != 3:
            raise RuntimeError(f"unexpected git diff --numstat -z record: {tok!r}")
        add_s, del_s, path = parts
        if add_s.isdigit():
            additions += int(add_s)
        if del_s.isdigit():
            deletions += int(del_s)
        if path == "":
            if i + 1 >= len(tokens):
                raise RuntimeError("truncated rename record in git diff --numstat -z")
            old_path = tokens[i]
            new_path = tokens[i + 1]
            i += 2
            paths = (old_path, new_path)
        else:
            paths = (path,)
        records.append(paths)
        for p in paths:
            if p not in seen:
                seen.add(p)
                files.append(p)
    return records, files, additions, deletions


def _changed_paths_between(repo, old_sha, new_sha):
    raw = _git(
        repo,
        ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--name-status", "-z", old_sha, new_sha],
    )
    out = _decode_git_paths(raw, "git diff --name-status -z")
    paths = []
    if not out:
        return paths
    tokens = out.split("\x00")
    i = 0
    while i < len(tokens):
        status = tokens[i]
        i += 1
        if status == "":
            continue
        if status[0] in ("R", "C"):
            if i + 1 >= len(tokens):
                raise RuntimeError("truncated rename record in git diff --name-status -z")
            paths.append(tokens[i])
            paths.append(tokens[i + 1])
            i += 2
        else:
            if i >= len(tokens):
                raise RuntimeError("truncated path record in git diff --name-status -z")
            paths.append(tokens[i])
            i += 1
    return paths


def _per_file_hashes(repo, base_sha, head_sha, records):
    per_path_digests = {}
    for paths in records:
        raw = _git(
            repo,
            [
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--full-index",
                f"{base_sha}...{head_sha}",
                "--",
                *paths,
            ],
        )
        digest = hashlib.sha256(raw).hexdigest()
        for path in paths:
            per_path_digests.setdefault(path, []).append(digest)

    hashes = {}
    for path, digests in per_path_digests.items():
        if len(digests) == 1:
            hashes[path] = digests[0]
        else:
            joined = "\n".join(sorted(digests)).encode("utf-8")
            hashes[path] = hashlib.sha256(joined).hexdigest()
    return hashes


def _is_utf8_str(val):
    if not isinstance(val, str) or "\x00" in val:
        return False
    try:
        val.encode("utf-8", "strict")
    except UnicodeEncodeError:
        return False
    return True


def _is_non_neg_int(val):
    return isinstance(val, int) and not isinstance(val, bool) and val >= 0


def _require_hex(pin_data, key, pattern, label):
    if key not in pin_data:
        raise ValueError(f"missing required pin field: {key}")
    val = pin_data[key]
    if not isinstance(val, str) or not pattern.fullmatch(val):
        raise ValueError(f"pin field '{key}' must be a {label}")
    return val.lower()


def _reject_duplicate_keys(pairs):
    obj = {}
    for key, val in pairs:
        if key in obj:
            raise ValueError(f"duplicate JSON key in pin: {key!r}")
        obj[key] = val
    return obj


def load_pin_json(raw_text):
    return json.loads(raw_text, object_pairs_hook=_reject_duplicate_keys)


def validate_pin(pin_data):
    if not isinstance(pin_data, dict):
        raise ValueError("pin JSON must be an object")

    base_sha = _require_hex(pin_data, "base_sha", _COMMIT_HEX_RE, "40- or 64-character hex commit SHA")
    head_sha = _require_hex(pin_data, "head_sha", _COMMIT_HEX_RE, "40- or 64-character hex commit SHA")
    diff_sha256 = _require_hex(pin_data, "diff_sha256", _SHA256_HEX_RE, "64-character hex SHA-256")
    if "merge_base_sha" in pin_data:
        merge_base_sha = _require_hex(
            pin_data, "merge_base_sha", _COMMIT_HEX_RE, "40- or 64-character hex commit SHA"
        )
    else:
        raise ValueError("missing required pin field: merge_base_sha")

    if "base_ref" in pin_data:
        base_ref = pin_data["base_ref"]
        if not _is_utf8_str(base_ref) or not base_ref.strip() or base_ref.startswith("-"):
            raise ValueError("pin field 'base_ref' must be a non-empty UTF-8 git ref string")
    else:
        raise ValueError("missing required pin field: base_ref")

    if "patch_id" in pin_data:
        patch_id = pin_data["patch_id"]
        if not isinstance(patch_id, str) or (patch_id != "" and not _COMMIT_HEX_RE.fullmatch(patch_id)):
            raise ValueError("pin field 'patch_id' must be an empty string or a 40-/64-character hex patch-id")
        patch_id = patch_id.lower()
    else:
        patch_id = ""

    if "files" not in pin_data:
        raise ValueError("missing required pin field: files")
    files = pin_data["files"]
    if not isinstance(files, list) or any(not _is_utf8_str(p) or p == "" for p in files):
        raise ValueError("pin field 'files' must be a list of non-empty UTF-8 path strings")
    if len(set(files)) != len(files):
        raise ValueError("inconsistent pin: duplicate paths in 'files'")

    for count_key in ("file_count", "additions", "deletions"):
        if count_key not in pin_data:
            raise ValueError(f"missing required pin field: {count_key}")
        if not _is_non_neg_int(pin_data[count_key]):
            raise ValueError(f"pin field '{count_key}' must be a non-negative integer")

    file_count = pin_data["file_count"]
    additions = pin_data["additions"]
    deletions = pin_data["deletions"]

    if file_count != len(files):
        raise ValueError(
            f"inconsistent pin: file_count ({file_count}) does not match len(files) ({len(files)})"
        )

    if "file_sha256" in pin_data:
        raw_hashes = pin_data["file_sha256"]
        if not isinstance(raw_hashes, dict):
            raise ValueError("pin field 'file_sha256' must be an object mapping path strings to SHA-256 hex strings")
        file_sha256 = {}
        for k, v in raw_hashes.items():
            if not _is_utf8_str(k) or k == "":
                raise ValueError("pin field 'file_sha256' keys must be non-empty UTF-8 path strings")
            if not isinstance(v, str) or not _SHA256_HEX_RE.fullmatch(v):
                raise ValueError(f"pin field 'file_sha256[{k!r}]' must be a 64-character hex SHA-256")
            file_sha256[k] = v.lower()
        if set(file_sha256.keys()) != set(files):
            raise ValueError("inconsistent pin: 'file_sha256' keys must match 'files'")
    else:
        raise ValueError("missing required pin field: file_sha256")

    if base_sha == head_sha and merge_base_sha != head_sha:
        raise ValueError("inconsistent pin: identical base_sha and head_sha require merge_base_sha == head_sha")
    if merge_base_sha == head_sha and diff_sha256 != EMPTY_DIFF_SHA256:
        raise ValueError("inconsistent pin: identical merge_base_sha and head_sha require an empty diff")

    if diff_sha256 == EMPTY_DIFF_SHA256:
        if patch_id != "":
            raise ValueError("inconsistent pin: empty diff_sha256 cannot have a non-empty patch_id")
        if files or file_count != 0 or additions != 0 or deletions != 0 or file_sha256:
            raise ValueError("inconsistent pin: empty diff_sha256 cannot list files or line counts")
    elif file_count == 0:
        raise ValueError("inconsistent pin: non-empty diff_sha256 cannot have zero files")

    return {
        "base_ref": base_ref,
        "base_sha": base_sha,
        "merge_base_sha": merge_base_sha,
        "head_sha": head_sha,
        "diff_sha256": diff_sha256,
        "patch_id": patch_id,
        "file_count": file_count,
        "additions": additions,
        "deletions": deletions,
        "files": list(files),
        "file_sha256": file_sha256,
    }


def compute_pin(repo, base_ref, head_ref):
    base_sha = _rev_parse(repo, base_ref)
    head_sha = _rev_parse(repo, head_ref)
    merge_base_sha = _git(repo, ["merge-base", base_sha, head_sha]).decode("utf-8").strip().lower()
    diff_bytes = _diff_full_index(repo, base_sha, head_sha)
    diff_sha256 = hashlib.sha256(diff_bytes).hexdigest()
    pid = _patch_id(repo, diff_bytes)
    records, files, additions, deletions = _numstat(repo, base_sha, head_sha)
    file_hashes = _per_file_hashes(repo, base_sha, head_sha, records)
    return {
        "base_ref": base_ref,
        "base_sha": base_sha,
        "merge_base_sha": merge_base_sha,
        "head_sha": head_sha,
        "diff_sha256": diff_sha256,
        "patch_id": pid,
        # Distinct tracked paths affected by the diff, including both endpoints of renames.
        "file_count": len(files),
        "additions": additions,
        "deletions": deletions,
        "files": files,
        "file_sha256": file_hashes,
    }


def check_pin(repo, pin_data, head_ref="HEAD", base_ref=None):
    pin = validate_pin(pin_data)
    pinned_base = pin["base_sha"]
    pinned_merge_base = pin["merge_base_sha"]
    pinned_head = pin["head_sha"]
    pinned_diff = pin["diff_sha256"]
    pinned_patch = pin["patch_id"]
    pinned_files = pin["files"]
    pinned_file_hashes = pin["file_sha256"]

    cur_head = _rev_parse(repo, head_ref)
    try:
        recorded_base = _rev_parse(repo, pin["base_ref"])
    except RuntimeError as exc:
        raise RuntimeError(
            f"recorded base_ref {pin['base_ref']!r} could not be resolved: {exc}"
        ) from exc
    cur_base = _rev_parse(repo, base_ref) if base_ref is not None else recorded_base

    cur_merge_base = _git(repo, ["merge-base", cur_base, cur_head]).decode("utf-8").strip().lower()
    cur_diff_bytes = _diff_full_index(repo, cur_base, cur_head)
    cur_diff_sha = hashlib.sha256(cur_diff_bytes).hexdigest()
    cur_patch_id = _patch_id(repo, cur_diff_bytes)
    cur_records, cur_files, cur_additions, cur_deletions = _numstat(repo, cur_base, cur_head)
    cur_file_hashes = _per_file_hashes(repo, cur_base, cur_head, cur_records)

    if cur_diff_sha == pinned_diff:
        mismatches = [
            msg for bad, msg in (
                (bool(pinned_patch) and cur_patch_id != pinned_patch, "pinned patch_id does not match current git patch-id --stable"),
                (set(pinned_files) != set(cur_files) or pin["file_count"] != len(cur_files), "pinned files/file_count disagree with current diff"),
                (pinned_file_hashes != cur_file_hashes, "pinned file_sha256 disagrees with current diff"),
                (pin["additions"] != cur_additions or pin["deletions"] != cur_deletions, "pinned additions/deletions disagree with current diff"),
            ) if bad
        ]
        if mismatches:
            raise ValueError(f"inconsistent pin proof: diff_sha256 matches current diff, but {mismatches[0]}")

    base_moved = cur_merge_base != pinned_merge_base or cur_base != pinned_base
    if pinned_base != cur_base:
        base_delta = f"base ({pinned_base[:7]} -> {cur_base[:7]})"
    else:
        base_delta = f"merge-base ({pinned_merge_base[:7]} -> {cur_merge_base[:7]})"

    reason = None
    if cur_diff_sha == pinned_diff and not base_moved:
        verdict = "MATCH"
        changed_files = []
    elif base_moved and pinned_patch and cur_patch_id and cur_patch_id == pinned_patch:
        verdict = "SAME-PATCH-NEW-BASE"
        changed_files = []
    else:
        verdict = "DRIFT"
        changed = set()
        for path in set(pinned_files) ^ set(cur_files):
            changed.add(path)
        for path in set(pinned_files) | set(cur_files):
            if pinned_file_hashes.get(path) != cur_file_hashes.get(path):
                changed.add(path)
        if not base_moved and _try_rev_parse(repo, pinned_head) is not None:
            for path in _changed_paths_between(repo, pinned_head, cur_head):
                changed.add(path)
        changed_files = sorted(changed)
        if base_moved and pinned_diff == EMPTY_DIFF_SHA256 and cur_diff_sha == EMPTY_DIFF_SHA256:
            reason = (
                f"{base_delta} moved on an empty diff; "
                "no stable patch-id exists to verify patch equivalence"
            )
        elif base_moved and (not pinned_patch or not cur_patch_id):
            reason = (
                f"{base_delta} moved, but stable patch-id proof is missing or empty; "
                "cannot verify patch equivalence"
            )

    return {
        "verdict": verdict,
        "reason": reason,
        "pinned_base": pinned_base,
        "pinned_merge_base": pinned_merge_base,
        "pinned_head": pinned_head,
        "pinned_diff": pinned_diff,
        "pinned_patch_id": pinned_patch,
        "pinned_file_count": pin["file_count"],
        "pinned_additions": pin["additions"],
        "pinned_deletions": pin["deletions"],
        "current_base": cur_base,
        "current_merge_base": cur_merge_base,
        "current_head": cur_head,
        "current_diff": cur_diff_sha,
        "current_patch_id": cur_patch_id,
        "changed_files": changed_files,
    }


_UNICODE_LINE_SEPS = frozenset("\u0085\u2028\u2029")


def _format_path(path):
    needs_quote = (
        path != path.strip()
        or path == "(none detected)"
        or any(
            ch in ',\\"' or ord(ch) < 0x20 or 0x7f <= ord(ch) <= 0x9f or ch in _UNICODE_LINE_SEPS
            for ch in path
        )
    )
    return json.dumps(path, ensure_ascii=True) if needs_quote else path


def format_check(result):
    lines = [
        (
            f"pinned: base {result['pinned_base'][:7]} head {result['pinned_head'][:7]} "
            f"diff {result['pinned_diff'][:8]}... "
            f"({result['pinned_file_count']} files, +{result['pinned_additions']}/-{result['pinned_deletions']})"
        ),
        (
            f"now:    head {result['current_head'][:7]} diff {result['current_diff'][:8]}..."
        ),
    ]
    verdict = result["verdict"]
    if verdict == "MATCH":
        lines.append("MATCH: this is exactly the change that was reviewed.")
    elif verdict == "SAME-PATCH-NEW-BASE":
        if result["pinned_base"] != result["current_base"]:
            moved_desc = f"base moved ({result['pinned_base'][:7]} -> {result['current_base'][:7]})"
        else:
            moved_desc = (
                f"merge-base moved ({result['pinned_merge_base'][:7]} -> "
                f"{result['current_merge_base'][:7]})"
            )
        lines.append(
            f"SAME-PATCH-NEW-BASE: git patch-id --stable matches the reviewed change, "
            f"but {moved_desc}."
        )
    else:
        reason = result.get("reason")
        if reason:
            if result["changed_files"]:
                files_str = ", ".join(_format_path(p) for p in result["changed_files"])
                lines.append(f"DRIFT: {reason}. Changed files: {files_str}")
            else:
                lines.append(f"DRIFT: {reason}.")
        else:
            files_str = ", ".join(_format_path(p) for p in result["changed_files"]) or "(none detected)"
            lines.append(f"DRIFT: change differs from pin. Changed files: {files_str}")
    return "\n".join(lines)


def main(argv=None):
    ap = _PinArgumentParser(
        description="Pin an exact reviewed git diff and check MATCH, SAME-PATCH-NEW-BASE, or DRIFT."
    )
    sub = ap.add_subparsers(dest="cmd", required=True, parser_class=_PinArgumentParser)

    p_pin = sub.add_parser("pin", help="Record base, head, diff SHA-256, file count, and +/- lines.")
    p_pin.add_argument("--base", default="main", help="Base ref or SHA (default: main).")
    p_pin.add_argument("--head", default="HEAD", help="Head ref or SHA (default: HEAD).")
    p_pin.add_argument("--repo", default=".", help="Path to git repository (default: .).")
    p_pin.add_argument(
        "--write",
        nargs="?",
        const="review-pin.json",
        default=None,
        metavar="PATH",
        help="Write pin JSON to PATH (default review-pin.json) only when explicitly asked.",
    )

    p_chk = sub.add_parser("check", help="Verify a head against a saved pin JSON file.")
    p_chk.add_argument("--pin", required=True, help="Path to review-pin.json.")
    p_chk.add_argument("--head", default="HEAD", help="Head ref or SHA to verify (default: HEAD).")
    p_chk.add_argument("--base", default=None, help="Optional current base ref or SHA.")
    p_chk.add_argument("--repo", default=".", help="Path to git repository (default: .).")

    try:
        args = ap.parse_args(argv)
    except _CliError as exc:
        print(str(exc), file=sys.stderr)
        return EXIT_ERROR

    try:
        if args.cmd == "pin":
            pin_data = compute_pin(args.repo, args.base, args.head)
            rendered = json.dumps(pin_data, indent=2) + "\n"
            if args.write is not None:
                pathlib.Path(args.write).write_text(rendered, encoding="utf-8")
            print(rendered, end="")
            return EXIT_MATCH

        pin_path = pathlib.Path(args.pin)
        if not pin_path.is_file():
            print(f"error: pin file not found: {args.pin}", file=sys.stderr)
            return EXIT_ERROR
        pin_data = load_pin_json(pin_path.read_text(encoding="utf-8"))
        result = check_pin(args.repo, pin_data, head_ref=args.head, base_ref=args.base)
        print(format_check(result))
        if result["verdict"] == "MATCH":
            return EXIT_MATCH
        if result["verdict"] == "SAME-PATCH-NEW-BASE":
            return EXIT_SAME_PATCH_NEW_BASE
        return EXIT_DRIFT
    except (RuntimeError, ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return EXIT_ERROR


if __name__ == "__main__":
    raise SystemExit(main())
