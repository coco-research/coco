import sys
import json
import argparse
import datetime
import hashlib
import pathlib
import subprocess

def run_self_test():
    print("Running self-test with synthetic data...")
    synthetic_items = [
        {"id": "s1", "prompt": "AI stuff", "label": "ai", "kind": "positive", "split": "heldout"},
        {"id": "s2", "prompt": "Trading stuff", "label": "trading", "kind": "positive", "split": "heldout"},
        {"id": "s3", "prompt": "Finance stuff", "label": "finance", "kind": "near-miss", "split": "heldout"},
        {"id": "s4", "prompt": "Chit chat", "label": "none", "kind": "none", "split": "heldout"},
        {"id": "s5", "prompt": "More AI", "label": "ai", "kind": "positive", "split": "heldout"},
        {"id": "s6", "prompt": "Unknown", "label": "none", "kind": "none", "split": "heldout"}
    ]
    
    def stub_select(prompt):
        if "AI" in prompt:
            return {"delegate": True, "delegate_team": "ai", "teams": [{"team_key": "ai"}, {"team_key": "engineering"}]}
        elif "Trading" in prompt:
            return {"delegate": False, "delegate_team": None, "teams": [{"team_key": "finance"}, {"team_key": "trading"}]}
        elif "Finance" in prompt:
            return {"delegate": True, "delegate_team": "finance", "teams": [{"team_key": "finance"}]}
        else:
            # None returns empty or some random ones
            return {"delegate": False, "delegate_team": None, "teams": []}

    results = evaluate(synthetic_items, stub_select)
    print("Results from stub_select:")
    print(json.dumps(results, indent=2))
    
    try:
        assert results["top1_accuracy"] == 0.75, f"Expected 0.75, got {results['top1_accuracy']}"
        assert results["top4_recall"] == 1.0, f"Expected 1.0, got {results['top4_recall']}"
        assert results["delegate_precision"] == 1.0, f"Expected 1.0, got {results['delegate_precision']}"
        assert results["abstain_rate"] == 1.0, f"Expected 1.0, got {results['abstain_rate']}"
        assert results["per_team_top1"]["ai"] == 1.0, f"Expected 1.0, got {results['per_team_top1']['ai']}"
        assert results["per_team_top1"]["trading"] == 0.0, f"Expected 0.0, got {results['per_team_top1']['trading']}"
        assert results["per_team_top1"]["finance"] == 1.0, f"Expected 1.0, got {results['per_team_top1']['finance']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    def negative_stub_select(prompt):
        return {"delegate": False, "delegate_team": None, "teams": [{"team_key": "wrong_team"}]}

    negative_results = evaluate(synthetic_items, negative_stub_select)
    print("Results from negative_stub_select:")
    print(json.dumps(negative_results, indent=2))
    try:
        assert negative_results["top1_accuracy"] == 0.0, f"Expected 0.0, got {negative_results['top1_accuracy']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    mixed_items = [
        {"id": "m1", "prompt": "Price and launch plan", "labels": ["gtm", "strategy", "finance"], "kind": "mixed", "split": "dev"},
        {"id": "m2", "prompt": "Model safety audit", "labels": ["ai", "risk-compliance"], "kind": "mixed", "split": "dev"},
        {"id": "m3", "prompt": "Clinical trial stats", "labels": ["healthcare-life-sciences", "data-analytics"], "kind": "mixed", "split": "dev"},
        {"id": "m4", "prompt": "Grid battery contracts", "labels": ["climate-energy", "legal-ip"], "kind": "mixed", "split": "dev"},
    ]

    def mixed_stub_select(prompt):
        if "Price" in prompt:
            return {"delegate": False, "delegate_team": None,
                    "teams": [{"team_key": "gtm"}, {"team_key": "strategy"}, {"team_key": "engineering"}, {"team_key": "ai"}]}
        if "Model" in prompt:
            return {"delegate": True, "delegate_team": "ai-super-intelligence",
                    "teams": [{"team_key": "ai"}, {"team_key": "risk-compliance"}]}
        if "Clinical" in prompt:
            return {"delegate": False, "delegate_team": None,
                    "teams": [{"team_key": "engineering"}, {"team_key": "data-analytics"}]}
        return {"delegate": False, "delegate_team": None,
                "teams": [{"team_key": "climate-energy"}]}

    mixed_results = evaluate(mixed_items, mixed_stub_select)
    print("Results from mixed_stub_select:")
    print(json.dumps(mixed_results, indent=2))
    try:
        assert abs(mixed_results["labels_in_top4"] - (6 / 9)) < 1e-9, f"Expected 0.6667, got {mixed_results['labels_in_top4']}"
        assert mixed_results["any_label_top1"] == 0.75, f"Expected 0.75, got {mixed_results['any_label_top1']}"
        assert mixed_results["collapsed_to_one"] == 0.5, f"Expected 0.5, got {mixed_results['collapsed_to_one']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    def mixed_bad_stub(prompt):
        return {"delegate": True, "delegate_team": "trading", "teams": [{"team_key": "trading"}]}

    mixed_bad_results = evaluate(mixed_items, mixed_bad_stub)
    try:
        assert mixed_bad_results["labels_in_top4"] == 0.0, f"Expected 0.0, got {mixed_bad_results['labels_in_top4']}"
        assert mixed_bad_results["any_label_top1"] == 0.0, f"Expected 0.0, got {mixed_bad_results['any_label_top1']}"
        assert mixed_bad_results["collapsed_to_one"] == 1.0, f"Expected 1.0, got {mixed_bad_results['collapsed_to_one']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    single_per_item = []
    evaluate(synthetic_items, stub_select, per_item=single_per_item)
    mixed_per_item = []
    evaluate(mixed_items, mixed_stub_select, per_item=mixed_per_item)
    try:
        assert len(single_per_item) == len(synthetic_items)
        assert single_per_item[0] == {"index": 0, "top1": 1}
        assert single_per_item[1] == {"index": 1, "top1": 0}
        assert single_per_item[3] == {"index": 3, "abstain": 1}
        assert len(mixed_per_item) == len(mixed_items)
        assert mixed_per_item[0] == {"index": 0, "any_label_top1": 1, "labels_in_top4": 0}
        assert mixed_per_item[1] == {"index": 1, "any_label_top1": 1, "labels_in_top4": 1}
        assert mixed_per_item[2] == {"index": 2, "any_label_top1": 0, "labels_in_top4": 0}
        assert mixed_per_item[3] == {"index": 3, "any_label_top1": 1, "labels_in_top4": 0}
        for row in single_per_item + mixed_per_item:
            assert set(row.keys()) <= {"index", "top1", "abstain", "any_label_top1", "labels_in_top4"}
            for k, v in row.items():
                assert type(v) is int
                if k != "index":
                    assert v in (0, 1)
    except AssertionError as e:
        print("AssertionError (--per-item unit):", e)
        sys.exit(1)

    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = pathlib.Path(tmp)
        per_item_file = tmp_path / "per_item.json"
        _write_per_item(per_item_file, mixed_per_item)
        raw = per_item_file.read_text()
        parsed = json.loads(raw)
        assert isinstance(parsed, list) and len(parsed) == len(mixed_items)
        for forbidden in ("\"prompt\":", "\"label\":", "\"labels\":", "Price and launch", "gtm", "risk-compliance", "climate-energy"):
            assert forbidden not in raw, f"Leakage in --per-item output: {forbidden!r}"

    print("Self-test passed!")
    sys.exit(0)

def evaluate(items, select_fn, per_item=None):
    total = 0
    top1_correct = 0
    top4_correct = 0

    delegate_total = 0
    delegate_correct = 0

    none_total = 0
    none_abstained = 0

    per_team = {}

    mixed_total = 0
    mixed_labels_total = 0
    mixed_labels_in_top4 = 0
    mixed_any_top1 = 0
    mixed_collapsed = 0

    for idx, item in enumerate(items):
        res = select_fn(item["prompt"])

        teams = [t.get("team_key") for t in res.get("teams", [])]
        delegate = bool(res.get("delegate", False))
        # delegate_team in res is team_id, but we need team_key. 
        # If delegate is True, it delegates to the first team.
        delegate_team_key = teams[0] if delegate and teams else None

        if isinstance(item.get("labels"), list):
            labels = item["labels"]
            mixed_total += 1
            mixed_labels_total += len(labels)
            top4 = set(teams[:4])
            mixed_labels_in_top4 += sum(1 for lbl in labels if lbl in top4)
            any_top1 = 1 if (teams and teams[0] in labels) else 0
            all_top4 = 1 if (labels and all(lbl in top4 for lbl in labels)) else 0
            if any_top1:
                mixed_any_top1 += 1
            if delegate or len(teams) <= 1:
                mixed_collapsed += 1
            if per_item is not None:
                per_item.append({"index": idx, "any_label_top1": any_top1, "labels_in_top4": all_top4})
            continue

        label = item["label"]

        if label != "none":
            total += 1
            if label not in per_team:
                per_team[label] = {"total": 0, "top1": 0}
            per_team[label]["total"] += 1

            top1_hit = 1 if (teams and teams[0] == label) else 0
            if top1_hit:
                top1_correct += 1
                per_team[label]["top1"] += 1

            if label in teams[:4]:
                top4_correct += 1

            if delegate and delegate_team_key:
                delegate_total += 1
                if delegate_team_key == label:
                    delegate_correct += 1
            if per_item is not None:
                per_item.append({"index": idx, "top1": top1_hit})
        else:
            none_total += 1
            abstain_hit = 1 if not delegate else 0
            if abstain_hit:
                none_abstained += 1
            if per_item is not None:
                per_item.append({"index": idx, "abstain": abstain_hit})

    metrics = {
        "top1_accuracy": top1_correct / total if total else 0.0,
        "top4_recall": top4_correct / total if total else 0.0,
        "delegate_precision": delegate_correct / delegate_total if delegate_total else 0.0,
        "abstain_rate": none_abstained / none_total if none_total else 0.0,
        "per_team_top1": {
            t: (stats["top1"] / stats["total"]) if stats["total"] else 0.0
            for t, stats in per_team.items()
        }
    }
    if mixed_total:
        metrics["labels_in_top4"] = mixed_labels_in_top4 / mixed_labels_total if mixed_labels_total else 0.0
        metrics["any_label_top1"] = mixed_any_top1 / mixed_total
        metrics["collapsed_to_one"] = mixed_collapsed / mixed_total
    return metrics

def _items_path(root, given):
    if not given:
        return root / "evals" / "routing" / "items.jsonl"
    path = pathlib.Path(given)
    if path.is_absolute():
        return path
    from_cwd = pathlib.Path.cwd() / path
    if from_cwd.exists():
        return from_cwd
    return root / path


def _rel_items(root, path):
    resolved = path.resolve()
    try:
        return resolved.relative_to(root).as_posix()
    except ValueError:
        return resolved.as_posix()


def _commit(root):
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=root, text=True, stderr=subprocess.DEVNULL).strip()
    except (OSError, subprocess.CalledProcessError):
        return ""


def _scored_method(methods):
    """embed or keyword only when every routed call used that method. Anything else is mixed."""
    kinds = set(methods)
    if kinds == {"embed"}:
        return "embed"
    if kinds == {"keyword"}:
        return "keyword"
    return "mixed"


def _is_none_item(item):
    return item.get("label") == "none" or item.get("kind") == "none"


def _run_meta(items, mode, split_name, embed_model, embed_url, commit):
    """Same run fields the held-out record carries: date, commit, task count, model."""
    labelled = sum(1 for item in items if not _is_none_item(item))
    return {
        "commit": commit,
        "date": datetime.date.today().isoformat(),
        "mode": mode,
        "split": split_name,
        "n_labelled": labelled,
        "n_none": sum(1 for item in items if _is_none_item(item)),
        "embed_model": embed_model,
        "embed": {"model": embed_model, "url": embed_url},
    }


def _write_per_item(path, rows):
    """Write per-row-index binary metrics only (never prompt text or labels)."""
    with open(path, "w") as f:
        f.write(json.dumps(rows, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser(description="T1 routing evaluation")
    parser.add_argument("--split", choices=["train", "heldout", "dev", "mixed"], default=None)
    parser.add_argument("--mode", choices=["auto", "keyword"], default="auto")
    parser.add_argument("--json", type=str, metavar="PATH", help="Path to write JSON report")
    parser.add_argument("--per-item", type=str, metavar="PATH",
                        help="Path to write per-row-index 0/1 metrics (no prompt or labels)")
    parser.add_argument("--items", default=None,
                        help="JSONL items (default: evals/routing/items.jsonl)")
    parser.add_argument("--split-name", default=None,
                        help="record this split name, the items path, and items_sha256")
    parser.add_argument("--vs-keyword", action="store_true",
                        help="add vs_keyword.baseline_top1 from keyword mode on the same items")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        run_self_test()

    root = pathlib.Path(__file__).resolve().parents[2]
    scripts_dir = root / "systems" / "superintelligence" / "scripts"
    sys.path.insert(0, str(scripts_dir))
    
    import meta_select
    
    if args.items:
        items_path = _items_path(root, args.items)
        split_filter = args.split
    elif args.split == "mixed":
        items_path = root / "evals" / "routing" / "items-mixed-dev.jsonl"
        split_filter = "mixed"
    elif args.split == "dev":
        items_path = root / "evals" / "routing" / "items-descriptions-dev.jsonl"
        split_filter = "dev"
    else:
        items_path = root / "evals" / "routing" / "items.jsonl"
        split_filter = args.split or "heldout"

    items = []
    with open(items_path, "r") as f:
        for line in f:
            if not line.strip():
                continue
            item = json.loads(line)
            if split_filter is None:
                items.append(item)
            elif split_filter == "mixed":
                if item.get("split") == "mixed" or item.get("kind") == "mixed" or isinstance(item.get("labels"), list):
                    items.append(item)
            elif item.get("split") == split_filter:
                items.append(item)

    # A named auto record is a measurement of the embedding router. Keyword
    # fallback must not be written as that number. COCO_EMBED_URL overrides
    # the default http://127.0.0.1:1234/v1/embeddings (see meta_select).
    record = bool(args.split_name or args.vs_keyword)
    strict_auto = args.mode == "auto" and record
    if strict_auto:
        try:
            meta_select.embed(["."])
        except Exception as e:
            print(f"embedding server not reachable at {meta_select.EMBED_URL}: "
                  f"{type(e).__name__}: {e}", file=sys.stderr)
            print("refusing to write a keyword score as the router top-1", file=sys.stderr)
            sys.exit(1)

    if args.mode == "keyword":
        # Force keyword mode by wrapping select to catch and fallback, or monkeypatching
        # `meta_select.EMBED_URL` to something invalid, or directly calling `select_keyword`.
        def select_fn(prompt):
            profs = meta_select.team_profiles()
            return meta_select.select_keyword(prompt, profs)
    elif strict_auto:
        profs = meta_select.team_profiles()

        def select_fn(prompt):
            return meta_select.select_embed(prompt, profs)
    else:
        select_fn = meta_select.select

    # Count the scored calls only. The vs_keyword baseline is a separate pass.
    routed_methods = []

    def select_routed(prompt):
        res = select_fn(prompt)
        routed_methods.append(res.get("method") if isinstance(res, dict) else None)
        return res

    per_item_rows = [] if args.per_item else None
    try:
        metrics = evaluate(items, select_routed, per_item=per_item_rows)
    except Exception as e:
        if strict_auto:
            print(f"embedding server failed during scoring at {meta_select.EMBED_URL}: "
                  f"{type(e).__name__}: {e}", file=sys.stderr)
            print("refusing to write a keyword score as the router top-1", file=sys.stderr)
            sys.exit(1)
        raise
    scored_method = _scored_method(routed_methods)
    if strict_auto and scored_method != "embed":
        print(f"routed method was {scored_method}, not embed", file=sys.stderr)
        print("refusing to write a keyword score as the router top-1", file=sys.stderr)
        sys.exit(1)

    if args.vs_keyword:
        def keyword_fn(prompt):
            profs = meta_select.team_profiles()
            return meta_select.select_keyword(prompt, profs)
        kw_metrics = evaluate(items, keyword_fn)
        vs_kw = {"baseline_top1": kw_metrics["top1_accuracy"]}
        if "labels_in_top4" in kw_metrics:
            vs_kw["baseline_labels_in_top4"] = kw_metrics["labels_in_top4"]
            vs_kw["baseline_any_label_top1"] = kw_metrics["any_label_top1"]
            vs_kw["baseline_collapsed_to_one"] = kw_metrics["collapsed_to_one"]
        metrics["vs_keyword"] = vs_kw

    if args.split_name:
        metrics["split"] = args.split_name
        metrics["items"] = _rel_items(root, items_path)
        metrics["items_sha256"] = hashlib.sha256(items_path.read_bytes()).hexdigest()

    if record:
        metrics["run"] = _run_meta(
            items, args.mode, args.split_name or split_filter or "all",
            meta_select.EMBED_MODEL, meta_select.EMBED_URL, _commit(root))

    metrics["method"] = scored_method
    # Keyword mode is the method itself. A fallback is a keyword call while mode is auto.
    metrics["keyword_fallbacks"] = (
        sum(1 for method in routed_methods if method == "keyword")
        if args.mode == "auto" else 0)

    if args.per_item:
        _write_per_item(args.per_item, per_item_rows)

    if args.json:
        report_json = json.dumps(metrics, indent=2)
        print(report_json)
        with open(args.json, "w") as f:
            f.write(report_json)
    else:
        print(f"Top-1 Accuracy: {metrics['top1_accuracy']:.2%}")
        print(f"Top-4 Recall:   {metrics['top4_recall']:.2%}")
        print(f"Delegate Prec:  {metrics['delegate_precision']:.2%}")
        print(f"Abstain Rate:   {metrics['abstain_rate']:.2%}")
        if "labels_in_top4" in metrics:
            print(f"Labels in Top-4: {metrics['labels_in_top4']:.2%}")
            print(f"Any Label Top-1: {metrics['any_label_top1']:.2%}")
            print(f"Collapsed to 1:  {metrics['collapsed_to_one']:.2%}")
        print("Per-team Top-1:")
        for t, acc in metrics["per_team_top1"].items():
            print(f"  {t}: {acc:.2%}")

if __name__ == "__main__":
    main()
