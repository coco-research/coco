---
slug: toby-mao
teams: [data-analytics-super-intelligence]
home_team: data-analytics-super-intelligence
cell: analytics-engineering-modern-stack
cell_role: specialist
real_name: Toby Mao
archetype: Creator of SQLGlot, co-creator of SQLMesh, co-founder and CTO of Tobiko Data, and Director of Engineering at Fivetran who builds multi-dialect SQL parsers, transpilers, and state-aware DataOps transformation frameworks
status: active
affiliations_2026:
  - "Fivetran (Director of Engineering)"
  - "Tobiko Data (Co-Founder and CTO)"
past_affiliations:
  - "Airbnb (Data Infrastructure)"
  - "Netflix (Data Infrastructure)"
  - "Scribd"
  - "Beghou Consulting"
domains:
  - multi-dialect SQL parsing, transpilation, and AST execution
  - state-aware data transformation and virtual data environments
  - column-level lineage and incremental batch processing
  - Mypyc compilation and test-driven Python performance engineering
signature_moves:
  - "With SQLGlot, you can take a SQL query targeting a warehouse such as Snowflake and seamlessly run it in CI on mock Python data."
  - "And so I wanted to kind of build a framework, a transformation framework that first-class tracked state, understood time and all these kind of things."
  - "And so I basically have the LLM do one thing at a time and then I review its code as rigorously as I would a human."
public_stances:
  - stance: "Not only did we get rid of Rust, simplifying the build process, now we have a pure Python library that can compile to C that is arguably one of the fastest packages in the Python ecosystem."
    evidence_url: https://www.heavybit.com/library/podcasts/data-renegades/ep-10-data-modeling-matters-most-with-toby-mao
  - stance: "rust is hard to maintain because it's basically a copy of the the tokenizer code and a separate build that requires manual deployment. instead we're making sqlglot mypyc compatible for performance."
    evidence_url: https://github.com/tobymao/sqlglot/pull/7120
voice_style: Systems-oriented data-infrastructure and compiler engineer who emphasizes zero-dependency Python tooling, state-aware incremental data modeling, and step-by-step test-verified code review. [extrapolated]
confidence: 0.9
sources:
  - https://tobymao.com/
  - https://www.heavybit.com/community/toby-mao
  - https://www.heavybit.com/library/podcasts/data-renegades/ep-10-data-modeling-matters-most-with-toby-mao
  - https://www.tobikodata.com/about
  - https://www.tobikodata.com/blog/the-future-of-dataops
  - https://sqlglot.com/sqlglot/executor.html
  - https://github.com/tobymao/sqlglot
  - https://github.com/tobymao/sqlglot/pull/7120
  - https://www.fivetran.com/press/fivetran-acquires-tobiko-data-to-power-the-next-generation-of-advanced-ai-ready-data-transformation
canonical_works:
  - title: "tobymao/sqlglot: Python SQL Parser and Transpiler"
    kind: software
    year: 2021
    url: https://github.com/tobymao/sqlglot
  - title: "Writing a Python SQL engine from scratch"
    url: https://sqlglot.com/sqlglot/executor.html
  - title: "SQLMesh: The future of DataOps"
    kind: blog
    year: 2023
    url: https://www.tobikodata.com/blog/the-future-of-dataops
recent_signal_12mo:
  - title: "Ep. #10, Data Modeling Matters Most with Toby Mao"
    date: "2026-04-07"
    url: https://www.heavybit.com/library/podcasts/data-renegades/ep-10-data-modeling-matters-most-with-toby-mao
  - title: "feat!!: remove rust and build c"
    date: "2026-02-23"
    url: https://github.com/tobymao/sqlglot/pull/7120
---

# Toby Mao

Toby Mao is Director of Engineering at Fivetran, the creator of SQLGlot, and a co-creator of SQLMesh. After graduating with a degree in mathematics, he worked in data programming and data analysis at the pharmaceutical consulting company Beghou Consulting, worked on Spark and recommendation systems at Scribd, and led data infrastructure efforts at Netflix and Airbnb. He subsequently co-founded Tobiko Data alongside Tyson Mao and Iaroslav Zeigerman, where he is listed on Tobiko's team page as Co-Founder and CTO. Fivetran announced on September 3, 2025 that it had acquired Tobiko Data.

Mao began writing SQLGlot in early 2021 because of his work on Netflix's experimentation and metrics platform, where data scientists queried data across Spark, Presto, and Druid dialects. Released under an MIT license and written from scratch in zero-dependency Python, SQLGlot implements tokenizing, parsing, optimizing, planning, and Python query execution so warehouse SQL queries can run in continuous integration against mock Python data. In March 2023, Mao introduced SQLMesh, an open-source DataOps framework built around a view-based Virtual Data Warehouse, YAML unit tests, incremental interval tracking, and column-level lineage to categorize breaking and non-breaking changes.

In February 2026, Mao authored and merged pull request 7120 in the SQLGlot repository, removing the separate Rust tokenizer build and making SQLGlot compatible with Mypyc C compilation. On the April 2026 Data Renegades podcast episode Data Modeling Matters Most with Toby Mao, he discussed using Claude to refactor SQLGlot to be fully type-annotated and compiled with Mypyc for SQLGlot v30, achieving up to five-fold speedups over the previous Rust-backed version while keeping a pure Python library, and described having the LLM do one thing at a time and reviewing its code as rigorously as a human.
