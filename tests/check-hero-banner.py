#!/usr/bin/env python3
"""Verify the generated README visual suite, manifest, alt text, and image claims policy.

Checks:
  - docs/readme/hero-counts.json (schema 3) declares count-free and version-free
    image policy and matches every rendered README visual PNG (hero-{dark,light},
    local-first-{dark,light}, board-strip-{dark,light}) plus social-preview.png
    when listed: valid 8-bit PNG at expected dimensions and matching SHA-256;
  - README.md references all 6 dark/light visuals and sets hero-dark.png alt
    text to the manifest alt text (with no counts, version, or banned phrases);
  - docs/readme/render-hero.mjs painted text (--dump-text) contains no counts,
    no version strings, and no disallowed image claims.

Run from repo root:
  python3 tests/check-hero-banner.py
  python3 tests/check-hero-banner.py --self-test
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

EXPECTED_ASSETS = {
    "docs/readme/hero-dark.png": (1600, 620),
    "docs/readme/hero-light.png": (1600, 620),
    "docs/readme/local-first-dark.png": (1600, 380),
    "docs/readme/local-first-light.png": (1600, 380),
    "docs/readme/board-strip-dark.png": (1600, 540),
    "docs/readme/board-strip-light.png": (1600, 540),
}

EXPECTED_AUX_ASSETS = {
    "docs/readme/social-preview.png": (1280, 640),
}

EXPECTED_HERO_ALT = (
    "Coco Super Intelligence: summon an advisory board of expert personas "
    "inside your AI coding tool"
)

# Regex patterns for disallowed phrases in rendered image text.
DISALLOWED_IMAGE_PATTERNS = [
    ("superlative phrase", re.compile(r"world[\s-]+class", re.I)),
    ("licence marketing label", re.compile(r"open[\s-]+core", re.I)),
    ("no-telemetry claim", re.compile(r"no\s+telemetry", re.I)),
    ("zero-overwritten claim", re.compile(r"zero\s+overwritten", re.I)),
    ("compliance badge", re.compile(r"\b(?:soc\s*2|gdpr|hipaa)\b", re.I)),
    ("reversible claim", re.compile(r"\breversible\b", re.I)),
    ("atomic claim", re.compile(r"\batomic\b", re.I)),
    ("version string", re.compile(r"\bv?\d+\.\d+(?:\.\d+)?\b", re.I)),
]

# Allowed literal tokens containing digits (SPDX licence id and M0 tool name).
ALLOWED_DIGIT_TOKENS = re.compile(r"\b(?:Apache-2\.0|M0)\b", re.I)


def check_painted_text(render_script: Path) -> list[str]:
    errors = []
    if not render_script.is_file():
        return [f"missing renderer script: {render_script}"]
    proc = subprocess.run(
        ["node", str(render_script), "--dump-text"],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return [f"render-hero.mjs --dump-text exited {proc.returncode}: {proc.stderr.strip()}"]
    try:
        painted = json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        return [f"render-hero.mjs --dump-text invalid JSON: {exc}"]

    for rel, lines in painted.items():
        joined = " ".join(lines)
        scrubbed = ALLOWED_DIGIT_TOKENS.sub("", joined)
        for label, pat in DISALLOWED_IMAGE_PATTERNS:
            target = scrubbed if label == "version string" else joined
            m = pat.search(target)
            if m:
                errors.append(f"{rel} painted text contains disallowed {label}: {m.group(0)!r}")
        m_num = re.search(r"\d+", scrubbed)
        if m_num:
            errors.append(f"{rel} painted text contains numeric count/digit: {m_num.group(0)!r}")
    return errors


def verify_png_record(
    root: Path, rel: str, want_dims: tuple[int, int], rec: object, errors: list[str]
) -> str | None:
    want_w, want_h = want_dims
    if not isinstance(rec, dict):
        errors.append(f"docs/readme/hero-counts.json missing entry for {rel}")
        return None
    for dim_key, want_dim in (("width", want_w), ("height", want_h)):
        dim_val = rec.get(dim_key)
        if type(dim_val) is not int or dim_val != want_dim:
            errors.append(
                f"docs/readme/hero-counts.json assets[{rel!r}].{dim_key}={dim_val!r} "
                f"!= {want_dim}; re-run: node docs/readme/render-hero.mjs"
            )
    fp = root / rel
    if not fp.is_file():
        errors.append(f"missing required file: {rel}")
        return None
    raw = fp.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n" or len(raw) < 26:
        errors.append(f"{rel} is not a valid PNG")
    else:
        w, h, depth = struct.unpack(">IIB", raw[16:25])
        if (w, h, depth) != (want_w, want_h, 8):
            errors.append(f"{rel} dims {(w, h, depth)} != {(want_w, want_h, 8)}")
    actual_sha = hashlib.sha256(raw).hexdigest()
    if rec.get("sha256") != actual_sha:
        errors.append(
            f"{rel} sha256 {actual_sha[:12]} != "
            f"hero-counts.json {str(rec.get('sha256'))[:12]}; "
            "re-run: node docs/readme/render-hero.mjs"
        )
    return actual_sha


def check_root(root: Path) -> list[str]:
    errors = []
    meta_path = root / "docs" / "readme" / "hero-counts.json"
    readme_path = root / "README.md"
    render_script = root / "docs" / "readme" / "render-hero.mjs"

    required = [meta_path, readme_path, render_script] + [
        root / rel for rel in EXPECTED_ASSETS
    ]
    for p in required:
        if not p.is_file():
            errors.append(f"missing required file: {p.relative_to(root)}")
    if errors:
        return errors

    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    if meta.get("schema") != 3:
        errors.append(f"docs/readme/hero-counts.json schema={meta.get('schema')!r} != 3")

    policy = meta.get("policy")
    if not isinstance(policy, dict) or policy.get("counts_in_images") is not False or policy.get("version_in_images") is not False:
        errors.append(
            "docs/readme/hero-counts.json policy must set counts_in_images=false and version_in_images=false"
        )
    for stale_key in ("counts", "by_department", "text"):
        if stale_key in meta:
            errors.append(
                f"docs/readme/hero-counts.json must not carry legacy {stale_key!r} field under count-free image policy"
            )

    if meta.get("alt") != EXPECTED_HERO_ALT:
        errors.append(
            f"docs/readme/hero-counts.json alt={meta.get('alt')!r} != {EXPECTED_HERO_ALT!r}"
        )

    hero_w, hero_h = EXPECTED_ASSETS["docs/readme/hero-dark.png"]
    for dim_key, want_dim in (("width", hero_w), ("height", hero_h)):
        dim_val = meta.get(dim_key)
        if type(dim_val) is not int or dim_val != want_dim:
            errors.append(
                f"docs/readme/hero-counts.json {dim_key}={dim_val!r} != {want_dim}; "
                "re-run: node docs/readme/render-hero.mjs"
            )

    recorded_assets = meta.get("assets")
    if not isinstance(recorded_assets, dict):
        errors.append("docs/readme/hero-counts.json missing assets map")
        return errors

    for rel, dims in EXPECTED_ASSETS.items():
        actual_sha = verify_png_record(root, rel, dims, recorded_assets.get(rel), errors)
        if rel == "docs/readme/hero-dark.png" and actual_sha and meta.get("sha256") != actual_sha:
            errors.append(
                f"docs/readme/hero-dark.png sha256 {actual_sha[:12]} != "
                f"top-level hero-counts.json {str(meta.get('sha256'))[:12]}"
            )

    aux_assets = meta.get("auxiliary_assets") or {}
    if isinstance(aux_assets, dict):
        for rel, dims in EXPECTED_AUX_ASSETS.items():
            if rel in aux_assets or (root / rel).is_file():
                verify_png_record(root, rel, dims, aux_assets.get(rel), errors)

    readme = readme_path.read_text(encoding="utf-8")
    m = re.search(r'<img\s+[^>]*src="docs/readme/hero-dark\.png"[^>]*>', readme)
    if not m:
        errors.append('README.md does not reference <img src="docs/readme/hero-dark.png">')
    else:
        tag = m.group(0)
        am = re.search(r'alt="([^"]*)"', tag)
        alt = am.group(1) if am else ""
        if alt != EXPECTED_HERO_ALT:
            errors.append(
                f"README.md hero-dark.png alt text mismatch (got {alt!r}, want {EXPECTED_HERO_ALT!r})"
            )

    for rel in EXPECTED_ASSETS:
        if rel not in readme:
            errors.append(f"README.md does not reference {rel}")

    errors.extend(check_painted_text(render_script))
    return errors


def self_test() -> int:
    failures = 0

    def expect(ok: bool, what: str, detail: str = "") -> None:
        nonlocal failures
        print(f"  {'PASS' if ok else 'FAIL'}: {what}")
        if not ok:
            failures += 1
            if detail:
                print("    " + detail.strip().replace("\n", "\n    "))

    with tempfile.TemporaryDirectory(prefix="hero-banner-test-") as td:
        tmp = Path(td)
        copy_list = [
            "docs/readme/hero-counts.json",
            "docs/readme/render-hero.mjs",
            "README.md",
            *EXPECTED_ASSETS.keys(),
            *(rel for rel in EXPECTED_AUX_ASSETS if (ROOT / rel).is_file()),
        ]
        for rel in copy_list:
            dst = tmp / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / rel, dst)

        errs = check_root(tmp)
        expect(not errs, "unmodified tree passes check-hero-banner", "\n".join(errs))

        # Tamper PNG byte -> must fail sha256 match
        png = tmp / "docs" / "readme" / "hero-dark.png"
        orig_png = png.read_bytes()
        png.write_bytes(orig_png + b"\x00")
        errs = check_root(tmp)
        expect(
            bool(errs) and any("sha256" in e for e in errs),
            "tampered hero-dark.png fails sha256 check",
            "\n".join(errs),
        )
        png.write_bytes(orig_png)

        # Tamper light board-strip PNG -> must also fail sha256 match
        bs = tmp / "docs" / "readme" / "board-strip-light.png"
        orig_bs = bs.read_bytes()
        bs.write_bytes(orig_bs + b"\x00")
        errs = check_root(tmp)
        expect(
            bool(errs) and any("board-strip-light.png sha256" in e for e in errs),
            "tampered board-strip-light.png fails sha256 check",
            "\n".join(errs),
        )
        bs.write_bytes(orig_bs)

        # Plant count into render-hero.mjs painted text -> must fail
        rs = tmp / "docs" / "readme" / "render-hero.mjs"
        orig_rs = rs.read_text(encoding="utf-8")
        rs.write_text(
            orig_rs.replace("expert personas.</span>", "519 expert personas.</span>", 1),
            encoding="utf-8",
        )
        errs = check_root(tmp)
        expect(
            bool(errs) and any("numeric count/digit" in e for e in errs),
            "planted count in render-hero.mjs painted text fails check",
            "\n".join(errs),
        )
        # Plant disallowed version string into render-hero.mjs -> must fail
        rs.write_text(
            orig_rs.replace("APACHE-2.0 CORE · LOCAL STATE", "v9.9.9 · APACHE-2.0 CORE", 1),
            encoding="utf-8",
        )
        errs = check_root(tmp)
        expect(
            bool(errs) and any("version string" in e for e in errs),
            "planted version string in render-hero.mjs painted text fails check",
            "\n".join(errs),
        )
        # Plant disallowed phrase into render-hero.mjs -> must fail
        rs.write_text(
            orig_rs.replace("Privacy · Audits · Security", "Privacy · Audits · Security · " + "GD" + "PR", 1),
            encoding="utf-8",
        )
        errs = check_root(tmp)
        expect(
            bool(errs) and any("compliance badge" in e for e in errs),
            "planted compliance badge in render-hero.mjs painted text fails check",
            "\n".join(errs),
        )
        rs.write_text(orig_rs, encoding="utf-8")

        # Tamper hero alt text in README -> must fail
        rm = tmp / "README.md"
        orig_rm = rm.read_text(encoding="utf-8")
        rm.write_text(
            orig_rm.replace(EXPECTED_HERO_ALT, "Summon 519 minds", 1),
            encoding="utf-8",
        )
        errs = check_root(tmp)
        expect(
            bool(errs) and any("alt text mismatch" in e for e in errs),
            "tampered README hero alt fails check",
            "\n".join(errs),
        )
        rm.write_text(orig_rm, encoding="utf-8")

        # Manifest without width -> main() fails cleanly (exit 1, no traceback)
        mp = tmp / "docs" / "readme" / "hero-counts.json"
        orig_meta = mp.read_text(encoding="utf-8")
        mdata = json.loads(orig_meta)
        mdata.pop("width", None)
        mp.write_text(json.dumps(mdata, indent=2) + "\n", encoding="utf-8")
        buf = io.StringIO()
        prev_env = os.environ.get("COCO_HERO_ROOT")
        os.environ["COCO_HERO_ROOT"] = str(tmp)
        try:
            with contextlib.redirect_stdout(buf):
                rc = main([])
        finally:
            if prev_env is None:
                os.environ.pop("COCO_HERO_ROOT", None)
            else:
                os.environ["COCO_HERO_ROOT"] = prev_env
        out = buf.getvalue()
        expect(
            rc == 1 and "width=" in out and "Traceback" not in out,
            "manifest without width fails cleanly in main() with no traceback",
            f"rc={rc}\n{out}",
        )
        mp.write_text(orig_meta, encoding="utf-8")

    print("self-test:", "all cases pass" if not failures else f"{failures} case(s) failed")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    root = Path(os.environ.get("COCO_HERO_ROOT", ROOT))
    errs = check_root(root)
    if errs:
        for e in errs:
            print("FAIL:", e)
        return 1
    meta = json.loads((root / "docs" / "readme" / "hero-counts.json").read_text(encoding="utf-8"))
    aux_n = len(meta.get("auxiliary_assets") or {})
    print(
        f"PASS: {len(EXPECTED_ASSETS)} README visuals"
        + (f" + {aux_n} auxiliary" if aux_n else "")
        + f" (hero-dark {meta['width']}x{meta['height']}, sha256={meta['sha256'][:12]}) "
        + "verified count-free and version-free"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
