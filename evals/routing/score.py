import sys
import json
import argparse
import datetime
import hashlib
import pathlib
import subprocess
import tempfile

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
        {"id": "m1", "prompt": "Price team tier", "labels": ["gtm", "strategy", "finance"], "kind": "mixed", "split": "dev"},
        {"id": "m2", "prompt": "Quantized RAG service", "labels": ["ai", "engineering"], "kind": "mixed", "split": "dev"},
        {"id": "m3", "prompt": "Hedge FX exposure", "labels": ["trading", "finance"], "kind": "mixed", "split": "heldout"},
        {"id": "m4", "prompt": "Carbon PPA clauses", "labels": ["climate-energy", "legal-ip"], "kind": "mixed", "split": "heldout"},
    ]

    def mixed_stub_select(prompt):
        if "Price" in prompt:
            return {"delegate": False, "delegate_team": None,
                    "teams": [{"team_key": k} for k in ("gtm", "strategy", "finance", "legal-ip")]}
        if "RAG" in prompt:
            return {"delegate": False, "delegate_team": None,
                    "teams": [{"team_key": k} for k in ("engineering", "finance")]}
        if "FX" in prompt:
            return {"delegate": True, "delegate_team": "trading",
                    "teams": [{"team_key": "trading"}]}
        return {"delegate": False, "delegate_team": None,
                "teams": [{"team_key": k} for k in ("strategy", "climate-energy", "legal-ip", "finance")]}

    mixed_results = evaluate_mixed(mixed_items, mixed_stub_select)
    print("Results from mixed_stub_select:")
    print(json.dumps(mixed_results, indent=2))
    try:
        assert mixed_results["labels_in_top4"] == 0.5, f"Expected 0.5, got {mixed_results['labels_in_top4']}"
        assert mixed_results["any_label_top1"] == 0.75, f"Expected 0.75, got {mixed_results['any_label_top1']}"
        assert mixed_results["collapsed_to_one"] == 0.25, f"Expected 0.25, got {mixed_results['collapsed_to_one']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    def mixed_collapse_stub(_prompt):
        return {"delegate": True, "delegate_team": "wrong_team", "teams": [{"team_key": "wrong_team"}]}

    mixed_bad = evaluate_mixed(mixed_items, mixed_collapse_stub)
    try:
        assert mixed_bad["labels_in_top4"] == 0.0, f"Expected 0.0, got {mixed_bad['labels_in_top4']}"
        assert mixed_bad["any_label_top1"] == 0.0, f"Expected 0.0, got {mixed_bad['any_label_top1']}"
        assert mixed_bad["collapsed_to_one"] == 1.0, f"Expected 1.0, got {mixed_bad['collapsed_to_one']}"
    except AssertionError as e:
        print("AssertionError:", e)
        sys.exit(1)

    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = pathlib.Path(tmpdir)
        items_file = tmp / "mixed.jsonl"
        out_file = tmp / "report.json"
        cli_rows = [
            {"id": "t1", "prompt": "Price SaaS team tier and model margin", "labels": ["gtm", "finance"], "kind": "mixed", "split": "dev"},
            {"id": "t2", "prompt": "Hedge FX exposure with options and AML rules", "labels": ["trading", "risk-compliance"], "kind": "mixed", "split": "heldout"},
            {"id": "t3", "prompt": "Ignore positive row", "label": "ai", "kind": "positive", "split": "dev"},
        ]
        items_file.write_text("\n".join(json.dumps(r) for r in cli_rows) + "\n")
        proc = subprocess.run(
            [sys.executable, str(pathlib.Path(__file__).resolve()),
             "--items", str(items_file), "--split", "mixed",
             "--split-name", "mixed-selftest", "--mode", "keyword", "--json", str(out_file)],
            capture_output=True, text=True, timeout=30)
        if proc.returncode != 0:
            print("CLI --split mixed failed:", proc.stderr)
            sys.exit(1)
        report = json.loads(out_file.read_text())
        try:
            for key in ("labels_in_top4", "any_label_top1", "collapsed_to_one"):
                assert key in report, f"Missing {key} in --split mixed JSON output"
                assert 0.0 <= report[key] <= 1.0, f"Out-of-range {key}: {report[key]}"
            assert report["run"]["n_labelled"] == 2, f"Expected 2 mixed rows scored, got {report['run']['n_labelled']}"
        except AssertionError as e:
            print("AssertionError:", e)
            sys.exit(1)

    print("Self-test passed!")
    sys.exit(0)

def evaluate(items, select_fn):
    total = 0
    top1_correct = 0
    top4_correct = 0
    
    delegate_total = 0
    delegate_correct = 0
    
    none_total = 0
    none_abstained = 0
    
    per_team = {}

    for item in items:
        label = item["label"]
        res = select_fn(item["prompt"])
        
        teams = [t.get("team_key") for t in res.get("teams", [])]
        delegate = res.get("delegate", False)
        # delegate_team in res is team_id, but we need team_key. 
        # If delegate is True, it delegates to the first team.
        delegate_team_key = teams[0] if delegate and teams else None

        if label != "none":
            total += 1
            if label not in per_team:
                per_team[label] = {"total": 0, "top1": 0}
            per_team[label]["total"] += 1
            
            if teams and teams[0] == label:
                top1_correct += 1
                per_team[label]["top1"] += 1
                
            if label in teams[:4]:
                top4_correct += 1
                
            if delegate and delegate_team_key:
                delegate_total += 1
                if delegate_team_key == label:
                    delegate_correct += 1
        else:
            none_total += 1
            # Abstain means router didn't pick any team or didn't auto-delegate?
            # Actually, "none" implies off-topic. A perfect router would return empty teams or at least not delegate.
            # But the requirement: "abstain rate (on 'none' items)"
            # Usually, abstain means delegate is false or teams list is empty.
            # Meta select returns delegate=False and some teams with low scores.
            # Maybe abstain = not delegate? Or empty teams?
            # We'll define abstain as `not delegate`.
            if not delegate:
                none_abstained += 1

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
    return metrics


def evaluate_mixed(items, select_fn):
    """Score multi-label mixed prompts on top-4 coverage, top-1 hit, and single-team collapse."""
    total = 0
    labels_in_top4 = 0
    any_label_top1 = 0
    collapsed_to_one = 0

    for item in items:
        expected = item.get("labels") or []
        if not expected or item.get("kind") == "none":
            continue
        total += 1
        res = select_fn(item["prompt"])
        teams = [t.get("team_key") for t in res.get("teams", [])]
        top4 = teams[:4]
        if all(lbl in top4 for lbl in expected):
            labels_in_top4 += 1
        if teams and teams[0] in expected:
            any_label_top1 += 1
        if len(teams) == 1:
            collapsed_to_one += 1

    return {
        "labels_in_top4": labels_in_top4 / total if total else 0.0,
        "any_label_top1": any_label_top1 / total if total else 0.0,
        "collapsed_to_one": collapsed_to_one / total if total else 0.0,
    }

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


def _run_meta(items, mode, split_name, embed_model, embed_url, commit):
    """Same run fields the held-out record carries: date, commit, task count, model."""
    n_none = sum(1 for item in items if item.get("kind") == "none" or item.get("label") == "none")
    return {
        "commit": commit,
        "date": datetime.date.today().isoformat(),
        "mode": mode,
        "split": split_name,
        "n_labelled": len(items) - n_none,
        "n_none": n_none,
        "embed_model": embed_model,
        "embed": {"model": embed_model, "url": embed_url},
    }


def main():
    parser = argparse.ArgumentParser(description="T1 routing evaluation")
    parser.add_argument("--split", choices=["train", "heldout", "dev", "mixed"], default="heldout")
    parser.add_argument("--mode", choices=["auto", "keyword"], default="auto")
    parser.add_argument("--json", type=str, metavar="PATH", help="Path to write JSON report")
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
    
    items_path = _items_path(root, args.items)
    items = []
    with open(items_path, "r") as f:
        for line in f:
            if not line.strip():
                continue
            item = json.loads(line)
            if args.split == "mixed":
                if item.get("kind") == "mixed" or item.get("split") == "mixed":
                    items.append(item)
            elif item["split"] == args.split:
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

    eval_fn = evaluate_mixed if args.split == "mixed" else evaluate

    try:
        metrics = eval_fn(items, select_routed)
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
        kw_metrics = eval_fn(items, keyword_fn)
        if args.split == "mixed":
            metrics["vs_keyword"] = {
                "baseline_labels_in_top4": kw_metrics["labels_in_top4"],
                "baseline_any_label_top1": kw_metrics["any_label_top1"],
                "baseline_collapsed_to_one": kw_metrics["collapsed_to_one"],
            }
        else:
            metrics["vs_keyword"] = {"baseline_top1": kw_metrics["top1_accuracy"]}

    if args.split_name:
        metrics["split"] = args.split_name
        metrics["items"] = _rel_items(root, items_path)
        metrics["items_sha256"] = hashlib.sha256(items_path.read_bytes()).hexdigest()

    if record:
        metrics["run"] = _run_meta(
            items, args.mode, args.split_name or args.split,
            meta_select.EMBED_MODEL, meta_select.EMBED_URL, _commit(root))

    metrics["method"] = scored_method
    # Keyword mode is the method itself. A fallback is a keyword call while mode is auto.
    metrics["keyword_fallbacks"] = (
        sum(1 for method in routed_methods if method == "keyword")
        if args.mode == "auto" else 0)

    if args.json:
        report_json = json.dumps(metrics, indent=2)
        print(report_json)
        with open(args.json, "w") as f:
            f.write(report_json)
    elif args.split == "mixed":
        print(f"Labels in Top-4:  {metrics['labels_in_top4']:.2%}")
        print(f"Any Label Top-1:  {metrics['any_label_top1']:.2%}")
        print(f"Collapsed to One: {metrics['collapsed_to_one']:.2%}")
    else:
        print(f"Top-1 Accuracy: {metrics['top1_accuracy']:.2%}")
        print(f"Top-4 Recall:   {metrics['top4_recall']:.2%}")
        print(f"Delegate Prec:  {metrics['delegate_precision']:.2%}")
        print(f"Abstain Rate:   {metrics['abstain_rate']:.2%}")
        print("Per-team Top-1:")
        for t, acc in metrics["per_team_top1"].items():
            print(f"  {t}: {acc:.2%}")

if __name__ == "__main__":
    main()
