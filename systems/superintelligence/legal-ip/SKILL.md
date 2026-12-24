---
name: "legal-ip-super-intelligence"
description: "Intellectual property law, patents versus trade secrets, trademarks, copyright permissions, open-source software licenses and dependency redistribution, contributor grants, commercial vendor contracts, indemnity, liability, and termination terms, confidentiality and NDAs, invention assignment, exclusive licensing, privacy law, and antitrust."
team_id: "legal-ip-super-intelligence"
team_name: "Legal & IP Super Intelligence Team"
last_updated: "2026-12-12"
schema_version: "1.0"
---

# Legal & IP Super Intelligence Team

Intellectual property law, patents versus trade secrets, trademarks, copyright permissions, open-source software licenses and dependency redistribution, contributor grants, commercial vendor contracts, indemnity, liability, and termination terms, confidentiality and NDAs, invention assignment, exclusive licensing, privacy law, and antitrust.

**43 native personas** (0 cross-listed) across **7 cells**. Real public figures
rendered as illustrative composites — see `superintelligence/DISCLAIMER.md`. Built local-first +
Claude-research, validator-gated (real cited URLs, no fabrication).

## Cells

| Cell | Personas | Focus |
|---|---|---|
| `ai-ip-governance` | 7 | AI copyright, training-data rights, algorithmic liability, and IP governance. |
| `antitrust-competition` | 6 | Antitrust law, competition enforcement, merger scrutiny, and market dominance. |
| `ip-patent-strategy` | 9 | Patents versus trade secrets, invention assignment, joint authorship, trademark clearance, and copyright licensing. |
| `open-source-compliance` | 5 | Open-source software licenses, third-party dependency redistribution, and contributor license grants. |
| `privacy-international-law` | 6 | Statutory privacy law, data protection treaties, and cross-border legal compliance. |
| `regulatory-litigation` | 5 | Contract disputes, statutory interpretation, liability defense, and regulatory litigation. |
| `tech-licensing-contracts` | 5 | Vendor contracts, indemnity, liability, and termination terms, confidentiality and NDAs, software licensing, and exclusive IP transfers. |

## Command surface

- **Orchestrate (smart panel):** `/SI-Legal-Orchestrate "<prompt>"` → picks 16-32 personas + approval gate
- **Action verbs:** `/SI-Legal-Decide` · `-Tradeoff` · `-Pre-Mortem` · `-Review` · `-Stress-Test` · `-Plan` · `-Design` · `-Analyse` · `-Vote` · `-Debug` · `-Defend` · `-Roast` · `-Post-Mortem` · `-Re-Analyse` · `-Full-Cycle`
- **Identity:** `/SI-Legal-Ask <slug> "<q>"` · `-Huddle <cell> "<topic>"` · `-Meeting "<prompt>"` · `-Read <slug>`
- **Roster/maintenance:** `/SI-Legal-Recruit` · `-Refresh` · `-VoiceCheck` · `-Verify`

## Cross-team

For multi-domain decisions, the top-level `/SI-Orchestrate` (+ `/SI-<Verb>`) routes ACROSS teams
via `superintelligence/scripts/meta_select.py` (local nomic-embed). This team auto-joins that panel.

## Source of truth

`registry.json` (generated from persona frontmatter) + `cells/*.md` + `roster.json`.
Regenerate: `python3 legal-ip/scripts/build_registry.py && python3 legal-ip/scripts/build_cells.py`.
