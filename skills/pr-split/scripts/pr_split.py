#!/usr/bin/env python3
"""Plan ordered PR slices under a changed-line cap. Python standard library only.

Strictly read-only on git. Prints git switch -c / git checkout / git rm commands
and runs none. Never pushes, never rewrites history, and never splits files silently.
Exit codes: 0 feasible, 1 usage/runtime/git error, 2 blocked/infeasible under --cap.
"""

import argparse
import errno
import os
import pathlib
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile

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

EXIT_OK, EXIT_ERROR, EXIT_BLOCKED, MAX_DEP_READ_BYTES = 0, 1, 2, 1024 * 1024
PACKAGE_MANIFESTS = frozenset({
    "Cargo.toml", "package.json", "pyproject.toml", "go.mod", "setup.py",
    "setup.cfg", "Gemfile", "composer.json", "pom.xml", "build.gradle", "SKILL.md",
})
CONTAINER_DIRS = frozenset({
    "packages", "pkg", "pkgs", "crates", "skills", "plugins", "adapters",
    "services", "apps", "libs", "modules", "systems", "agents", "components", "workspaces",
})


class _CLIParser(argparse.ArgumentParser):
    def error(self, message):
        self.print_usage(sys.stderr)
        self.exit(EXIT_ERROR, f"{self.prog}: error: {message}\n")


def _git_bytes(repo, args, *, env=None):
    proc = subprocess.run(["git", "--no-optional-locks", "-C", str(repo), "-c", "core.quotePath=false", *args], capture_output=True, env=env)
    if proc.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {proc.stderr.decode('utf-8', errors='replace').strip()}")
    return proc.stdout


def _dec(raw):
    return raw.decode("utf-8", errors="surrogateescape")


def _parse_z_diff(raw_bytes, *, is_status=False):
    """Parse NUL-delimited git diff (--numstat -z or --name-status -z) records."""
    it, items = iter(raw_bytes.split(b"\x00")), []
    for tok in it:
        if not tok:
            continue
        if is_status:
            raw_st = _dec(tok)
            try:
                old_path, path = (_dec(next(it)), _dec(next(it))) if raw_st[0] in ("R", "C") else (None, _dec(next(it)))
            except StopIteration as exc:
                raise RuntimeError("truncated --name-status -z record") from exc
            if not path or (old_path is not None and not old_path):
                raise RuntimeError("malformed --name-status -z record: empty path")
            items.append({"status": raw_st[0], "raw_status": raw_st, "path": path, "old_path": old_path})
        else:
            parts = _dec(tok).split("\t", 2)
            if len(parts) != 3:
                raise RuntimeError(f"malformed --numstat -z record: {_dec(tok)!r}")
            add_s, del_s, path = parts
            try:
                old_path, path = (_dec(next(it)), _dec(next(it))) if path == "" else (None, path)
            except StopIteration as exc:
                raise RuntimeError("truncated --numstat -z rename record") from exc
            if not path or (old_path is not None and not old_path):
                raise RuntimeError("malformed --numstat -z record: empty path")
            if add_s == "-" and del_s == "-":
                binary, add, delete = True, 0, 0
            elif add_s.isascii() and add_s.isdigit() and del_s.isascii() and del_s.isdigit():
                binary, add, delete = False, int(add_s), int(del_s)
            else:
                raise RuntimeError(f"malformed --numstat -z counts for {path}: {add_s!r}/{del_s!r}")
            items.append({"path": path, "old_path": old_path, "add": add, "del": delete, "total": add + delete, "binary": binary})
    return items


def collect_untracked_files(repo):
    """List excluded untracked files without touching or refreshing the Git index."""
    raw = _git_bytes(repo, ["ls-files", "--others", "--exclude-standard", "-z"])
    return sorted(_dec(tok) for tok in raw.split(b"\x00") if tok)


def _resolve_commit(repo, rev):
    return _git_bytes(repo, ["rev-parse", "--verify", f"{rev}^{{commit}}"]).decode("utf-8").strip()


def _merge_diff_inventories(numstat_items, status_items):
    """Join --numstat -z and --name-status -z inventories strictly; fail closed on any mismatch."""
    ns_map = {}
    for x in numstat_items:
        key = (x["path"], x["old_path"])
        if key in ns_map:
            raise RuntimeError(f"inconsistent git diff inventory: duplicate --numstat entry for {x['path']}")
        ns_map[key] = x
    stats, seen_st = [], set()
    for st in status_items:
        key = (st["path"], st["old_path"])
        if key in seen_st:
            raise RuntimeError(f"inconsistent git diff inventory: duplicate --name-status entry for {st['path']}")
        seen_st.add(key)
        ns = ns_map.pop(key, None)
        if ns is None:
            raise RuntimeError(f"inconsistent git diff inventory: missing --numstat entry for {st['path']}")
        stats.append({**st, "add": ns["add"], "del": ns["del"], "total": ns["total"], "binary": ns["binary"]})
    if ns_map:
        extra = ", ".join(sorted(k[0] for k in ns_map))
        raise RuntimeError(f"inconsistent git diff inventory: missing --name-status entry for {extra}")
    return stats


def collect_diff_stats(repo, range_spec=None, working_tree=False):
    """Read changed file stats from git using immutable commit SHAs without mutating state."""
    if range_spec and range_spec.startswith("-"):
        raise ValueError(f"invalid range spec: {range_spec}")
    if working_tree or not range_spec:
        base_sha, head_sha = _resolve_commit(repo, "HEAD"), "WORKTREE"
        diff_args = [base_sha]
    elif "..." in range_spec:
        b, h = range_spec.split("...", 1)
        left_sha, head_sha = _resolve_commit(repo, b or "HEAD"), _resolve_commit(repo, h or "HEAD")
        mbs = [line.strip() for line in _git_bytes(repo, ["merge-base", "--all", left_sha, head_sha]).decode("utf-8").splitlines() if line.strip()]
        if len(mbs) != 1:
            raise RuntimeError(f"cannot determine unique merge-base for {range_spec} (found {len(mbs)})")
        base_sha = mbs[0]
        diff_args = [f"{base_sha}..{head_sha}"]
    elif ".." in range_spec:
        b, h = range_spec.split("..", 1)
        base_sha, head_sha = _resolve_commit(repo, b or "HEAD"), _resolve_commit(repo, h or "HEAD")
        diff_args = [f"{base_sha}..{head_sha}"]
    else:
        base_sha, head_sha = _resolve_commit(repo, range_spec), _resolve_commit(repo, "HEAD")
        diff_args = [f"{base_sha}..{head_sha}"]
    flags = ["diff", "--no-ext-diff", "--no-color", "-M"]
    if head_sha == "WORKTREE":
        # Copy the index into a throwaway temp dir so git diff never refreshes the real .git/index.
        idx_spec = os.getenv("GIT_INDEX_FILE") or _dec(_git_bytes(repo, ["rev-parse", "--git-path", "index"])).strip()
        real_idx = pathlib.Path(idx_spec) if os.path.isabs(idx_spec) else (pathlib.Path(repo) / idx_spec)
        with tempfile.TemporaryDirectory() as tmp_dir:
            tmp_idx = pathlib.Path(tmp_dir) / "index"
            if real_idx.is_file():
                shutil.copy2(real_idx, tmp_idx)
            env = {"GIT_INDEX_FILE": str(tmp_idx)}
            keys = ("PATH", "HOME", "TMPDIR", "LANG", "LC_ALL", "XDG_CONFIG_HOME", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_NOSYSTEM", "GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR")
            if sys.platform == "win32":
                keys += ("SystemRoot", "TEMP", "TMP", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA")
            for key in keys:
                val = os.getenv(key)
                if val is not None:
                    env[key] = val
            ns_items = _parse_z_diff(_git_bytes(repo, [*flags, "--numstat", "-z", *diff_args], env=env))
            st_items = _parse_z_diff(_git_bytes(repo, [*flags, "--name-status", "-z", *diff_args], env=env), is_status=True)
    else:
        ns_items = _parse_z_diff(_git_bytes(repo, [*flags, "--numstat", "-z", *diff_args]))
        st_items = _parse_z_diff(_git_bytes(repo, [*flags, "--name-status", "-z", *diff_args]), is_status=True)
    return _merge_diff_inventories(ns_items, st_items), base_sha, head_sha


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
    if ".generated." in name or ".gen." in name or name.endswith("_pb2.py") or name.endswith(".pb.go"):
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


def _valid_rel(path):
    p = pathlib.PurePosixPath(path) if path and "\x00" not in path else None
    return None if (p is None or p.is_absolute() or any(x in ("", ".", "..") for x in p.parts)) else p


def _open_worktree_fd(repo, rel_path, *, directory=False):
    """Open rel_path inside repo via step-by-step dir_fd + O_NOFOLLOW traversal (no TOCTOU)."""
    rel = _valid_rel(rel_path)
    if rel is None:
        return None, f"invalid repository path ({rel_path})"
    nofollow, o_dir = getattr(os, "O_NOFOLLOW", None), getattr(os, "O_DIRECTORY", None)
    if nofollow is None or o_dir is None or os.open not in getattr(os, "supports_dir_fd", set()):
        return None, f"safe dir_fd traversal unsupported on this platform ({rel_path})"
    o_clo = getattr(os, "O_CLOEXEC", 0)
    o_nb = getattr(os, "O_NONBLOCK", 0)
    try:
        cur_fd = os.open(os.path.realpath(str(repo)), os.O_RDONLY | o_dir | o_clo)
    except OSError:
        return None, f"unreadable repository root ({rel_path})"
    try:
        for i, part in enumerate(rel.parts):
            is_last = i == len(rel.parts) - 1
            flags = os.O_RDONLY | nofollow | o_clo | (o_dir if (directory or not is_last) else o_nb)
            try:
                next_fd = os.open(part, flags, dir_fd=cur_fd)
            except OSError as exc:
                if exc.errno == errno.ENOENT:
                    return None, f"missing path ({rel_path})"
                if exc.errno == errno.ELOOP:
                    return None, f"symlink skipped ({rel_path})"
                if exc.errno == errno.ENOTDIR:
                    try:
                        if stat.S_ISLNK(os.lstat(part, dir_fd=cur_fd).st_mode):
                            return None, f"symlink skipped ({rel_path})"
                    except OSError:
                        pass
                return None, f"unreadable file ({rel_path})"
            os.close(cur_fd)
            cur_fd = next_fd
        out_fd, cur_fd = cur_fd, -1
        return out_fd, None
    finally:
        if cur_fd >= 0:
            os.close(cur_fd)


def _read_text_for_deps(repo, head_ref, path, *, max_bytes=None):
    """Read a regular in-repo UTF-8 file (<= max_bytes, no symlinks). Returns (text, err)."""
    limit = MAX_DEP_READ_BYTES if max_bytes is None else max_bytes
    if head_ref == "WORKTREE":
        fd, err = _open_worktree_fd(repo, path)
        if err:
            return None, err
        try:
            with os.fdopen(fd, "rb") as fh:
                st = os.fstat(fh.fileno())
                if not stat.S_ISREG(st.st_mode):
                    return None, f"non-regular file ({path})"
                raw = None if st.st_size > limit else fh.read(limit + 1)
        except OSError:
            return None, f"unreadable file ({path})"
    else:
        if _valid_rel(path) is None:
            return None, f"invalid repository path ({path})"
        try:
            entries = [t for t in _git_bytes(repo, ["ls-tree", "-z", "-l", head_ref, "--", path]).split(b"\x00") if t]
            if len(entries) != 1 or b"\t" not in entries[0]:
                return None, f"expected single exact git tree entry ({path})"
            meta_b, entry_path_b = entries[0].split(b"\t", 1)
            if _dec(entry_path_b) != path:
                return None, f"git tree entry path mismatch ({path})"
            fields = meta_b.decode("utf-8", errors="replace").split()
            if len(fields) < 4:
                return None, f"missing git object ({path})"
            mode, obj_type, sha, size_s = fields[:4]
            if mode == "120000":
                return None, f"symlink skipped ({path})"
            if mode not in ("100644", "100755") or obj_type != "blob":
                return None, f"non-regular git object mode {mode} ({path})"
            raw = None if (not size_s.isdigit() or int(size_s) > limit) else _git_bytes(repo, ["cat-file", "blob", sha])
        except RuntimeError:
            return None, f"unreadable git object ({path})"
    if raw is None or len(raw) > limit:
        return None, f"exceeds {limit}-byte read limit ({path})"
    try:
        return raw.decode("utf-8"), None
    except UnicodeDecodeError:
        return None, f"invalid UTF-8 ({path})"


def _detect_manifest_dirs(stats, repo=None, head_ref="HEAD"):
    mdirs, uncertain_dirs, ancs, mnotes = set(), set(), set(), []
    for s in stats:
        p = pathlib.PurePosixPath(s["path"])
        if p.name in PACKAGE_MANIFESTS and p.parent.as_posix() not in ("", "."):
            mdirs.add(p.parent.as_posix())
        ancs.update(a.as_posix() for a in p.parents if a.as_posix() not in ("", "."))
    if repo is None or not ancs:
        return mdirs, uncertain_dirs, mnotes
    if head_ref == "WORKTREE":
        nofollow, o_clo, o_nb = getattr(os, "O_NOFOLLOW", 0), getattr(os, "O_CLOEXEC", 0), getattr(os, "O_NONBLOCK", 0)
        for a in sorted(ancs):
            dir_fd, err = _open_worktree_fd(repo, a, directory=True)
            if err:
                if not err.startswith("missing path "):
                    uncertain_dirs.add(a)
                    mnotes.append(f"Uncertain package scope for {a}: {err}; withholding inferred pairings across this directory.")
                continue
            try:
                dir_notes = []
                for m in sorted(PACKAGE_MANIFESTS):
                    try:
                        mfd = os.open(m, os.O_RDONLY | nofollow | o_clo | o_nb, dir_fd=dir_fd)
                    except OSError as exc:
                        if exc.errno == errno.ENOENT:
                            continue
                        reason = f"symlink skipped ({a}/{m})" if exc.errno == errno.ELOOP else f"cannot inspect {a}/{m} ({errno.errorcode.get(exc.errno, exc.errno)})"
                        uncertain_dirs.add(a)
                        dir_notes.append(f"Uncertain package scope for {a}: {reason}; withholding inferred pairings across this directory.")
                        continue
                    try:
                        if stat.S_ISREG(os.fstat(mfd).st_mode):
                            mdirs.add(a)
                            uncertain_dirs.discard(a)
                            dir_notes.clear()
                            break
                    except OSError as exc:
                        uncertain_dirs.add(a)
                        dir_notes.append(f"Uncertain package scope for {a}: cannot stat {a}/{m} ({errno.errorcode.get(exc.errno, exc.errno)}); withholding inferred pairings across this directory.")
                    finally:
                        os.close(mfd)
                mnotes.extend(dir_notes)
            finally:
                os.close(dir_fd)
    else:
        valid_ancs = [f"{a}/" for a in sorted(ancs) if _valid_rel(a) is not None]
        if valid_ancs:
            try:
                for tok in _git_bytes(repo, ["ls-tree", "-z", "--name-only", head_ref, "--", *valid_ancs]).split(b"\x00"):
                    p = pathlib.PurePosixPath(_dec(tok)) if tok else None
                    if p and p.name in PACKAGE_MANIFESTS and p.parent.as_posix() not in ("", "."):
                        mdirs.add(p.parent.as_posix())
            except RuntimeError as exc:
                uncertain_dirs.update(ancs - mdirs)
                mnotes.append(f"Package manifest lookup failed at {head_ref}: {exc}; uncertain package scope — withholding inferred pairings across affected directories.")
    return mdirs, uncertain_dirs, mnotes


def resolve_package_scope(path, manifest_dirs=()):
    p = pathlib.PurePosixPath(path)
    if hit := next((a.as_posix() for a in p.parents if a.as_posix() in manifest_dirs), None):
        return hit
    parts = p.parts
    if len(parts) >= 4 and parts[0].lower() == "evals" and parts[1].lower() in CONTAINER_DIRS:
        return f"{parts[0]}/{parts[1]}/{parts[2]}"
    if len(parts) >= 3 and parts[0].lower() in CONTAINER_DIRS:
        return f"{parts[0]}/{parts[1]}"
    return parts[0] if len(parts) == 2 and parts[0].lower() in CONTAINER_DIRS else ""


def _resolve_scope_checked(path, manifest_dirs, uncertain_dirs):
    for anc in pathlib.PurePosixPath(path).parents:
        a = anc.as_posix()
        if a in manifest_dirs:
            return a, False
        if a in uncertain_dirs:
            return a, True
    return resolve_package_scope(path, manifest_dirs), False


def _build_units(stats, repo=None, head_ref="HEAD"):
    """Group files into package-scoped atomic units, flagging ambiguous or unpaired files."""
    mdirs, uncertain_dirs, notes = _detect_manifest_dirs(stats, repo=repo, head_ref=head_ref)
    scoped = []
    for s in stats:
        pkg, is_uncertain = _resolve_scope_checked(s["path"], mdirs, uncertain_dirs)
        scoped.append({"old_path": None, "status": "M", "raw_status": s.get("status", "M"), **s, "package": pkg, "scope_uncertain": is_uncertain})
    stats = scoped
    generated = [s for s in stats if is_generated_file(s["path"])]
    tests = [s for s in stats if not is_generated_file(s["path"]) and is_test_file(s["path"])]
    docs = [s for s in stats if not is_generated_file(s["path"]) and not is_test_file(s["path"]) and is_doc_file(s["path"])]
    impls = [
        s for s in stats
        if not is_generated_file(s["path"]) and not is_test_file(s["path"]) and not is_doc_file(s["path"])
    ]

    units = []
    impls_by_pkg, impl_by_stem, impl_by_name = {}, {}, {}
    for s in impls:
        pkg = s["package"]
        stem = canonical_stem(s["path"])
        unit = {
            "kind": "code",
            "package": pkg,
            "name": stem,
            "files": [s],
            "stems": {stem},
            "has_tests": False,
            "has_generated": False,
            "scope_uncertain": s["scope_uncertain"],
        }
        units.append(unit)
        if not s["scope_uncertain"]:
            impls_by_pkg.setdefault(pkg, []).append(unit)
            impl_by_stem.setdefault((pkg, stem), []).append(unit)
            impl_by_name.setdefault((pkg, pathlib.PurePosixPath(s["path"]).name), []).append(unit)

    def _same_dir(cands, file_path):
        d = pathlib.PurePosixPath(file_path).parent.as_posix()
        coloc = [u for u in cands if pathlib.PurePosixPath(u["files"][0]["path"]).parent.as_posix() == d]
        return coloc if len(coloc) == 1 else cands

    # Attach every test file ONLY within its own confirmed package scope
    orphan_tests = []
    for t in tests:
        pkg, t_stem, sc = t["package"], canonical_stem(t["path"]), t["package"] or "<root>"
        if t["scope_uncertain"]:
            notes.append(f"Unpaired test file {t['path']} in uncertain scope {sc} (inferred pairing withheld due to uncertain package scope).")
            orphan_tests.append(t)
            continue
        candidates = list(impl_by_stem.get((pkg, t_stem), ()))
        candidates = _same_dir(candidates, t["path"]) if len(candidates) > 1 else (candidates or [u for u in impls_by_pkg.get(pkg, ()) if len(u["name"]) >= 3 and (u["name"] in t_stem or t_stem in u["name"])])
        if len(candidates) == 1:
            candidates[0]["files"].append(t)
            candidates[0]["has_tests"] = True
        else:
            notes.append(f"Ambiguous test target for {t['path']} in scope {sc} (matches: {', '.join(sorted(u['files'][0]['path'] for u in candidates))}); kept unpaired — verify pairing manually." if candidates else f"Unpaired test file {t['path']} in scope {sc} (no matching implementation file changed in this scope).")
            orphan_tests.append(t)

    if orphan_tests:
        for t in orphan_tests:
            units.append({
                "kind": "test",
                "package": t["package"],
                "name": canonical_stem(t["path"]),
                "files": [t],
                "stems": {canonical_stem(t["path"])},
                "has_tests": True,
                "has_generated": False,
                "scope_uncertain": t["scope_uncertain"],
            })

    # Attach docs into one unit (or separate by top-level doc file if large)
    doc_units = []
    for d in docs:
        du = {
            "kind": "docs",
            "package": d["package"],
            "name": "docs-" + canonical_stem(d["path"]),
            "files": [d],
            "stems": {canonical_stem(d["path"])},
            "has_tests": False,
            "has_generated": False,
            "scope_uncertain": d["scope_uncertain"],
        }
        doc_units.append(du)

    # Attach generated files ONLY to a known trigger in the same confirmed package scope; keep unmatched orphans separate
    orphan_gen = []
    for g in generated:
        pkg, g_name = g["package"], pathlib.PurePosixPath(g["path"]).name
        sc, ln = pkg or "<root>", g_name.lower()
        if g["scope_uncertain"]:
            notes.append(f"Unpaired generated file {g['path']} in uncertain scope {sc} (inferred pairing withheld due to uncertain package scope).")
            orphan_gen.append(g)
            continue
        gen_stem = ln[:-7] if ln.endswith("_pb2.py") else (ln[:-6] if ln.endswith(".pb.go") else next((ln.split(m, 1)[0] for m in (".generated.", ".gen.") if m in ln), None))
        if g_name in GENERATED_TRIGGERS:
            cands = _same_dir([u for trig in GENERATED_TRIGGERS[g_name] for u in impl_by_name.get((pkg, trig), ())], g["path"])
            empty, ambig = f"expected trigger {'/'.join(GENERATED_TRIGGERS[g_name])} not changed in this scope", f"multiple triggers: {', '.join(sorted(u['files'][0]['path'] for u in cands))}"
        elif gen_stem:
            cands = list(impl_by_stem.get((pkg, gen_stem), ()))
            empty, ambig = f"no matching '{gen_stem}' source changed in this scope", f"matches: {', '.join(sorted(u['files'][0]['path'] for u in cands))}"
        else:
            cands = []
            empty, ambig = "no explicit trigger mapping — keep it with the slice that regenerates it", ""
        if len(cands) == 1:
            cands[0]["files"].append(g)
            cands[0]["has_generated"] = True
        else:
            notes.append(f"{'Ambiguous' if cands else 'Unpaired'} generated file {g['path']} in scope {sc} ({ambig if cands else empty}); kept unpaired.")
            orphan_gen.append(g)

    for g in sorted(orphan_gen, key=lambda x: x["path"]):
        units.append({"kind": "generated", "package": g["package"], "name": f"generated-{canonical_stem(g['path'])}", "files": [g], "stems": set(), "has_tests": False, "has_generated": True, "scope_uncertain": g["scope_uncertain"]})

    units.extend(doc_units)

    for u in units:
        u["files"].sort(key=lambda x: x["path"])
        u["add"] = sum(f["add"] for f in u["files"])
        u["del"] = sum(f["del"] for f in u["files"])
        u["total"] = sum(f["total"] for f in u["files"])
        u["binary_count"] = sum(1 for f in u["files"] if f["binary"])
        u["paths"] = [f["path"] for f in u["files"]]
    return units, notes


def _detect_unit_dependencies(units, repo, head_ref):
    """Package-scoped static import/reference scan with safe reads and ambiguity reporting."""
    deps, notes = {i: set() for i in range(len(units))}, []
    if repo is None:
        return deps, notes
    pkg_stems = {}
    for i, u in enumerate(units):
        if u["kind"] == "code" and not u.get("scope_uncertain"):
            for stem in u["stems"]:
                if len(stem) >= 3:
                    pkg_stems.setdefault((u["package"], stem), []).append(i)
    for i, u in enumerate(units):
        if u["kind"] != "code" or u.get("scope_uncertain"):
            continue
        pkg = u["package"]
        for f in u["files"]:
            if is_test_file(f["path"]) or is_generated_file(f["path"]) or f["status"] == "D":
                continue
            text, err = (None, "binary file") if f["binary"] else _read_text_for_deps(repo, head_ref, f["path"])
            if err is not None:
                notes.append(f"Unknown dependencies for {f['path']}: {err}.")
            elif text:
                for (t_pkg, stem), targets in pkg_stems.items():
                    others = [idx for idx in targets if idx != i] if t_pkg == pkg else []
                    matches = list(re.finditer(rf"\b(?:import|from|require|mod|use)\b[^\n]*\b{re.escape(stem)}\b", text)) if others else []
                    if not matches:
                        continue
                    if len(targets) == 1:
                        deps[i].add(others[0])
                        continue
                    parents = [pathlib.PurePosixPath(units[idx]["files"][0]["path"]).parent.name for idx in targets]
                    dis = {idx for m in matches for idx in others if (pn := pathlib.PurePosixPath(units[idx]["files"][0]["path"]).parent.name) and parents.count(pn) == 1 and re.search(rf"\b{re.escape(pn)}\b", m.group(0))}
                    if len(dis) == 1:
                        deps[i].add(next(iter(dis)))
                    else:
                        notes.append(f"Ambiguous dependency in {f['path']} referencing duplicate stem '{stem}' in scope {pkg or '<root>'} (candidates: {', '.join(sorted(units[idx]['files'][0]['path'] for idx in others))}); dependency not assumed.")
    return deps, notes


def _tarjan_scc(n, edges):
    """Tarjan's algorithm for strongly connected components."""
    idx, low, stack, on_stack, sccs = {}, {}, [], set(), []
    def visit(v):
        idx[v] = low[v] = len(idx)
        stack.append(v)
        on_stack.add(v)
        for w in sorted(edges.get(v, ())):
            if w not in idx:
                visit(w)
                low[v] = min(low[v], low[w])
            elif w in on_stack:
                low[v] = min(low[v], idx[w])
        if low[v] == idx[v]:
            comp = []
            while (node := stack.pop()) != v:
                on_stack.remove(node)
                comp.append(node)
            on_stack.remove(v)
            comp.append(v)
            sccs.append(sorted(comp))
    for start in range(n):
        if start not in idx:
            visit(start)
    return sccs


def _condense_cycles(units, deps):
    """Merge mutually dependent SCC cycles into atomic groups and condense edges into a DAG."""
    groups, u2g = [], {}
    for comp in _tarjan_scc(len(units), deps):
        gid = len(groups)
        for u_idx in comp:
            u2g[u_idx] = gid
        if len(comp) == 1:
            u = units[comp[0]]
            groups.append({**u, "names": [u["name"]], "files": list(u["files"]), "is_cycle": False, "cycle_members": []})
        else:
            ms = sorted(comp, key=lambda x: (units[x]["name"], units[x]["files"][0]["path"]))
            files = sorted((f for x in ms for f in units[x]["files"]), key=lambda f: f["path"])
            mnames = [units[x]["name"] for x in ms]
            groups.append({"kind": "code", "package": units[ms[0]]["package"], "name": " + ".join(mnames), "names": mnames, "files": files, "add": sum(f["add"] for f in files), "del": sum(f["del"] for f in files), "total": sum(f["total"] for f in files), "binary_count": sum(1 for f in files if f["binary"]), "has_tests": any(units[x]["has_tests"] for x in ms), "has_generated": any(units[x]["has_generated"] for x in ms), "scope_uncertain": any(units[x].get("scope_uncertain") for x in ms), "is_cycle": True, "cycle_members": mnames})
    gdeps = {g: {u2g[d] for u_idx, ds in deps.items() if u2g[u_idx] == g for d in ds if u2g[d] != g} for g in range(len(groups))}
    return groups, gdeps


def _topo_order(units, deps):
    """Order units: dependency prerequisites first, code before docs, deterministic tie-break."""
    kind_rank = {"code": 0, "test": 1, "generated": 2, "docs": 3}
    remaining = set(range(len(units)))
    ordered = []
    while remaining:
        ready = [i for i in remaining if not (deps[i] & remaining)]
        if not ready:
            raise RuntimeError("internal error: condensed dependency graph contains a cycle")
        ready.sort(key=lambda i: (kind_rank.get(units[i]["kind"], 9), units[i]["package"], units[i]["name"], units[i]["files"][0]["path"]))
        pick = ready[0]
        ordered.append(pick)
        remaining.remove(pick)
    return ordered


def plan_splits(stats, cap=400, repo=None, head_ref="HEAD", *, untracked_files=None):
    """Compute ordered PR slices under cap, returning a structured plan dict."""
    if cap <= 0:
        raise ValueError("--cap must be a positive integer")
    untracked = sorted(untracked_files or ())
    if not stats:
        return {"slices": [], "blocked": [], "notes": [], "is_blocked": False, "cap": cap, "untracked_files": untracked}

    raw_units, unit_notes = _build_units(stats, repo=repo, head_ref=head_ref)
    raw_deps, dep_notes = _detect_unit_dependencies(raw_units, repo, head_ref)
    units, deps = _condense_cycles(raw_units, raw_deps)
    order = _topo_order(units, deps)
    notes = list(unit_notes) + list(dep_notes)
    if bin_paths := sorted(s["path"] for s in stats if s.get("binary")):
        notes.append(f"Binary file(s) with unmeasured line size (not counted as 0 lines; review manually against --cap {cap}): {', '.join(bin_paths)}.")

    oversized_warnings, oversized_singles = [], set()
    for s in sorted(stats, key=lambda x: x["path"]):
        if s["total"] > cap:
            oversized_singles.add(s["path"])
            oversized_warnings.append({
                "kind": "oversized_file",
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
        # Try packing into the last compatible slice if under cap and kind/package match
        placed = False
        if slices:
            last = slices[-1]
            same_bucket = (
                u["package"] == last["package"] and not u["is_cycle"] and not last["is_cycle"]
                and not u.get("scope_uncertain") and not last.get("scope_uncertain")
                and u["binary_count"] == 0 and last["binary_count"] == 0 and u["total"] <= cap and last["total"] <= cap
                and (
                    (u["kind"] == "docs" and last["kind"] == "docs")
                    or (u["kind"] == "code" and last["kind"] == "code" and not u["has_generated"] and not last["has_generated"])
                )
            )
            if same_bucket and (last["total"] + u["total"] <= cap):
                last["units"].append(u_idx)
                last["files"].extend(u["files"])
                last["add"] += u["add"]
                last["del"] += u["del"]
                last["total"] += u["total"]
                last["binary_count"] += u["binary_count"]
                last["has_tests"] = last["has_tests"] or u["has_tests"]
                last["has_generated"] = last["has_generated"] or u["has_generated"]
                last["names"].extend(u["names"])
                unit_to_slice[u_idx] = len(slices)
                placed = True
        if not placed:
            slices.append({
                "index": len(slices) + 1,
                "kind": u["kind"],
                "package": u["package"],
                "units": [u_idx],
                "names": list(u["names"]),
                "files": list(u["files"]),
                "add": u["add"],
                "del": u["del"],
                "total": u["total"],
                "binary_count": u["binary_count"],
                "has_tests": u["has_tests"],
                "has_generated": u["has_generated"],
                "scope_uncertain": u.get("scope_uncertain", False),
                "is_cycle": u["is_cycle"],
                "cycle_members": list(u["cycle_members"]),
                "depends_on": [],
            })
            unit_to_slice[u_idx] = len(slices)

    # Compute slice-level dependencies and readable titles
    for sl in slices:
        sl_deps = set()
        for u_idx in sl["units"]:
            for dep_u in deps.get(u_idx, ()):
                dep_slice = unit_to_slice.get(dep_u)
                if dep_slice and dep_slice != sl["index"]:
                    if dep_slice > sl["index"]:
                        raise RuntimeError("internal error: forward slice dependency encountered")
                    sl_deps.add(dep_slice)
        sl["depends_on"] = sorted(sl_deps)
        if sl["kind"] == "docs":
            base_title, base_slug = "docs", "docs"
        else:
            label = " + ".join(sl["names"][:2])
            if len(sl["names"]) > 2:
                label += f" (+{len(sl['names']) - 2} more)"
            if sl["kind"] == "test":
                base_title, base_slug = f"{label} (unpaired test)", f"test-{sl['names'][0]}"
            else:
                if sl["has_tests"] and "test" not in label:
                    label += " + tests"
                if sl["has_generated"] and "generated" not in label:
                    label += " + generated"
                base_title, base_slug = label, sl["names"][0]
        sl["title"] = f"{sl['package']}: {base_title}" if sl["package"] else base_title
        sl["slug"] = _slugify(f"{sl['package']}-{base_slug}" if sl["package"] else base_slug)
        sl["files"].sort(key=lambda f: f["path"])
        sl["over_cap"] = sl["blocked"] = sl["total"] > cap
        fstr = ", ".join(f["path"] for f in sl["files"])
        if sl["is_cycle"]:
            mstr = ", ".join(sl["cycle_members"])
            if sl["blocked"]:
                oversized_warnings.append({"kind": "oversized_cycle", "paths": [f["path"] for f in sl["files"]], "add": sl["add"], "del": sl["del"], "total": sl["total"], "cap": cap, "suggestion": f"Dependency cycle ({mstr}: {fstr}; +{sl['add']}/-{sl['del']}, {sl['total']} changed lines) exceeds --cap {cap} as an indivisible group. Break the cycle manually (extract shared types/interfaces into a base module first, then split the dependents) — never discard dependencies or split silently."})
            else:
                notes.append(f"Dependency cycle grouped together in slice {sl['index']} ({mstr}; +{sl['add']}/-{sl['del']} <= --cap {cap}).")
        elif sl["blocked"] and len(sl["files"]) > 1:
            fit = " even though each member file fits individually" if all(f["path"] not in oversized_singles for f in sl["files"]) else ""
            oversized_warnings.append({"kind": "oversized_group", "paths": [f["path"] for f in sl["files"]], "add": sl["add"], "del": sl["del"], "total": sl["total"], "cap": cap, "suggestion": f"Indivisible group '{sl['title']}' ({fstr}; +{sl['add']}/-{sl['del']}, {sl['total']} changed lines) exceeds --cap {cap}{fit}. Split the implementation/trigger and paired test or generated files into smaller cohesive modules manually — never separate them or split silently."})

    return {"slices": slices, "blocked": oversized_warnings, "notes": notes, "is_blocked": bool(oversized_warnings) or any(s["blocked"] for s in slices), "cap": cap, "untracked_files": untracked}


def format_plan(plan, base_ref, head_ref):
    slices, blocked, notes, cap, untracked = plan["slices"], plan["blocked"], plan["notes"], plan["cap"], plan.get("untracked_files", [])
    if not slices:
        return ("\n".join(["No tracked changed files to split.", "", "Excluded untracked files (not included in git diff HEAD; stage or commit them first if they belong in the split):", *(f"- {p}" for p in untracked)]) if untracked else "No changed files to split.")
    lines = []
    for sl in slices:
        dep_note = ", depends on " + ", ".join(str(d) for d in sl["depends_on"]) if sl["depends_on"] else ""
        fword = "1 file" if len(sl["files"]) == 1 else f"{len(sl['files'])} files"
        sz = f"+{sl['add']}/-{sl['del']}" if sl["binary_count"] == 0 else (f"{sl['binary_count']} binary (size unknown)" if sl["binary_count"] == len(sl["files"]) else f"+{sl['add']}/-{sl['del']}, {sl['binary_count']} binary (size unknown)")
        cyc_note = f" [cycle: {', '.join(sl['cycle_members'])}]" if sl["is_cycle"] else ""
        cap_note = " [BLOCKED: OVER CAP]" if sl["blocked"] else ""
        lines.append(f"{sl['index']}. {sl['title']} ({fword}, {sz}){dep_note}{cyc_note}{cap_note}")
        for f in sl["files"]:
            st, old = f.get("status", "M"), f.get("old_path")
            pdisp = f"{old} -> {f['path']} [{st}]" if st in ("R", "C") and old else (f"{f['path']} [{st}]" if st in ("D", "T") else f["path"])
            sdisp = "(binary (size unknown))" if f.get("binary") else f"(+{f['add']}/-{f['del']})"
            lines.append(f"   - {pdisp} {sdisp}")

    for heading, rows in (
        (f"Blocked — infeasible under --cap {cap} (not split silently):", [w["suggestion"] for w in blocked]),
        ("Notes & warnings:", notes),
        ("Excluded untracked files (not included in git diff HEAD; stage or commit them first if they belong in the split):", untracked),
    ):
        if rows:
            lines.extend(["", heading, *(f"- {r}" for r in rows)])

    lines.append("")
    if plan["is_blocked"]:
        lines.append(f"# Git commands suppressed: plan is blocked (one or more files or indivisible groups exceed --cap {cap}).")
        lines.append("# Resolve the blocked items manually above, then re-run pr_split.py to generate runnable slice commands.")
        if head_ref == "WORKTREE":
            lines.append("# Note: --working-tree mode also requires committing changes to a stable ref before checking out isolated slice branches.")
    elif head_ref == "WORKTREE":
        lines.append("# Git commands withheld (--working-tree mode):")
        lines.append("# Uncommitted working-tree changes have no stable commit ref, so staging commands would carry unrelated dirty files across branches instead of isolating each slice.")
        lines.append("# Commit your working tree to a temporary branch (or create a commit/stash ref), then re-run pr_split.py <base>..<temp-ref> to print isolated slice commands.")
    else:
        lines.append("# Git commands (printed only; none executed):")
        lines.append("# Prerequisite: start from a clean working tree and index; each command commits its slice cleanly before switching.")
        anc, withheld = {}, set()
        for sl in slices:
            idx, deps = sl["index"], sl["depends_on"]
            anc[idx] = set(deps).union(*(anc.get(d, set()) for d in deps))
            prereqs = sorted(d for d in deps if not any(d in anc.get(o, set()) for o in deps if o != d))
            withheld_deps = sorted(d for d in deps if d in withheld)
            if len(prereqs) > 1 or withheld_deps:
                withheld.add(idx)
                if len(prereqs) > 1:
                    reason = f"multiple independent prerequisites (slices {', '.join(map(str, prereqs))})"
                else:
                    reason = f"depends on withheld slice(s) {', '.join(map(str, withheld_deps))}"
                lines.append(
                    f"# Commands withheld for slice {idx} ({sl['title']}): {reason}. "
                    f"Integrate the prerequisites into a verified commit first, then re-run pr_split.py <integrated-sha>..{head_ref} to generate commands."
                )
                continue
            branch, eff_base = f"split/{idx}-{sl['slug']}", base_ref
            if len(prereqs) == 1:
                pr_sl = slices[prereqs[0] - 1]
                eff_base = f"split/{pr_sl['index']}-{pr_sl['slug']}"
                lines.append(f"# slice {idx} depends on slice {pr_sl['index']} (stack on committed {eff_base}, or land slice {pr_sl['index']} into {base_ref} first and branch from updated base):")
            rm_p = sorted({f["path"] for f in sl["files"] if f.get("status") == "D"} | {f["old_path"] for f in sl["files"] if f.get("status") == "R" and f.get("old_path")})
            co_p = sorted({f["path"] for f in sl["files"] if f.get("status") != "D"})
            parts = [f"git switch -c {shlex.quote(branch)} {shlex.quote(eff_base)}"]
            if rm_p:
                parts.append("git --literal-pathspecs rm -- " + " ".join(shlex.quote(p) for p in rm_p))
            if co_p:
                parts.append(f"git --literal-pathspecs checkout {shlex.quote(head_ref)} -- " + " ".join(shlex.quote(p) for p in co_p))
            msg = f"split {idx}: {sl['title']}"
            parts.append(f"git commit -m {shlex.quote(msg)}")
            lines.append(" && ".join(parts))
    return "\n".join(lines)


def main(argv=None):
    ap = _CLIParser(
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
        untracked = collect_untracked_files(args.repo) if head_ref == "WORKTREE" else []
        plan = plan_splits(stats, cap=args.cap, repo=args.repo, head_ref=head_ref, untracked_files=untracked)
        print(format_plan(plan, base_ref, head_ref))
        return EXIT_BLOCKED if plan["is_blocked"] else EXIT_OK
    except (RuntimeError, ValueError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return EXIT_ERROR


if __name__ == "__main__":
    raise SystemExit(main())
