//! Core diff inventory parser, classifiers, path validator, and graph ordering for PR splitting.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Parsed entry from `git diff --numstat -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumstatEntry {
    /// Destination (or current) repository-relative path.
    pub path: String,
    /// Source path for renames and copies.
    pub old_path: Option<String>,
    /// Added line count (`0` for binary files).
    pub add: u64,
    /// Deleted line count (`0` for binary files).
    pub del: u64,
    /// Sum of added and deleted lines (`0` for binary files).
    pub total: u64,
    /// True when git reported `-\t-\t` for binary content.
    pub binary: bool,
}

/// Parsed entry from `git diff --name-status -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameStatusEntry {
    /// Single-letter status code (`A`, `M`, `D`, `R`, `C`, etc.).
    pub status: char,
    /// Full status token as emitted by git (for example `R100`).
    pub raw_status: String,
    /// Destination (or current) repository-relative path.
    pub path: String,
    /// Source path for renames and copies.
    pub old_path: Option<String>,
}

/// Joined per-file diff inventory entry combining status and line counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffEntry {
    /// Single-letter status code (`A`, `M`, `D`, `R`, `C`, etc.).
    pub status: char,
    /// Full status token as emitted by git (for example `R100`).
    pub raw_status: String,
    /// Destination (or current) repository-relative path.
    pub path: String,
    /// Source path for renames and copies.
    pub old_path: Option<String>,
    /// Added line count (`0` for binary files).
    pub add: u64,
    /// Deleted line count (`0` for binary files).
    pub del: u64,
    /// Sum of added and deleted lines (`0` for binary files).
    pub total: u64,
    /// True when git reported `-\t-\t` for binary content.
    pub binary: bool,
}

/// Logical unit category ordered by topological tie-break priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    /// Implementation code unit.
    Code,
    /// Unpaired test unit.
    Test,
    /// Unpaired generated artifact unit.
    Generated,
    /// Documentation unit.
    Docs,
}

/// Minimal graph node metadata used by cycle condensation and topological sorting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphUnit {
    /// Unit category for deterministic ordering.
    pub kind: UnitKind,
    /// Confirmed package scope (empty string for repository root).
    pub package: String,
    /// Logical unit name (usually canonical stem).
    pub name: String,
    /// Lexicographically first path belonging to this unit.
    pub primary_path: String,
}

/// Condensed strongly connected component node in a dependency DAG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedGroup {
    /// Group category (`UnitKind::Code` for multi-unit cycles).
    pub kind: UnitKind,
    /// Confirmed package scope of the group.
    pub package: String,
    /// Group name (`" + "` joined for multi-unit cycles).
    pub name: String,
    /// Lexicographically first path among member units.
    pub primary_path: String,
    /// Original unit indices sorted by `(name, primary_path)`.
    pub members: Vec<usize>,
    /// True when two or more mutually dependent units were merged.
    pub is_cycle: bool,
    /// Names of member units when `is_cycle` is true.
    pub cycle_members: Vec<String>,
}

/// Parse NUL-delimited `git diff --numstat -z` bytes, failing closed on malformed input.
pub fn parse_z_numstat(_raw: &[u8]) -> Result<Vec<NumstatEntry>, String> {
    unimplemented!("pr_split::parse_z_numstat")
}

/// Parse NUL-delimited `git diff --name-status -z` bytes, failing closed on malformed input.
pub fn parse_z_name_status(_raw: &[u8]) -> Result<Vec<NameStatusEntry>, String> {
    unimplemented!("pr_split::parse_z_name_status")
}

/// Join numstat and name-status inventories strictly; reject duplicates or mismatches.
pub fn merge_diff_inventories(
    _numstat: &[NumstatEntry],
    _status: &[NameStatusEntry],
) -> Result<Vec<DiffEntry>, String> {
    unimplemented!("pr_split::merge_diff_inventories")
}

/// Return true if `path` matches test directory or test filename conventions.
pub fn is_test_file(_path: &str) -> bool {
    unimplemented!("pr_split::is_test_file")
}

/// Return true if `path` matches generated lockfile, count, or codegen conventions.
pub fn is_generated_file(_path: &str) -> bool {
    unimplemented!("pr_split::is_generated_file")
}

/// Return true if `path` is a documentation file (excluding `INDEX.md`).
pub fn is_doc_file(_path: &str) -> bool {
    unimplemented!("pr_split::is_doc_file")
}

/// Normalize a code or test filename to its logical module stem.
pub fn canonical_stem(_path: &str) -> String {
    unimplemented!("pr_split::canonical_stem")
}

/// Convert arbitrary text into a lowercase ASCII hyphen slug capped at 32 bytes.
pub fn slugify(_text: &str) -> String {
    unimplemented!("pr_split::slugify")
}

/// Return true if `path` is a safe relative POSIX path with no traversal, NUL, or backslashes.
pub fn is_valid_rel_path(_path: &str) -> bool {
    unimplemented!("pr_split::is_valid_rel_path")
}

/// Compute strongly connected components with sorted member indices using Tarjan's algorithm.
pub fn tarjan_scc(_edges: &[BTreeSet<usize>]) -> Result<Vec<Vec<usize>>, String> {
    unimplemented!("pr_split::tarjan_scc")
}

/// Merge cyclic units deterministically into atomic groups and condense cross-group edges.
pub fn condense_cycles(
    _units: &[GraphUnit],
    _deps: &[BTreeSet<usize>],
) -> Result<(Vec<CondensedGroup>, Vec<BTreeSet<usize>>), String> {
    unimplemented!("pr_split::condense_cycles")
}

/// Return a deterministic topological ordering (prerequisites first), failing closed on cycles.
pub fn topo_order(
    _groups: &[CondensedGroup],
    _deps: &[BTreeSet<usize>],
) -> Result<Vec<usize>, String> {
    unimplemented!("pr_split::topo_order")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(kind: UnitKind, package: &str, name: &str, path: &str) -> GraphUnit {
        GraphUnit {
            kind,
            package: package.to_owned(),
            name: name.to_owned(),
            primary_path: path.to_owned(),
        }
    }

    fn edge_list(specs: &[&[usize]]) -> Vec<BTreeSet<usize>> {
        specs.iter().map(|s| s.iter().copied().collect()).collect()
    }

    #[test]
    fn parses_numstat_name_status_and_merges_valid_records() {
        let ns_raw = b"12\t3\tsrc/a.py\0\
            0\t10\tsrc/obsolete.py\0\
            10\t2\t\0src/legacy.py\0src/modern.py\0\
            5\t0\t\0src/orig.py\0src/copy.py\0\
            -\t-\tassets/icon.png\0\
            1\t4\tsrc/has space\ttab\nline.py\0\
            2\t1\t\0src/old space\t1.py\0src/new\nname.py\0";
        let st_raw = b"M\0src/a.py\0\
            D\0src/obsolete.py\0\
            R100\0src/legacy.py\0src/modern.py\0\
            C100\0src/orig.py\0src/copy.py\0\
            A\0assets/icon.png\0\
            M\0src/has space\ttab\nline.py\0\
            R090\0src/old space\t1.py\0src/new\nname.py\0";
        let ns = parse_z_numstat(ns_raw).unwrap();
        let st = parse_z_name_status(st_raw).unwrap();
        let merged = merge_diff_inventories(&ns, &st).unwrap();
        assert_eq!(merged.len(), 7);
        assert_eq!((merged[0].status, merged[0].total), ('M', 15));
        assert_eq!((merged[1].status, merged[1].del), ('D', 10));
        assert_eq!(merged[2].raw_status, "R100");
        assert_eq!(merged[2].old_path.as_deref(), Some("src/legacy.py"));
        assert_eq!(merged[2].path, "src/modern.py");
        assert_eq!(merged[3].status, 'C');
        assert!(merged[4].binary && merged[4].total == 0);
        assert_eq!(merged[5].path, "src/has space\ttab\nline.py");
        assert_eq!(merged[6].old_path.as_deref(), Some("src/old space\t1.py"));
        assert_eq!(merged[6].path, "src/new\nname.py");
        assert!(parse_z_numstat(b"").unwrap().is_empty());
        assert!(parse_z_name_status(b"").unwrap().is_empty());
    }

    #[test]
    fn diff_parsers_and_merge_fail_closed_on_malformed_inputs() {
        for bad in [
            b"short_malformed_record\0".as_slice(),
            b"-\t5\ta.py\0",
            b"5\t-\ta.py\0",
            b"abc\tdef\ta.py\0",
            b"1\t2\t\0only_old\0",
            b"1\t2\t\0\0new.py\0",
            b"1\t2\t\0old.py\0\0",
            b"1\t2\t\0",
            b"1\t2\t\0\0",
            b"1\t2\t\0\0\0",
            b"18446744073709551615\t1\ta.py\0",
            b"1\t0\tsrc/\xff.py\0",
        ] {
            assert!(parse_z_numstat(bad).is_err(), "expected err for {bad:?}");
        }
        for bad in [
            b"M\0".as_slice(),
            b"R100\0old.py\0",
            b"C100\0\0new.py\0",
            b"A\0\0",
            b"Z\0a.py\0",
            b"Mextra\0a.py\0",
            b"Rbad\0old\0new\0",
            b"M\0\xff.py\0",
        ] {
            assert!(
                parse_z_name_status(bad).is_err(),
                "expected err for {bad:?}"
            );
        }
        let one_ns = parse_z_numstat(b"1\t0\ta.py\0").unwrap();
        let one_st = parse_z_name_status(b"M\0a.py\0").unwrap();
        assert!(merge_diff_inventories(&[], &one_st)
            .unwrap_err()
            .contains("missing --numstat"));
        assert!(merge_diff_inventories(&one_ns, &[])
            .unwrap_err()
            .contains("missing --name-status"));
        let dup_ns = parse_z_numstat(b"1\t0\ta.py\02\t0\ta.py\0").unwrap();
        let dup_st = parse_z_name_status(b"M\0a.py\0M\0a.py\0").unwrap();
        assert!(merge_diff_inventories(&dup_ns, &one_st)
            .unwrap_err()
            .contains("duplicate --numstat"));
        assert!(merge_diff_inventories(&one_ns, &dup_st)
            .unwrap_err()
            .contains("duplicate --name-status"));
        let ren_ns = parse_z_numstat(b"1\t0\t\0old_a.py\0new.py\0").unwrap();
        let ren_st = parse_z_name_status(b"R100\0old_b.py\0new.py\0").unwrap();
        assert!(merge_diff_inventories(&ren_ns, &ren_st).is_err());
    }

    #[test]
    fn classifiers_stem_slug_and_path_validation_match_spec() {
        for p in [
            "tests/test_a.py",
            "src/test/a.rs",
            "pkg/__tests__/a.ts",
            "pkg/spec/a.rb",
            "pkg/specs/a.rb",
            "src/test_foo.py",
            "src/foo_test.py",
            "src/foo_test.go",
            "src/foo_test.rs",
            "src/foo.test.ts",
            "src/foo.spec.js",
        ] {
            assert!(is_test_file(p), "expected test file: {p}");
        }
        for p in ["src/foo.py", "src/testing.py", "src/contest/app.rs"] {
            assert!(!is_test_file(p), "unexpected test file: {p}");
        }
        for p in [
            "Cargo.lock",
            "packages/a/Cargo.lock",
            "docs/asset-counts.json",
            "docs/delivered-counts.json",
            "docs/by-domain/ai.md",
            "api.generated.ts",
            "a.gen.go",
            "foo_pb2.py",
            "foo.pb.go",
            "INDEX.md",
        ] {
            assert!(is_generated_file(p), "expected generated file: {p}");
        }
        assert!(!is_generated_file("src/foo.py") && !is_generated_file("README.md"));
        for p in [
            "README.md",
            "docs/guide.rst",
            "notes.txt",
            "spec.adoc",
            "docs/page.html",
        ] {
            assert!(is_doc_file(p), "expected doc file: {p}");
        }
        for p in ["INDEX.md", "docs/INDEX.md", "src/lib.rs", ".md", "foo."] {
            assert!(!is_doc_file(p), "unexpected doc file: {p}");
        }
        for p in [
            "src/foo.py",
            "tests/test_foo.py",
            "src/foo_test.rs",
            "src/foo_tests.rs",
            "src/foo.spec.ts",
            "src/foo.test.tsx",
            "src/foo.test.js",
            "src/foo.test.jsx",
            "src/foo.spec.js",
            "src/foo.test.py",
            "src/foo.spec.py",
            "tests/test_foo_test.py",
        ] {
            assert_eq!(canonical_stem(p), "foo", "stem mismatch for {p}");
        }
        assert_eq!(canonical_stem("Cargo.toml"), "cargo");
        assert_eq!(canonical_stem(".env"), ".env");
        assert_eq!(slugify("packages/a: Foo__Bar!"), "packages-a-foo-bar");
        assert_eq!(slugify("!!!"), "slice");
        assert_eq!(slugify(""), "slice");
        assert_eq!(slugify("a".repeat(40).as_str()).len(), 32);
        for p in ["src/lib.rs", "README.md", "a/b/c.py"] {
            assert!(is_valid_rel_path(p), "expected valid path: {p}");
        }
        for p in [
            "",
            "/etc/passwd",
            "../a.py",
            "a/../b.py",
            "a/./b.py",
            ".",
            "..",
            "a//b.py",
            "a/",
            "a\0b.py",
            "a\\b.py",
            "\\a.py",
        ] {
            assert!(!is_valid_rel_path(p), "expected invalid path: {p:?}");
        }
    }

    #[test]
    fn tarjan_scc_handles_dag_cycles_disconnected_and_self_loop() {
        assert_eq!(tarjan_scc(&[]).unwrap(), Vec::<Vec<usize>>::new());
        assert_eq!(
            tarjan_scc(&edge_list(&[&[1], &[2], &[]])).unwrap(),
            vec![vec![2], vec![1], vec![0]]
        );
        assert_eq!(
            tarjan_scc(&edge_list(&[&[1], &[0], &[0]])).unwrap(),
            vec![vec![0, 1], vec![2]]
        );
        assert_eq!(
            tarjan_scc(&edge_list(&[&[1], &[2], &[0]])).unwrap(),
            vec![vec![0, 1, 2]]
        );
        let disc = tarjan_scc(&edge_list(&[&[1], &[0], &[], &[4], &[3]])).unwrap();
        assert_eq!(disc, vec![vec![0, 1], vec![2], vec![3, 4]]);
        assert_eq!(tarjan_scc(&edge_list(&[&[0]])).unwrap(), vec![vec![0]]);
        assert!(tarjan_scc(&edge_list(&[&[1]])).is_err());
    }

    #[test]
    fn condense_cycles_and_topo_order_preserve_edges_and_tie_break() {
        let units = vec![
            unit(UnitKind::Code, "", "beta", "src/beta.py"),
            unit(UnitKind::Code, "", "alpha", "src/alpha.py"),
            unit(UnitKind::Code, "", "consumer", "src/consumer.py"),
            unit(UnitKind::Code, "", "base", "src/base.py"),
        ];
        let deps = edge_list(&[&[1], &[0, 3], &[1], &[]]);
        let (groups, gdeps) = condense_cycles(&units, &deps).unwrap();
        assert_eq!(groups.len(), 3);
        let cyc_id = groups.iter().position(|g| g.is_cycle).unwrap();
        let base_id = groups.iter().position(|g| g.name == "base").unwrap();
        let cons_id = groups.iter().position(|g| g.name == "consumer").unwrap();
        assert_eq!(groups[cyc_id].name, "alpha + beta");
        assert_eq!(groups[cyc_id].primary_path, "src/alpha.py");
        assert_eq!(groups[cyc_id].cycle_members, vec!["alpha", "beta"]);
        assert_eq!(groups[cyc_id].members, vec![1, 0]);
        assert!(gdeps[cyc_id].contains(&base_id));
        assert!(gdeps[cons_id].contains(&cyc_id));
        let order = topo_order(&groups, &gdeps).unwrap();
        assert_eq!(order, vec![base_id, cyc_id, cons_id]);

        let diamond = vec![
            unit(UnitKind::Code, "", "entrypoint", "src/entrypoint.py"),
            unit(UnitKind::Code, "", "facade", "src/facade.py"),
            unit(UnitKind::Code, "", "base_b", "src/base_b.py"),
            unit(UnitKind::Code, "", "base_a", "src/base_a.py"),
        ];
        let (dg, dd) = condense_cycles(&diamond, &edge_list(&[&[1], &[2, 3], &[], &[]])).unwrap();
        assert_eq!(topo_order(&dg, &dd).unwrap(), vec![3, 2, 1, 0]);

        let tied = vec![
            unit(UnitKind::Docs, "", "readme", "README.md"),
            unit(UnitKind::Generated, "", "lock", "Cargo.lock"),
            unit(UnitKind::Test, "", "orphan", "tests/test_orphan.py"),
            unit(UnitKind::Code, "pkg/b", "alpha", "pkg/b/alpha.py"),
            unit(UnitKind::Code, "pkg/a", "zeta", "pkg/a/zeta.py"),
            unit(UnitKind::Code, "pkg/a", "alpha", "pkg/a/alpha.py"),
        ];
        let (tg, td) = condense_cycles(&tied, &edge_list(&[&[], &[], &[], &[], &[], &[]])).unwrap();
        assert_eq!(topo_order(&tg, &td).unwrap(), vec![5, 4, 3, 2, 1, 0]);

        let (self_g, self_d) = condense_cycles(
            &[unit(UnitKind::Code, "", "a", "a.py")],
            &edge_list(&[&[0]]),
        )
        .unwrap();
        assert!(!self_g[0].is_cycle && self_d[0].is_empty());
        assert!(topo_order(&groups[..2], &edge_list(&[&[1], &[0]])).is_err());
        assert!(topo_order(&groups[..1], &edge_list(&[&[0]])).is_err());
        assert!(condense_cycles(&units[..1], &edge_list(&[])).is_err());
    }
}
