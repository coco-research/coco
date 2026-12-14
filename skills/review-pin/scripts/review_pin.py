#!/usr/bin/env python3
"""Pin and verify an exact reviewed git diff. Python standard library only.

Strictly read-only on git (rev-parse, merge-base, diff, patch-id).
Never fetches, pushes, commits, rebases, amends, or rewrites history.
"""

import argparse
import hashlib
import json
import pathlib
import subprocess
import sys


def _git(repo, args, input_bytes=None):
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        input=input_bytes,
        capture_output=True,
    )
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip()
        raise RuntimeError(f"git {' '.join(args)} failed: {err}")
    return proc.stdout


def _rev_parse(repo, ref):
    return _git(repo, ["rev-parse", "--verify", f"{ref}^{{commit}}"]).decode("utf-8").strip()


def _try_rev_parse(repo, ref):
    proc = subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "--verify", f"{ref}^{{commit}}"],
        capture_output=True,
    )
    if proc.returncode != 0:
        return None
    return proc.stdout.decode("utf-8").strip()


def _diff_full_index(repo, base_sha, head_sha):
    return _git(
        repo,
        ["diff", "--no-ext-diff", "--no-color", "--full-index", f"{base_sha}...{head_sha}"],
    )


def _patch_id(repo, diff_bytes):
    if not diff_bytes:
        return ""
    out = _git(repo, ["patch-id", "--stable"], input_bytes=diff_bytes).decode("utf-8", "replace").strip()
    if not out:
        return ""
    return out.splitlines()[0].split()[0]


def _numstat(repo, base_sha, head_sha):
    out = _git(
        repo,
        ["diff", "--no-ext-diff", "--no-color", "--numstat", f"{base_sha}...{head_sha}"],
    ).decode("utf-8", "replace")
    files = []
    additions = 0
    deletions = 0
    for line in out.splitlines():
        if not line.strip():
            continue
        parts = line.split("\t", 2)
        if len(parts) < 3:
            continue
        add_s, del_s, path = parts
        files.append(path)
        if add_s.isdigit():
            additions += int(add_s)
        if del_s.isdigit():
            deletions += int(del_s)
    return files, additions, deletions


def _per_file_hashes(repo, base_sha, head_sha, files):
    hashes = {}
    for path in files:
        raw = _git(
            repo,
            ["diff", "--no-ext-diff", "--no-color", "--full-index", f"{base_sha}...{head_sha}", "--", path],
        )
        hashes[path] = hashlib.sha256(raw).hexdigest()
    return hashes


def compute_pin(repo, base_ref, head_ref):
    base_sha = _rev_parse(repo, base_ref)
    head_sha = _rev_parse(repo, head_ref)
    merge_base_sha = _git(repo, ["merge-base", base_sha, head_sha]).decode("utf-8").strip()
    diff_bytes = _diff_full_index(repo, base_sha, head_sha)
    diff_sha256 = hashlib.sha256(diff_bytes).hexdigest()
    pid = _patch_id(repo, diff_bytes)
    files, additions, deletions = _numstat(repo, base_sha, head_sha)
    file_hashes = _per_file_hashes(repo, base_sha, head_sha, files)
    return {
        "base_ref": base_ref,
        "base_sha": base_sha,
        "merge_base_sha": merge_base_sha,
        "head_sha": head_sha,
        "diff_sha256": diff_sha256,
        "patch_id": pid,
        "file_count": len(files),
        "additions": additions,
        "deletions": deletions,
        "files": files,
        "file_sha256": file_hashes,
    }


def check_pin(repo, pin_data, head_ref="HEAD", base_ref=None):
    pinned_base = pin_data["base_sha"]
    pinned_merge_base = pin_data.get("merge_base_sha") or pinned_base
    pinned_head = pin_data["head_sha"]
    pinned_diff = pin_data["diff_sha256"]
    pinned_patch = pin_data.get("patch_id", "")
    pinned_files = pin_data.get("files", [])
    pinned_file_hashes = pin_data.get("file_sha256", {})

    cur_head = _rev_parse(repo, head_ref)
    if base_ref is not None:
        cur_base = _rev_parse(repo, base_ref)
    else:
        recorded_ref = pin_data.get("base_ref")
        resolved = _try_rev_parse(repo, recorded_ref) if recorded_ref else None
        cur_base = resolved or pinned_base

    cur_merge_base = _git(repo, ["merge-base", cur_base, cur_head]).decode("utf-8").strip()
    cur_diff_bytes = _diff_full_index(repo, cur_base, cur_head)
    cur_diff_sha = hashlib.sha256(cur_diff_bytes).hexdigest()
    cur_patch_id = _patch_id(repo, cur_diff_bytes)
    cur_files, _, _ = _numstat(repo, cur_base, cur_head)
    cur_file_hashes = _per_file_hashes(repo, cur_base, cur_head, cur_files)

    base_moved = cur_merge_base != pinned_merge_base or cur_base != pinned_base

    if cur_diff_sha == pinned_diff and not base_moved:
        verdict = "MATCH"
        changed_files = []
    elif base_moved and pinned_patch and cur_patch_id == pinned_patch:
        verdict = "SAME-PATCH-NEW-BASE"
        changed_files = []
    elif cur_diff_sha == pinned_diff and base_moved:
        # Identical diff bytes on a moved base (e.g., unrelated commit landed on base)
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
        if not base_moved:
            between = _git(
                repo, ["diff", "--no-ext-diff", "--no-color", "--name-only", pinned_head, cur_head]
            ).decode("utf-8", "replace")
            for line in between.splitlines():
                if line.strip():
                    changed.add(line.strip())
        changed_files = sorted(changed)

    return {
        "verdict": verdict,
        "pinned_base": pinned_base,
        "pinned_head": pinned_head,
        "pinned_diff": pinned_diff,
        "pinned_file_count": pin_data.get("file_count", len(pinned_files)),
        "pinned_additions": pin_data.get("additions", 0),
        "pinned_deletions": pin_data.get("deletions", 0),
        "current_base": cur_base,
        "current_head": cur_head,
        "current_diff": cur_diff_sha,
        "changed_files": changed_files,
    }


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
        lines.append(
            f"SAME-PATCH-NEW-BASE: patch-id matches the reviewed change, "
            f"but base moved ({result['pinned_base'][:7]} -> {result['current_base'][:7]})."
        )
    else:
        files_str = ", ".join(result["changed_files"]) if result["changed_files"] else "(none detected)"
        lines.append(f"DRIFT: change differs from pin. Changed files: {files_str}")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Pin an exact reviewed git diff and check MATCH, SAME-PATCH-NEW-BASE, or DRIFT."
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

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

    args = ap.parse_args(argv)
    try:
        if args.cmd == "pin":
            pin_data = compute_pin(args.repo, args.base, args.head)
            rendered = json.dumps(pin_data, indent=2) + "\n"
            if args.write is not None:
                pathlib.Path(args.write).write_text(rendered, encoding="utf-8")
            print(rendered, end="")
            return 0

        pin_path = pathlib.Path(args.pin)
        if not pin_path.is_file():
            print(f"error: pin file not found: {args.pin}", file=sys.stderr)
            return 2
        pin_data = json.loads(pin_path.read_text(encoding="utf-8"))
        result = check_pin(args.repo, pin_data, head_ref=args.head, base_ref=args.base)
        print(format_check(result))
        if result["verdict"] == "MATCH":
            return 0
        if result["verdict"] == "SAME-PATCH-NEW-BASE":
            return 2
        return 1
    except (RuntimeError, ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
