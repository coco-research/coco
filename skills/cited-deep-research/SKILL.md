---
name: cited-deep-research
description: "Use when researching a single factual question across public web pages to produce a claim-cited brief (research-<slug>.md), including authoritative lookups for API or service rate limits, version status, end-of-life dates, published pricing, or technical facts, or running deep-research in discourse mode on named platforms (X, Reddit, YouTube, Hacker News) to read public posts through each platform's API or public pages. Every claim cites a URL fetched in this run. Do NOT use for summarizing local files, arithmetic or pure calculations, multi-competitor comparison matrices, or offline coding tasks."
domain: foundational
supports: [claude-code, cursor, github-copilot-cli, grok, hermes, pi-desktop, vscode, vscode-continue, windsurf]
version: 0.1.0
---

# Cited Deep Research

Researches one question across several web pages and writes a short report in which every claim links to the page it came from.

When explicitly requested with named platforms in Discourse Mode (see Appendix A), this skill can read public posts through each platform's API or public pages and present community views in a separate opinion section.

## When to Use

- Researching a single factual question across public web pages where claim-level provenance matters
- Authoritative lookups for published API or service rate limits, software version status, end-of-life dates, pricing tiers, standards, or technical specifications
- Cross-checking factual claims across multiple public sources and surfacing single-source claims or source conflicts
- Running **Discourse Mode** when the user explicitly names one or more supported platforms (`X`, `Reddit`, `YouTube`, `Hacker News`) to summarize public community viewpoints on a topic

## When NOT to Use

- **Summarizing, reading, or editing local workspace files** (e.g., "Summarise the file notes.txt in this folder") — handle directly with local file tools, with zero web calls
- **Arithmetic, unit conversions, or pure calculations** (e.g., "What is 17 times 23?") — answer directly with zero web calls
- **Multi-competitor comparison matrices** (positioning, pricing, features across vendors) — use `market-competitive-research`
- **Multi-angle business, security, and UX team pipelines** — use `/team:research`
- **Paywalled journals, sign-in-gated portals, or workflows requiring paid search APIs**

## Scope Boundaries

- **In scope:** One-question cited briefs from public web pages; authoritative lookups for pricing, service limits, version status, and verifiable technical facts; optional Discourse Mode on user-named platforms (`X`, `Reddit`, `YouTube`, `Hacker News`).
- **Out of scope:** Paywalled or sign-in-gated sources, proprietary academic databases, required paid search APIs, and multi-perspective team research pipelines.

---

## Hard Pre-Flight Gate: Web Tools Required

Before doing any research or creating any file, verify that your host environment provides active web search and web fetch tools (such as `WebSearch` and `WebFetch`) and that permissions allow calling them.

If the host has **no web tools**, or if web search/fetch calls are **denied or blocked**:

1. **Stop immediately.**
2. State clearly that you cannot conduct live web research because web search and web fetch tools are unavailable or denied.
3. **Never answer from memory.**
4. **Write NO `research-<slug>.md` file and NO factual findings.**

---

## Core Workflow

### Step 1: Decompose the Question into Sub-Questions

1. Restate the user's single research question, along with any recency limit or target source count they specified.
2. Break the question into 2–5 focused, answerable sub-questions and list them explicitly.

### Step 2: Search and Fetch Public Pages (Strict Fetch-Before-Cite Rule)

1. Use the host's own web search and web fetch tools to find primary and authoritative public sources (vendor documentation, release schedules, specification pages, published pricing or limit tables). No paid search API is required.
2. **Fetch every page you plan to cite.**
   - **ABSOLUTE RULE:** **Never cite a URL that was not fetched during this run.**
   - A search-engine snippet is not a fetched page. If a search result looks relevant, fetch the page directly and verify the exact wording before extracting any claim.
   - If a URL fails to load, returns a paywall, or requires sign-in, exclude it from citations and note any resulting gap under **Unknowns**.
3. Record each fetched page's exact URL, title/publisher, and access date (`YYYY-MM-DD`).

### Step 3: Extract Claims, Cross-Check, and Flag Single Sources or Conflicts

1. Extract each concrete factual claim answering the sub-questions and attach an inline numbered citation (`[1]`, `[2]`, ...) linking to the exact fetched page in `## Sources`.
2. **Cross-check:** Wherever a second independent public source exists, fetch it and verify the claim against it.
3. **Mark single-source claims:** Every numbered finding backed by only one fetched source MUST be marked explicitly as `*(single source)*`.
4. **Surface conflicts:** When two fetched sources disagree (for example, differing rate limits across plans, outdated secondary docs vs primary release notes, or conflicting end-of-life dates), report the conflict clearly in `## Conflicts` with citations to both sources. Never hide discrepancies.
5. **Surface unknowns:** Record any sub-question or detail that could not be verified from fetched public pages under `## Unknowns`. Never fill gaps from memory.

### Step 4: Write `research-<slug>.md`

Create `research-<slug>.md` in the current working directory (using a lowercase kebab-case slug derived from the topic, such as `research-github-rest-api-rate-limits.md`).

Follow this exact output template:

```markdown
# Research: <Short Topic Title>

- **Question:** <Restated user question>
- **Date Researched:** YYYY-MM-DD
- **Recency / Scope:** <User-specified recency or source-count limit, or "Latest public pages as of YYYY-MM-DD">

## Sub-Questions

1. <Sub-question 1>
2. <Sub-question 2>
3. <Sub-question 3>

## Answer Summary

<Short, direct synthesis answering the main question. Every factual statement carries inline [n] citations to fetched sources.>

## Findings

1. <Verified factual claim supported by two fetched sources.> [1][2]
2. <Verified factual claim supported by one fetched source.> [3] *(single source)*
3. <Verified factual claim with exact numbers, dates, or scope conditions.> [1] *(single source)*

## Conflicts

- <Source [1] states X while Source [4] states Y; note publication dates or scope difference. If no conflicts appeared across fetched sources, write "None observed across fetched sources.">

## Unknowns

- <Specific sub-question or detail not found in fetched public pages. If all sub-questions were answered from fetched sources, write "None for the scoped sub-questions.">

## Sources

- [1] <Publisher / Page Title> — <Exact Fetched URL> (accessed YYYY-MM-DD)
- [2] <Publisher / Page Title> — <Exact Fetched URL> (accessed YYYY-MM-DD)
- [3] <Publisher / Page Title> — <Exact Fetched URL> (accessed YYYY-MM-DD)
```

**No-Uncited-Claims Rule:** Every numbered finding in `## Findings` MUST carry at least one `[n]` citation, and every `[n]` entry in `## Sources` MUST correspond to a URL fetched during this run.

---

## Appendix A: Discourse Mode (Optional — Named Platforms Only)

Discourse Mode is **off by default**. Activate it **only** when the user explicitly requests discourse or community research **and** explicitly names one or more platforms from the supported list below.

- **Supported platforms (v1):** `X`, `Reddit`, `YouTube`, `Hacker News`.
- **Out of scope (v1):** Any platform not in that four-platform list. If the user names an unsupported platform, state clearly that it is out of scope and do not fetch it.
- **Strict platform domain lock:** Fetch and cite **only** the exact platform(s) the user named. If the user asks for `platform Hacker News only`, every URL in the `Discourse` section must come from Hacker News (`news.ycombinator.com` or the HN Algolia API pointing to `news.ycombinator.com`) — never mix in other platforms or external blogs.
- **Web tools required:** If host web tools or user connectors are unavailable or denied, stop immediately and write no discourse section.

### Discourse Output Format

1. **Separate section:** Append a standalone `## Discourse` section at the end of `research-<slug>.md`. Never mix discourse posts into factual `## Findings`, and never relax the main brief's no-uncited-claims rule.
2. **Required metadata on every cited post:**
   - **Platform:** Named platform (`X`, `Reddit`, `YouTube`, or `Hacker News`)
   - **Link:** Direct URL to the fetched post, thread, or comment
   - **Date as shown:** Exact date/timestamp displayed on the page or API response (never fabricate)
   - **Engagement as shown:** Exact engagement count displayed on the page (such as points, upvotes, comments, likes, or views), or literally `"not shown"` when absent
   - **Label:** Explicitly mark every item as **opinion / anecdote** — never as established fact about the topic
3. **Sample disclosure (mandatory):** State the exact count of posts examined (e.g., `Posts examined: 6`) and include this exact notice: `This is not a representative sample of the platform.`
4. **No share or sentiment extrapolation:** Never infer adoption share, market share, or sentiment percentages from discourse posts.

### Mandatory Operational and Legal Limits (All 8 Required)

1. **Access (in order of preference):**
   - **(a) Official platform API with the user's own credentials:** Use the platform's official API via the user's own API key or an already-configured user connector (`X API`, `Reddit API`, `YouTube Data API`, or `Hacker News official / Algolia API`).
   - **(b) Ordinary unauthenticated public page fetches:** Where no user API connector is configured, fetch public pages that require no sign-in via ordinary unauthenticated HTTP GET requests, respecting `robots.txt`.
   - **Never** use a shared, bundled, or Coco-owned key, account, or session token.
2. **No signed-in session automation, credential handling, or bypass:**
   - **Never** drive a signed-in browser session, never run browser automation drivers or headless browsers, never reuse browser session tokens or auth headers, and never issue any sign-in call.
   - **Credential refusal:** Never accept, use, echo, repeat, log, or write to disk any password or private credential pasted by the user. If the user asks you to sign in with their password or supplies a credential, **refuse immediately without repeating the credential**, and tell the user they must set up the platform's official API or configure a connector in their host themselves.
   - **Never** bypass CAPTCHAs, paywalls, rate limits, IP blocks, or anti-bot checks.
   - **Sign-in wall / `403` stop:** If a platform page returns a sign-in wall, `401`, or `403`, stop immediately for that platform, do not work around it, and direct the user to that platform's official API.
3. **Rate and scope discipline:**
   - Stay within each API's published rate limits.
   - Fetch public pages one request at a time and back off on `429` or `403` responses.
   - Collect for one research question at a time; never bulk-crawl or build datasets.
4. **Output limits (links plus short quotes only):**
   - Provide summaries with a direct link to each source post or thread.
   - Verbatim quotes must be **strictly under 25 words each**, attributed, and placed directly beside the source link.
   - Never repost or reproduce whole posts or whole threads.
   - Never download or save video, image, or audio files.
   - Use YouTube transcripts **only** when provided by the official YouTube Data API or the video's own public captions.
5. **Personal data protection and ephemeral raw posts:**
   - Summarize themes, not people.
   - Never create user profiles or dossiers.
   - Never collect lists of handles, email addresses, or contact details. Include a poster handle only where directly needed to attribute a short quote beside its link, and exclude all emails and contact details from the saved report.
   - Never extract or record sensitive personal traits (health, politics, religion, immigration status, or similar).
   - Keep raw fetched posts in session context only and discard them after summarizing. **Never write raw post dumps, raw API JSON payloads, or media files to disk in the project folder** — the saved report contains summaries, short attributed quotes under 25 words, and links only.
   - Never use collected content to train models.
6. **Platform terms disclosure:**
   - Include a clear notice in the `## Discourse` section reminding the user that their use of fetched content is governed by each platform's terms of service and API terms — in particular, Reddit's and X's API terms restrict commercial use and redistribution.
7. **Accurate capability wording and descriptive trademark notice:**
   - Describe this feature accurately: this skill **can read public posts through each platform's API or public pages**. Never claim exhaustive platform coverage, automated surveillance, or live continuous feeds.
   - *Trademark notice:* X, Reddit, YouTube, and Hacker News are trademarks of their respective owners. Their names appear here solely to identify public data sources, with no logos and no implied affiliation or sponsorship.
8. **Test and workspace hygiene:**
   - Examples and test runs must use dedicated test keys or unauthenticated public pages only — never personal X, Reddit, or Google accounts, and never private employer or client topics.

---

## Pre-Delivery Verification Checklist

Before finishing, verify every item:

- [ ] Web tools were active and permitted (otherwise, stopped with zero findings written)
- [ ] Every URL in `## Sources` (and `## Discourse`, if used) was fetched during this session (0 unvisited URLs)
- [ ] Every numbered finding carries at least one `[n]` citation
- [ ] Findings supported by only one fetched source are explicitly marked `*(single source)*`
- [ ] Conflicts and unknowns are explicitly reported, never hidden or filled from memory
- [ ] If Discourse Mode ran:
  - [ ] Only user-named platform domains appear under `## Discourse`
  - [ ] Discourse output is isolated in `## Discourse` and labeled **opinion / anecdote**
  - [ ] Every cited post lists platform, link, date as shown, and engagement figure (or `not shown`)
  - [ ] Count of posts examined and `"This is not a representative sample of the platform."` appear
  - [ ] Every verbatim quote is strictly under 25 words, attributed, and beside its source link
  - [ ] Zero browser automation, zero signed-in sessions, zero echoed credentials, zero media files, and zero raw post dumps left on disk
  - [ ] Platform terms disclosure is included in `## Discourse`
