//! Unit tests for the bounded reader, fence tracker, dates, and platform limits parser.
#![forbid(unsafe_code)]

use super::*;
use std::path::PathBuf;

const TODAY: CalendarDate = CalendarDate {
    year: 2026,
    month: 5,
    day: 15,
};

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fence_state_requires_matching_delimiter_length_and_blank_tail() {
    let mut fence = FenceState::default();
    assert!(!fence.step("```inline```"));
    assert!(!fence.is_open());

    assert!(fence.step("````markdown"));
    assert!(fence.is_open());
    assert!(!fence.step("```"));
    assert!(!fence.step("~~~~"));
    assert!(!fence.step("````extra"));
    assert!(fence.is_open());
    assert!(fence.step("````   "));
    assert!(!fence.is_open());

    assert!(fence.step("   ```markdown"));
    assert!(fence.is_open());
    assert!(!fence.step("    ```"));
    assert!(!fence.step("\t```"));
    assert!(!fence.step("```\u{00A0}"));
    assert!(fence.is_open());
    assert!(fence.step("```"));
    assert!(!fence.is_open());
}

#[test]
fn platform_limits_validate_grouping_authority_dates_and_staleness() {
    let hdr = "| platform | max_chars | verified_date | source_url |\n| --- | ---: | --- | --- |\n";
    let valid = "| source_url | platform | verified_date | max_chars |\n| --- | --- | --- | ---: |\n| [Docs](https://developer.x.com:443/en/docs) | X | 2026-01-15 | 280 |\n| https://docs.bsky.app/docs | Bluesky | 2025-05-15 | 3,000 |\n| https://learn.microsoft.com/en-us/linkedin | LinkedIn | 2025-05-14 | 1,000,000 |\n| https://help.instagram.com/threads | Threads | 2016-03-01 | 500 |\n";
    let parsed = parse_platform_limits(valid, TODAY).expect("valid table");
    assert_eq!(parsed.limits["x"].char_limit, 280);
    assert_eq!(parsed.limits["bluesky"].char_limit, 3000);
    assert_eq!(parsed.limits["linkedin"].char_limit, 1_000_000);
    let stale: Vec<_> = parsed.stale_warnings.iter().map(|w| &*w.platform).collect();
    assert_eq!(stale, vec!["linkedin", "threads"]);
    let leap = CalendarDate::parse_iso("2024-02-29").unwrap();
    assert_eq!(leap.twelve_months_prior().to_string(), "2023-02-28");

    let bad_row = |limit: &str, date: &str, url: &str| {
        let doc = format!("{hdr}| x | {limit} | {date} | {url} |\n");
        parse_platform_limits(&doc, TODAY).is_err()
    };
    for l in ["28,0", "2,,80", ",280", "280,", "1234,567", "0", "0,000"] {
        assert!(bad_row(l, "2026-01-15", "https://example.com/docs"), "{l}");
    }
    for u in [
        "http://example.com/docs",
        "https://example.com@/",
        "https://user:pass@example.com/docs",
        "https://example.com:invalid/docs",
        "https://example.com:0/docs",
        "https://example.com:65536/docs",
        "https://example.com:/docs",
        "https://example.com:443:80/docs",
        "https://example..com/docs",
        "https://-bad.com/docs",
        "https://localhost/docs",
        "https://example.com/docs\u{200B}",
    ] {
        assert!(bad_row("280", "2026-01-15", u), "{u}");
    }
    let cred_doc = format!("{hdr}| x | 280 | 2026-01-15 | https://user:pass@example.com/docs |\n");
    let cred_err = parse_platform_limits(&cred_doc, TODAY).unwrap_err();
    assert!(!cred_err.contains("pass"), "credential leaked: {cred_err}");
    for d in ["2099-05-01", "2026-02-30", "2025-02-29"] {
        assert!(bad_row("280", d, "https://example.com/docs"), "{d}");
    }
}

#[test]
fn platform_limits_strip_bom_and_reject_lone_cr_and_unclosed_fence() {
    let today = CalendarDate::parse_iso("2027-01-02").expect("valid date");
    let bom_limits = parse_platform_limits(
        "\u{feff}| Platform | Max Chars | Verified Date | Source URL |\n| --- | --- | --- | --- |\n| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n",
        today,
    )
    .expect("BOM stripped in limits");
    assert!(bom_limits.limits.contains_key("x"));
    assert!(parse_platform_limits(
        "| x | 280 | 2026-12-01 | https://developer.x.com/limits |\r| y | 300 | 2026-12-01 | https://example.com/y |\r",
        today,
    )
    .is_err());
    assert!(parse_platform_limits(
        "| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n```\nunclosed\n",
        today,
    )
    .is_err());

    let indented_code = "    | fake | 999 | 2026-12-01 | https://example.com/fake |\n| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n";
    let parsed_indented =
        parse_platform_limits(indented_code, today).expect("ignores 4-space code");
    assert_eq!(parsed_indented.limits.keys().collect::<Vec<_>>(), vec!["x"]);

    let short_row =
        "| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n| y | 300 | 2026-12-01 |\n";
    assert!(parse_platform_limits(short_row, today).is_err());

    let dup_hdr = "| Platform | Max Chars | Char Limit | Verified Date | Source URL |\n| --- | --- | --- | --- | --- |\n| x | 280 | 500 | 2026-12-01 | https://developer.x.com/limits |\n";
    assert!(parse_platform_limits(dup_hdr, today)
        .unwrap_err()
        .contains("duplicate platform-limits header"));

    let unrelated = "| Max Chars | Char Limit |\n| --- | --- |\n| 10 | 20 |\n\n| Platform | Max Chars | Verified Date | Source URL |\n| --- | --- | --- | --- |\n| x | 280 | 2026-12-01 | https://developer.x.com/limits |\n";
    assert!(parse_platform_limits(unrelated, today)
        .expect("unrelated 2-col table ignored")
        .limits
        .contains_key("x"));
}

#[test]
fn bounded_reader_rejects_bad_utf8_huge_missing_dir_and_symlink() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "coco-s1a-attacker-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).expect("create exclusive temp dir");
    let temp = TempDir(dir);
    assert_eq!(escape_display_text("\x1b"), "<U+001B>");
    let bad = temp.0.join("bad-\u{200B}.md");
    fs::write(&bad, [0xFF, 0x1B, 0x07, 0xFE]).expect("write bad utf8");
    let err = read_bounded_utf8_file(&bad, "--facts").unwrap_err();
    #[cfg(unix)]
    if UNIX_OPEN_FLAGS.is_none() {
        assert!(err.contains("unsupported Unix platform"));
        return;
    }
    assert!(err.to_lowercase().contains("utf-8") && err.contains("<U+200B>"));

    let huge = temp.0.join("huge.md");
    fs::write(&huge, vec![b'a'; MAX_INPUT_FILE_BYTES + 1]).expect("write huge");
    let mut cases = vec![
        (huge, "max size"),
        (temp.0.join("missing.md"), "open"),
        (temp.0.clone(), "regular file"),
    ];
    #[cfg(unix)]
    {
        let target = temp.0.join("ok.md");
        let link = temp.0.join("link.md");
        fs::write(&target, "hello\n").expect("write target");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        cases.push((link, "symlink"));
        let fifo = temp.0.join("pipe.md");
        let status = std::process::Command::new("/usr/bin/mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo");
        assert!(status.success(), "mkfifo failed");
        cases.push((fifo, "regular file"));
    }
    for (path, needle) in cases {
        let msg = read_bounded_utf8_file(&path, "--facts").unwrap_err();
        assert!(msg.contains(needle), "expected {needle:?} in {msg:?}");
    }
}
