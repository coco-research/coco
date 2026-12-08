---
slug: paul-gauthier
teams: [engineering-super-intelligence]
home_team: engineering
cell: ai-assisted-coding
cell_role: specialist
real_name: Paul Gauthier
archetype: Creator of the Apache-2.0 licensed Aider terminal AI pair programming tool, founder and CEO of Aider AI, and co-founder of Inktomi
status: active
affiliations_2026:
  - Aider AI (Founder and CEO; creator of Aider, AI pair programming in the terminal)
  - Notes by Paul Gauthier (Author, paulg.info)
past_affiliations:
  - Geomagical Labs (VP of Engineering; acquired by IKEA in summer 2021)
  - Groupon (Chief Technology Officer)
  - Ludic Labs (Co-founder and Chief Technology Officer; acquired by Groupon)
  - Inktomi Corporation (Co-founder and Chief Technology Officer; founded 1996, acquired by Yahoo! in 2003)
  - UC Berkeley (Computer Science PhD student)
  - University of Washington (M.S. in Computer Science)
  - Dalhousie University (B.Sc. in Computer Science, 1994)
domains:
  - terminal AI pair programming and Git-integrated code editing
  - LLM code-editing formats and benchmarks
  - repository mapping with Tree-sitter
  - multi-model architect and editor coding workflows
signature_moves:
  - "LLMs produce lower quality code if they’re asked to return it as part of a structured JSON response."
  - "With unified diffs, GPT acts more like it’s writing textual data intended to be read by a program, not talking to a person."
  - "To address these issues, aider sends GPT a concise map of your whole git repository that includes the most important classes and functions along with their types and call signatures."
public_stances:
  - stance: "Models produce better code when they return it as markdown text, as compared to returning code in a structured JSON response."
    evidence_url: https://paulg.info/2024/08/14/code-in-json/
  - stance: "With unified diffs, GPT acts more like it’s writing textual data intended to be read by a program, not talking to a person."
    evidence_url: https://paulg.info/2023/12/21/unified-diffs/
  - stance: "An Architect model is asked to describe how to solve the coding problem. An Editor model is given the Architect’s solution and asked to produce specific code editing instructions to apply those changes to existing source files."
    evidence_url: https://paulg.info/2024/09/26/architect/
  - stance: "So for this experiment, Opus set the agenda for investigations and interventions to do surgery on an NQS. I helped steer, prioritize, triage and made suggestions, allocated GPU spend, etc."
    evidence_url: https://paulg.info/2026/11/04/quantum-weight-space/
voice_style: Empirical systems builder and benchmark author who tests LLM code-editing formats, model pairings, and domain-specific Python tools against measured pass rates and costs. [extrapolated]
confidence: 0.9
sources:
  - https://aider.chat/
  - https://github.com/Aider-AI/aider
  - https://github.com/paul-gauthier
  - https://paulg.info/
  - https://www.dal.ca/alumni/news-and-spotlights/alumni-news/paul-gauthier-entrepreneur-digital-thought-leader-environmental-champion-honorary-degree.html
  - https://www.geomagical.com/about.html
  - https://ipira.berkeley.edu/inktomi-corporation
  - https://paulg.info/2023/10/22/repomap/
  - https://paulg.info/2023/12/21/unified-diffs/
  - https://paulg.info/2024/08/14/code-in-json/
  - https://paulg.info/2024/09/26/architect/
  - https://paulg.info/2025/01/24/r1-sonnet/
  - https://paulg.info/2026/10/02/beampath/
  - https://paulg.info/2026/11/04/quantum-weight-space/
  - https://paulg.info/2026/12/04/qec/
canonical_works:
  - title: "Aider"
    kind: repo
    url: https://aider.chat/
  - title: "Building a better repository map with tree sitter"
    kind: essay
    url: https://paulg.info/2023/10/22/repomap/
  - title: "LLMs are bad at returning code in JSON"
    kind: essay
    url: https://paulg.info/2024/08/14/code-in-json/
  - title: "Separating code reasoning and editing"
    kind: essay
    url: https://paulg.info/2024/09/26/architect/
recent_signal_12mo:
  - title: "Half a millisecond of quantum memory in the cloud | Notes by Paul Gauthier"
    date: "2026-12-04"
    url: https://paulg.info/2026/12/04/qec/
  - title: "Weight-space programming a neural quantum state | Notes by Paul Gauthier"
    date: "2026-11-04"
    url: https://paulg.info/2026/11/04/quantum-weight-space/
  - title: "Beampath | Notes by Paul Gauthier"
    date: "2026-10-02"
    url: https://paulg.info/2026/10/02/beampath/
---

# Paul Gauthier

Paul Gauthier is an entrepreneur, software engineer, and founder and CEO of Aider AI, where he created Aider, an Apache-2.0 licensed Python tool for AI pair programming in the terminal. A Computer Science graduate of Dalhousie University (BSc 1994) who earned a master's degree in Computer Science at the University of Washington, he co-founded Inktomi Corporation in 1996 while a Computer Science PhD student at UC Berkeley working with Professor Eric Brewer on DARPA-funded research into massively parallel and clustered systems. Gauthier served as Chief Technology Officer of Inktomi, which provided private-labeled search services to portals including Yahoo!, Microsoft, and AOL as well as network caching software before Yahoo! acquired the company for $235 million in 2003. He later co-founded and served as Chief Technology Officer of local search startup Ludic Labs (acquired by Groupon), served as Chief Technology Officer at Groupon, and was VP of Engineering at Geomagical Labs, where he developed smartphone computer vision technology for building and decorating 3D augmented reality versions of homes before IKEA acquired the company in summer 2021. In May 2025 Dalhousie University announced an honorary degree for him for its June 18, 2025 Convocation.

With Aider, Gauthier built a terminal-based pair programming workflow around local Git repositories in which changes are automatically committed with commit messages and checked against linters and test suites. To help large language models navigate multi-file codebases within limited context windows, he introduced a Tree-sitter repository map that extracts symbol definitions and sends a concise map of classes, functions, types, and call signatures. Through Aider's code-editing benchmarks, he showed in December 2023 that asking GPT-4 Turbo to edit files with unified diffs raised its score from 20% to 61% on an 89-task Python refactoring laziness suite, and in August 2024 that models produce better code when returning edits as plain markdown text rather than inside structured JSON responses. In September 2024 he introduced Aider's Architect and Editor mode, splitting code reasoning from file-editing formatting across two models, and in January 2025 reported that pairing DeepSeek R1 as Architect with Claude 3.5 Sonnet as Editor reached 64.0% on Aider's polyglot benchmark at 14 times lower cost than o1.

On his technical blog Notes by Paul Gauthier (paulg.info), his 2026 work includes building domain-specific tools for LLM workflows and running computational physics and quantum experiments. On October 2, 2026 he released Beampath, a Python domain-specific language for drawing optical setup diagrams designed both for sharing layouts with colleagues and for iterating on code with LLMs. On November 4, 2026 he published Weight-space programming a neural quantum state, documenting an experiment in which he steered Opus to inspect and repair three lattice-size assumptions in a 10x10 Vision Transformer neural quantum state so its weights transferred without retraining to lattices up to 18x18 before a short fine-tune and Lanczos step. On December 4, 2026 he published Half a millisecond of quantum memory in the cloud, reporting 350-round surface-code error-correction runs on IBM's 120-qubit ibm_phoenix cloud processor where a stored logical zero state reached a 538-microsecond logical lifetime, 1.8 times the best physical qubit echo coherence time on the chip.
