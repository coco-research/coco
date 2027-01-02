//! State machine types and scope helpers for the fact sheet Markdown parser.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::fact_markers::{append_segment, find_rejected_marker, CommentParts, OpenComment};
use super::parse::FenceState;

/// Single fact entry extracted from a fact sheet Markdown file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactEntry {
    /// Fact identifier (`F<digits>` or `FACT-<digits>`).
    pub id: String,
    /// Extracted fact statement text.
    pub text: String,
    /// Optional trailing source column text for table facts.
    pub source: Option<String>,
    /// 1-indexed line number where the fact definition appeared.
    pub line: usize,
    /// Rejection marker or reason when the fact failed P9 validation.
    pub rejected_marker: Option<String>,
}

/// Parsed fact sheet with valid facts isolated from rejected entries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactSheet {
    /// Validated facts keyed by identifier.
    pub facts: BTreeMap<String, FactEntry>,
    /// Facts rejected due to markers, headings, comments, or scoped labels.
    pub rejected: Vec<FactEntry>,
}

/// Table parsing state for Markdown fact tables.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum TableState {
    /// Not currently inside a Markdown table.
    #[default]
    None,
    /// Saw at least one non-fact row before a separator row.
    HeaderSeen,
    /// Inside the body rows of a Markdown table.
    Body,
}

/// Active fact item retaining parent context across continuations and child bullets.
pub struct ActiveFact {
    /// Index into `ParserState::entries`.
    pub entry_idx: usize,
    /// Column indentation of the fact definition.
    pub indent: usize,
    /// Whether a top-level code fence appeared inside this fact.
    pub after_fence: bool,
    /// Active child bullet `(line_no, indent, accumulated_text)`.
    pub child_bullet: Option<(usize, usize, String)>,
}

/// Buffered plain paragraph awaiting either a Setext underline or paragraph end.
pub struct PendingParagraph {
    /// 1-indexed line number of the first line in the paragraph.
    pub start_line: usize,
    /// Accumulated text across contiguous plain lines.
    pub text: String,
    /// Preceding fact index when this paragraph directly follows a top-level fence.
    pub post_fence_owner: Option<usize>,
    /// Enclosing non-fact list item indent when this paragraph sits inside a bullet.
    pub list_indent: Option<usize>,
    /// Earliest inline comment marker `(line_no, marker)` seen on post-fence lines.
    pub post_fence_comment: Option<(usize, &'static str)>,
}

/// Scoped lead-in rejection marker active for immediately following facts.
pub struct LeadRejection {
    /// Formatted reason naming the line and marker.
    pub reason: String,
    /// Whether at least one fact has already consumed this lead marker.
    pub saw_fact: bool,
    /// Count of blank lines observed since the lead line or last fact.
    pub blanks_since: usize,
}

/// Mutable parser state for line-by-line fact sheet parsing.
#[derive(Default)]
pub struct ParserState {
    /// Collected fact entries in source order.
    pub entries: Vec<FactEntry>,
    /// Comment rejection reasons aligned with `entries`.
    pub comment_markers: Vec<Option<String>>,
    /// Set of seen fact IDs used to reject duplicates.
    pub seen_ids: BTreeSet<String>,
    /// Active fenced code block state.
    fence: FenceState,
    /// Opening line number of the active fenced code block, if any.
    pub fence_start_line: Option<usize>,
    /// Currently open multiline HTML comment, if any.
    pub open_comment: Option<OpenComment>,
    /// Active fact item accepting continuations or child bullets.
    pub active_fact: Option<ActiveFact>,
    /// Pending child bullet rejection awaiting either a deeper fact or flush.
    pub pending_child: Option<(usize, usize, String)>,
    /// Whether a blank line occurred since the last content line.
    pub saw_blank: bool,
    /// Active heading rejection `(level, reason)`.
    pub rejected_heading: Option<(usize, String)>,
    /// Active top-level lead paragraph rejection.
    pub lead_rejected: Option<LeadRejection>,
    /// Stack of active scoped bullet rejections `(indent, reason)`.
    pub parent_bullets: Vec<(usize, String)>,
    /// Stack of enclosing non-fact list item indents for scoping lead paragraphs.
    pub list_indents: Vec<usize>,
    /// Contiguous plain paragraph buffer.
    pub pending_para: Option<PendingParagraph>,
    /// Current Markdown table state.
    pub table_state: TableState,
    /// Active table header rejection reason, if any.
    pub table_rejected: Option<String>,
}

impl ParserState {
    /// Return `true` when currently inside an open fenced code block.
    pub fn is_fence_open(&self) -> bool {
        self.fence.is_open()
    }

    /// Advance fenced code block state for one raw or comment-stripped line.
    pub fn step_fence(&mut self, line: &str) -> bool {
        self.fence.step(line)
    }

    /// Reset block-scoped state on headings and thematic breaks, preserving post-fence prose.
    pub fn reset_block_scope(&mut self, clear_bullets: bool) {
        self.finalize_pending_paragraph(false);
        self.finalize_child_bullet();
        self.active_fact = None;
        self.saw_blank = false;
        self.table_state = TableState::None;
        self.table_rejected = None;
        self.lead_rejected = None;
        self.pending_para = None;
        self.flush_pending_child();
        if clear_bullets {
            self.parent_bullets.clear();
            self.list_indents.clear();
        }
    }

    /// Update heading rejection scope for an ATX or Setext heading.
    pub fn apply_heading(&mut self, level: usize, line_no: usize, title: &str) {
        self.reset_block_scope(true);
        if self
            .rejected_heading
            .as_ref()
            .is_some_and(|(lvl, _)| level <= *lvl)
        {
            self.rejected_heading = None;
        }
        if self.rejected_heading.is_none() {
            if let Some(marker) = find_rejected_marker(title) {
                self.rejected_heading =
                    Some((level, format!("heading on line {line_no} ({marker})")));
            }
        }
    }

    /// Evaluate and clear `pending_para`, routing post-fence prose or scoped list leads.
    pub fn finalize_pending_paragraph(&mut self, for_upcoming: bool) {
        let Some(para) = self.pending_para.take() else {
            return;
        };
        if let Some(owner_idx) = para.post_fence_owner {
            if !for_upcoming {
                append_segment(&mut self.entries[owner_idx].text, &para.text);
                if let Some((comment_line, marker)) = para.post_fence_comment {
                    if self.comment_markers[owner_idx].is_none() {
                        self.comment_markers[owner_idx] =
                            Some(format!("comment on line {comment_line} ({marker})"));
                    }
                }
                return;
            }
        }
        let marker = find_rejected_marker(&para.text);
        if let Some(bullet_indent) = para.list_indent {
            if let Some(found) = marker {
                if self
                    .parent_bullets
                    .last()
                    .is_none_or(|(lvl, _)| *lvl < bullet_indent)
                {
                    self.parent_bullets
                        .push((bullet_indent, format!("line {} ({found})", para.start_line)));
                }
            }
            return;
        }
        self.lead_rejected = marker.map(|found| LeadRejection {
            reason: format!("line {} ({found})", para.start_line),
            saw_fact: false,
            blanks_since: 0,
        });
    }

    /// Push a new fact entry, reject duplicate IDs, allocate its comment slot, and attach comments.
    pub fn push_fact(
        &mut self,
        id: String,
        text: String,
        source: Option<String>,
        line: usize,
        parts: &CommentParts,
    ) -> Result<usize, String> {
        if !self.seen_ids.insert(id.clone()) {
            return Err(format!("duplicate fact ID \"{id}\" on line {line}"));
        }
        let rejected_marker = self.active_reason();
        let entry_idx = self.entries.len();
        self.entries.push(FactEntry {
            id,
            text,
            source,
            line,
            rejected_marker,
        });
        self.comment_markers.push(None);
        self.attach_comments(Some(entry_idx), line, parts);
        Ok(entry_idx)
    }

    /// Evaluate the active child bullet once its continuation lines end.
    pub fn finalize_child_bullet(&mut self) {
        let Some(entry_idx) = self.active_fact.as_ref().map(|active| active.entry_idx) else {
            return;
        };
        let Some((line_no, child_indent, text)) = self
            .active_fact
            .as_mut()
            .and_then(|active| active.child_bullet.take())
        else {
            return;
        };
        if let Some(marker) = find_rejected_marker(&text) {
            self.flush_pending_child();
            self.pending_child = Some((
                entry_idx,
                child_indent,
                format!("child item on line {line_no} ({marker})"),
            ));
            if self
                .parent_bullets
                .last()
                .is_none_or(|(lvl, _)| *lvl < child_indent)
            {
                self.parent_bullets.push((
                    child_indent,
                    format!("parent item on line {line_no} ({marker})"),
                ));
            }
        }
    }

    /// Apply any pending child bullet rejection to its parent fact.
    pub fn flush_pending_child(&mut self) {
        if let Some((entry_idx, _, reason)) = self.pending_child.take() {
            if self.entries[entry_idx].rejected_marker.is_none() {
                self.entries[entry_idx].rejected_marker = Some(reason);
            }
        }
    }

    /// Clear `pending_child` when a fact is nested deeper than the marked bullet.
    pub fn clear_child_if_deeper(&mut self, current_indent: usize) {
        if self
            .pending_child
            .as_ref()
            .is_some_and(|(_, lvl, _)| current_indent > *lvl)
        {
            self.pending_child = None;
        }
    }

    /// Pop bullet scopes and enclosing list indents at or shallower than `current_indent`.
    pub fn pop_bullets(&mut self, current_indent: usize) {
        if self
            .pending_child
            .as_ref()
            .is_some_and(|(_, lvl, _)| current_indent <= *lvl)
        {
            self.flush_pending_child();
        }
        while self
            .parent_bullets
            .last()
            .is_some_and(|(lvl, _)| *lvl >= current_indent)
        {
            self.parent_bullets.pop();
        }
        while self
            .list_indents
            .last()
            .is_some_and(|&lvl| lvl >= current_indent)
        {
            self.list_indents.pop();
        }
    }

    /// Return the highest-priority active rejection reason for a fact at the current point.
    pub fn active_reason(&mut self) -> Option<String> {
        if let Some(lead) = self.lead_rejected.as_mut() {
            lead.saw_fact = true;
            lead.blanks_since = 0;
        }
        self.rejected_heading
            .as_ref()
            .map(|(_, reason)| reason.clone())
            .or_else(|| self.table_rejected.clone())
            .or_else(|| self.parent_bullets.last().map(|(_, reason)| reason.clone()))
            .or_else(|| self.lead_rejected.as_ref().map(|lead| lead.reason.clone()))
    }

    /// Record the first rejection marker found in comment text owned by `entry_idx`.
    pub fn record_comment(&mut self, entry_idx: usize, line_no: usize, text: &str) {
        if text.is_empty() || self.comment_markers[entry_idx].is_some() {
            return;
        }
        if let Some(marker) = find_rejected_marker(text) {
            self.comment_markers[entry_idx] = Some(format!("comment on line {line_no} ({marker})"));
        }
    }

    /// Attach inline comments and begin tracking any unclosed comment opened on `line_no`.
    pub fn attach_comments(&mut self, owner: Option<usize>, line_no: usize, parts: &CommentParts) {
        if let Some(owner_idx) = owner {
            for seg in &parts.closed_inline {
                self.record_comment(owner_idx, line_no, seg);
            }
        }
        if let Some(tail) = parts.opened_tail.as_deref() {
            let text = owner.map_or_else(String::new, |_| tail.to_owned());
            self.open_comment = Some(OpenComment {
                start_line: line_no,
                owner,
                text,
            });
        }
    }

    /// Accumulate continued comment text and finalize when `-->` closes.
    pub fn advance_open_comment(&mut self, parts: &CommentParts) {
        if let Some(open) = self.open_comment.as_mut().filter(|o| o.owner.is_some()) {
            append_segment(&mut open.text, &parts.continued);
        }
        if parts.closed_continued {
            if let Some(open) = self.open_comment.take() {
                if let Some(owner_idx) = open.owner {
                    self.record_comment(owner_idx, open.start_line, &open.text);
                }
            }
        }
    }

    /// Finalize pending scopes and classify parsed entries into validated and rejected facts.
    pub fn finish(mut self) -> FactSheet {
        self.reset_block_scope(true);
        if let Some(open) = self.open_comment.take() {
            if let Some(owner_idx) = open.owner {
                self.record_comment(owner_idx, open.start_line, &open.text);
            }
        }
        let mut facts = BTreeMap::new();
        let mut rejected = Vec::new();
        for (mut entry, comment_marker) in self.entries.into_iter().zip(self.comment_markers) {
            if entry.rejected_marker.is_none() {
                let marker = find_rejected_marker(&entry.text)
                    .or_else(|| entry.source.as_deref().and_then(find_rejected_marker));
                entry.rejected_marker = marker.map(str::to_owned).or(comment_marker);
            }
            if entry.rejected_marker.is_some() {
                rejected.push(entry);
            } else {
                facts.insert(entry.id.clone(), entry);
            }
        }
        FactSheet { facts, rejected }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social_plan::fact_markers::strip_comment_from_line;

    #[test]
    fn reset_block_scope_flushes_post_fence_paragraph_and_comment() {
        let mut state = ParserState::default();
        let empty = strip_comment_from_line("", false);
        let idx = state
            .push_fact("F1".to_owned(), "Alpha".to_owned(), None, 1, &empty)
            .unwrap();
        assert!(state
            .push_fact("F1".to_owned(), "Duplicate".to_owned(), None, 2, &empty)
            .unwrap_err()
            .contains("duplicate fact ID"));
        state.pending_para = Some(PendingParagraph {
            start_line: 5,
            text: "Additional details".to_owned(),
            post_fence_owner: Some(idx),
            list_indent: None,
            post_fence_comment: Some((5, "draft")),
        });
        let sheet = state.finish();
        assert!(sheet.facts.is_empty());
        assert_eq!(sheet.rejected[0].id, "F1");
        assert_eq!(
            sheet.rejected[0].rejected_marker.as_deref(),
            Some("comment on line 5 (draft)")
        );
    }

    #[test]
    fn list_scoped_pending_paragraph_expires_on_sibling_bullet() {
        let mut state = ParserState::default();
        let empty = strip_comment_from_line("", false);
        state.list_indents.push(0);
        state.pending_para = Some(PendingParagraph {
            start_line: 2,
            text: "Draft:".to_owned(),
            post_fence_owner: None,
            list_indent: Some(0),
            post_fence_comment: None,
        });
        state.finalize_pending_paragraph(true);
        state.pop_bullets(2);
        state
            .push_fact("F1".to_owned(), "First".to_owned(), None, 3, &empty)
            .unwrap();
        state.pop_bullets(0);
        state
            .push_fact("F2".to_owned(), "Second".to_owned(), None, 5, &empty)
            .unwrap();
        let sheet = state.finish();
        assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
        assert_eq!(sheet.rejected[0].id, "F1");
    }
}
