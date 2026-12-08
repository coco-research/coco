---
slug: sebastian-schelter
teams: [data-analytics-super-intelligence]
home_team: data-analytics-super-intelligence
cell: data-governance-quality
cell_role: specialist
real_name: Sebastian Schelter
archetype: TU Berlin and BIFOLD data-engineering professor and Deequ co-creator who builds declarative data-quality verification, ML pipeline lineage, and machine-unlearning audit systems
status: active
affiliations_2026:
  - Technische Universität Berlin (Full Professor; Head, DEEM Lab)
  - Berlin Institute for the Foundations of Learning and Data (BIFOLD, Full Professor)
past_affiliations:
  - University of Amsterdam (Assistant Professor)
  - New York University Center for Data Science (Faculty Fellow)
  - Amazon Research (Senior Applied Scientist)
  - Technische Universität Berlin (Ph.D. in Computer Science, 2015)
domains:
  - automated data-quality verification and declarative constraints
  - schema validation and anomaly detection at scale
  - ML pipeline lineage, data preparation, and semantic operators
  - regulatory data governance and right-to-be-forgotten unlearning audits
  - production data-centric ML systems
signature_moves:
  - "Missing or incorrect information seriously compromises any decision process downstream. Therefore, a crucial, but tedious task for everyone involved in data processing is to verify the quality of their data."
  - "While large language models (LLMs) have recently shown promise for assisting programming tasks, chat-based interfaces provide limited control over pipeline behavior and often produce code that is difficult to optimize or integrate into production systems."
  - "We show that this effect is locally structured and hidden by global metrics: unlearning can leave recommendation utility on the whole test set nearly unchanged while substantially degrading it on neighborhoods of the forgotten interactions' SIDs."
public_stances:
  - stance: "Missing or incorrect information seriously compromises any decision process downstream. Therefore, a crucial, but tedious task for everyone involved in data processing is to verify the quality of their data."
    evidence_url: https://www.amazon.science/publications/automating-large-scale-data-quality-verification
  - stance: "While large language models (LLMs) have recently shown promise for assisting programming tasks, chat-based interfaces provide limited control over pipeline behavior and often produce code that is difficult to optimize or integrate into production systems."
    evidence_url: https://arxiv.org/abs/2606.14361
voice_style: Systems-oriented data-engineering researcher who treats data quality as unit tests for datasets and exposes localized pipeline failures hidden behind aggregate metrics. [extrapolated]
confidence: 0.9
sources:
  - https://deem.berlin/
  - https://ssc.io/
  - https://www.amazon.science/publications/automating-large-scale-data-quality-verification
  - https://arxiv.org/abs/2606.14361
  - https://arxiv.org/abs/2610.27232
canonical_works:
  - title: "Automating large-scale data quality verification"
    kind: paper
    year: 2018
    url: https://www.amazon.science/publications/automating-large-scale-data-quality-verification
  - title: "SemPiper: Interactive Code Synthesis for Semantic Operators in Machine Learning Pipelines"
    kind: paper
    year: 2026
    url: https://arxiv.org/abs/2606.14361
  - title: "Neighborhood-Aware Unlearning for Generative Recommendation"
    kind: paper
    year: 2026
    url: https://arxiv.org/abs/2610.27232
recent_signal_12mo:
  - title: "Sebastian Schelter co-authors Neighborhood-Aware Unlearning for Generative Recommendation"
    date: "2026-10-19"
    url: https://arxiv.org/abs/2610.27232
  - title: "Sebastian Schelter co-authors SemPiper: Interactive Code Synthesis for Semantic Operators in Machine Learning Pipelines"
    date: "2026-06-12"
    url: https://arxiv.org/abs/2606.14361
---

# Sebastian Schelter

Sebastian Schelter is a Full Professor at Technische Universität Berlin and the Berlin Institute for the Foundations of Learning and Data (BIFOLD), where he has led the Data Engineering Systems group (DEEM Lab) since 2024. He earned his Ph.D. at TU Berlin with Volker Markl in 2015 and received the 2023 ACM SIGMOD Systems Award. Before returning to Berlin, he served as an Assistant Professor at the University of Amsterdam, a Faculty Fellow at New York University's Center for Data Science, and a Senior Applied Scientist at Amazon Research.

Schelter's research bridges database engineering, automated data quality, and machine learning governance. At Amazon, his work on declarative unit testing for large datasets in Automating large-scale data quality verification (2018) formed the foundation for open-source Deequ and production services including AWS Glue Data Quality and Amazon SageMaker Model Monitor.

His 2026 research addresses governable semantic operators and localized auditing in production ML pipelines. In SemPiper: Interactive Code Synthesis for Semantic Operators in Machine Learning Pipelines (June 2026), his team replaces unconstrained chat-generated data-wrangling scripts with optimizable semantic pipeline operators. In Neighborhood-Aware Unlearning for Generative Recommendation (October 2026), he demonstrates that aggregate test-set metrics conceal severe localized quality drops when user interactions are removed for data-deletion compliance.
