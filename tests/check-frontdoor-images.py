#!/usr/bin/env python3
"""Verify the README front-door images agree with docs/asset-counts.json.

Fails when:
  - docs/readme/frontdoor-counts.json is missing or records a count that differs
    from docs/asset-counts.json;
  - one of the four frontdoor PNGs is missing, not a PNG of the recorded size,
    or its sha256 differs from the recorded one.

Re-render with: node docs/readme/render-frontdoor.mjs

Run from repo root:
  python3 tests/check-frontdoor-images.py
  python3 tests/check-frontdoor-images.py --self-test
"""
import hashlib
import json
import shutil
import struct
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
META = "docs/readme/frontdoor-counts.json"
IMAGES = [
    "docs/readme/frontdoor-hero-light.png",
    "docs/readme/frontdoor-hero-dark.png",
    "docs/readme/frontdoor-board-light.png",
    "docs/readme/frontdoor-board-dark.png",
]
RERUN = "re-run: node docs/readme/render-frontdoor.mjs"


def want_counts(assets: dict) -> dict:
    return {
        "personas": assets["personas"]["total"],
        "departments": assets["departments"]["total"],
        "skills": assets["skills"]["total"],
        "commands": assets["commands"]["customer_facing"],
        "agents": assets["agents"]["total"],
        "by_department": assets["personas"]["by_department"],
    }


def check_root(root: Path) -> list[str]:
    asset_path = root / "docs" / "asset-counts.json"
    meta_path = root / META
    missing = [p for p in (asset_path, meta_path) if not p.is_file()]
    if missing:
        return [f"missing required file: {p.relative_to(root)}" for p in missing]

    errors = []
    want = want_counts(json.loads(asset_path.read_text(encoding="utf-8")))
    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    got = meta.get("counts") or {}
    for key, val in want.items():
        if got.get(key) != val:
            errors.append(f"{META} counts.{key}={got.get(key)!r} != docs/asset-counts.json ({val!r}); {RERUN}")

    recorded = {img.get("file"): img for img in meta.get("images") or []}
    for rel in IMAGES:
        img = recorded.get(rel)
        if img is None:
            errors.append(f"{META} has no entry for {rel}; {RERUN}")
            continue
        png = root / rel
        if not png.is_file():
            errors.append(f"missing image: {rel}; {RERUN}")
            continue
        raw = png.read_bytes()
        if raw[:8] != b"\x89PNG\r\n\x1a\n" or len(raw) < 24:
            errors.append(f"{rel} is not a valid PNG")
            continue
        w, h = struct.unpack(">II", raw[16:24])
        if (w, h) != (img.get("width"), img.get("height")):
            errors.append(f"{rel} is {w}x{h}, {META} says {img.get('width')}x{img.get('height')}")
        sha = hashlib.sha256(raw).hexdigest()
        if sha != img.get("sha256"):
            errors.append(f"{rel} sha256 {sha[:12]} != recorded {str(img.get('sha256'))[:12]}; {RERUN}")
    return errors


def self_test() -> int:
    failures = 0

    def expect(ok: bool, what: str, detail: list[str]) -> None:
        nonlocal failures
        print(f"  {'PASS' if ok else 'FAIL'}: {what}")
        if not ok:
            failures += 1
            for line in detail:
                print("    " + line)

    with tempfile.TemporaryDirectory(prefix="frontdoor-test-") as td:
        tmp = Path(td)
        for rel in ["docs/asset-counts.json", META, *IMAGES]:
            dst = tmp / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / rel, dst)

        errs = check_root(tmp)
        expect(not errs, "unmodified tree passes", errs)

        ap = tmp / "docs" / "asset-counts.json"
        orig = ap.read_text(encoding="utf-8")
        data = json.loads(orig)
        data["personas"]["by_department"]["engineering"] += 1
        ap.write_text(json.dumps(data), encoding="utf-8")
        errs = check_root(tmp)
        expect(any("counts.by_department" in e for e in errs), "changed department count fails", errs)
        ap.write_text(orig, encoding="utf-8")

        png = tmp / IMAGES[0]
        orig_png = png.read_bytes()
        png.write_bytes(orig_png + b"\x00")
        errs = check_root(tmp)
        expect(any("sha256" in e for e in errs), "tampered image fails sha256 check", errs)
        png.unlink()
        errs = check_root(tmp)
        expect(any("missing image" in e for e in errs), "missing image fails", errs)

    print("self-test:", "all cases pass" if not failures else f"{failures} case(s) failed")
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    errs = check_root(ROOT)
    for e in errs:
        print("FAIL:", e)
    if errs:
        return 1
    print(f"PASS: {len(IMAGES)} front-door images match {META} and docs/asset-counts.json")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
