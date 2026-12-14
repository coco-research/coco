#!/usr/bin/env python3
"""Plan ordered PR slices under a changed-line cap. Python standard library only.

Strictly read-only on git. Prints git switch -c / git checkout commands and
runs none. Never pushes, never rewrites history, and never splits files silently.
"""

import argparse
import pathlib
import re
import shlex
import subprocess
import sys

DOC_EXTS = frozenset({".md", ".rst", ".txt", ".adoc"})

GENERATED_NAMES = frozenset({
    "Cargo.lock",
    "package-lock.json",
    "bun.lock",
    "bun.lockb",
    "yarn.lock",
    "pnpm-lock.yaml",
    "poetry.lock",
    "Pipfile.lock",
    "go.sum",
    "Gemfile.lock",
    "composer.lock",
    "INDEX.md",
    "asset-counts.json",
    "delivered-counts.json",
    "hero-counts.json",
    "hero-dark.png",
})

GENERATED_TRIGGERS = {
    "Cargo.lock": ("Cargo.toml",),
    "package-lock.json": ("package.json",),
    "bun.lock": ("package.json",),
    "bun.lockb": ("package.json",),
    "yarn.lock": ("package.json",),
    "pnpm-lock.yaml": ("package.json",),
    "poetry.lock": ("pyproject.toml",),
    "Pipfile.lock": ("Pipfile",),
    "go.sum": ("go.mod",),
    "Gemfile.lock": ("Gemfile",),
    "composer.lock": ("composer.json",),
}


def _git(repo, args):
    proc = subprocess.run(
        ["git", "-C", str(repo), *args],
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {proc.stderr.strip()}")
    return proc.stdout


def parse_numstat(output):
    """Parse git diff --numstat lines into list of file stat dicts."""
    items = []
    for line in output.splitlines():
        if not line.strip():
            continue
        parts = line.split("\t", 2)
        if len(parts) < 3:
            continue
        add_s, del_s, path = parts
        add = int(add_s) if add_s.isdigit() else 0
        delete = int(del_s) if del_s.isdigit() else 0
        items.append({
            "path": path,
            "add": add,
            "del": delete,
            "total": add + delete,
            "binary": not (add_s.isdigit() and del_s.isdigit()),
        })
    return items


def collect_diff_stats(repo, range_spec=None, working_tree=False):
    """Read changed file stats from git without mutating repository state."""
    if working_tree or not range_spec:
        out = _git(repo, ["diff", "--no-ext-diff", "--no-color", "--numstat", "HEAD"])
        return parse_numstat(out), "HEAD", "WORKTREE"
    if "..." in range_spec:
        base, head = range_spec.split("...", 1)
        out = _git(repo, ["diff", "--no-ext-diff", "--no-color", "--numstat", f"{base}...{head}"])
    elif ".." in range_spec:
        base, head = range_spec.split("..", 1)
        out = _git(repo, ["diff", "--no-ext-diff", "--no-color", "--numstat", f"{base}..{head}"])
    else:
        base, head = range_spec, "HEAD"
        out = _git(repo, ["diff", "--no-ext-diff", "--no-color", "--numstat", f"{base}..{head}"])
    return parse_numstat(out), base or "HEAD", head or "HEAD"


def is_test_file(path):
    p = pathlib.PurePosixPath(path)
    name = p.name.lower()
    parts = [part.lower() for part in p.parts]
    if any(part in ("test", "tests", "__tests__", "spec", "specs") for part in parts[:-1]):
        return True
    if name.startswith("test_") or name.endswith("_test.py") or name.endswith("_test.go") or name.endswith("_test.rs"):
        return True
    if ".test." in name or ".spec." in name:
        return True
    return False


def is_generated_file(path):
    p = pathlib.PurePosixPath(path)
    name = p.name
    lower = path.lower()
    if name in GENERATED_NAMES:
        return True
    if ".generated." in name or name.endswith("_pb2.py") or name.endswith(".pb.go"):
        return True
    if lower.startswith("docs/by-domain/") or "counts.json" in name:
        return True
    return False


def is_doc_file(path):
    p = pathlib.PurePosixPath(path)
    if p.name == "INDEX.md":
        return False
    return p.suffix.lower() in DOC_EXTS or (len(p.parts) > 1 and p.parts[0].lower() == "docs")


def canonical_stem(path):
    """Normalize a code or test filename to its logical module stem."""
    name = pathlib.PurePosixPath(path).name.lower()
    for suffix in (".test.ts", ".test.tsx", ".test.js", ".test.jsx", ".spec.ts", ".spec.js"):
        if name.endswith(suffix):
            return name[: -len(suffix)]
    stem = pathlib.PurePosixPath(path).stem.lower()
    if stem.startswith("test_"):
        stem = stem[5:]
    if stem.endswith("_test"):
        stem = stem[:-5]
    if stem.endswith("_tests"):
        stem = stem[:-6]
    if stem.endswith(".test"):
        stem = stem[:-5]
    if stem.endswith(".spec"):
        stem = stem[:-5]
    return stem


def _slugify(text):
    slug = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    return slug[:32] or "slice"


def _read_text_for_deps(repo, head_ref, path):
    try:
        if head_ref == "WORKTREE":
            full = pathlib.Path(repo) / path
            if full.is_file():
                return full.read_text(encoding="utf-8", errors="replace")
            return ""
        return _git(repo, ["show", f"{head_ref}:{path}"])
    except (OSError, RuntimeError):
        return ""


def _build_units(stats):
    """Group files into atomic units: impl + its tests, and generated + its trigger."""
    by_path = {s["path"]: s for s in stats}
    generated = [s for s in stats if is_generated_file(s["path"])]
    tests = [s for s in stats if not is_generated_file(s["path"]) and is_test_file(s["path"])]
    docs = [s for s in stats if not is_generated_file(s["path"]) and not is_test_file(s["path"]) and is_doc_file(s["path"])]
    impls = [
        s for s in stats
        if not is_generated_file(s["path"]) and not is_test_file(s["path"]) and not is_doc_file(s["path"])
    ]

    units = []
    impl_by_stem = {}
    impl_by_name = {}
    for s in impls:
        stem = canonical_stem(s["path"])
        unit = {
            "kind": "code",
            "name": stem,
            "files": [s],
            "stems": {stem},
            "has_tests": False,
            "has_generated": False,
        }
        units.append(unit)
        impl_by_stem.setdefault(stem, []).append(unit)
        impl_by_name.setdefault(pathlib.PurePosixPath(s["path"]).name, []).append(unit)

    # Attach every test file to the implementation unit it tests
    orphan_tests = []
    for t in tests:
        t_stem = canonical_stem(t["path"])
        candidates = impl_by_stem.get(t_stem)
        if not candidates:
            # Substring match fallback (e.g. test_tokenizer_edges -> tokenizer)
            for stem, ulist in impl_by_stem.items():
                if len(stem) >= 3 and (stem in t_stem or t_stem in stem):
                    candidates = ulist
                    break
        if candidates:
            target = candidates[0]
            target["files"].append(t)
            target["has_tests"] = True
        else:
            orphan_tests.append(t)

    if orphan_tests:
        for t in orphan_tests:
            units.append({
                "kind": "test",
                "name": canonical_stem(t["path"]),
                "files": [t],
                "stems": {canonical_stem(t["path"])},
                "has_tests": True,
                "has_generated": False,
            })

    # Attach docs into one unit (or separate by top-level doc file if large)
    doc_units = []
    for d in docs:
        du = {
            "kind": "docs",
            "name": "docs-" + canonical_stem(d["path"]),
            "files": [d],
            "stems": {canonical_stem(d["path"])},
            "has_tests": False,
            "has_generated": False,
        }
        doc_units.append(du)

    # Attach generated files to the unit that triggers regeneration
    orphan_generated = []
    for g in generated:
        g_name = pathlib.PurePosixPath(g["path"]).name
        attached = False
        for trig in GENERATED_TRIGGERS.get(g_name, ()):
            if trig in impl_by_name:
                target = impl_by_name[trig][0]
                target["files"].append(g)
                target["has_generated"] = True
                attached = True
                break
        if not attached:
            # Count / index files ride with skill/agent/code changes if any exist
            code_units = [u for u in units if u["kind"] == "code"]
            if code_units:
                code_units[0]["files"].append(g)
                code_units[0]["has_generated"] = True
                attached = True
            elif doc_units:
                doc_units[0]["files"].append(g)
                doc_units[0]["has_generated"] = True
                attached = True
        if not attached:
            orphan_generated.append(g)

    if orphan_generated:
        units.append({
            "kind": "generated",
            "name": "generated",
            "files": orphan_generated,
            "stems": set(),
            "has_tests": False,
            "has_generated": True,
        })

    units.extend(doc_units)

    for u in units:
        u["files"].sort(key=lambda x: x["path"])
        u["add"] = sum(f["add"] for f in u["files"])
        u["del"] = sum(f["del"] for f in u["files"])
        u["total"] = sum(f["total"] for f in u["files"])
        u["paths"] = [f["path"] for f in u["files"]]
        u["oversized_files"] = []
    return units, by_path


def _detect_unit_dependencies(units, repo, head_ref):
    """Lightweight static import/reference scan between code units."""
    deps = {i: set() for i in range(len(units))}
    if repo is None:
        return deps
    stem_to_unit = {}
    for i, u in enumerate(units):
        if u["kind"] == "code":
            for stem in u["stems"]:
                if len(stem) >= 3:
                    stem_to_unit[stem] = i
    for i, u in enumerate(units):
        if u["kind"] != "code":
            continue
        blob = "\n".join(
            _read_text_for_deps(repo, head_ref, f["path"])
            for f in u["files"]
            if not is_test_file(f["path"]) and not is_generated_file(f["path"])
        )
        if not blob:
            continue
        for stem, target_idx in stem_to_unit.items():
            if target_idx == i:
                continue
            if re.search(rf"\b(?:import|from|require|mod|use)\b[^\n]*\b{re.escape(stem)}\b", blob):
                deps[i].add(target_idx)
    return deps


def _topo_order(units, deps):
    """Order units: dependency prerequisites first, code before docs, deterministic tie-break."""
    kind_rank = {"code": 0, "test": 1, "generated": 2, "docs": 3}
    remaining = set(range(len(units)))
    ordered = []
    while remaining:
        ready = [i for i in remaining if not (deps[i] & remaining)]
        if not ready:
            ready = sorted(remaining)
        ready.sort(key=lambda i: (kind_rank.get(units[i]["kind"], 9), units[i]["name"]))
        pick = ready[0]
        ordered.append(pick)
        remaining.remove(pick)
    return ordered


def plan_splits(stats, cap=400, repo=None, head_ref="HEAD"):
    """Compute ordered PR slices under cap, returning (slices, oversized_warnings)."""
    if cap <= 0:
        raise ValueError("--cap must be a positive integer")
    if not stats:
        return [], []

    units, _ = _build_units(stats)
    deps = _detect_unit_dependencies(units, repo, head_ref)
    order = _topo_order(units, deps)

    oversized_warnings = []
    for s in sorted(stats, key=lambda x: x["path"]):
        if s["total"] > cap:
            oversized_warnings.append({
                "path": s["path"],
                "add": s["add"],
                "del": s["del"],
                "total": s["total"],
                "cap": cap,
                "suggestion": (
                    f"{s['path']} (+{s['add']}/-{s['del']}, {s['total']} changed lines) "
                    f"exceeds --cap {cap} on its own. Split it manually into smaller modules "
                    f"(for example extract helpers/types first, then callers) — never split silently."
                ),
            })

    slices = []
    unit_to_slice = {}

    for u_idx in order:
        u = units[u_idx]
        # Try packing into the last compatible slice if under cap and kind matches
        placed = False
        if slices:
            last = slices[-1]
            same_bucket = (
                (u["kind"] == "docs" and last["kind"] == "docs")
                or (u["kind"] == "code" and last["kind"] == "code" and not u["has_generated"] and not last["has_generated"])
            )
            if same_bucket and (last["total"] + u["total"] <= cap):
                last["units"].append(u_idx)
                last["files"].extend(u["files"])
                last["add"] += u["add"]
                last["del"] += u["del"]
                last["total"] += u["total"]
                last["has_tests"] = last["has_tests"] or u["has_tests"]
                last["has_generated"] = last["has_generated"] or u["has_generated"]
                last["names"].append(u["name"])
                unit_to_slice[u_idx] = len(slices)
                placed = True
        if not placed:
            slices.append({
                "index": len(slices) + 1,
                "kind": u["kind"],
                "units": [u_idx],
                "names": [u["name"]],
                "files": list(u["files"]),
                "add": u["add"],
                "del": u["del"],
                "total": u["total"],
                "has_tests": u["has_tests"],
                "has_generated": u["has_generated"],
                "depends_on": [],
            })
            unit_to_slice[u_idx] = len(slices)

    # Compute slice-level dependencies and readable titles
    for sl in slices:
        sl_deps = set()
        for u_idx in sl["units"]:
            for dep_u in deps.get(u_idx, ()):
                dep_slice = unit_to_slice.get(dep_u)
                if dep_slice and dep_slice < sl["index"]:
                    sl_deps.add(dep_slice)
        sl["depends_on"] = sorted(sl_deps)
        if sl["kind"] == "docs":
            sl["title"] = "docs"
            sl["slug"] = "docs"
        else:
            label = " + ".join(sl["names"][:2])
            if len(sl["names"]) > 2:
                label += f" (+{len(sl['names']) - 2} more)"
            if sl["has_tests"] and "test" not in label:
                label += " + tests"
            if sl["has_generated"]:
                label += " + generated"
            sl["title"] = label
            sl["slug"] = _slugify(sl["names"][0])
        sl["files"].sort(key=lambda f: f["path"])
        sl["over_cap"] = sl["total"] > cap

    return slices, oversized_warnings


def format_plan(slices, oversized_warnings, base_ref, head_ref):
    if not slices:
        return "No changed files to split."
    lines = []
    for sl in slices:
        dep_note = ""
        if sl["depends_on"]:
            dep_note = ", depends on " + ", ".join(str(d) for d in sl["depends_on"])
        cap_note = " [OVER CAP]" if sl["over_cap"] else ""
        lines.append(
            f"{sl['index']}. {sl['title']} ({len(sl['files'])} files, +{sl['add']}/-{sl['del']}){dep_note}{cap_note}"
        )
        for f in sl["files"]:
            lines.append(f"   - {f['path']} (+{f['add']}/-{f['del']})")

    if oversized_warnings:
        lines.append("")
        lines.append("Oversized single-file warnings (not split silently):")
        for w in oversized_warnings:
            lines.append(f"- {w['suggestion']}")

    lines.append("")
    lines.append("# Git commands (printed only; none executed):")
    for sl in slices:
        branch = f"split/{sl['index']}-{sl['slug']}"
        quoted_files = " ".join(shlex.quote(f["path"]) for f in sl["files"])
        if head_ref == "WORKTREE":
            lines.append(
                f"git switch -c {shlex.quote(branch)} {shlex.quote(base_ref)} && git add -- {quoted_files}"
            )
        else:
            lines.append(
                f"git switch -c {shlex.quote(branch)} {shlex.quote(base_ref)} "
                f"&& git checkout {shlex.quote(head_ref)} -- {quoted_files}"
            )
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Plan ordered PR slices under a line cap without running mutating git commands."
    )
    ap.add_argument(
        "range_spec",
        nargs="?",
        default=None,
        help="Git commit range such as main..feature (omit with --working-tree for uncommitted changes).",
    )
    ap.add_argument(
        "--working-tree",
        action="store_true",
        help="Inspect uncommitted changes against HEAD.",
    )
    ap.add_argument(
        "--cap",
        type=int,
        default=400,
        help="Maximum changed lines (+/-) per PR slice (default: 400).",
    )
    ap.add_argument(
        "--repo",
        default=".",
        help="Path to git repository (default: .).",
    )
    args = ap.parse_args(argv)
    try:
        stats, base_ref, head_ref = collect_diff_stats(
            args.repo, range_spec=args.range_spec, working_tree=args.working_tree
        )
        slices, warnings = plan_splits(stats, cap=args.cap, repo=args.repo, head_ref=head_ref)
        print(format_plan(slices, warnings, base_ref, head_ref))
        return 0
    except (RuntimeError, ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
