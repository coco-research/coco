//! Offline, read-only fact-sheet Markdown parser (`fact-sheet.md`, stdlib only) isolating unverified or draft facts in a single linear pass.
#![forbid(unsafe_code)]

use super::fact_markers::{
    append_segment, extract_line_fact, find_rejected_marker, is_fact_id, is_thematic_break,
    leading_indent, list_item_indent, parse_heading_line, parse_setext_underline,
    strip_comment_from_line, CommentParts,
};
use super::fact_state::{ActiveFact, ParserState, PendingParagraph, TableState};
pub use super::fact_state::{FactEntry, FactSheet};
use super::parse::{is_separator_row, preprocess_markdown_input, split_table_row, strip_wrappers};

/// Parse fact entries and isolate unverified/draft/estimate/todo/etc. entries.
pub fn parse_fact_sheet(contents: &str) -> Result<FactSheet, String> {
    let contents = preprocess_markdown_input(contents)?;
    let mut state = ParserState::default();

    for (idx, raw_line) in contents.lines().enumerate() {
        let line_no = idx + 1;
        if state.is_fence_open() {
            if state.step_fence(raw_line) {
                state.fence_start_line = None;
            }
            continue;
        }
        let was_in_comment = state.open_comment.is_some();
        let parts = strip_comment_from_line(raw_line, was_in_comment);
        if was_in_comment {
            state.advance_open_comment(&parts);
        }
        let comment_only =
            (was_in_comment || parts.opened_tail.is_some() || !raw_line.trim().is_empty())
                && parts.cleaned.trim().is_empty();
        if comment_only {
            if state.open_comment.is_none() {
                let raw_indented = raw_line.starts_with([' ', '\t']);
                let owner = state
                    .active_fact
                    .as_ref()
                    .filter(|_| !state.saw_blank || raw_indented)
                    .map(|active| active.entry_idx);
                state.attach_comments(owner, line_no, &parts);
            }
            continue;
        }

        let cleaned_line = parts.cleaned.as_str();
        let (line_cols, _) = leading_indent(cleaned_line);
        if state.step_fence(cleaned_line) {
            state.fence_start_line = Some(line_no);
            state.attach_comments(None, line_no, &parts);
            state.finalize_pending_paragraph(true);
            state.finalize_child_bullet();
            if let Some(active) = state.active_fact.as_mut() {
                if line_cols <= active.indent {
                    active.after_fence = true;
                }
            }
            state.table_state = TableState::None;
            state.table_rejected = None;
            continue;
        }
        let trimmed = cleaned_line.trim();
        if trimmed.is_empty() {
            state.saw_blank = true;
            state.table_state = TableState::None;
            state.table_rejected = None;
            let ends_with_colon = state
                .pending_para
                .as_ref()
                .is_some_and(|p| p.text.trim_end().ends_with(':'));
            state.finalize_pending_paragraph(ends_with_colon);
            if let Some(lead) = state.lead_rejected.as_mut() {
                lead.blanks_since += 1;
                if lead.blanks_since > 1 {
                    state.lead_rejected = None;
                }
            }
            continue;
        }

        if state.pending_para.is_some() {
            if let Some(level) = parse_setext_underline(cleaned_line) {
                let para = state.pending_para.take().expect("checked is_some");
                state.attach_comments(None, line_no, &parts);
                state.apply_heading(level, para.start_line, &para.text);
                continue;
            }
        }
        if is_thematic_break(cleaned_line) {
            state.attach_comments(None, line_no, &parts);
            state.reset_block_scope(true);
            continue;
        }
        if let Some((level, title)) = parse_heading_line(cleaned_line) {
            state.attach_comments(None, line_no, &parts);
            state.apply_heading(level, line_no, title);
            continue;
        }

        if trimmed.starts_with('|') {
            handle_table_row(&mut state, trimmed, line_cols, line_no, &parts)?;
            continue;
        }

        state.table_state = TableState::None;
        state.table_rejected = None;
        if let Some((id, text, def_indent)) = extract_line_fact(cleaned_line) {
            state.finalize_pending_paragraph(true);
            state.finalize_child_bullet();
            state.pop_bullets(def_indent);
            state.clear_child_if_deeper(def_indent);
            let entry_idx = state.push_fact(id, text, None, line_no, &parts)?;
            state.active_fact = Some(ActiveFact {
                entry_idx,
                indent: def_indent,
                after_fence: false,
                child_bullet: None,
            });
            state.saw_blank = false;
            continue;
        }

        let list_indent = list_item_indent(cleaned_line);
        let mut child_owner = None;
        let mut post_fence_owner = None;
        if let Some(active) = state.active_fact.as_mut() {
            let indented = cleaned_line.starts_with([' ', '\t']);
            if let Some(item_indent) = list_indent {
                if item_indent > active.indent {
                    let owner = active.entry_idx;
                    state.finalize_child_bullet();
                    if let Some(active) = state.active_fact.as_mut() {
                        active.child_bullet = Some((line_no, item_indent, trimmed.to_owned()));
                    }
                    state.saw_blank = false;
                    child_owner = Some(owner);
                } else {
                    state.finalize_child_bullet();
                    state.active_fact = None;
                    state.saw_blank = false;
                }
            } else if active.child_bullet.is_some() && line_cols > active.indent {
                let owner = active.entry_idx;
                if let Some((_, _, child_text)) = active.child_bullet.as_mut() {
                    append_segment(child_text, trimmed);
                }
                state.attach_comments(Some(owner), line_no, &parts);
                state.saw_blank = false;
                continue;
            } else if active.after_fence && !state.saw_blank && !indented {
                post_fence_owner = Some(active.entry_idx);
                state.finalize_child_bullet();
                state.active_fact = None;
                state.saw_blank = false;
            } else if !state.saw_blank || indented {
                let owner = active.entry_idx;
                append_segment(&mut state.entries[owner].text, trimmed);
                state.attach_comments(Some(owner), line_no, &parts);
                state.saw_blank = false;
                state.pending_para = None;
                continue;
            } else {
                state.finalize_child_bullet();
                state.active_fact = None;
                state.saw_blank = false;
            }
        }

        if let Some(item_indent) = list_indent {
            state.attach_comments(child_owner, line_no, &parts);
            state.finalize_pending_paragraph(true);
            state.pop_bullets(item_indent);
            if child_owner.is_none() {
                if let Some(marker) = find_rejected_marker(trimmed) {
                    state.parent_bullets.push((
                        item_indent,
                        format!("parent item on line {line_no} ({marker})"),
                    ));
                }
                state.list_indents.push(item_indent);
            }
            continue;
        }

        state.pop_bullets(line_cols);
        if trimmed.starts_with('>') {
            state.attach_comments(None, line_no, &parts);
            state.finalize_pending_paragraph(true);
            continue;
        }
        record_plain_line(
            &mut state,
            trimmed,
            line_cols,
            line_no,
            post_fence_owner,
            &parts,
        );
    }

    if let Some(line) = state.fence_start_line {
        return Err(format!("unclosed code fence starting on line {line}"));
    }
    if let Some(open) = state.open_comment {
        return Err(format!(
            "unclosed HTML comment starting on line {}",
            open.start_line
        ));
    }
    state.finalize_pending_paragraph(false);
    state.finalize_child_bullet();
    state.flush_pending_child();
    if state.entries.is_empty() {
        return Err("no fact definitions found (expected IDs like F1 or FACT-1)".to_owned());
    }
    Ok(state.finish())
}

fn handle_table_row(
    state: &mut ParserState,
    trimmed: &str,
    line_cols: usize,
    line_no: usize,
    parts: &CommentParts,
) -> Result<(), String> {
    state.finalize_pending_paragraph(true);
    state.finalize_child_bullet();
    state.active_fact = None;
    state.saw_blank = false;
    state.pop_bullets(line_cols);
    let cells = split_table_row(trimmed);
    if is_separator_row(&cells) {
        if state.table_state == TableState::HeaderSeen {
            state.table_state = TableState::Body;
        }
        state.attach_comments(None, line_no, parts);
    } else if cells.len() >= 2 {
        let id = strip_wrappers(&cells[0], true);
        if is_fact_id(id) {
            state.clear_child_if_deeper(line_cols);
            let rest: Vec<&str> = cells[2..]
                .iter()
                .filter(|c| !c.is_empty())
                .map(String::as_str)
                .collect();
            let source = (!rest.is_empty()).then(|| rest.join(" | "));
            state.push_fact(id.to_owned(), cells[1].clone(), source, line_no, parts)?;
            state.table_state = TableState::Body;
        } else {
            if state.table_state != TableState::Body {
                state.table_state = TableState::HeaderSeen;
                if state.table_rejected.is_none() {
                    if let Some(marker) = cells.iter().find_map(|c| find_rejected_marker(c)) {
                        state.table_rejected =
                            Some(format!("table header on line {line_no} ({marker})"));
                    }
                }
            }
            state.attach_comments(None, line_no, parts);
        }
    } else {
        state.attach_comments(None, line_no, parts);
    }
    Ok(())
}

fn record_plain_line(
    state: &mut ParserState,
    trimmed: &str,
    line_cols: usize,
    line_no: usize,
    post_fence_owner: Option<usize>,
    parts: &CommentParts,
) {
    let inline_marker = parts
        .closed_inline
        .iter()
        .find_map(|seg| find_rejected_marker(seg).map(|marker| (line_no, marker)));
    let owner = match state.pending_para.as_mut() {
        Some(para) => {
            append_segment(&mut para.text, trimmed);
            if para.post_fence_owner.is_some() && para.post_fence_comment.is_none() {
                para.post_fence_comment = inline_marker;
            }
            para.post_fence_owner
        }
        None => {
            let list_indent = state
                .list_indents
                .last()
                .copied()
                .filter(|&lvl| line_cols > lvl);
            state.pending_para = Some(PendingParagraph {
                start_line: line_no,
                text: trimmed.to_owned(),
                post_fence_owner,
                list_indent,
                post_fence_comment: post_fence_owner.and(inline_marker),
            });
            post_fence_owner
        }
    };
    if let Some(owner_idx) = owner {
        if parts.opened_tail.is_some() {
            state.attach_comments(Some(owner_idx), line_no, parts);
        }
    } else {
        state.attach_comments(None, line_no, parts);
    }
}

#[cfg(test)]
#[path = "facts_tests.rs"]
mod tests;
