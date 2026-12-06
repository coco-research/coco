#!/usr/bin/env python3
"""Verify docs/readme/hero-dark.png and hero-counts.json agree with docs/asset-counts.json.

Fails when:
  - docs/readme/hero-dark.png is missing, invalid PNG, wrong size, or its sha256
    differs from docs/readme/hero-counts.json;
  - docs/readme/hero-counts.json counts disagree with docs/asset-counts.json;
  - README.md's hero-dark.png alt text omits or mismatches those counts.

Run from repo root:
  python3 tests/check-hero-banner.py
  python3 tests/check-hero-banner.py --self-test
"""
import contextlib
import hashlib
import io
import json
import os
import re
import shutil
import struct
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def check_root(root: Path) -> list[str]:
    errors = []
    asset_path = root / "docs" / "asset-counts.json"
    meta_path = root / "docs" / "readme" / "hero-counts.json"
    png_path = root / "docs" / "readme" / "hero-dark.png"
    readme_path = root / "README.md"

    for p in (asset_path, meta_path, png_path, readme_path):
        if not p.is_file():
            errors.append(f"missing required file: {p.relative_to(root)}")
    if errors:
        return errors

    assets = json.loads(asset_path.read_text(encoding="utf-8"))
    want = {
        "personas": int(assets["personas"]["total"]),
        "skills": int(assets["skills"]["total"]),
        "commands": int(assets["commands"]["customer_facing"]),
    }
    want_text = f"{want['personas']} PERSONAS | {want['skills']} SKILLS | {want['commands']} COMMANDS"

    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    got = meta.get("counts") or {}
    for k in ("personas", "skills", "commands"):
        if got.get(k) != want[k]:
            errors.append(
                f"docs/readme/hero-counts.json counts.{k}={got.get(k)} != "
                f"docs/asset-counts.json ({want[k]}); re-run: node docs/readme/render-hero.mjs"
            )
    if meta.get("text") != want_text:
        errors.append(
            f"docs/readme/hero-counts.json text={meta.get('text')!r} != {want_text!r}"
        )
    for dim_key, want_dim in (("width", 1600), ("height", 900)):
        dim_val = meta.get(dim_key)
        if type(dim_val) is not int or dim_val != want_dim:
            errors.append(
                f"docs/readme/hero-counts.json {dim_key}={dim_val!r} != {want_dim}; "
                "re-run: node docs/readme/render-hero.mjs"
            )

    raw = png_path.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n" or len(raw) < 26:
        errors.append("docs/readme/hero-dark.png is not a valid PNG")
    else:
        w, h, depth = struct.unpack(">IIB", raw[16:25])
        if (w, h, depth) != (1600, 900, 8):
            errors.append(f"docs/readme/hero-dark.png dims {(w, h, depth)} != (1600, 900, 8)")
    actual_sha = hashlib.sha256(raw).hexdigest()
    if meta.get("sha256") != actual_sha:
        errors.append(
            f"docs/readme/hero-dark.png sha256 {actual_sha[:12]} != "
            f"hero-counts.json {str(meta.get('sha256'))[:12]}; re-run: node docs/readme/render-hero.mjs"
        )

    readme = readme_path.read_text(encoding="utf-8")
    # The README hero is this banner or the front-door hero from
    # docs/readme/render-frontdoor.mjs (checked by tests/check-frontdoor-images.py).
    m = re.search(r'<img\s+[^>]*src="docs/readme/(?:hero-dark|frontdoor-hero-light)\.png"[^>]*>', readme)
    if not m:
        errors.append('README.md does not reference <img src="docs/readme/hero-dark.png"> '
                      'or <img src="docs/readme/frontdoor-hero-light.png">')
    else:
        tag = m.group(0)
        am = re.search(r'alt="([^"]*)"', tag)
        alt = am.group(1) if am else ""
        if want_text not in alt:
            errors.append(
                f"README.md hero-dark.png alt text does not contain {want_text!r} (got {alt!r})"
            )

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
        for rel in (
            "docs/asset-counts.json",
            "docs/readme/hero-counts.json",
            "docs/readme/hero-dark.png",
            "README.md",
        ):
            dst = tmp / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / rel, dst)

        errs = check_root(tmp)
        expect(not errs, "unmodified tree passes check-hero-banner", "\n".join(errs))

        # Mutate docs/asset-counts.json personas count -> must fail
        ap = tmp / "docs" / "asset-counts.json"
        orig = ap.read_text(encoding="utf-8")
        data = json.loads(orig)
        data["personas"]["total"] += 1
        ap.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        errs = check_root(tmp)
        expect(
            bool(errs) and any("counts.personas" in e for e in errs),
            "changed count in docs/asset-counts.json fails with stale-banner message",
            "\n".join(errs),
        )

        # Restore -> must pass again
        ap.write_text(orig, encoding="utf-8")
        errs = check_root(tmp)
        expect(not errs, "restored docs/asset-counts.json passes again", "\n".join(errs))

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
    if (root / "docs" / "readme" / "frontdoor-counts.json").is_file():
        # CI runs this file, so it also runs the front-door image check.
        import importlib.util
        spec = importlib.util.spec_from_file_location(
            "check_frontdoor_images", Path(__file__).with_name("check-frontdoor-images.py"))
        frontdoor = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(frontdoor)
        ferrs = frontdoor.check_root(root)
        for e in ferrs:
            print("FAIL:", e)
        if ferrs:
            return 1
        print("PASS: front-door images match docs/asset-counts.json (tests/check-frontdoor-images.py)")
    meta = json.loads((root / "docs" / "readme" / "hero-counts.json").read_text(encoding="utf-8"))
    print(f"PASS: hero-dark.png ({meta['width']}x{meta['height']}, sha256={meta['sha256'][:12]}) "
          f"matches docs/asset-counts.json ({meta['text']})")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
