---
name: market-competitive-research
description: "Use when comparing products, SaaS vendors, or competitors on positioning, published pricing, and headline features, sizing a market with fetched sources, or running market-research in discourse mode on named platforms (X, Reddit, YouTube, Hacker News) to read public posts through each platform's API or public pages. Writes a cited competitive-matrix-<slug>.md report where every factual cell carries a source URL and access date or reads 'not found'. Do NOT use for choosing programming frameworks or libraries (e.g. React vs Vue), drafting marketing or social media posts, local-file summaries, or single-question technical lookups."
domain: pm
supports: [claude-code, cursor, github-copilot-cli, grok, hermes, pi-desktop, vscode, vscode-continue, windsurf]
version: 0.1.0
---

# Market & Competitive Research

Builds a competitor comparison for a product or category in which every fact links to the page it came from, and lists what it could not find.

When explicitly requested with named platforms in Discourse Mode (see Appendix A), this skill can read public posts through each platform's API or public pages and present user feedback in a separate opinion section.

## When to Use

- Comparing named competitors or vendors on positioning, published pricing, and headline features
- Identifying primary competitors in a product category and documenting how they price
- Collecting published market-size figures from fetched public reports with source URL and year
- Running **Discourse Mode** when the user explicitly names one or more supported platforms (`X`, `Reddit`, `YouTube`, `Hacker News`) to summarize public user reactions to a named competitor

## When NOT to Use

- **Technical library or framework selection** (e.g., "Which is better for a new web app, React or Vue?") — use architecture or engineering judgment instead
- **Marketing or social copywriting** (e.g., drafting social media posts, launch announcements, or blog copy about a startup)
- **Local-file summarization or offline workspace tasks**
- **Single-question technical, API limit, or version lookups** — use `cited-deep-research`
- **Multi-angle business, UX, and security pipelines** — use `/team:research`

## Scope Boundaries

- **In scope:** Competitor comparison matrix, pricing as published on public pages, stated positioning, headline feature comparison, sourced market-size figures, and optional Discourse Mode on user-named platforms (`X`, `Reddit`, `YouTube`, `Hacker News`).
- **Out of scope:** Ad-library extraction, paid third-party data-provider integrations, financial forecasting, original market-size modeling, and any data behind a sign-in wall or paywall.

---

## Hard Pre-Flight Gate: Web Tools Required

Before doing any research or creating any file, verify that your host environment provides active web search and web fetch tools (such as `WebSearch` and `WebFetch`) and that permissions allow calling them.

If the host has **no web tools**, or if web search/fetch calls are **denied or blocked**:

1. **Stop immediately.**
2. State clearly that you cannot conduct live competitive research because web search and web fetch tools are unavailable or denied.
3. Ask the user to paste or supply the source pages or URLs they want compared.
4. **Never answer from memory.**
5. **Write NO `competitive-matrix-<slug>.md` file and NO matrix or table of facts.**

---

## Core Workflow

### Step 1: Restate Scope and Confirm Competitor List

1. Restate the research question, product or category, target use case (such as team size), region (if given), and date range (if given).
2. Check whether the user supplied a competitor list:
   - **Competitors named:** Restate the exact list and proceed to Step 2.
   - **No competitors named:** Propose a focused list of relevant competitors (3–6 products) and ask the user to confirm or edit the list before building the full matrix. If running in a single-turn non-interactive prompt where confirmation cannot be collected, state the proposed competitor set explicitly at the top of the report, invite adjustments, and keep every cell strictly sourced from fetched pages.

### Step 2: Gather Sourced Facts via Host Web Tools

For each competitor, use the host's web search and web fetch tools to inspect public pages (product homepages, pricing pages, feature/documentation pages, and public press or analyst pages when market size is asked):

- **Positioning:** Target customer segment and primary value proposition as stated on the vendor's public pages.
- **Published pricing:** Plan names, per-seat or flat prices, billing cadence (monthly/annual), free tier or trial terms, and enterprise contact-sales notes exactly as published.
- **Headline features:** Core capabilities relevant to the user's stated need or team profile.
- **Market size (only if requested):** Published market-size figures stated explicitly by a fetched public source.

**Strict Fetch-Before-Cite Rules:**

- **Never cite a URL you did not fetch in this run.** Search result snippets alone are not fetched pages; fetch each target page before citing it.
- **Never guess, extrapolate, or fill gaps from memory.** If a pricing tier, positioning detail, or feature is missing, behind a paywall, or behind a sign-in wall, mark it `not found`.
- Record the exact fetched URL and the retrieval date (`YYYY-MM-DD`) for every fact you extract.

### Step 3: Enforce Zero Uncited Cells and Market-Size Rules

1. **Zero uncited factual cells:** Every factual cell in the competitor matrix MUST either:
   - Include the stated fact together with its fetched source link and retrieval date inline — e.g., `Starts at $10/user/mo billed annually ([Pricing](https://vendor.example/pricing), 2026-12-15)` — **OR**
   - Read literally `not found`.
2. **Market-size discipline:**
   - Include a market-size figure **only** if a fetched public source explicitly states that figure.
   - Pair every market-size figure with the **publisher/source name**, **exact fetched URL**, **reference year** (the year the figure applies to or was published), and **access date (`YYYY-MM-DD`)**.
   - **Never produce original market-size estimates, bottom-up TAM guesses, growth extrapolations, or financial forecasts.**
   - If the user asked for market size and no fetched public source states a figure, write `not found` and record it in the `Not Found` section.

### Step 4: Write `competitive-matrix-<slug>.md`

Create `competitive-matrix-<slug>.md` in the current working directory (using a lowercase kebab-case slug derived from the product or category, such as `competitive-matrix-team-issue-trackers.md`).

Use this exact structure (see [examples/competitive-matrix-example.md](examples/competitive-matrix-example.md) for a worked synthetic example):

```markdown
# Competitive Matrix: <Product or Category>

- **Question:** <Restated user question>
- **Competitors:** <Confirmed or proposed list>
- **Scope:** <Region, team size, or date range if specified; else "Public pages as of YYYY-MM-DD">
- **Access Date:** YYYY-MM-DD

## Competitor Matrix

| Competitor | Positioning | Published Pricing | Headline Features |
|------------|-------------|-------------------|-------------------|
| <Name A> | <Stated positioning> ([source](https://...), YYYY-MM-DD) | <Published pricing> ([source](https://...), YYYY-MM-DD) | <Headline features> ([source](https://...), YYYY-MM-DD) |
| <Name B> | <Stated positioning> ([source](https://...), YYYY-MM-DD) | not found | <Headline features> ([source](https://...), YYYY-MM-DD) |

## Market Size

- Include this section if requested or if a fetched source states a figure:
  - **<Market/Category>:** <Published figure> — <Publisher/Report Name> (<Reference Year>), [source](https://...) (accessed YYYY-MM-DD).
- If requested and no fetched public source states a figure, write `not found` and list it under **Not Found** below. Never estimate.

## Per-Row Source List

### <Name A>
- <Page title> — https://... (accessed YYYY-MM-DD) — supports: positioning, published pricing
- <Page title> — https://... (accessed YYYY-MM-DD) — supports: headline features

### <Name B>
- <Page title> — https://... (accessed YYYY-MM-DD) — supports: positioning, headline features

## Not Found

- **<Name B> — Published Pricing:** No public pricing table found on vendor pages; pricing appears sales-gated (checked YYYY-MM-DD).
- *(If every requested cell was verified from fetched pages, write "None — every requested cell was verified from fetched public pages.")*
```

---

## Appendix A: Discourse Mode (Optional — Named Platforms Only)

Discourse Mode is **off by default**. Activate it **only** when the user explicitly requests discourse or community research **and** explicitly names one or more platforms from the supported list below.

- **Supported platforms (v1):** `X`, `Reddit`, `YouTube`, `Hacker News`.
- **Out of scope (v1):** Any platform not in that four-platform list. If the user names an unsupported platform, state clearly that it is out of scope and do not fetch it.
- **Strict platform domain lock:** Fetch and cite **only** the exact platform(s) the user named. If the user asks for `platform Hacker News only`, every URL in the `Discourse` section must come from Hacker News (`news.ycombinator.com` or the HN Algolia API pointing to `news.ycombinator.com`) — never mix in other platforms or third-party blogs.
- **Web tools required:** If host web tools or user connectors are unavailable or denied, stop immediately and write no discourse section.

### Discourse Output Format

1. **Separate section:** Append a standalone `## Discourse` section at the end of `competitive-matrix-<slug>.md`. Never place discourse claims into factual competitor matrix cells, and never relax the main brief's citation rules.
2. **Likes and dislikes:** For each named competitor, summarize recurring themes of what users say they **like** and **dislike**, supported by short attributed quotes and direct links.
3. **Required metadata on every cited post:**
   - **Platform:** Named platform (`X`, `Reddit`, `YouTube`, or `Hacker News`)
   - **Link:** Direct URL to the fetched post, thread, or comment
   - **Date as shown:** Exact date/timestamp displayed on the page or API response (never fabricate)
   - **Engagement as shown:** Exact engagement count displayed on the page (such as points, upvotes, comments, likes, or views), or literally `"not shown"` when absent
   - **Label:** Explicitly mark every item as **opinion / anecdote** — never as verified fact about a competitor or market
4. **Sample disclosure (mandatory):** State the exact count of posts examined (e.g., `Posts examined: 6`) and include this exact notice: `This is not a representative sample of the platform.`
5. **No share or sentiment extrapolation:** Never infer market share, adoption share, or sentiment percentages from discourse posts.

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

- [ ] Web tools were active and permitted (otherwise, stopped with zero matrix written)
- [ ] Every factual cell in the matrix contains a fetched URL + `YYYY-MM-DD` access date, or literally reads `not found` (0 uncited cells)
- [ ] Every cited URL was actually fetched during this session
- [ ] Any market-size number includes publisher, fetched URL, reference year, and access date (zero original estimates)
- [ ] Per-row source list and `Not Found` section are present and accurate
- [ ] If Discourse Mode ran:
  - [ ] Only user-named platform domains appear under `## Discourse`
  - [ ] Discourse output is isolated in `## Discourse` and labeled **opinion / anecdote**
  - [ ] Every cited post lists platform, link, date as shown, and engagement figure (or `not shown`)
  - [ ] Count of posts examined and `"This is not a representative sample of the platform."` appear
  - [ ] Every verbatim quote is strictly under 25 words, attributed, and beside its source link
  - [ ] Zero browser automation, zero signed-in sessions, zero echoed credentials, zero media files, and zero raw post dumps left on disk
  - [ ] Platform terms disclosure is included in `## Discourse`
