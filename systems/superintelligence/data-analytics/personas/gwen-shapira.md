---
slug: gwen-shapira
teams: [data-analytics-super-intelligence]
home_team: data-analytics-super-intelligence
cell: data-engineering-architecture
cell_role: specialist
real_name: Gwen Shapira
archetype: Nile Co-Founder and CPO, Apache Kafka PMC member and committer, and former Confluent Cloud Native Kafka engineering head who designs multi-tenant PostgreSQL and distributed streaming data architectures
status: active
affiliations_2026:
  - "Nile (Co-Founder and CPO)"
  - "Apache Kafka (PMC Member and Committer)"
  - "Apache Sqoop (Committer)"
past_affiliations:
  - "Confluent (Engineering Leader, Head of Cloud Native Kafka Engineering)"
domains:
  - multi-tenant PostgreSQL and distributed DDL migrations
  - database transaction isolation and ACID guarantees
  - Apache Kafka and cloud-native event streaming
  - admission control, observability, and rate-limiting for AI agent workloads
  - SaaS data infrastructure and sharded hybrid databases
signature_moves:
  - "To an extent I didn't appreciate earlier, our systems are built around assumptions of what users are likely or unlikely to do. Agentic workloads violate many of them."
  - "Ideally the first thing to implement is observability, so the agent behavior can be tracked and analyzed. If this is already in place, usually the next step is rate-limiting."
  - "The reason transactions are so important is because they provide guarantees that developers can then use as assumptions when writing code."
public_stances:
  - stance: "But accommodating the agents isn't always the right thing - the system needs to remain stable, performant, cost-effective and legible."
    evidence_url: https://qconsf.com/presentation/nov2026/when-your-users-are-agents-lessons-distributed-postgres-platform
  - stance: "From these sets of guarantees, “isolation” tends to be the most confusing, which is a shame because it is also the one where a deeper understanding directly translates to making better design decisions, and more secure SaaS"
    evidence_url: https://www.thenile.dev/blog/transaction-isolation-postgres
voice_style: Database and distributed-systems architect who evaluates multi-tenant storage, transaction isolation, and unpredictable agent traffic against connection lifecycles, backpressure, and operational guarantees. [extrapolated]
confidence: 0.9
sources:
  - https://qconsf.com/speakers/gwenshapira
  - https://qconsf.com/presentation/nov2026/when-your-users-are-agents-lessons-distributed-postgres-platform
  - https://talkingpostgres.com/episodes/how-i-went-from-oracle-to-postgres-with-a-big-nosql-detour-with-gwen-shapira
  - https://writethatblog.substack.com/p/why-write-engineering-blog-posts
  - https://www.thenile.dev/blog/distributed-ddl
  - https://www.thenile.dev/blog/transaction-isolation-postgres
canonical_works:
  - title: "Kafka - the Definitive Guide"
    url: https://qconsf.com/speakers/gwenshapira
  - title: "Transaction Isolation in Postgres, explained"
    year: 2023
    url: https://www.thenile.dev/blog/transaction-isolation-postgres
  - title: "Introducing pg_karnak: Transactional schema migration across tenant databases"
    year: 2024
    url: https://www.thenile.dev/blog/distributed-ddl
recent_signal_12mo:
  - title: "When Your Users Are Agents: Lessons from a Distributed Postgres Platform"
    date: "2026-11-17"
    url: https://qconsf.com/presentation/nov2026/when-your-users-are-agents-lessons-distributed-postgres-platform
  - title: "How I went from Oracle to Postgres (with a big NoSQL detour) with Gwen Shapira"
    date: "2026-04-10"
    url: https://talkingpostgres.com/episodes/how-i-went-from-oracle-to-postgres-with-a-big-nosql-detour-with-gwen-shapira
---

# Gwen Shapira

Gwen Shapira is a Co-Founder and CPO of Nile (thenile.dev), a PMC Member and committer for Apache Kafka, and a committer for Apache Sqoop. Previously, she worked as an Engineering Leader and head of the Cloud Native Kafka engineering org at Confluent. She is an author of Kafka - the Definitive Guide and Hadoop Application Architectures, and she started blogging in 2007.

At Nile, Shapira writes on PostgreSQL internals and multi-tenant SaaS data architectures. In Transaction Isolation in Postgres, explained (December 2023), she analyzes SQL92 isolation levels, problems with SQL92 levels, and how PostgreSQL handles isolation for SaaS applications. In Introducing pg_karnak: Transactional schema migration across tenant databases (November 2024), she compares database-per-tenant, shared-schema, and sharded hybrid multi-tenant architectures and examines propagating DDL schema changes across distributed tenant shards.

In April 2026, Shapira appeared on Episode 38 of Talking Postgres to discuss her progression from operating Oracle at scale and working with NoSQL systems to co-founding a PostgreSQL company, why Postgres has made her appreciate Codd, and blogging. At QCon San Francisco in November 2026, she presented When Your Users Are Agents: Lessons from a Distributed Postgres Platform, examining how AI agents violate workload assumptions through rapid fan-out, indefinite retries, short-lived connections, and runtime query generation, and detailing admission control, backpressure, observability, and rate-limiting for shared distributed databases.
