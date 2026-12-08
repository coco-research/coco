# Personas Index

Auto-generated. Run `python3 scripts/build-index.py` to refresh.

**Total: 518 personas across 13 departments (98 expertise cells)** and **342 generated `/SI-*` commands**.

> Personas are modeled on the public writing of named experts and are not those people's views or endorsement. See [`systems/superintelligence/DISCLAIMER.md`](../../systems/superintelligence/DISCLAIMER.md). To request removal or correction of a persona, see [`TAKEDOWN.md`](TAKEDOWN.md).

Related indexes: [Skills](../../skills/INDEX.md) · [Commands](../../commands/INDEX.md) · [Systems](../../systems/INDEX.md) · [Super Intelligence overview](../../systems/superintelligence/README.md)

## Departments

| Department | Command prefix | Personas | Cells | Skill | Roster |
|------------|----------------|---------:|------:|-------|--------|
| Engineering Super Intelligence Team | `/SI-Eng-*` | 72 | 11 | [`SKILL.md`](../../systems/superintelligence/engineering/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/engineering/ROSTER.md) |
| AI Super Intelligence Team | `/SI-AI-*` | 59 | 8 | [`SKILL.md`](../../systems/superintelligence/ai/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/ai/ROSTER.md) |
| Product & Design Super Intelligence Team | `/SI-PD-*` | 56 | 8 | [`SKILL.md`](../../systems/superintelligence/product-design/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/product-design/ROSTER.md) |
| Finance Super Intelligence Team | `/SI-Fin-*` | 47 | 7 | [`SKILL.md`](../../systems/superintelligence/finance/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/finance/ROSTER.md) |
| Trading Super Intelligence Team | `/SI-Trade-*` | 46 | 8 | [`SKILL.md`](../../systems/superintelligence/trading/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/trading/ROSTER.md) |
| Climate & Energy Super Intelligence Team | `/SI-Climate-*` | 34 | 7 | [`SKILL.md`](../../systems/superintelligence/climate-energy/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/climate-energy/ROSTER.md) |
| Legal & IP Super Intelligence Team | `/SI-Legal-*` | 32 | 7 | [`SKILL.md`](../../systems/superintelligence/legal-ip/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/legal-ip/ROSTER.md) |
| Data & Analytics Super Intelligence Team | `/SI-Data-*` | 30 | 7 | [`SKILL.md`](../../systems/superintelligence/data-analytics/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/data-analytics/ROSTER.md) |
| Healthcare & Life Sciences Super Intelligence Team | `/SI-Health-*` | 30 | 7 | [`SKILL.md`](../../systems/superintelligence/healthcare-life-sciences/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/healthcare-life-sciences/ROSTER.md) |
| Risk & Compliance (GRC) Super Intelligence Team | `/SI-GRC-*` | 30 | 7 | [`SKILL.md`](../../systems/superintelligence/risk-compliance/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/risk-compliance/ROSTER.md) |
| Strategy Super Intelligence Team | `/SI-Strat-*` | 30 | 7 | [`SKILL.md`](../../systems/superintelligence/strategy/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/strategy/ROSTER.md) |
| Education & EdTech Super Intelligence Team | `/SI-Edu-*` | 29 | 7 | [`SKILL.md`](../../systems/superintelligence/education-edtech/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/education-edtech/ROSTER.md) |
| Sales, GTM & Marketing Super Intelligence Team | `/SI-GTM-*` | 23 | 7 | [`SKILL.md`](../../systems/superintelligence/gtm/SKILL.md) | [`ROSTER.md`](../../systems/superintelligence/gtm/ROSTER.md) |

## How panels are assembled

- **Stage A (team routing):** [`meta_select.py`](../../systems/superintelligence/scripts/meta_select.py) scores a prompt against team and cell descriptions in [`registry.json`](../../systems/superintelligence/registry.json) using local embeddings with automatic keyword fallback.
- **Stage B (persona seating):** the orchestrator seats 16–32 personas weighted 0.40 domain fit, 0.30 cell coverage, and 0.30 productive conflict.
- **Debate mode (`--debate`):** runs reacting rounds along declared productive-conflict pairs and returns a decision matrix with cited stances and named dissent.

Full `/SI-*` command surface: [`commands/INDEX.md`](../../commands/INDEX.md#generated-si-commands).
