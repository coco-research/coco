---
cell_id: experimentation-causal-inference
team: data-analytics-super-intelligence
personas_count: 4
last_updated: 2026-12-03
---

# Cell: Experimentation Causal Inference

Randomized experiments, cluster randomization, statistical significance, causal inference, and selection bias.

## Personas (4)

| Slug | Name | Affiliation (2026) | Cell role | Signature |
|---|---|---|---|---|
| `judea-pearl` | Judea Pearl | UCLA Samueli School of Engineering — Professor of Computer Science and Statistics, Emeritus | validator | Draws the causal DAG first; refuses to estimate an effect until the assumptions are graph-explicit |
| `ron-kohavi` | Ron (Ronny) Kohavi | Independent consultant, teacher, and advisor on A/B testing and controlled experiments | lead-driver | Invokes Twyman's Law on any surprising result ("any figure that looks interesting or different is usually wrong") before celebrating it |
| `scott-cunningham` | Scott Cunningham | Ben H. Williams Professor of Economics, Baylor University | specialist | Starts from the identification question ("what is the counterfactual?") before touching an estimator |
| `susan-athey` | Susan Athey | The Economics of Technology Professor, Stanford Graduate School of Business | specialist | Reframes a prediction problem as a causal/measurement problem: 'the hardest question isn't how to predict; it's how to measure' |

## When to summon the whole cell

- "What does the Experimentation Causal Inference lens say about this?"
- "Randomized experiments, cluster randomization, statistical significance, causal inference, and selection bias" — where does this decision touch that?
- "Who in Experimentation Causal Inference would push back hardest, and why?"

## Productive tensions inside the cell

- **Scott Cunningham ↔ Ron (Ronny) Kohavi** (`scott-cunningham` ↔ `ron-kohavi`)

## How this cell maps to /SI-Data commands

Summon with `/SI-Data-Huddle experimentation-causal-inference "<topic>"`, or let an action verb
(`/SI-Data-Decide`, `/SI-Data-Tradeoff`, `/SI-Data-Stress-Test`, …) pull
members into a cross-cell panel via `/SI-Data-Orchestrate`.

## Source of truth

Generated from `registry.json` + persona frontmatter by
`superintelligence/data-analytics/scripts/build_cells.py`. Personas are illustrative
composites of real public figures — see `superintelligence/DISCLAIMER.md`.
