# MCP Server: Health Vietnam
> Zero-auth remote Streamable HTTP MCP server exposing evidence-based medical guides, WHO Asia-Pacific clinical calculators, nutrition methodology, and a 15-language healthcare directory ([healthvietnam/healthvietnam.com](https://github.com/healthvietnam/healthvietnam.com)).

**Affiliation:** This listing is submitted on behalf of the Health Vietnam maintainers.

The description and setup steps are the maintainers' own. Coco Research does not endorse, maintain or support Health Vietnam.

## Installation

Health Vietnam runs as a hosted, zero-auth remote MCP server over Streamable HTTP (`https://healthvietnam.com/mcp`) — no local binary, API key, or OAuth setup is required.

You can also install the 5 companion clinical and nutrition `SKILL.md` skills directly:

```bash
npx skills add healthvietnam/healthvietnam.com
```

## Configuration

For Claude Code, register the remote Streamable HTTP server:

```bash
claude mcp add --transport http health-vietnam https://healthvietnam.com/mcp
```

Or add the server block to your MCP settings (`~/.claude/settings.json`, `.cursor/mcp.json`, or host equivalents):

```json
{
  "mcpServers": {
    "health-vietnam": {
      "type": "http",
      "url": "https://healthvietnam.com/mcp"
    }
  }
}
```

## Tools Provided

Live `tools/list` exposes 12 read-only tools (covering 5 core clinical/knowledge tools highlighted in the upstream repository `mcp/README.md`, plus 7 specialized health, calculator, directory, and healthcare-career tools) and 37 stateless calculators callable via MCP or JSON API:

| Tool | Description |
|------|-------------|
| `search_medical_guides` | Search reviewed medical guides and clinical reference pages across 961 A-Z topics |
| `get_medical_knowledge_graph` | Retrieve structured medical condition relationships and linked resources |
| `search_medical_hubs` | Browse 28 clinical specialty hubs and topic clusters |
| `list_health_topics` | List covered bilingual and 15-language health topics |
| `recommend_clinical_tools` | Recommend relevant calculators and interactive screeners for a clinical scenario |
| `calculate_health_metric` | Execute stateless clinical and wellness formulas (including 16 core WHO Asia-Pacific calculators; 41 total on web) |
| `get_clinical_methodology` | Inspect formulas, cutoffs, citations, and clinical caveats for each calculator |
| `get_health_quiz_methodology` | Inspect methodology and scoring rules behind health self-screeners |
| `calculate_vn_salary_benefits` | Compute Vietnam social/health insurance and net-salary benefits for healthcare staff |
| `search_medical_directory` | Search the 15-language healthcare provider and medical directory |
| `search_healthcare_jobs` | Search curated Vietnam healthcare openings |
| `get_career_knowledge_graph` | Explore clinical role pathways and medical career structures |

## Integration with Coco

Use Health Vietnam alongside Coco's research and documentation workflows when an agent needs cited clinical formulas (such as WHO Asia-Pacific BMI thresholds, eGFR, BMR, or maternal due-date calculations), transparent clinical methodology references, or structured multilingual patient-education topics.
Pair tool outputs with clinical source URLs returned by `get_clinical_methodology` rather than treating automated calculations as medical advice.

## Security Notes

- All 12 MCP tools are read-only (`readOnlyHint: true`) and stateless (`openWorldHint: false`).
- Do not send patient-identifying health records (PII/PHI) into remote calculation or search queries; pass de-identified numeric parameters only.
- Published under **CC-BY-4.0** for open research, education, and citation ([DOI 10.5281/zenodo.25181432](https://doi.org/10.5281/zenodo.25181432)).
