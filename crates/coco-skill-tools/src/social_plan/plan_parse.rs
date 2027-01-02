//! Social plan Markdown parser (`plan.md`) preserving preamble, titles, `No claim`, and gaps.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::gap_scan::{extract_needs_source_gaps, unfenced_regions};
use super::parse::{escape_display_text, is_fact_id, strip_wrappers, FenceState};

const FULLWIDTH_COLON: char = '\u{FF1A}';

/// Maximum allowed length in bytes for a normalized `Platform:` metadata value.
pub const MAX_PLATFORM_LEN: usize = 128;

/// Non-empty text block appearing before the first post header in a plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreambleBlock {
    pub line: usize,
    pub text: String,
}

/// Parsed social post or thread-part entry from a plan Markdown file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PostEntry {
    pub index: usize,
    pub line: usize,
    pub title: String,
    pub platform: Option<String>,
    pub body: String,
    pub raw_body_len: usize,
    pub cited_fact_ids: Vec<String>,
    pub has_sources_line: bool,
    pub no_claim: bool,
    pub needs_source_gaps: Vec<String>,
}

/// Parsed social content plan preserving preamble text and post entries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SocialPlan {
    pub preamble: Option<PreambleBlock>,
    pub posts: Vec<PostEntry>,
}

struct ThreadCtx {
    level: usize,
    line: usize,
    title: String,
    platform: Option<String>,
    saw_part: bool,
    title_emitted: bool,
}

struct ActivePost {
    entry: PostEntry,
    part_title: String,
    cited_set: BTreeSet<String>,
    seen_meta: BTreeSet<String>,
    body_lines: Vec<String>,
    in_metadata: bool,
    is_thread: bool,
}

impl ActivePost {
    fn new(
        line: usize,
        title: String,
        part_title: String,
        platform: Option<String>,
        is_thread: bool,
    ) -> Self {
        Self {
            entry: PostEntry {
                line,
                title,
                platform,
                ..PostEntry::default()
            },
            part_title,
            cited_set: BTreeSet::new(),
            seen_meta: BTreeSet::new(),
            body_lines: Vec::new(),
            in_metadata: true,
            is_thread,
        }
    }

    fn push_citation(&mut self, fact_id: &str) {
        if self.cited_set.insert(fact_id.to_owned()) {
            self.entry.cited_fact_ids.push(fact_id.to_owned());
        }
    }
}

/// Parse a social plan while preserving preamble, titles, nested headings, `No claim`, and gaps.
pub fn parse_social_plan(contents: &str) -> Result<SocialPlan, String> {
    let normalized = normalize_input(contents)?;
    let mut preamble: Option<(usize, Vec<String>)> = None;
    let mut saw_post = false;
    let mut posts = Vec::new();
    let mut fence = FenceState::default();
    let mut fence_open_line: Option<usize> = None;
    let mut thread_ctx: Option<ThreadCtx> = None;
    let mut active: Option<ActivePost> = None;

    for (idx, raw_line) in normalized.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        let was_fence_open = fence.is_open();
        let is_fence_edge = fence.step(raw_line);
        if is_fence_edge {
            fence_open_line = fence.is_open().then_some(line_no);
        }

        if !was_fence_open && !is_fence_edge && !is_indented_code(raw_line) {
            if let Some((level, title)) = parse_heading(raw_line.trim_start_matches(' ').trim_end())
            {
                let lower = title.to_ascii_lowercase();
                let in_thread = thread_ctx.as_ref().is_some_and(|ctx| level > ctx.level);
                let is_part = level >= 2
                    && (starts_kw(&lower, "thread part")
                        || (in_thread && starts_kw(&lower, "part")));
                let is_thread = level >= 2 && !is_part && starts_kw(&lower, "thread");
                let is_post = level >= 2 && !is_part && !is_thread && starts_kw(&lower, "post");

                if is_part || is_thread || is_post {
                    saw_post = true;
                    flush_post(&mut active, &mut posts, thread_ctx.as_mut())?;
                    if !in_thread || is_thread {
                        close_thread(&mut thread_ctx)?;
                    }
                    if is_thread {
                        thread_ctx = Some(ThreadCtx {
                            level,
                            line: line_no,
                            title: title.to_owned(),
                            platform: None,
                            saw_part: false,
                            title_emitted: false,
                        });
                        active = Some(ActivePost::new(
                            line_no,
                            title.to_owned(),
                            title.to_owned(),
                            None,
                            true,
                        ));
                    } else if is_part {
                        let (full_title, inherited, thread_gaps, thread_title) =
                            if let Some(ctx) = thread_ctx.as_mut() {
                                let emit_title = !ctx.saw_part && !ctx.title_emitted;
                                ctx.saw_part = true;
                                let (full_title, extra_gaps, emitted_title) = if emit_title {
                                    ctx.title_emitted = true;
                                    (
                                        format!("{} | {title}", ctx.title),
                                        extract_needs_source_gaps(&ctx.title),
                                        Some(ctx.title.clone()),
                                    )
                                } else {
                                    (title.to_owned(), Vec::new(), None)
                                };
                                (full_title, ctx.platform.clone(), extra_gaps, emitted_title)
                            } else {
                                (title.to_owned(), None, Vec::new(), None)
                            };
                        let mut post = ActivePost::new(
                            line_no,
                            full_title,
                            title.to_owned(),
                            inherited,
                            false,
                        );
                        post.entry.needs_source_gaps.extend(thread_gaps);
                        if let Some(ref emitted) = thread_title {
                            extract_inline_citations(emitted, &mut post);
                        }
                        active = Some(post);
                    } else {
                        active = Some(ActivePost::new(
                            line_no,
                            title.to_owned(),
                            title.to_owned(),
                            None,
                            false,
                        ));
                    }
                    continue;
                }

                if saw_post {
                    if level <= 2 {
                        close_thread(&mut thread_ctx)?;
                        return Err(format!(
                            "unrecognized section heading on line {line_no}: \"{}\"",
                            escape_display_text(title)
                        ));
                    }
                    if !in_thread {
                        close_thread(&mut thread_ctx)?;
                    }
                    if let Some(post) = active.as_mut() {
                        post.in_metadata = false;
                        post.body_lines.push(raw_line.to_owned());
                        continue;
                    }
                }
            }
        }

        if !saw_post {
            if !fence.is_open() && !is_fence_edge && !is_indented_code(raw_line) {
                if let Some((key, _)) = parse_metadata_key_val(trimmed) {
                    let canonical = match key.as_str() {
                        "platform" => Some("platform"),
                        "sources" | "source" | "facts" => Some("sources"),
                        "no_claim" => Some("no_claim"),
                        _ => None,
                    };
                    if let Some(canon) = canonical {
                        let wrapped_gap = canon == "sources"
                            && key == "source"
                            && preamble
                                .as_ref()
                                .is_some_and(|(_, lines)| body_ends_with_unclosed_needs(lines));
                        if !wrapped_gap {
                            return Err(format!(
                                "metadata '{canon}' before the first post heading on line {line_no}, expected '## Post 1'"
                            ));
                        }
                    }
                }
            }
            if let Some((_, lines)) = preamble.as_mut() {
                lines.push(raw_line.to_owned());
            } else if !trimmed.is_empty() {
                preamble = Some((line_no, vec![raw_line.to_owned()]));
            }
            continue;
        }

        if let Some(post) = active.as_mut() {
            if is_fence_edge || (!trimmed.is_empty() && is_indented_code(raw_line)) {
                post.in_metadata = false;
                post.body_lines.push(raw_line.to_owned());
                continue;
            }
            if !fence.is_open() {
                if post.in_metadata {
                    if trimmed.is_empty()
                        || apply_post_metadata(post, trimmed, line_no, &mut thread_ctx)?
                    {
                        continue;
                    }
                    post.in_metadata = false;
                } else if let Some((key, _)) = parse_metadata_key_val(trimmed) {
                    let canonical = match key.as_str() {
                        "platform" => Some("platform"),
                        "sources" | "source" | "facts" => Some("sources"),
                        "no_claim" => Some("no_claim"),
                        _ => None,
                    };
                    if let Some(canon) = canonical {
                        let wrapped_gap = canon == "sources"
                            && key == "source"
                            && body_ends_with_unclosed_needs(&post.body_lines);
                        if !wrapped_gap {
                            return Err(format!(
                                "metadata '{canon}' after body text on line {line_no}"
                            ));
                        }
                    }
                }
            }
            post.body_lines.push(raw_line.to_owned());
        }
    }

    if let Some(open_line) = fence_open_line {
        return Err(format!("unclosed code fence starting on line {open_line}"));
    }
    flush_post(&mut active, &mut posts, thread_ctx.as_mut())?;
    close_thread(&mut thread_ctx)?;
    if posts.is_empty() {
        return Err("no post or thread-part entries found (expected '## Post 1')".to_owned());
    }

    let preamble = preamble.map(|(line, mut lines)| {
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        PreambleBlock {
            line,
            text: lines.join("\n"),
        }
    });
    Ok(SocialPlan { preamble, posts })
}

fn normalize_input(contents: &str) -> Result<String, String> {
    let without_bom = contents.strip_prefix('\u{FEFF}').unwrap_or(contents);
    let mut out = String::with_capacity(without_bom.len());
    let mut chars = without_bom.chars().peekable();
    let mut line_no = 1usize;

    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
                out.push('\n');
                line_no += 1;
            } else {
                return Err(format!(
                    "unsupported lone carriage return (CR) line ending on line {line_no}"
                ));
            }
        } else {
            if ch == '\n' {
                line_no += 1;
            }
            out.push(ch);
        }
    }
    Ok(out)
}

fn body_ends_with_unclosed_needs(body_lines: &[String]) -> bool {
    let mut fence = FenceState::default();
    for line in body_lines.iter().rev() {
        if fence.step(line) {
            return false;
        }
        let stripped =
            line.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '*' | '_' | '`' | '~'));
        if stripped.is_empty() {
            continue;
        }
        let Some((_, tail)) = line.rsplit_once('[') else {
            return false;
        };
        let trimmed =
            tail.trim_matches(|ch: char| matches!(ch, ' ' | '\t' | '*' | '_' | '`' | '~'));
        return trimmed.eq_ignore_ascii_case("needs");
    }
    false
}

fn close_thread(slot: &mut Option<ThreadCtx>) -> Result<(), String> {
    let Some(ctx) = slot.take() else {
        return Ok(());
    };
    if !ctx.saw_part {
        return Err(format!(
            "thread heading \"{}\" on line {} has no thread parts",
            escape_display_text(&ctx.title),
            ctx.line
        ));
    }
    Ok(())
}

fn parse_metadata_key_val(trimmed: &str) -> Option<(String, &str)> {
    let stripped = ["- ", "* ", "+ "]
        .into_iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
        .map_or(trimmed, str::trim_start);
    let (raw_key, raw_val) = stripped.split_once([':', FULLWIDTH_COLON])?;
    let key = raw_key
        .trim()
        .trim_matches(|ch: char| matches!(ch, '*' | '_' | '`'))
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    (!key.is_empty()).then_some((key, raw_val))
}

fn apply_post_metadata(
    post: &mut ActivePost,
    trimmed: &str,
    line_no: usize,
    thread_ctx: &mut Option<ThreadCtx>,
) -> Result<bool, String> {
    let Some((key, raw_val)) = parse_metadata_key_val(trimmed) else {
        return Ok(false);
    };
    let canonical = match key.as_str() {
        "platform" => "platform",
        "sources" | "source" | "facts" => "sources",
        "no_claim" => "no_claim",
        _ => return Ok(false),
    };
    if !post.seen_meta.insert(canonical.to_owned()) {
        return Err(format!("duplicate {canonical} metadata on line {line_no}"));
    }

    match canonical {
        "platform" => {
            let norm = strip_wrappers(raw_val, false).to_ascii_lowercase();
            if norm.len() > MAX_PLATFORM_LEN {
                return Err(format!(
                    "platform value on line {line_no} exceeds max length ({MAX_PLATFORM_LEN} bytes)"
                ));
            }
            let platform = (!norm.is_empty()).then_some(norm);
            if let Some(ctx) = thread_ctx.as_mut().filter(|_| post.is_thread) {
                ctx.platform = platform.clone();
            }
            post.entry.platform = platform;
        }
        "sources" => {
            post.entry.has_sources_line = true;
            for token in split_tokens(raw_val) {
                let id =
                    token.trim_matches(|ch: char| matches!(ch, '*' | '_' | '`' | '~' | '[' | ']'));
                if id.is_empty()
                    || matches!(id.to_ascii_lowercase().as_str(), "none" | "n/a" | "na")
                {
                    continue;
                }
                if !is_fact_id(id) {
                    return Err(format!("invalid fact ID in Sources on line {line_no}"));
                }
                post.push_citation(id);
            }
        }
        "no_claim" => {
            let value = strip_wrappers(raw_val, false).trim().to_ascii_lowercase();
            match value.as_str() {
                "yes" => post.entry.no_claim = true,
                "no" => post.entry.no_claim = false,
                _ => {
                    return Err(format!(
                        "invalid No claim value on line {line_no} (expected 'yes' or 'no')"
                    ));
                }
            }
        }
        _ => {}
    }
    Ok(true)
}

fn flush_post(
    slot: &mut Option<ActivePost>,
    posts: &mut Vec<PostEntry>,
    thread_ctx: Option<&mut ThreadCtx>,
) -> Result<(), String> {
    let Some(mut post) = slot.take() else {
        return Ok(());
    };
    let start = post
        .body_lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(post.body_lines.len());
    let mut end = post.body_lines.len();
    while end > start {
        let line = &post.body_lines[end - 1];
        let trimmed = line.trim();
        let is_rule = !is_indented_code(line)
            && trimmed.len() >= 3
            && matches!(trimmed.as_bytes()[0], b'-' | b'*' | b'_')
            && trimmed.bytes().all(|byte| byte == trimmed.as_bytes()[0]);
        if !trimmed.is_empty() && !is_rule {
            break;
        }
        end -= 1;
    }

    let body = post.body_lines[start..end].join("\n");
    if post.is_thread && body.is_empty() {
        if post.entry.has_sources_line || post.seen_meta.contains("no_claim") {
            return Err(format!(
                "thread heading on line {} cannot declare Sources or No claim without body text",
                post.entry.line
            ));
        }
        return Ok(());
    }
    if post.is_thread {
        if let Some(ctx) = thread_ctx {
            ctx.title_emitted = true;
        }
    }

    let part_title = std::mem::take(&mut post.part_title);
    post.entry
        .needs_source_gaps
        .extend(extract_needs_source_gaps(&part_title));
    extract_inline_citations(&part_title, &mut post);
    post.entry
        .needs_source_gaps
        .extend(extract_needs_source_gaps(&body));
    for region in unfenced_regions(&body) {
        extract_inline_citations(&region, &mut post);
    }

    post.entry.index = posts.len() + 1;
    post.entry.raw_body_len = body.chars().count();
    post.entry.body = body;
    posts.push(post.entry);
    Ok(())
}

fn extract_inline_citations(body: &str, post: &mut ActivePost) {
    let mut rest = body;
    while let Some((_, after_open)) = rest.split_once('[') {
        let Some(delim_pos) = after_open.find(['[', ']']) else {
            break;
        };
        if after_open.as_bytes()[delim_pos] == b'[' {
            rest = &after_open[delim_pos..];
            continue;
        }
        let inner = &after_open[..delim_pos];
        let mut tokens = split_tokens(inner).peekable();
        if tokens.peek().is_some() && tokens.all(is_fact_id) {
            for tok in split_tokens(inner) {
                post.push_citation(tok);
            }
        }
        rest = &after_open[delim_pos + 1..];
    }
}

fn is_indented_code(raw_line: &str) -> bool {
    raw_line.starts_with("    ") || raw_line.trim_start_matches(' ').starts_with('\t')
}

fn split_tokens(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|ch: char| matches!(ch, ',' | ';') || ch.is_ascii_whitespace())
        .filter(|token| !token.is_empty())
}

fn starts_kw(lower: &str, keyword: &str) -> bool {
    lower.strip_prefix(keyword).is_some_and(|rest| {
        rest.chars()
            .next()
            .is_none_or(|ch| ch.is_ascii_whitespace() || matches!(ch, ':' | '#'))
            || rest.strip_prefix('-').is_some_and(|tail| {
                tail.starts_with(|ch: char| ch.is_ascii_whitespace() || ch.is_ascii_digit())
            })
    })
}

fn parse_heading(trimmed: &str) -> Option<(usize, &str)> {
    let level = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = trimmed[level..]
        .strip_prefix(' ')
        .or_else(|| trimmed[level..].strip_prefix('\t'))?
        .trim();
    let without_hashes = after.trim_end_matches('#');
    let title = if without_hashes.is_empty() || without_hashes.ends_with([' ', '\t']) {
        without_hashes.trim_end()
    } else {
        after
    };
    (!title.is_empty()).then_some((level, title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_preamble_threads_titles_no_claim_and_needs_source_length() {
        let plan = parse_social_plan(
            "\
# Launch Plan 2026

Summary claims 99% savings before Post 1.

## Post 1: Learning C# ###
Platform: x
Sources: **F1**, **F2**

Lightweight update. [F1]

## Thread: Launch
Platform: bluesky

### Thread Part 1/2
Sources: _F2_, `F6`, ~~F3~~, **F4, F5**

1/2 Cuts 30%. [F2]

## Post 2: Event
Platform: bluesky
No claim: YeS

Doors open.

## Post 3: Gap
Platform: linkedin
Sources: **[F1]**, **[F7]**

[NEEDS SOURCE: customer count] Launch. [F1]
",
        )
        .expect("plan parses");
        let preamble = plan.preamble.expect("preamble captured");
        assert_eq!(preamble.line, 1);
        assert!(preamble.text.contains("99% savings"));
        assert_eq!(plan.posts.len(), 4);
        assert_eq!(plan.posts[0].title, "Post 1: Learning C#");
        assert!(plan.posts[0].has_sources_line && !plan.posts[0].no_claim);
        assert_eq!(plan.posts[0].cited_fact_ids, vec!["F1", "F2"]);
        assert_eq!(plan.posts[1].title, "Thread: Launch | Thread Part 1/2");
        assert_eq!(plan.posts[1].platform.as_deref(), Some("bluesky"));
        assert_eq!(
            plan.posts[1].cited_fact_ids,
            vec!["F2", "F6", "F3", "F4", "F5"]
        );
        assert!(plan.posts[2].no_claim && !plan.posts[2].has_sources_line);
        let gap_post = &plan.posts[3];
        assert_eq!(gap_post.cited_fact_ids, vec!["F1", "F7"]);
        assert_eq!(gap_post.needs_source_gaps, vec!["customer count"]);
        let expected_body = "[NEEDS SOURCE: customer count] Launch. [F1]";
        assert_eq!(gap_post.raw_body_len, expected_body.chars().count());
    }

    #[test]
    fn keeps_nested_headings_and_rejects_unrecognized_top_level_sections() {
        let nested = parse_social_plan(
            "\
## Post 1: Benchmark
Platform: x
Sources: F1

Intro line.

### Results
Cold builds take 14 seconds. [F1]
",
        )
        .expect("nested heading stays in body");
        assert_eq!(nested.posts.len(), 1);
        assert!(nested.posts[0].body.contains("### Results"));
        assert!(nested.posts[0]
            .body
            .contains("Cold builds take 14 seconds."));

        let err = parse_social_plan(
            "\
## Post 1: First
Platform: x
Sources: F1

Hello. [F1]

## Notes
Unchecked claim 999%.
",
        )
        .unwrap_err();
        assert!(err.contains("unrecognized section heading"), "{err}");
        assert!(err.contains("Notes"), "{err}");
        assert!(parse_social_plan("no posts here").is_err());
    }

    #[test]
    fn matched_fences_prevent_fake_headings_and_closing_hashes_preserve_csharp() {
        let plan = parse_social_plan(
            "\
## Post 1: Example
Platform: x
Sources: F1

````markdown
## Post 99: Fake
```
    ````
Still inside fence.
````
After fence. [F1]
",
        )
        .expect("fence handled");
        assert_eq!(plan.posts.len(), 1);
        assert!(plan.posts[0].body.contains("## Post 99: Fake"));
        assert!(plan.posts[0].body.contains("After fence."));
        assert_eq!(
            parse_heading("## Post 1: Learning C#"),
            Some((2, "Post 1: Learning C#"))
        );
        assert_eq!(parse_heading("## Post 1: C# ###"), Some((2, "Post 1: C#")));
        assert_eq!(
            parse_heading("## Post 1: Title\t##"),
            Some((2, "Post 1: Title"))
        );
        assert_eq!(parse_heading("## ###"), None);
    }

    #[test]
    fn extracts_nested_and_after_unclosed_bracket_needs_source_gaps() {
        let plan = parse_social_plan(
            "## Post 1: Links\nPlatform: x\n\n[See [NEEDS SOURCE: customer count]](https://example.com) and [unclosed [NEEDS SOURCE: price] plus [unclosed [F1].\n",
        )
        .expect("nested gap parses");
        assert_eq!(
            plan.posts[0].needs_source_gaps,
            vec!["customer count", "price"]
        );
        assert_eq!(plan.posts[0].cited_fact_ids, vec!["F1"]);
        assert_eq!(
            plan.posts[0].raw_body_len,
            "[See [NEEDS SOURCE: customer count]](https://example.com) and [unclosed [NEEDS SOURCE: price] plus [unclosed [F1]."
                .chars()
                .count()
        );
    }

    #[test]
    fn indented_code_lines_bypass_metadata_and_sources_validates_fact_ids() {
        let indented_top =
            "## Post 1: Code\nPlatform: x\n\n \tNo claim: yes\n\n    Source: F2\n    ---\n";
        let plan = parse_social_plan(indented_top).expect("indented code lines stay body text");
        assert!(!plan.posts[0].no_claim);
        assert!(plan.posts[0].cited_fact_ids.is_empty());
        assert!(plan.posts[0].body.contains(" \tNo claim: yes"));
        assert!(plan.posts[0].body.contains("    Source: F2"));
        assert!(plan.posts[0].body.contains("    ---"));

        let bad_sources =
            "## Post 1: Gap In Meta\nPlatform: x\nSources: [NEEDS SOURCE: audit]\n\nHello.\n";
        assert!(parse_social_plan(bad_sources)
            .unwrap_err()
            .contains("invalid fact ID in Sources on line 3"));

        let title_cites_and_hyphen_headings = "## Post 1: Cuts 30% [F1]\nPlatform: x\n\n### Thread-safe queues\n### Post-launch results\nDetails.\n\n## Thread: Launch [F2]\nPlatform: x\n\n### Part 1: Intro [F3]\nBody.\n";
        let parsed = parse_social_plan(title_cites_and_hyphen_headings)
            .expect("hyphenated headings stay nested and title citations extract");
        assert_eq!(parsed.posts.len(), 2);
        assert_eq!(parsed.posts[0].cited_fact_ids, vec!["F1"]);
        assert!(parsed.posts[0].body.contains("### Thread-safe queues"));
        assert!(parsed.posts[0].body.contains("### Post-launch results"));
        assert_eq!(parsed.posts[1].cited_fact_ids, vec!["F2", "F3"]);
    }

    #[test]
    fn r1_strict_no_claim_orphan_thread_thread_title_fullwidth_and_empty_post() {
        let bad_no_claim = "## Post 1: A\nPlatform: x\nNo claim: yes, cuts costs by 50%\n\nHi.\n";
        assert!(parse_social_plan(bad_no_claim)
            .unwrap_err()
            .contains("line 3"));
        assert!(
            parse_social_plan("## Post 1: A\nPlatform: x\nNo claim: maybe\n\nHi.\n")
                .unwrap_err()
                .contains("line 3")
        );

        let orphan = "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\n## Thread: cuts 50%\nPlatform: x\n";
        assert!(parse_social_plan(orphan).unwrap_err().contains("line 7"));

        let threaded =
            "## Thread: cuts costs by 50% [NEEDS SOURCE: audit]\nPlatform: x\n\n### Part 1\nSources: F1\n\nHi [F1]\n\n### Part 2\nSources: F1\n\nYo [F1]\n";
        let plan = parse_social_plan(threaded).expect("thread with parts parses");
        assert_eq!(plan.posts.len(), 2);
        assert!(plan.posts[0].title.contains("cuts costs by 50%"));
        assert_eq!(plan.posts[0].needs_source_gaps, vec!["audit"]);
        assert_eq!(plan.posts[1].title, "Part 2");
        assert!(plan.posts[1].needs_source_gaps.is_empty());

        let nested_orphan =
            "## Thread: Outer\nPlatform: x\n\n### Thread: Inner\n\n#### Part 1\nSources: F1\n\nHi [F1]\n";
        assert!(parse_social_plan(nested_orphan)
            .unwrap_err()
            .contains("line 1"));

        let big_title = "t".repeat(1_024);
        let mut many_parts = format!("## Thread: {big_title}\nPlatform: x\n\n");
        for num in 1..=200 {
            many_parts.push_str(&format!("### Part {num}\nSources: F1\n\nHi [F1]\n\n"));
        }
        let many_plan = parse_social_plan(&many_parts).expect("200-part thread parses");
        let total_title_len: usize = many_plan.posts.iter().map(|p| p.title.len()).sum();
        assert!(
            total_title_len < 4_096,
            "titles grew quadratically: {total_title_len}"
        );

        let fw = "## Post 1: A\nPlatform\u{FF1A} x\nSources\u{FF1A} F1\nNo claim\u{FF1A} no\n\nHi [F1]\n\n## Post 2: cuts 50%\nPlatform: x\n";
        let fw_plan = parse_social_plan(fw).expect("full-width colon and empty post parse");
        assert_eq!(fw_plan.posts.len(), 2);
        assert_eq!(fw_plan.posts[0].platform.as_deref(), Some("x"));
        assert_eq!(fw_plan.posts[0].cited_fact_ids, vec!["F1"]);
        assert!(!fw_plan.posts[0].no_claim);
        assert_eq!(fw_plan.posts[1].title, "Post 2: cuts 50%");
    }

    #[test]
    fn r2_gaps_in_body_and_title_and_linear_citation_dedup() {
        let doc = "## Post 1: 30% [NEEDS SOURCE: title gap]\nPlatform: x\nSources: F1\n\nCuts 30% [NEEDS SOURCE: where from?\nAlso [NEEDS SOURCE].\nSpaces [NEEDS  SOURCE: two] [needs source : lower] [**NEEDS SOURCE:** bold]\nBroken [NEEDS\nSOURCE: wrapped]\n```\n[NEEDS SOURCE: inside backticks] [F9]\n```\n~~~\n[NEEDS SOURCE: inside tildes] [F8]\n~~~\n";
        let plan = parse_social_plan(doc).expect("gaps parse");
        assert_eq!(
            plan.posts[0].needs_source_gaps,
            vec![
                "title gap",
                "where from?",
                "",
                "two",
                "lower",
                "bold",
                "wrapped",
                "inside backticks",
                "inside tildes",
            ]
        );
        // Citations inside code fences stay uncounted even though gaps inside fences are counted.
        assert_eq!(plan.posts[0].cited_fact_ids, vec!["F1"]);

        let ids: Vec<String> = (1..=5_000).map(|num| format!("F{num}")).collect();
        let sources_line = format!("Sources: {}, F1, F5000", ids.join(", "));
        let many_brackets = format!("{}[F1]", "[".repeat(20_000));
        let scaled = parse_social_plan(&format!(
            "## Post 1: Scale\nPlatform: x\n{sources_line}\n\n{many_brackets}\n"
        ))
        .expect("large citation list parses");
        assert_eq!(scaled.posts[0].cited_fact_ids.len(), 5_000);
        let indented_and_thread = "### Thread: Launch\nPlatform: x\n\n#### Part 1: Intro\nSources: F1\n\n    ## Post 99\n    ## Notes\n\nFirst part.\n\n### Notes\nSibling note closes thread context.\n\n#### Part 2: Not a thread part\nStill inside Notes, not a new post.\n";
        let parsed = parse_social_plan(indented_and_thread).expect("indented & sibling heading");
        assert_eq!(parsed.posts.len(), 1);
        assert!(parsed.posts[0].body.contains("    ## Post 99"));
        assert!(parsed.posts[0]
            .body
            .contains("#### Part 2: Not a thread part"));
    }

    #[test]
    fn r3_r4_r5_metadata_after_body_unclosed_fence_duplicates_bom_and_cr() {
        for doc in [
            "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\nPost 2\n------\nPlatform: x\n\nCuts 99%.\n",
            "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\n**Post 2**\nPlatform: x\n\nCuts 99%.\n",
            "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\n##Post 2\nPlatform: x\n\nCuts 99%.\n",
            "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\n### Post_2\nPlatform: x\n\nCuts 99%.\n",
            "## Post 1: A\nHi, we cut 30%.\n**Platform:** x\n",
            "## Post 1: A\nPlatform: x\n\nHi.\nSource: F2\n",
            "## Post 1: A\nPlatform: x\nSources: F1\n\nHi [F1]\n\n```\ncode never closed\n",
        ] {
            assert!(
                parse_social_plan(doc).is_err(),
                "expected error for:\n{doc}"
            );
        }
        let late_source =
            parse_social_plan("## Post 1: A\nPlatform: x\n\nHi.\nSource: F2\n").unwrap_err();
        assert!(
            late_source.contains("metadata 'sources' after body text"),
            "{late_source}"
        );

        for doc in [
            "## Post 1: A\nPlatform: x\nPlatform: linkedin\nSources: F1\n\nHi [F1]\n",
            "## Post 1: A\nPlatform: x\nSources: F1\nSources: F2\n\nHi [F1]\n",
            "## Post 1: A\nPlatform: x\nNo claim: no\nNo claim: yes\n\nHi.\n",
            "## Thread: T\nPlatform: x\nPlatform: bluesky\n\n### Part 1\nSources: F1\n\nHi [F1]\n",
        ] {
            assert!(parse_social_plan(doc).unwrap_err().contains("duplicate"));
        }

        let bom_crlf = "\u{FEFF}## Post 1: A\r\nPlatform: x\r\nSources: F1\r\n\r\nHi [F1]\r\n";
        let plan = parse_social_plan(bom_crlf).expect("BOM + CRLF parses");
        assert!(plan.preamble.is_none());
        assert_eq!(plan.posts[0].title, "Post 1: A");
        assert_eq!(plan.posts[0].body, "Hi [F1]");

        let lone_cr = "## Post 1: A\rPlatform: x\rSources: F1\r\rHi [F1]\r";
        assert!(parse_social_plan(lone_cr)
            .unwrap_err()
            .contains("carriage return"));

        // Y1: metadata lines in preamble reject hidden first posts before '## Post 1'.
        for hidden_first in [
            "## Post1: cuts 50%\nPlatform: x\n\nBody.\n\n## Post 2\nPlatform: x\nSources: F1\n\nOk [F1]\n",
            "# Post 1: cuts 50%\nPlatform: x\n\nBody.\n\n## Post 2\nPlatform: x\nSources: F1\n\nOk [F1]\n",
            "**Post 1**\nPlatform: x\n\nBody.\n\n## Post 2\nPlatform: x\nSources: F1\n\nOk [F1]\n",
            "## Tweet 1\nPlatform: x\n\nBody.\n\n## Post 2\nPlatform: x\nSources: F1\n\nOk [F1]\n",
        ] {
            let err = parse_social_plan(hidden_first).unwrap_err();
            assert!(
                err.contains("metadata 'platform' before the first post heading on line 2"),
                "{err}"
            );
        }
    }

    #[test]
    fn ocr_finding1_bodyless_thread_rejects_sources_and_no_claim() {
        let bodyless_no_claim = "## Thread: Launch\nNo claim: yes\n\n### Part 1\nHello.\n";
        assert!(parse_social_plan(bodyless_no_claim).is_err());
        let bodyless_sources = "## Thread: Launch\nSources: F1\n\n### Part 1\nHello.\n";
        assert!(parse_social_plan(bodyless_sources).is_err());
        let bodyless_no = "## Thread: Launch\nNo claim: no\n\n### Part 1\nHello.\n";
        assert!(parse_social_plan(bodyless_no).is_err());
    }

    #[test]
    fn ocr_finding2_thread_with_intro_emits_title_and_gaps_only_once() {
        let intro_thread = "## Thread: Launch [NEEDS SOURCE: audit]\nPlatform: x\n\nIntro line.\n\n### Part 1\nSources: F1\n\nHi [F1]\n";
        let intro_plan = parse_social_plan(intro_thread).expect("thread with intro parses");
        assert_eq!(intro_plan.posts.len(), 2);
        assert_eq!(intro_plan.posts[0].needs_source_gaps, vec!["audit"]);
        assert_eq!(intro_plan.posts[1].title, "Part 1");
        assert!(intro_plan.posts[1].needs_source_gaps.is_empty());
    }

    #[test]
    fn ocr_finding3_rejects_oversized_platform_values() {
        let huge_platform = format!(
            "## Post 1: Big\nPlatform: {}\nSources: F1\n\nHi [F1]\n",
            "x".repeat(200)
        );
        assert!(parse_social_plan(&huge_platform).is_err());
    }

    #[test]
    fn ocr_finding4_blank_and_formatting_lines_inside_wrapped_needs_source() {
        let blank_gap =
            "## Post 1: Wrapped\nPlatform: x\n\nCheck [NEEDS\n\n  ** \nSOURCE: audit]\n";
        let gap_plan = parse_social_plan(blank_gap).expect("blank-line wrapped gap parses");
        assert_eq!(gap_plan.posts[0].needs_source_gaps, vec!["audit"]);
    }
}
