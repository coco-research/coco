#!/usr/bin/env python3
"""Verify the generated README visual suite and hero-counts.json agree with live counts.

Checks:
  - docs/readme/hero-counts.json matches docs/asset-counts.json and
    docs/delivered-counts.json (totals and per-department counts);
  - every README visual PNG (hero-{dark,light}, local-first-{dark,light},
    board-strip-{dark,light}) exists, is a valid 8-bit PNG at expected dimensions,
    and matches its recorded sha256 in hero-counts.json;
  - README.md references the dark/light visuals and includes the live counts
    line in hero-dark.png's alt text.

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

EXPECTED_ASSETS = {
    "docs/readme/hero-dark.png": (1600, 620),
    "docs/readme/hero-light.png": (1600, 620),
    "docs/readme/local-first-dark.png": (1600, 380),
    "docs/readme/local-first-light.png": (1600, 380),
    "docs/readme/board-strip-dark.png": (1600, 540),
    "docs/readme/board-strip-light.png": (1600, 540),
}


def check_root(root: Path) -> list[str]:
    errors = []
    asset_path = root / "docs" / "asset-counts.json"
    delivered_path = root / "docs" / "delivered-counts.json"
    meta_path = root / "docs" / "readme" / "hero-counts.json"
    readme_path = root / "README.md"

    required = [asset_path, delivered_path, meta_path, readme_path] + [
        root / rel for rel in EXPECTED_ASSETS
    ]
    for p in required:
        if not p.is_file():
            errors.append(f"missing required file: {p.relative_to(root)}")
    if errors:
        return errors

    assets = json.loads(asset_path.read_text(encoding="utf-8"))
    delivered = json.loads(delivered_path.read_text(encoding="utf-8"))
    want = {
        "personas": int(assets["personas"]["total"]),
        "departments": int(assets["departments"]["total"]),
        "skills": int(assets["skills"]["total"]),
        "delivered_skills": int(delivered["skills"]),
        "commands": int(assets["commands"]["customer_facing"]),
        "agents": int(assets["agents"]["total"]),
        "adapters": int(assets["adapters"]["total"]),
    }
    want_by_dept = assets["personas"]["by_department"]
    want_text = f"{want['personas']} PERSONAS | {want['skills']} SKILLS | {want['commands']} COMMANDS"

    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    got = meta.get("counts") or {}
    for k, expected_val in want.items():
        if got.get(k) != expected_val:
            errors.append(
                f"docs/readme/hero-counts.json counts.{k}={got.get(k)} != "
                f"live truth ({expected_val}); re-run: node docs/readme/render-hero.mjs"
            )
    if meta.get("by_department") != want_by_dept:
        errors.append(
            "docs/readme/hero-counts.json by_department disagrees with "
            "docs/asset-counts.json; re-run: node docs/readme/render-hero.mjs"
        )
    if meta.get("text") != want_text:
        errors.append(
            f"docs/readme/hero-counts.json text={meta.get('text')!r} != {want_text!r}"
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

    for rel, (want_w, want_h) in EXPECTED_ASSETS.items():
        rec = recorded_assets.get(rel)
        if not isinstance(rec, dict):
            errors.append(f"docs/readme/hero-counts.json missing entry for {rel}")
            continue
        for dim_key, want_dim in (("width", want_w), ("height", want_h)):
            dim_val = rec.get(dim_key)
            if type(dim_val) is not int or dim_val != want_dim:
                errors.append(
                    f"docs/readme/hero-counts.json assets[{rel!r}].{dim_key}={dim_val!r} "
                    f"!= {want_dim}; re-run: node docs/readme/render-hero.mjs"
                )
        raw = (root / rel).read_bytes()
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
        if rel == "docs/readme/hero-dark.png" and meta.get("sha256") != actual_sha:
            errors.append(
                f"docs/readme/hero-dark.png sha256 {actual_sha[:12]} != "
                f"top-level hero-counts.json {str(meta.get('sha256'))[:12]}"
            )

    readme = readme_path.read_text(encoding="utf-8")
    m = re.search(r'<img\s+[^>]*src="docs/readme/hero-dark\.png"[^>]*>', readme)
    if not m:
        errors.append('README.md does not reference <img src="docs/readme/hero-dark.png">')
    else:
        tag = m.group(0)
        am = re.search(r'alt="([^"]*)"', tag)
        alt = am.group(1) if am else ""
        if want_text not in alt:
            errors.append(
                f"README.md hero-dark.png alt text does not contain {want_text!r} (got {alt!r})"
            )

    for rel in EXPECTED_ASSETS:
        if rel not in readme:
            errors.append(f"README.md does not reference {rel}")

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
            "docs/asset-counts.json",
            "docs/delivered-counts.json",
            "docs/readme/hero-counts.json",
            "README.md",
            *EXPECTED_ASSETS.keys(),
        ]
        for rel in copy_list:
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
    print(
        f"PASS: {len(EXPECTED_ASSETS)} README visuals "
        f"(hero-dark {meta['width']}x{meta['height']}, sha256={meta['sha256'][:12]}) "
        f"match docs/asset-counts.json ({meta['text']})"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
