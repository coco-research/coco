//! Offline grounding, superlative, imprecise-amount (P2b), growth-claim, preamble, and length checks (P1-P8).
//!
//! Known limit: units are not compared ("50%" against "50 teams"). A person still reads every post.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub use super::claim_words::{
    find_grounded_claim_words, find_growth_claims, strip_structural_title_prefix,
};
use super::gap_scan::extract_needs_source_gaps;
use super::numbers::{find_mixed_script_words, scan_numbers, NumericValue};
use super::parse::{escape_display_text, FactEntry, FactSheet, PlatformLimits, StaleLimitWarning};
use super::plan_parse::SocialPlan;

/// Overall verdict for a verified social plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanStatus {
    Pass,
    Violations,
    OpenGaps,
}

impl PlanStatus {
    /// Return the process exit code (`0` pass, `1` violations, `3` open gaps).
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Violations => 1,
            Self::OpenGaps => 3,
        }
    }
}

/// Specific verification rule violated by a social plan.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ViolationKind {
    NonAsciiNumeric,
    StyledLetters,
    LookalikeNumber,
    UngroundedNumber,
    NumberOverflow,
    MissingCitation,
    RejectedFact,
    UnknownFact,
    UngroundedSuperlative,
    MixedScriptWord,
    GrowthClaim,
    MissingPlatform,
    UnknownPlatform,
    LengthExceeded,
}

impl fmt::Display for ViolationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonAsciiNumeric => "non-ascii-numeric",
            Self::StyledLetters => "styled-letters",
            Self::LookalikeNumber => "lookalike-number",
            Self::UngroundedNumber => "ungrounded-number",
            Self::NumberOverflow => "number-overflow",
            Self::MissingCitation => "missing-citation",
            Self::RejectedFact => "rejected-fact",
            Self::UnknownFact => "unknown-fact",
            Self::UngroundedSuperlative => "ungrounded-superlative",
            Self::MixedScriptWord => "mixed-script-word",
            Self::GrowthClaim => "growth-claim",
            Self::MissingPlatform => "missing-platform",
            Self::UnknownPlatform => "unknown-platform",
            Self::LengthExceeded => "length-exceeded",
        })
    }
}

/// Single refusal emitted while verifying a plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Violation {
    pub kind: ViolationKind,
    pub scope: String,
    pub line: usize,
    pub message: String,
}

/// Post marked `No claim: yes`, surfaced for human review even when checks pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NoClaimPost {
    pub index: usize,
    pub title: String,
    pub line: usize,
}

/// Open `[NEEDS SOURCE: ...]` marker preserved for distinct non-zero exit status (P8).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenGap {
    pub post_index: usize,
    pub line: usize,
    pub description: String,
}

/// Full offline verification report produced for a social plan.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ValidationReport {
    pub violations: Vec<Violation>,
    pub no_claim_posts: Vec<NoClaimPost>,
    pub open_gaps: Vec<OpenGap>,
    pub stale_warnings: Vec<StaleLimitWarning>,
}

impl ValidationReport {
    /// Compute the overall verdict (`Violations` takes precedence over `OpenGaps`).
    pub fn status(&self) -> PlanStatus {
        if !self.violations.is_empty() {
            PlanStatus::Violations
        } else if !self.open_gaps.is_empty() {
            PlanStatus::OpenGaps
        } else {
            PlanStatus::Pass
        }
    }

    /// Return the exit code matching [`Self::status`].
    pub fn exit_code(&self) -> u8 {
        self.status().exit_code()
    }

    /// Format a readable plain-text summary of violations, gaps, `No claim` posts, and warnings.
    pub fn format_summary(&self) -> String {
        let mut lines = Vec::new();
        for warning in &self.stale_warnings {
            lines.push(format!(
                "warning: {}",
                escape_display_text(&warning.message)
            ));
        }
        for post in &self.no_claim_posts {
            lines.push(format!(
                "no-claim: post {} (line {}): {}",
                post.index,
                post.line,
                escape_display_text(&post.title)
            ));
        }
        for gap in &self.open_gaps {
            let scope = if gap.post_index == 0 {
                "preamble".to_owned()
            } else {
                format!("post {}", gap.post_index)
            };
            lines.push(format!(
                "open-gap: {scope} (line {}): [NEEDS SOURCE: {}]",
                gap.line,
                escape_display_text(&gap.description)
            ));
        }
        for violation in &self.violations {
            lines.push(format!(
                "violation [{}] {} (line {}): {}",
                violation.kind,
                escape_display_text(&violation.scope),
                violation.line,
                escape_display_text(&violation.message)
            ));
        }
        lines.join("\n")
    }
}

/// Verify a parsed social plan against verified facts and platform limits (P1-P8, P2b, N1-N2).
pub fn verify_social_plan(
    plan: &SocialPlan,
    facts: &FactSheet,
    limits: &PlatformLimits,
) -> ValidationReport {
    let mut report = ValidationReport {
        stale_warnings: limits.stale_warnings.clone(),
        ..ValidationReport::default()
    };
    let rejected_by_id: BTreeMap<&str, &FactEntry> = facts
        .rejected
        .iter()
        .map(|entry| (entry.id.as_str(), entry))
        .collect();
    let empty_numbers = BTreeSet::new();
    let empty_claim_words = BTreeSet::new();

    if let Some(preamble) = &plan.preamble {
        check_text_grounding(
            &preamble.text,
            "preamble",
            preamble.line,
            &empty_numbers,
            &empty_claim_words,
            &mut report.violations,
        );
        for description in extract_needs_source_gaps(&preamble.text) {
            report.open_gaps.push(OpenGap {
                post_index: 0,
                line: preamble.line,
                description,
            });
        }
    }

    for post in &plan.posts {
        let scope = format!("post {}", post.index);
        let mut verified_facts = Vec::new();
        for fact_id in &post.cited_fact_ids {
            if let Some(entry) = facts.facts.get(fact_id) {
                verified_facts.push(entry);
            } else if let Some(rejected) = rejected_by_id.get(fact_id.as_str()) {
                let reason = rejected.rejected_marker.as_deref().unwrap_or("rejected");
                report.violations.push(Violation {
                    kind: ViolationKind::RejectedFact,
                    scope: scope.clone(),
                    line: post.line,
                    message: format!(
                        "cited fact \"{}\" was rejected (marker: \"{}\")",
                        escape_display_text(fact_id),
                        escape_display_text(reason)
                    ),
                });
            } else {
                report.violations.push(Violation {
                    kind: ViolationKind::UnknownFact,
                    scope: scope.clone(),
                    line: post.line,
                    message: format!(
                        "cited fact \"{}\" does not exist",
                        escape_display_text(fact_id)
                    ),
                });
            }
        }

        if post.no_claim {
            report.no_claim_posts.push(NoClaimPost {
                index: post.index,
                title: post.title.clone(),
                line: post.line,
            });
        } else if verified_facts.is_empty() {
            report.violations.push(Violation {
                kind: ViolationKind::MissingCitation,
                scope: scope.clone(),
                line: post.line,
                message: "post must cite at least one verified fact or set 'No claim: yes'"
                    .to_owned(),
            });
        }

        let mut allowed_numbers = BTreeSet::new();
        let mut allowed_claim_words = BTreeSet::new();
        for fact in &verified_facts {
            for claim in scan_numbers(&fact.text).values {
                allowed_numbers.insert(claim.value);
            }
            for word in find_grounded_claim_words(&fact.text) {
                allowed_claim_words.insert(word);
            }
        }

        let checked_title = strip_structural_title_prefix(&post.title);
        let mut seen_growth = BTreeSet::new();
        if !checked_title.is_empty() {
            let title_scope = format!("{scope} title");
            seen_growth.extend(check_text_grounding(
                checked_title,
                &title_scope,
                post.line,
                &allowed_numbers,
                &allowed_claim_words,
                &mut report.violations,
            ));
        }

        seen_growth.extend(check_text_grounding(
            &post.body,
            &scope,
            post.line,
            &allowed_numbers,
            &allowed_claim_words,
            &mut report.violations,
        ));
        if !checked_title.is_empty() {
            let combined = format!("{checked_title}\n{}", post.body);
            for claim in find_growth_claims(&combined) {
                if seen_growth.insert(claim.clone()) {
                    report.violations.push(Violation {
                        kind: ViolationKind::GrowthClaim,
                        scope: scope.clone(),
                        line: post.line,
                        message: format!(
                            "forbidden growth promise \"{}\" across title and body",
                            escape_display_text(&claim)
                        ),
                    });
                }
            }
        }

        match post.platform.as_deref() {
            None => report.violations.push(Violation {
                kind: ViolationKind::MissingPlatform,
                scope: scope.clone(),
                line: post.line,
                message: "post is missing a Platform field".to_owned(),
            }),
            Some(platform) => match limits.limits.get(platform) {
                None => report.violations.push(Violation {
                    kind: ViolationKind::UnknownPlatform,
                    scope: scope.clone(),
                    line: post.line,
                    message: format!(
                        "platform \"{}\" is missing from verified limits",
                        escape_display_text(platform)
                    ),
                }),
                Some(limit) if post.raw_body_len > limit.char_limit => {
                    report.violations.push(Violation {
                        kind: ViolationKind::LengthExceeded,
                        scope: scope.clone(),
                        line: post.line,
                        message: format!(
                            "raw body length {} exceeds {platform} limit {}",
                            post.raw_body_len, limit.char_limit
                        ),
                    });
                }
                Some(_) => {}
            },
        }

        for description in &post.needs_source_gaps {
            report.open_gaps.push(OpenGap {
                post_index: post.index,
                line: post.line,
                description: description.clone(),
            });
        }
    }

    report
}

fn check_text_grounding(
    text: &str,
    scope: &str,
    line: usize,
    allowed_numbers: &BTreeSet<NumericValue>,
    allowed_claim_words: &BTreeSet<String>,
    violations: &mut Vec<Violation>,
) -> Vec<String> {
    let scan = scan_numbers(text);
    for bad in scan.non_ascii_numerics {
        violations.push(Violation {
            kind: ViolationKind::NonAsciiNumeric,
            scope: scope.to_owned(),
            line,
            message: format!(
                "non-ASCII numeric character U+{:04X} is not allowed",
                bad.code_point
            ),
        });
    }
    for word in scan.styled_words {
        violations.push(Violation {
            kind: ViolationKind::StyledLetters,
            scope: scope.to_owned(),
            line,
            message: format!(
                "word \"{}\" uses styled letters, write it plainly",
                escape_display_text(&word)
            ),
        });
    }
    for hit in scan.lookalike_numbers {
        violations.push(Violation {
            kind: ViolationKind::LookalikeNumber,
            scope: scope.to_owned(),
            line,
            message: format!(
                "word \"{}\" uses look-alike letters for \"{}\"",
                escape_display_text(&hit.word),
                escape_display_text(&hit.folded)
            ),
        });
    }
    for phrase in scan.overflow_phrases {
        violations.push(Violation {
            kind: ViolationKind::NumberOverflow,
            scope: scope.to_owned(),
            line,
            message: format!(
                "numeric phrase overflows safe bounds: \"{}\"",
                escape_display_text(&phrase)
            ),
        });
    }
    let mut seen_numbers = BTreeSet::new();
    for claim in scan.values {
        if !allowed_numbers.contains(&claim.value) && seen_numbers.insert(claim.value.clone()) {
            violations.push(Violation {
                kind: ViolationKind::UngroundedNumber,
                scope: scope.to_owned(),
                line,
                message: format!(
                    "number \"{}\" (value {}) is not grounded in any cited verified fact",
                    escape_display_text(&claim.raw),
                    claim.value
                ),
            });
        }
    }

    for word in find_grounded_claim_words(text) {
        if !allowed_claim_words.contains(&word) {
            violations.push(Violation {
                kind: ViolationKind::UngroundedSuperlative,
                scope: scope.to_owned(),
                line,
                message: format!(
                    "claim word \"{}\" is not grounded in any cited verified fact",
                    escape_display_text(&word)
                ),
            });
        }
    }

    for mixed in find_mixed_script_words(text) {
        violations.push(Violation {
            kind: ViolationKind::MixedScriptWord,
            scope: scope.to_owned(),
            line,
            message: format!(
                "word \"{}\" mixes Unicode scripts ({:?})",
                escape_display_text(&mixed.word),
                mixed.scripts
            ),
        });
    }

    let growth = find_growth_claims(text);
    for claim in &growth {
        violations.push(Violation {
            kind: ViolationKind::GrowthClaim,
            scope: scope.to_owned(),
            line,
            message: format!(
                "forbidden growth promise \"{}\"",
                escape_display_text(claim)
            ),
        });
    }
    growth
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social_plan::parse::{parse_fact_sheet, parse_platform_limits, CalendarDate};
    use crate::social_plan::plan_parse::parse_social_plan;

    const TODAY: CalendarDate = CalendarDate {
        year: 2026,
        month: 5,
        day: 15,
    };

    fn sample_facts() -> FactSheet {
        parse_fact_sheet(
            "\
- [F1] Cold builds take 14 seconds across 10 teams.
- [F2] Cut memory usage by -14 percent for 10,000 teams.
- [F3] The fastest local build mode with two dozen presets.
- [F4] Only verified number one release checklist.
- [F5] UNVERIFIED: 99% faster across every bank.
- [F6] Latency dropped to 0.5 seconds (double throughput, triple retries).
- [F7] Guaranteed uptime of 100 percent.
- [F8] Hundreds of teams saw tenfold speedups, twice the cache hits, zero regressions, and one percent overhead.
",
        )
        .expect("facts parse")
    }

    fn sample_limits() -> PlatformLimits {
        parse_platform_limits(
            "\
| platform | max_chars | verified_date | source_url |
| --- | ---: | --- | --- |
| x | 280 | 2026-01-15 | https://developer.x.com/en/docs |
| bluesky | 300 | 2026-01-15 | https://docs.bsky.app/docs |
| linkedin | 3000 | 2025-01-10 | https://learn.microsoft.com/en-us/linkedin |
",
            TODAY,
        )
        .expect("limits parse")
    }

    fn verify(plan_md: &str) -> ValidationReport {
        let plan = parse_social_plan(plan_md).expect("plan parses");
        verify_social_plan(&plan, &sample_facts(), &sample_limits())
    }

    #[test]
    fn p1_through_p8_p2b_and_n1_n2_table_test() {
        struct Case {
            name: &'static str,
            plan: &'static str,
            want_status: PlanStatus,
            want_kinds: &'static [ViolationKind],
            want_no_claim: usize,
            want_gaps: usize,
        }

        let cases = [
            Case {
                name: "clean grounded post with one free",
                plan: "# Social Launch Plan\n\n## Post 1: Release Day\nPlatform: x\nSources: F1\n\nOne day left. Cold builds take fourteen seconds for 10 teams. [F1]\n",
                want_status: PlanStatus::Pass,
                want_kinds: &[],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p1 non-ascii digits refused",
                plan: "## Post 1: Digits\nPlatform: x\nSources: F1\n\nTakes \u{FF11}\u{FF14}s and \u{2460} step. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::NonAsciiNumeric],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "n1 glued scale exaggeration 10k teams against 10 teams refused",
                plan: "## Post 1: Scale\nPlatform: x\nSources: F1\n\nUsed by 10k teams today. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::UngroundedNumber],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "n2 styled letters and cyrillic lookalike refused",
                plan: "## Post 1: Obfuscated\nPlatform: bluesky\nNo claim: yes\n\n\u{1D41F}\u{1D422}\u{1D41F}\u{1D42D}\u{1D432} and \u{0455}\u{0456}\u{0445} teams.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::StyledLetters, ViolationKind::LookalikeNumber],
                want_no_claim: 1,
                want_gaps: 0,
            },
            Case {
                name: "n2 plain russian and greek no-claim post allowed",
                plan: "## Post 1: Multilingual\nPlatform: bluesky\nNo claim: yes\n\nМы запустили новую версию вчера. Κυκλοφορήσαμε τη νέα έκδοση.\n",
                want_status: PlanStatus::Pass,
                want_kinds: &[],
                want_no_claim: 1,
                want_gaps: 0,
            },
            Case {
                name: "p2 word numbers grounded vs ungrounded",
                plan: "## Post 1: Words\nPlatform: x\nSources: F2, F3\n\nTen thousand teams and two dozen presets. [F2, F3]\n\n## Post 2: Bad Words\nPlatform: x\nSources: F1\n\nNine seconds to launch. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::UngroundedNumber],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p2b imprecise amounts grounded vs ungrounded",
                plan: "## Post 1: Grounded P2b\nPlatform: x\nSources: F8\n\nHundreds saw ten-fold gains, twice the hits, zero regressions, and one% overhead. [F8]\n\n## Post 2: Ungrounded P2b\nPlatform: x\nSources: F1\n\nThousands of teams, a third faster, one point better. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::UngroundedSuperlative],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p2 half double triple grounded",
                plan: "## Post 1: Multipliers\nPlatform: x\nSources: F6\n\nHalf a second, double throughput, triple retries. [F6]\n",
                want_status: PlanStatus::Pass,
                want_kinds: &[],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p3 missing citation refused",
                plan: "## Post 1: Uncited\nPlatform: x\n\nThe fastest tool on the market, used by every bank.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::MissingCitation,
                    ViolationKind::UngroundedSuperlative,
                ],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p3 rejected and unknown citations refused",
                plan: "## Post 1: Rejected\nPlatform: x\nSources: F5\n\nClaimed fast. [F5]\n\n## Post 2: Unknown\nPlatform: x\nSources: F99\n\nClaimed. [F99]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::RejectedFact,
                    ViolationKind::UnknownFact,
                    ViolationKind::MissingCitation,
                ],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p3 no-claim clean recorded and bad no-claim refused",
                plan: "## Post 1: Event\nPlatform: bluesky\nNo claim: yes\n\nDoors open one evening.\n\n## Post 2: Sneaky\nPlatform: bluesky\nNo claim: yes\n\nNine seconds and the best app.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::UngroundedNumber,
                    ViolationKind::UngroundedSuperlative,
                ],
                want_no_claim: 2,
                want_gaps: 0,
            },
            Case {
                name: "p4 superlatives grounded vs ungrounded",
                plan: "## Post 1: Grounded\nPlatform: x\nSources: F3, F4\n\nThe fastest, only, number one checklist. [F3, F4]\n\n## Post 2: Ungrounded\nPlatform: x\nSources: F1\n\nThe best leading tool for all teams. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::UngroundedSuperlative],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p5 obfuscated growth words and mixed script refused",
                plan: "## Post 1: Evasion\nPlatform: bluesky\nNo claim: yes\n\nReady to go-viral, go **viral**, go_viral, g\u{200B}o viral, v-i-r-a-l, g-o-v-i-r-a-l, g\u{043E} viral, v\u{0456}ral, we guarantee more followers, and grow overnight.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::MixedScriptWord, ViolationKind::GrowthClaim],
                want_no_claim: 1,
                want_gaps: 0,
            },
            Case {
                name: "p5 guaranteed uptime without growth target allowed",
                plan: "## Post 1: Uptime\nPlatform: x\nSources: F7\n\nGuaranteed uptime of 100 percent. [F7]\n",
                want_status: PlanStatus::Pass,
                want_kinds: &[],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p5 guarantee split across title and body refused",
                plan: "## Post 1: Guaranteed\nPlatform: x\nNo claim: yes\n\nMore followers today.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::GrowthClaim],
                want_no_claim: 1,
                want_gaps: 0,
            },
            Case {
                name: "p6 minus sign in body and title must match exact sign",
                plan: "## Post 1: Negative Grounded\nPlatform: x\nSources: F2\n\nMemory changed by \u{2212}14 percent. [F2]\n\n## Post 1 -14 seconds\nPlatform: x\nSources: F1\n\nCold builds are quick. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::UngroundedNumber],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p7 title 99% and preamble checked",
                plan: "# Best Plan 2026\n\nPreamble guarantees viral reach and 99% savings.\n\n## Post 99% faster\nPlatform: x\nSources: F1\n\nCold builds are quick. [F1]\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::UngroundedNumber,
                    ViolationKind::UngroundedSuperlative,
                    ViolationKind::GrowthClaim,
                ],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p8 open gap returns distinct exit code 3",
                plan: "## Post 1: Gap\nPlatform: x\nSources: F1\n\n[NEEDS SOURCE: launch date] Cold builds take 14s. [F1]\n",
                want_status: PlanStatus::OpenGaps,
                want_kinds: &[],
                want_no_claim: 0,
                want_gaps: 1,
            },
            Case {
                name: "preamble gap reported with open gaps exit code 3",
                plan: "Intro [NEEDS SOURCE: who]\n\n## Post 1: Clean\nPlatform: x\nSources: F1\n\nCold builds take 14s. [F1]\n",
                want_status: PlanStatus::OpenGaps,
                want_kinds: &[],
                want_no_claim: 0,
                want_gaps: 1,
            },
            Case {
                name: "claims inside backtick and tilde fences are still checked",
                plan: "## Post 1: Fenced\nPlatform: x\nSources: F1\n\n```\nWe cut latency by 99% and are the best.\n```\n~~~\nGuaranteed viral growth.\n~~~\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::UngroundedNumber,
                    ViolationKind::UngroundedSuperlative,
                    ViolationKind::GrowthClaim,
                ],
                want_no_claim: 0,
                want_gaps: 0,
            },
            Case {
                name: "p8 needs source counts toward platform length limit",
                plan: "",
                want_status: PlanStatus::Violations,
                want_kinds: &[ViolationKind::LengthExceeded],
                want_no_claim: 0,
                want_gaps: 1,
            },
            Case {
                name: "p8 missing and unknown platform refused",
                plan: "## Post 1: No Platform\nNo claim: yes\n\nHello.\n\n## Post 2: Unknown Platform\nPlatform: mastodon\nNo claim: yes\n\nHello.\n",
                want_status: PlanStatus::Violations,
                want_kinds: &[
                    ViolationKind::MissingPlatform,
                    ViolationKind::UnknownPlatform,
                ],
                want_no_claim: 2,
                want_gaps: 0,
            },
        ];

        for case in cases {
            let owned_plan;
            let plan_text = if case.name == "p8 needs source counts toward platform length limit" {
                let padding = "a".repeat(250);
                owned_plan = format!(
                    "## Post 1: Too Long\nPlatform: x\nSources: F1\n\n[NEEDS SOURCE: {padding}] 14s cold builds. [F1]\n"
                );
                &owned_plan
            } else {
                case.plan
            };
            let report = verify(plan_text);
            assert_eq!(report.status(), case.want_status, "{}", case.name);
            assert_eq!(
                report.exit_code(),
                case.want_status.exit_code(),
                "{}",
                case.name
            );
            assert_eq!(
                report.no_claim_posts.len(),
                case.want_no_claim,
                "{}",
                case.name
            );
            assert_eq!(report.open_gaps.len(), case.want_gaps, "{}", case.name);
            for kind in case.want_kinds {
                assert!(
                    report.violations.iter().any(|v| v.kind == *kind),
                    "{}: missing {kind:?} in {:?}",
                    case.name,
                    report.violations
                );
            }
        }
    }

    #[test]
    fn summary_formats_styled_letters_rejected_reason_and_stale_warning() {
        let styled = verify(
            "## Post 1: Styled\nPlatform: x\nNo claim: yes\n\n\u{FF46}\u{FF49}\u{FF46}\u{FF54}\u{FF59} percent.\n",
        );
        assert!(styled
            .format_summary()
            .contains("styled letters, write it plainly"));

        let report = verify(
            "## Post 1: Stale And Rejected\nPlatform: linkedin\nSources: F5\n\nUpdate. [F5]\n",
        );
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.kind == ViolationKind::RejectedFact && v.message.contains("unverified")),
            "{:?}",
            report.violations
        );
        assert_eq!(report.stale_warnings.len(), 1);
        assert_eq!(report.stale_warnings[0].platform, "linkedin");
        assert!(report.format_summary().contains("rejected-fact"));
    }
}
