//! Unit tests for the fact sheet Markdown parser (P9, Q1-Q5, T1-T2).
#![forbid(unsafe_code)]

use super::*;

#[test]
fn skips_fenced_facts_with_matched_fence_delimiters() {
    let facts = parse_fact_sheet(
        "````markdown\n- [F90] inside\n```\n    ````\n- [F91] still inside\n````\n- [F1] 14s cold build.\n",
    )
    .expect("parses after matched fence");
    assert_eq!(facts.facts.len(), 1);
    assert!(facts.facts.contains_key("F1"));
}

#[test]
fn parses_valid_fact_sheet_and_isolates_rejected_markers() {
    let sheet = parse_fact_sheet(
        "# Facts\n- [F1] 14s.\nF2: 30%.\n**F3**: 42 KB.\n| FACT-4 | A \\| B | ci-report |\n- [F5] UNVERIFIED: 99%.\n- [F6] **draft** 42.\n- [F7] _estimate_ 20%.\n- [F8] TODO 500.\n- [F9] UN\u{200B}VERIFIED 77.\n- [F10] **dr*a*ft** 88.\n- [F11] Valid drafted templates and underestimated risk.\n| FACT-12 | 3 tiers | UN\u{00AD}VERIFIED |\n- [F13] 10 teams\n  (estimate)\n- [F14] 10 teams\n\n  (estimate)\n**F15:** bold colon.\nF16: **bold body**\nF17:**tight bold**\n",
    )
    .expect("fact sheet parses");
    assert_eq!(sheet.facts.len(), 8);
    assert_eq!(sheet.facts["F15"].text, "bold colon.");
    assert_eq!(sheet.facts["F16"].text, "**bold body**");
    assert_eq!(sheet.facts["F17"].text, "**tight bold**");
    assert_eq!(sheet.facts["FACT-4"].text, "A | B");
    assert_eq!(sheet.facts["FACT-4"].source.as_deref(), Some("ci-report"));
    assert!(sheet.facts.contains_key("F11"));
    let got: Vec<_> = sheet
        .rejected
        .iter()
        .map(|e| (&*e.id, e.rejected_marker.as_deref().unwrap()))
        .collect();
    let want = vec![
        ("F5", "unverified"),
        ("F6", "draft"),
        ("F7", "estimate"),
        ("F8", "todo"),
        ("F9", "unverified"),
        ("F10", "draft"),
        ("FACT-12", "unverified"),
        ("F13", "estimate"),
        ("F14", "estimate"),
    ];
    assert_eq!(got, want);
    assert!(parse_fact_sheet("# empty\n").is_err());
    assert!(parse_fact_sheet("- [F1] a\n- [F1] b\n").is_err());
}

#[test]
fn q1_continuation_lines_unindented_single_space_and_post_fence_reject_fact() {
    let doc = "F1: 10,000 users\nunverified, check later\n\nF2: 50 teams\n estimate pending\n\n- [F3] 14s cold build\n```\nnote inside item\n```\ntodo verify\n\nF4: 20 plugins\n\nUnrelated paragraph prose.\n";
    let sheet = parse_fact_sheet(doc).expect("parses");
    let rejected: Vec<&str> = sheet.rejected.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(rejected, vec!["F1", "F2", "F3"]);
    assert!(sheet.facts.contains_key("F4"));
}

#[test]
fn q2_marked_heading_and_table_header_reject_scoped_facts() {
    let doc = "## Unverified\n- [F1] 10 users.\n### Sub details\n- [F2] 20 users.\n## Verified\n- [F3] 30 users.\n| ID | Unverified claim | Source |\n| --- | --- | --- |\n| F4 | 40 users | deck |\n";
    let sheet = parse_fact_sheet(doc).expect("parses");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F3"]);
    let rejected: Vec<&str> = sheet.rejected.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(rejected, vec!["F1", "F2", "F4"]);
    assert!(sheet.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1")));
}

#[test]
fn q3_strips_html_comments_and_rejects_unclosed_comment() {
    let doc = "<!-- - [F99] hidden -->\n<!--\n- [F98] multiline\n-->\n```\n<!-- ok in code -->\n```\n- [F1] 14s.\n";
    let sheet = parse_fact_sheet(doc).expect("commented facts skipped");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(parse_fact_sheet("<!-- unclosed\n- [F1] 14s.\n").is_err());
}

#[test]
fn q4_expanded_markers_and_hyphen_forms_reject_facts() {
    let doc = "- [F1] estimated 10s\n- [F2] estimates 20s\n- [F3] unconfirmed 30s\n- [F4] TBD\n- [F5] tbc\n- [F6] placeholder metric\n- [F7] un-verified claim\n- [F8] to-do item\n- [F9] not-verified stat\n- [F10] not confirmed yet\n- [F11] not yet verified\n- [F12] to do check\n";
    let sheet = parse_fact_sheet(doc).expect("parses");
    assert!(sheet.facts.is_empty(), "leftover valid: {:?}", sheet.facts);
    assert_eq!(sheet.rejected.len(), 12);
}

#[test]
fn q5_strict_fact_ids_reject_gpt_covid_and_sha_prefixes() {
    let doc =
        "GPT-4: 100 tokens.\nCOVID-19: 5 cases.\nSHA-256: 64 hex.\n- [F0] zero.\n- [FACT-4] valid.\n";
    let sheet = parse_fact_sheet(doc).expect("parses strict IDs");
    let ids: Vec<&str> = sheet.facts.keys().map(String::as_str).collect();
    assert_eq!(ids, vec!["F0", "FACT-4"]);
}

#[test]
fn ocr_regressions_table_body_sibling_list_comment_fence_and_bom() {
    let tbl = "| ID | Claim | Source |\n| --- | --- | --- |\n| F1 | 10s | a |\n| GPT-4 | draft |\n| F2 | 20s | b |\n";
    let tbl_sheet = parse_fact_sheet(tbl).expect("table body parses");
    assert_eq!(tbl_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1", "F2"]);
    assert!(tbl_sheet.rejected.is_empty());

    let sib = "- [F1] 10 users\n- Draft the announcement\n";
    let sib_sheet = parse_fact_sheet(sib).expect("sibling list parses");
    assert_eq!(sib_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(sib_sheet.rejected.is_empty());

    let fence_doc = "<!--\n-->```\n```\n<!--\nF1: hidden\n-->\nF2: visible\n";
    let fence_sheet = parse_fact_sheet(fence_doc).expect("comment-fence parses");
    assert_eq!(fence_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert!(fence_sheet.rejected.is_empty());

    let cont_doc = "F1: 10 users\n<!--\n\n-->\nunverified\n";
    let cont_sheet = parse_fact_sheet(cont_doc).expect("comment continuation parses");
    assert!(cont_sheet.facts.is_empty());
    assert_eq!(cont_sheet.rejected[0].id, "F1");

    let plain_sub = "F1: 10 users\n  - unverified\n";
    let plain_sub_sheet = parse_fact_sheet(plain_sub).expect("indented sub-bullet parses");
    assert!(plain_sub_sheet.facts.is_empty());
    assert_eq!(plain_sub_sheet.rejected[0].id, "F1");

    let tab_sib = "- [F1] 10 users\n-\tDraft the announcement\n1)\tdraft task\n";
    let tab_sib_sheet = parse_fact_sheet(tab_sib).expect("tab/paren sibling parses");
    assert_eq!(tab_sib_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(tab_sib_sheet.rejected.is_empty());

    let fence_tbl = "| ID | Claim | Source |\n| --- | --- | --- |\n| F1 | 10s | a |\n```\ncode\n```\n| ID | Unverified claim | Source |\n| --- | --- | --- |\n| F2 | 20s | b |\n";
    let fence_tbl_sheet = parse_fact_sheet(fence_tbl).expect("fence resets table state");
    assert_eq!(fence_tbl_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert_eq!(fence_tbl_sheet.rejected[0].id, "F2");

    let tab_nest = "  - [F1] 10 users\n\t- unverified\n";
    let tab_nest_sheet = parse_fact_sheet(tab_nest).expect("tab column indent parses");
    assert!(tab_nest_sheet.facts.is_empty());
    assert_eq!(tab_nest_sheet.rejected[0].id, "F1");

    let compound = "F1: un-verified-claim\nF2: undrafted clean fact\n";
    let compound_sheet = parse_fact_sheet(compound).expect("hyphen compound parses");
    assert_eq!(compound_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(compound_sheet.rejected[0].id, "F1");

    let empty_hd = "## Draft\nF1: first\n##\nF2: second\n";
    let empty_hd_sheet = parse_fact_sheet(empty_hd).expect("empty ATX heading parses");
    assert_eq!(empty_hd_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(empty_hd_sheet.rejected[0].id, "F1");

    let bom_facts = parse_fact_sheet("\u{feff}## Draft\nF1: hidden\n## Live\nF2: 14s\n")
        .expect("BOM stripped in facts");
    assert_eq!(bom_facts.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(bom_facts.rejected[0].id, "F1");
    assert!(parse_fact_sheet("F1: 10\rF2: unverified\r").is_err());
    assert!(parse_fact_sheet("F1: 10\n```\nunclosed\nF2: 20\n").is_err());
}

#[test]
fn t1_comments_attached_to_live_facts_are_scanned_while_standalone_comments_are_ignored() {
    let inline = parse_fact_sheet("- F1: 10,000 users <!-- unverified -->\n").expect("inline");
    assert!(inline.facts.is_empty());
    assert_eq!(inline.rejected[0].id, "F1");
    assert!(inline.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1")));

    let next_indented =
        parse_fact_sheet("- F1: 10,000 users\n  <!-- unverified -->\n").expect("indented");
    assert!(next_indented.facts.is_empty());
    assert_eq!(next_indented.rejected[0].id, "F1");

    let multiline = parse_fact_sheet("- F1: 10,000 users\n  <!--\n  draft estimate\n  -->\n")
        .expect("multiline");
    assert!(multiline.facts.is_empty());
    assert_eq!(multiline.rejected[0].id, "F1");

    let standalone = parse_fact_sheet(
        "<!-- unverified note -->\n- F1: 10,000 users\n\n<!-- draft standalone -->\n- F2: 20,000 users\n",
    )
    .expect("standalone");
    assert_eq!(
        standalone.facts.keys().collect::<Vec<_>>(),
        vec!["F1", "F2"]
    );
    assert!(standalone.rejected.is_empty());

    let hidden_fact =
        parse_fact_sheet("<!-- - [F99] hidden -->\n- F1: 14s.\n").expect("hidden fact");
    assert_eq!(hidden_fact.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(hidden_fact.rejected.is_empty());
}

#[test]
fn t2_lead_lines_setext_headings_and_parent_bullets_reject_scoped_facts() {
    let colon = parse_fact_sheet("Unverified:\n- F1: 10 users\n- F2: 20 users\n").expect("colon");
    assert!(colon.facts.is_empty());
    assert_eq!(colon.rejected.len(), 2);
    assert!(colon.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1")));

    let bold_blank = parse_fact_sheet("**Unverified**\n\n- F1: 10 users\n\nVerified:\n- F2: 20\n")
        .expect("bold blank");
    assert_eq!(bold_blank.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(bold_blank.rejected[0].id, "F1");

    let setext_dash =
        parse_fact_sheet("Unverified\n---\n- F1: 10 users\n\nVerified\n---\n- F2: 20 users\n")
            .expect("setext dash");
    assert_eq!(setext_dash.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(setext_dash.rejected[0].id, "F1");
    assert!(setext_dash.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1")));

    let setext_eq = parse_fact_sheet("Unverified\n===\n- F1: 10 users\n\n## Verified\n- F2: 20\n")
        .expect("setext eq");
    assert!(setext_eq.facts.is_empty(), "h1 stays active over h2");
    assert_eq!(setext_eq.rejected.len(), 2);

    let parent = parse_fact_sheet("- Unverified\n  - F1: 10 users\n  - F2: 20\n- F3: 30 users\n")
        .expect("parent bullet");
    assert_eq!(parent.facts.keys().collect::<Vec<_>>(), vec!["F3"]);
    let rej_ids: Vec<&str> = parent.rejected.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(rej_ids, vec!["F1", "F2"]);

    let neg = parse_fact_sheet("None of these are estimates:\n- F1: 10 users\n").expect("negated");
    assert!(neg.facts.is_empty());
    assert!(neg.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1")));

    let two_blanks = parse_fact_sheet("**Unverified**\n\n\n- F1: 10 users\n").expect("two blanks");
    assert_eq!(two_blanks.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
}

#[test]
fn ocr_stamp_fixes_phrases_multiline_comments_nested_bullets_and_multiline_setext() {
    let phrase = parse_fact_sheet("F1: Revenue is not yet confirmed\n").expect("not yet confirmed");
    assert!(phrase.facts.is_empty());
    assert_eq!(phrase.rejected[0].id, "F1");
    assert_eq!(
        phrase.rejected[0].rejected_marker.as_deref(),
        Some("not yet confirmed")
    );

    let ml_comment =
        parse_fact_sheet("F1: Claim <!-- not\nverified -->\n").expect("multiline comment");
    assert!(ml_comment.facts.is_empty());
    assert_eq!(ml_comment.rejected[0].id, "F1");
    assert!(ml_comment.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1") && m.contains("not verified")));

    assert!(parse_fact_sheet("F1: Claim <!-- not\nverified\n").is_err());

    let nested = parse_fact_sheet("- F1: Published\n  - Draft\n    - F2: Pending\n")
        .expect("nested rejection bullet");
    assert_eq!(nested.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert_eq!(nested.rejected.len(), 1);
    assert_eq!(nested.rejected[0].id, "F2");

    let cont = parse_fact_sheet("- F1: Published\n  not verified\n").expect("plain continuation");
    assert!(cont.facts.is_empty());
    assert_eq!(cont.rejected[0].id, "F1");

    let nested_ok =
        parse_fact_sheet("- F1: Published\n  - F2: Verified\n").expect("nested clean fact");
    assert_eq!(nested_ok.facts.keys().collect::<Vec<_>>(), vec!["F1", "F2"]);
    assert!(nested_ok.rejected.is_empty());

    let ml_setext = parse_fact_sheet("Draft\nQuarterly figures\n-----------------\nF1: Revenue\n")
        .expect("multiline setext");
    assert!(ml_setext.facts.is_empty());
    assert_eq!(ml_setext.rejected[0].id, "F1");
    assert!(ml_setext.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1") && m.contains("draft")));

    let non_setext = parse_fact_sheet("Draft\nQuarterly figures\n\n\nF1: Revenue\n")
        .expect("non-setext paragraph");
    assert_eq!(non_setext.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(non_setext.rejected.is_empty());
}

#[test]
fn finding1_sibling_child_bullets_retain_parent_fact_scope() {
    let sibling_reject =
        parse_fact_sheet("- F1: Ships in May\n  - Source: roadmap\n  - Status: draft\n")
            .expect("sibling child draft");
    assert!(sibling_reject.facts.is_empty());
    assert_eq!(sibling_reject.rejected[0].id, "F1");

    let first_child_reject =
        parse_fact_sheet("- F1: Ships in May\n  - Status: draft\n  - Source: roadmap\n")
            .expect("first child draft");
    assert!(first_child_reject.facts.is_empty());
    assert_eq!(first_child_reject.rejected[0].id, "F1");

    let nested_after_sibling =
        parse_fact_sheet("- F1: Published\n  - Source: ok\n  - Draft\n    - F2: Pending\n")
            .expect("nested fact after sibling child");
    assert_eq!(
        nested_after_sibling.facts.keys().collect::<Vec<_>>(),
        vec!["F1"]
    );
    assert_eq!(nested_after_sibling.rejected.len(), 1);
    assert_eq!(nested_after_sibling.rejected[0].id, "F2");
}

#[test]
fn finding2_wrapped_lead_paragraphs_evaluate_full_text() {
    let wrapped = parse_fact_sheet("Draft figures\nfor next quarter:\n- F1: Revenue doubled\n")
        .expect("wrapped lead");
    assert!(wrapped.facts.is_empty());
    assert_eq!(wrapped.rejected[0].id, "F1");
    assert!(wrapped.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1") && m.contains("draft")));

    let cross_phrase = parse_fact_sheet("Not\nyet confirmed:\n- F1: Revenue doubled\n")
        .expect("cross-line lead phrase");
    assert!(cross_phrase.facts.is_empty());
    assert_eq!(cross_phrase.rejected[0].id, "F1");
    assert!(cross_phrase.rejected[0]
        .rejected_marker
        .as_deref()
        .is_some_and(|m| m.contains("line 1") && m.contains("not yet confirmed")));
}

#[test]
fn finding3_four_space_indented_heading_does_not_clear_rejected_heading() {
    let indented =
        parse_fact_sheet("# Draft\n\n    # Approved\n\nF1: Pending\n").expect("indented heading");
    assert!(indented.facts.is_empty());
    assert_eq!(indented.rejected[0].id, "F1");

    let three_space =
        parse_fact_sheet("# Draft\n\n   # Approved\n\nF1: Clean\n").expect("three-space heading");
    assert_eq!(three_space.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(three_space.rejected.is_empty());
}

#[test]
fn finding4_nested_table_fact_consumes_grouping_without_rejecting_outer_fact() {
    let doc = "- F1: Published\n  - Draft\n    | ID | Claim | Source |\n    | --- | --- | --- |\n    | F2 | Pending | deck |\n";
    let sheet = parse_fact_sheet(doc).expect("nested table fact");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert_eq!(sheet.rejected.len(), 1);
    assert_eq!(sheet.rejected[0].id, "F2");
}

#[test]
fn finding5_thematic_break_clears_lead_scope_before_continuation() {
    let doc = "Draft:\n- F1: Old\n***\n- F2: Approved\n";
    let sheet = parse_fact_sheet(doc).expect("thematic break");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(sheet.rejected.len(), 1);
    assert_eq!(sheet.rejected[0].id, "F1");
    assert!(!sheet.rejected[0].text.contains("***"));
}

#[test]
fn v2_finding1_child_bullet_continuation_markers_and_nested_facts() {
    let doc = "- F1: Alpha\n  - Status:\n    unverified\n";
    let sheet = parse_fact_sheet(doc).expect("child continuation");
    assert!(sheet.facts.is_empty());
    assert_eq!(sheet.rejected[0].id, "F1");

    let wrapped = "- F1: Alpha\n  - Status: not\n    verified\n";
    let wrapped_sheet = parse_fact_sheet(wrapped).expect("wrapped child phrase");
    assert!(wrapped_sheet.facts.is_empty());
    assert_eq!(wrapped_sheet.rejected[0].id, "F1");

    let nested = "- F1: Alpha\n  - Note:\n    draft\n    - F2: Pending\n";
    let nested_sheet = parse_fact_sheet(nested).expect("nested under child continuation");
    assert_eq!(nested_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert_eq!(nested_sheet.rejected.len(), 1);
    assert_eq!(nested_sheet.rejected[0].id, "F2");
}

#[test]
fn v2_finding2_comments_on_child_bullets_keep_parent_owner_only() {
    let child = "- F1: Alpha\n  - Source: report <!-- draft -->\n";
    let sheet = parse_fact_sheet(child).expect("child comment");
    assert!(sheet.facts.is_empty());
    assert_eq!(sheet.rejected[0].id, "F1");

    let sibling = "- F1: Alpha\n- Note <!-- draft -->\n";
    let sib_sheet = parse_fact_sheet(sibling).expect("sibling comment");
    assert_eq!(sib_sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert!(sib_sheet.rejected.is_empty());
}

#[test]
fn v2_finding3_top_level_fence_allows_subsequent_lead_label() {
    let doc = "- F1: Alpha\n```\ncode\n```\nDraft:\n- F2: Pending\n";
    let sheet = parse_fact_sheet(doc).expect("fence before lead label");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F1"]);
    assert_eq!(sheet.rejected.len(), 1);
    assert_eq!(sheet.rejected[0].id, "F2");
}

#[test]
fn v2_finding4_long_paragraph_evaluates_once_in_linear_time() {
    let mut doc = "Draft\n".to_owned();
    doc.push_str(&"plain filler line\n".repeat(5_000));
    doc.push_str("- F1: Revenue\n");
    let start = std::time::Instant::now();
    let sheet = parse_fact_sheet(&doc).expect("long paragraph");
    assert!(
        start.elapsed().as_millis() < 500,
        "too slow: {:?}",
        start.elapsed()
    );
    assert!(sheet.facts.is_empty());
    assert_eq!(sheet.rejected[0].id, "F1");
}

#[test]
fn v3_finding1_heading_or_break_after_post_fence_draft_still_rejects_fact() {
    let heading = "- F1: Alpha\n```\ncode\n```\nDraft\n## Next\n- F2: Clean\n";
    let sheet = parse_fact_sheet(heading).expect("post-fence heading");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(sheet.rejected[0].id, "F1");

    let brk = "- F1: Alpha\n```\ncode\n```\nDraft\n***\n- F2: Clean\n";
    let brk_sheet = parse_fact_sheet(brk).expect("post-fence thematic break");
    assert_eq!(brk_sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(brk_sheet.rejected[0].id, "F1");
}

#[test]
fn v3_finding2_comments_on_post_fence_continuations_reject_preceding_fact() {
    let inline = "- F1: Alpha\n```\ncode\n```\nAdditional details <!-- draft -->\n## Next\n";
    let sheet = parse_fact_sheet(inline).expect("post-fence inline comment");
    assert!(sheet.facts.is_empty());
    assert_eq!(sheet.rejected[0].id, "F1");

    let multiline = "- F1: Alpha\n```\ncode\n```\nAdditional details <!-- not\nverified -->\n";
    let ml_sheet = parse_fact_sheet(multiline).expect("post-fence multiline comment");
    assert!(ml_sheet.facts.is_empty());
    assert_eq!(ml_sheet.rejected[0].id, "F1");
}

#[test]
fn v3_finding3_list_scoped_lead_label_does_not_leak_across_sibling_groups() {
    let doc = "- Group A\n  Draft:\n  - F1: First\n- Group B\n  - F2: Second\n";
    let sheet = parse_fact_sheet(doc).expect("group-scoped lead");
    assert_eq!(sheet.facts.keys().collect::<Vec<_>>(), vec!["F2"]);
    assert_eq!(sheet.rejected.len(), 1);
    assert_eq!(sheet.rejected[0].id, "F1");
}

#[test]
fn m1_m2_m3_hyphens_tbd_short_comments_and_new_markers() {
    let short1 = parse_fact_sheet("<!-->\n## Not approved\nF1: Pending\n").expect("short <!-->");
    assert!(short1.facts.is_empty());
    assert_eq!(short1.rejected[0].id, "F1");

    let short2 = parse_fact_sheet("<!--->\n## Not approved\nF1: Pending\n").expect("short <!--->");
    assert!(short2.facts.is_empty());
    assert_eq!(short2.rejected[0].id, "F1");

    let doc =
        "F1: un\u{2011}verified\nF2: not\u{2010}verified\nF3: T.B.D.\nF4: drafts\nF5: estimation\n";
    let sheet = parse_fact_sheet(doc).expect("m1 and m3 markers");
    assert!(sheet.facts.is_empty());
    assert_eq!(sheet.rejected.len(), 5);
}
