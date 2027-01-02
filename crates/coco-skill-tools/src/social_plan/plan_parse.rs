//! Social plan Markdown parser (`plan.md`) preserving preamble, titles, `No claim`, and gaps.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::parse::{escape_display_text, is_fact_id, strip_wrappers, FenceState};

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

struct ActivePost {
    entry: PostEntry,
    cited_set: BTreeSet<String>,
    body_lines: Vec<String>,
    in_metadata: bool,
    is_thread: bool,
}

impl ActivePost {
    fn new(line: usize, title: &str, platform: Option<String>, is_thread: bool) -> Self {
        Self {
            entry: PostEntry {
                line,
                title: title.to_owned(),
                platform,
                ..PostEntry::default()
            },
            cited_set: BTreeSet::new(),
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
    let mut preamble: Option<(usize, Vec<String>)> = None;
    let mut saw_post = false;
    let mut posts = Vec::new();
    let mut fence = FenceState::default();
    let mut thread_ctx: Option<(usize, Option<String>)> = None;
    let mut active: Option<ActivePost> = None;

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        let is_fence_edge = fence.step(raw_line);

        if !is_fence_edge
            && !fence.is_open()
            && !raw_line.starts_with("    ")
            && !raw_line.starts_with('\t')
        {
            if let Some((level, title)) = parse_heading(raw_line.trim_start_matches(' ').trim_end())
            {
                let lower = title.to_ascii_lowercase();
                let in_thread = thread_ctx
                    .as_ref()
                    .is_some_and(|(parent, _)| level > *parent);
                if !in_thread {
                    thread_ctx = None;
                }
                let is_part = level >= 2
                    && (starts_kw(&lower, "thread part")
                        || (in_thread && starts_kw(&lower, "part")));
                let is_thread = level >= 2 && !is_part && starts_kw(&lower, "thread");
                let is_post = level >= 2 && !is_part && !is_thread && starts_kw(&lower, "post");

                if is_part || is_thread || is_post {
                    saw_post = true;
                    flush_post(&mut active, &mut posts);
                    if is_thread {
                        thread_ctx = Some((level, None));
                    }
                    let inherited = is_part
                        .then(|| thread_ctx.as_ref().and_then(|(_, plat)| plat.clone()))
                        .flatten();
                    active = Some(ActivePost::new(line_no, title, inherited, is_thread));
                    continue;
                }

                if saw_post {
                    if level <= 2 {
                        return Err(format!(
                            "unrecognized section heading on line {line_no}: \"{}\"",
                            escape_display_text(title)
                        ));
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
            if let Some((_, lines)) = preamble.as_mut() {
                lines.push(raw_line.to_owned());
            } else if !trimmed.is_empty() {
                preamble = Some((line_no, vec![raw_line.to_owned()]));
            }
            continue;
        }

        if let Some(post) = active.as_mut() {
            if is_fence_edge {
                post.in_metadata = false;
                post.body_lines.push(raw_line.to_owned());
                continue;
            }
            if !fence.is_open() && post.in_metadata {
                if trimmed.is_empty() || apply_post_metadata(post, trimmed, &mut thread_ctx) {
                    continue;
                }
                post.in_metadata = false;
            }
            post.body_lines.push(raw_line.to_owned());
        }
    }

    flush_post(&mut active, &mut posts);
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

fn apply_post_metadata(
    post: &mut ActivePost,
    trimmed: &str,
    thread_ctx: &mut Option<(usize, Option<String>)>,
) -> bool {
    let stripped = ["- ", "* ", "+ "]
        .into_iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
        .map_or(trimmed, str::trim_start);
    let Some((raw_key, raw_val)) = stripped.split_once(':') else {
        return false;
    };
    let key = raw_key
        .trim()
        .trim_matches(|ch: char| matches!(ch, '*' | '_' | '`'))
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    match key.as_str() {
        "platform" => {
            let norm = strip_wrappers(raw_val, false).to_ascii_lowercase();
            let platform = (!norm.is_empty()).then_some(norm);
            if let Some((_, thread_platform)) = thread_ctx.as_mut().filter(|_| post.is_thread) {
                *thread_platform = platform.clone();
            }
            post.entry.platform = platform;
            true
        }
        "sources" | "source" | "facts" => {
            post.entry.has_sources_line = true;
            for token in split_tokens(raw_val) {
                let id =
                    token.trim_matches(|ch: char| matches!(ch, '*' | '_' | '`' | '~' | '[' | ']'));
                if !id.is_empty()
                    && !matches!(id.to_ascii_lowercase().as_str(), "none" | "n/a" | "na")
                {
                    post.push_citation(id);
                }
            }
            true
        }
        "no_claim" => {
            post.entry.no_claim |= strip_wrappers(raw_val, false).eq_ignore_ascii_case("yes");
            true
        }
        _ => false,
    }
}

fn flush_post(slot: &mut Option<ActivePost>, posts: &mut Vec<PostEntry>) {
    let Some(mut post) = slot.take() else {
        return;
    };
    let start = post
        .body_lines
        .iter()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(post.body_lines.len());
    let mut end = post.body_lines.len();
    while end > start {
        let trimmed = post.body_lines[end - 1].trim();
        let is_rule = trimmed.len() >= 3
            && matches!(trimmed.as_bytes()[0], b'-' | b'*' | b'_')
            && trimmed.bytes().all(|byte| byte == trimmed.as_bytes()[0]);
        if !trimmed.is_empty() && !is_rule {
            break;
        }
        end -= 1;
    }

    let body = post.body_lines[start..end].join("\n");
    if post.is_thread && body.is_empty() {
        return;
    }

    for gap in extract_needs_source_gaps(&body) {
        post.entry.needs_source_gaps.push(gap);
    }
    extract_inline_citations(&body, &mut post);

    post.entry.index = posts.len() + 1;
    post.entry.raw_body_len = body.chars().count();
    post.entry.body = body;
    posts.push(post.entry);
}

fn extract_needs_source_gaps(body: &str) -> Vec<String> {
    let mut gaps = Vec::new();
    let bytes = body.as_bytes();
    let needle = b"[needs source:";
    let mut idx = 0usize;

    while idx + needle.len() <= bytes.len() {
        if bytes[idx..idx + needle.len()].eq_ignore_ascii_case(needle) {
            let start = idx + needle.len();
            if let Some(rel_end) = body[start..].find(']') {
                gaps.push(body[start..start + rel_end].trim().to_owned());
                idx = start + rel_end + 1;
                continue;
            }
            break;
        }
        idx += body[idx..].chars().next().map_or(1, char::len_utf8);
    }
    gaps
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
        let tokens: Vec<&str> = split_tokens(inner).collect();
        if !tokens.is_empty() && tokens.iter().all(|tok| is_fact_id(tok)) {
            for tok in tokens {
                post.push_citation(tok);
            }
        }
        rest = &after_open[delim_pos + 1..];
    }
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
            .is_none_or(|ch| ch.is_ascii_whitespace() || matches!(ch, ':' | '-' | '#'))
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
    fn matched_fences_prevent_fake_headings_inside_posts() {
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
    }

    #[test]
    fn extracts_nested_and_after_unclosed_bracket_needs_source_gaps() {
        let plan = parse_social_plan(
            "\
## Post 1: Links
Platform: x
Sources: F1

[See [NEEDS SOURCE: customer count]](https://example.com) and [unclosed [NEEDS SOURCE: price] plus [unclosed [F1].
",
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
    fn closing_hash_stripping_preserves_csharp_and_strips_atx_tail() {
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
    fn citation_dedup_scales_cleanly_for_many_distinct_ids() {
        let ids: Vec<String> = (1..=5_000).map(|num| format!("F{num}")).collect();
        let sources_line = format!("Sources: {}, F1, F5000", ids.join(", "));
        let many_brackets = format!("{}[F1]", "[".repeat(20_000));
        let plan = parse_social_plan(&format!(
            "## Post 1: Scale\nPlatform: x\n{sources_line}\n\n{many_brackets}\n"
        ))
        .expect("large citation list parses");
        assert_eq!(plan.posts[0].cited_fact_ids.len(), 5_000);
        assert_eq!(plan.posts[0].cited_fact_ids[0], "F1");
        assert_eq!(plan.posts[0].cited_fact_ids[4_999], "F5000");

        let indented_and_thread = "\
### Thread: Launch
Platform: x

#### Part 1: Intro
Sources: F1

    ## Post 99
    ## Notes

First part.

### Notes
Sibling note closes thread context.

#### Part 2: Not a thread part
Still inside Notes, not a new post.
";
        let parsed =
            parse_social_plan(indented_and_thread).expect("indented code & sibling heading");
        assert_eq!(parsed.posts.len(), 1);
        assert!(parsed.posts[0].body.contains("    ## Post 99"));
        assert!(parsed.posts[0]
            .body
            .contains("#### Part 2: Not a thread part"));
    }
}
