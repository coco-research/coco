//! Core diff inventory parser, classifiers, path validator, and graph ordering for PR splitting.
#![forbid(unsafe_code)]

use std::collections::{btree_set::Iter as SetIter, BTreeMap, BTreeSet};

const GENERATED: &str = "Cargo.lock package-lock.json bun.lock bun.lockb yarn.lock \
pnpm-lock.yaml poetry.lock Pipfile.lock go.sum Gemfile.lock composer.lock INDEX.md \
asset-counts.json delivered-counts.json hero-counts.json hero-dark.png";

/// Parsed entry from `git diff --numstat -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumstatEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub add: u64,
    pub del: u64,
    pub total: u64,
    pub binary: bool,
}

/// Parsed entry from `git diff --name-status -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameStatusEntry {
    pub status: char,
    pub raw_status: String,
    pub path: String,
    pub old_path: Option<String>,
}

/// Joined per-file diff inventory entry combining status and line counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffEntry {
    pub status: char,
    pub raw_status: String,
    pub path: String,
    pub old_path: Option<String>,
    pub add: u64,
    pub del: u64,
    pub total: u64,
    pub binary: bool,
}

/// Logical unit category ordered by topological tie-break priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitKind {
    Code,
    Test,
    Generated,
    Docs,
}

/// Minimal graph node metadata used by cycle condensation and topological sorting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphUnit {
    pub kind: UnitKind,
    pub package: String,
    pub name: String,
    pub primary_path: String,
}

/// Condensed strongly connected component node in a dependency DAG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedGroup {
    pub kind: UnitKind,
    pub package: String,
    pub name: String,
    pub primary_path: String,
    pub members: Vec<usize>,
    pub is_cycle: bool,
    pub cycle_members: Vec<String>,
}

fn dec<'a>(raw: &'a [u8], ctx: &str) -> Result<&'a str, String> {
    std::str::from_utf8(raw).map_err(|_| format!("invalid UTF-8 in {ctx}"))
}

fn read_pair<'a>(
    it: &mut impl Iterator<Item = &'a [u8]>,
    ctx: &str,
    two: bool,
) -> Result<(Option<String>, String), String> {
    let mut next = || dec(it.next().ok_or_else(|| format!("truncated {ctx}"))?, ctx);
    let o = two.then(|| next().map(str::to_owned)).transpose()?;
    let p = next()?.to_owned();
    let valid = !p.is_empty() && o.as_deref() != Some("");
    valid
        .then_some((o, p))
        .ok_or(format!("empty path in {ctx}"))
}

fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|p| !p.is_empty()).collect()
}

fn stem_ext(name: &str) -> (&str, &str) {
    match (name.find(|c| c != '.'), name.rfind('.')) {
        (Some(f), Some(d)) if d > f && d + 1 < name.len() => (&name[..d], &name[d..]),
        _ => (name, ""),
    }
}

fn check_edges(n: usize, edges: &[BTreeSet<usize>]) -> Result<(), String> {
    for (v, nbrs) in edges.iter().enumerate() {
        if let Some(&w) = nbrs.iter().find(|&&w| w >= n) {
            return Err(format!("edge {v}->{w} out of bounds (n={n})"));
        }
    }
    Ok(())
}

/// Parse NUL-delimited `git diff --numstat -z` bytes, failing closed on malformed input.
pub fn parse_z_numstat(raw: &[u8]) -> Result<Vec<NumstatEntry>, String> {
    let (mut it, mut out) = (raw.split(|&b| b == 0), Vec::new());
    while let Some(tok) = it.next() {
        if tok.is_empty() {
            continue;
        }
        let s = dec(tok, "--numstat -z")?;
        let mut p = s.splitn(3, '\t');
        let (Some(a_s), Some(d_s), Some(ps)) = (p.next(), p.next(), p.next()) else {
            return Err(format!("malformed --numstat -z record: {s:?}"));
        };
        let (old_path, path) = match ps {
            "" => read_pair(&mut it, "--numstat -z", true)?,
            _ => (None, ps.into()),
        };
        let dig = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        let bad = || format!("malformed --numstat -z counts for {path}: {a_s:?}/{d_s:?}");
        let (binary, add, del, total) = match (a_s, d_s) {
            ("-", "-") => (true, 0, 0, 0),
            (a_s, d_s) if dig(a_s) && dig(d_s) => {
                let a = a_s.parse::<u64>().map_err(|_| bad())?;
                let d = d_s.parse::<u64>().map_err(|_| bad())?;
                (false, a, d, a.checked_add(d).ok_or_else(bad)?)
            }
            _ => return Err(bad()),
        };
        out.push(NumstatEntry {
            path,
            old_path,
            add,
            del,
            total,
            binary,
        });
    }
    Ok(out)
}

/// Parse NUL-delimited `git diff --name-status -z` bytes, failing closed on malformed input.
pub fn parse_z_name_status(raw: &[u8]) -> Result<Vec<NameStatusEntry>, String> {
    let (mut it, mut out) = (raw.split(|&b| b == 0), Vec::new());
    while let Some(tok) = it.next() {
        if tok.is_empty() {
            continue;
        }
        let rs = dec(tok, "--name-status -z")?;
        let mut ch = rs.chars();
        let st = ch.next().ok_or("malformed --name-status -z: empty")?;
        let ok = match st {
            'R' | 'C' => ch.as_str().bytes().all(|b| b.is_ascii_digit()),
            'A' | 'M' | 'D' | 'T' | 'U' | 'X' | 'B' => ch.as_str().is_empty(),
            _ => false,
        };
        if !ok {
            return Err(format!("malformed --name-status -z status: {rs:?}"));
        }
        let (status, raw_status) = (st, rs.into());
        let (old_path, path) = read_pair(&mut it, "--name-status -z", matches!(st, 'R' | 'C'))?;
        out.push(NameStatusEntry {
            status,
            raw_status,
            path,
            old_path,
        });
    }
    Ok(out)
}

/// Join numstat and name-status inventories strictly; reject duplicates or mismatches.
pub fn merge_diff_inventories(
    numstat: &[NumstatEntry],
    status: &[NameStatusEntry],
) -> Result<Vec<DiffEntry>, String> {
    let inv = |m, p: &str| format!("inconsistent git diff inventory: {m} for {p}");
    let mut map: BTreeMap<(&str, Option<&str>), &NumstatEntry> = BTreeMap::new();
    for x in numstat {
        if map.insert((&x.path, x.old_path.as_deref()), x).is_some() {
            return Err(inv("duplicate --numstat entry", &x.path));
        }
    }
    let (mut out, mut seen) = (Vec::with_capacity(status.len()), BTreeSet::new());
    for st in status {
        let key = (st.path.as_str(), st.old_path.as_deref());
        if !seen.insert(key) {
            return Err(inv("duplicate --name-status entry", &st.path));
        }
        let n = map
            .remove(&key)
            .ok_or_else(|| inv("missing --numstat entry", &st.path))?;
        let (add, del, total, binary) = (n.add, n.del, n.total, n.binary);
        out.push(DiffEntry {
            status: st.status,
            raw_status: st.raw_status.clone(),
            path: st.path.clone(),
            old_path: st.old_path.clone(),
            add,
            del,
            total,
            binary,
        });
    }
    if !map.is_empty() {
        return Err(inv(
            "missing --name-status entry",
            &map.keys().map(|k| k.0).collect::<Vec<_>>().join(", "),
        ));
    }
    Ok(out)
}

/// Return true if `path` matches test directory or test filename conventions.
pub fn is_test_file(path: &str) -> bool {
    let lo = path.to_lowercase();
    let ps = parts(&lo);
    let Some((&n, dirs)) = ps.split_last() else {
        return false;
    };
    let d_ok = |d: &&str| {
        "test tests __tests__ spec specs"
            .split(' ')
            .any(|t| *d == t)
    };
    let e_ok = |s: &str| n.ends_with(s);
    dirs.iter().any(d_ok)
        || "_test.py _test.go _test.rs".split(' ').any(e_ok)
        || n.starts_with("test_")
        || n.contains(".test.")
        || n.contains(".spec.")
}

/// Return true if `path` matches generated lockfile, count, or codegen conventions.
pub fn is_generated_file(path: &str) -> bool {
    let Some(&n) = parts(path).last() else {
        return false;
    };
    let lit = GENERATED.split(' ').any(|g| g == n);
    let pat = n.contains(".generated.") || n.contains(".gen.") || n.contains("counts.json");
    let end = n.ends_with("_pb2.py") || n.ends_with(".pb.go");
    lit || pat || end || path.to_lowercase().starts_with("docs/by-domain/")
}

/// Return true if `path` is a documentation file (excluding `INDEX.md`).
pub fn is_doc_file(path: &str) -> bool {
    let ps = parts(path);
    let Some(&n) = ps.last() else { return false };
    let ext = stem_ext(n).1.to_lowercase();
    let doc = matches!(ext.as_str(), ".md" | ".rst" | ".txt" | ".adoc");
    n != "INDEX.md" && (doc || (ps.len() > 1 && ps[0].eq_ignore_ascii_case("docs")))
}

/// Normalize a code or test filename to its logical module stem.
pub fn canonical_stem(path: &str) -> String {
    let Some(&raw) = parts(path).last() else {
        return String::new();
    };
    let lo = raw.to_lowercase();
    let cs = ".test.ts .test.tsx .test.js .test.jsx .spec.ts .spec.js";
    if let Some(s) = cs.split(' ').find_map(|x| lo.strip_suffix(x)) {
        return s.into();
    }
    let base = stem_ext(raw).0.to_lowercase();
    let s = base.strip_prefix("test_").unwrap_or(&base);
    "_test _tests .test .spec"
        .split(' ')
        .fold(s, |a, x| a.strip_suffix(x).unwrap_or(a))
        .into()
}

/// Convert arbitrary text into a lowercase ASCII hyphen slug capped at 32 bytes.
pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(slug.trim_end_matches('-').len().min(32));
    if slug.is_empty() {
        "slice".into()
    } else {
        slug
    }
}

/// Return true if `path` is a safe relative POSIX path with no traversal, NUL, or backslashes.
pub fn is_valid_rel_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\0', '\\'])
        && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

/// Compute strongly connected components with sorted member indices using Tarjan's algorithm.
pub fn tarjan_scc(edges: &[BTreeSet<usize>]) -> Result<Vec<Vec<usize>>, String> {
    let n = edges.len();
    check_edges(n, edges)?;
    let (mut idx, mut low, mut on) = (vec![None; n], vec![0usize; n], vec![false; n]);
    let (mut st, mut sccs, mut next) = (Vec::new(), Vec::new(), 0usize);
    let mut fr: Vec<(usize, SetIter<'_, usize>)> = Vec::new();
    for start in 0..n {
        let mut enter = idx[start].is_none().then_some(start);
        loop {
            if let Some(u) = enter.take() {
                (idx[u], low[u], on[u], next) = (Some(next), next, true, next + 1);
                st.push(u);
                fr.push((u, edges[u].iter()));
            }
            let Some((v, it)) = fr.last_mut() else { break };
            let v = *v;
            if let Some(&w) = it.next() {
                match idx[w] {
                    None => enter = Some(w),
                    Some(i) if on[w] => low[v] = low[v].min(i),
                    _ => {}
                }
            } else {
                fr.pop();
                if let Some(&(p, _)) = fr.last() {
                    low[p] = low[p].min(low[v]);
                }
                if Some(low[v]) == idx[v] {
                    let cut = st.iter().rposition(|&x| x == v).unwrap_or(0);
                    let mut c = st.split_off(cut);
                    c.iter().for_each(|&x| on[x] = false);
                    c.sort_unstable();
                    sccs.push(c);
                }
            }
        }
    }
    Ok(sccs)
}

/// Merge cyclic units deterministically into atomic groups and condense cross-group edges.
pub fn condense_cycles(
    units: &[GraphUnit],
    deps: &[BTreeSet<usize>],
) -> Result<(Vec<CondensedGroup>, Vec<BTreeSet<usize>>), String> {
    if units.len() != deps.len() {
        return Err("unit/edge length mismatch".into());
    }
    let sccs = tarjan_scc(deps)?;
    let (mut groups, mut u2g) = (Vec::with_capacity(sccs.len()), vec![0; units.len()]);
    for mut c in sccs {
        c.iter().for_each(|&u| u2g[u] = groups.len());
        let is_cycle = c.len() > 1;
        if is_cycle {
            c.sort_by_key(|&i| (&units[i].name, &units[i].primary_path));
        }
        let mn: Vec<String> = c.iter().map(|&i| units[i].name.clone()).collect();
        let f = &units[c[0]];
        let pp = c.iter().map(|&i| &*units[i].primary_path).min();
        let primary_path = pp.unwrap_or("").into();
        let (kind, name, cycle_members) = if is_cycle {
            (UnitKind::Code, mn.join(" + "), mn)
        } else {
            (f.kind, f.name.clone(), vec![])
        };
        let package = f.package.clone();
        groups.push(CondensedGroup {
            kind,
            package,
            name,
            primary_path,
            members: c,
            is_cycle,
            cycle_members,
        });
    }
    let mut gd = vec![BTreeSet::new(); groups.len()];
    for (u, ds) in deps.iter().enumerate() {
        for &d in ds {
            if u2g[u] != u2g[d] {
                gd[u2g[u]].insert(u2g[d]);
            }
        }
    }
    Ok((groups, gd))
}

/// Return a deterministic topological ordering (prerequisites first), failing closed on cycles.
pub fn topo_order(
    groups: &[CondensedGroup],
    deps: &[BTreeSet<usize>],
) -> Result<Vec<usize>, String> {
    if groups.len() != deps.len() {
        return Err("group/edge length mismatch".into());
    }
    check_edges(groups.len(), deps)?;
    let mut rem: BTreeSet<usize> = (0..groups.len()).collect();
    let mut out = Vec::with_capacity(groups.len());
    while !rem.is_empty() {
        let key = |&i: &usize| {
            (
                &groups[i].kind,
                &groups[i].package,
                &groups[i].name,
                &groups[i].primary_path,
            )
        };
        let ready = rem.iter().copied().filter(|&i| deps[i].is_disjoint(&rem));
        let pick = ready
            .min_by_key(key)
            .ok_or("condensed graph contains a cycle")?;
        out.push(pick);
        rem.remove(&pick);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn es(s: &[&[usize]]) -> Vec<BTreeSet<usize>> {
        s.iter().map(|r| r.iter().copied().collect()).collect()
    }
    fn us(spec: &str) -> Vec<GraphUnit> {
        let f = |r: &str| {
            let v: Vec<&str> = r.split(',').collect();
            let k = match v[0] {
                "T" => UnitKind::Test,
                "G" => UnitKind::Generated,
                "D" => UnitKind::Docs,
                _ => UnitKind::Code,
            };
            GraphUnit {
                kind: k,
                package: v[1].into(),
                name: v[2].into(),
                primary_path: v[3].into(),
            }
        };
        spec.split('|').map(f).collect()
    }

    #[test]
    fn parses_numstat_name_status_and_merges_valid_records() {
        let ns = b"12\t3\tsrc/a.py\x000\t10\tsrc/d.py\x0010\t2\t\0old.py\0new.py\x005\t0\t\0o.py\0c.py\0-\t-\ti.png\x001\t4\ta b\tc\nd.py\x002\t1\t\0o \t1\0n\n2\0";
        let st = b"M\0src/a.py\0D\0src/d.py\0R100\0old.py\0new.py\0C100\0o.py\0c.py\0A\0i.png\0M\0a b\tc\nd.py\0R090\0o \t1\0n\n2\0";
        let (pn, ps) = (parse_z_numstat(ns).unwrap(), parse_z_name_status(st));
        let m = merge_diff_inventories(&pn, &ps.unwrap()).unwrap();
        assert!((m.len(), m[0].status, m[0].total, m[1].del) == (7, 'M', 15, 10));
        assert!(m[2].raw_status == "R100" && m[2].old_path.as_deref() == Some("old.py"));
        assert!(m[3].status == 'C' && m[4].binary && m[4].total == 0);
        assert!(m[5].path == "a b\tc\nd.py" && m[6].path == "n\n2");
        assert!(m[6].old_path.as_deref() == Some("o \t1"));
        assert!(parse_z_numstat(b"").unwrap().is_empty());
        assert!(parse_z_name_status(b"").unwrap().is_empty());
    }

    #[test]
    fn diff_parsers_and_merge_fail_closed_on_malformed_inputs() {
        let bn = b"short\0|-\t5\ta\0|5\t-\ta\0|a\tb\tc\0|1\t2\t\0o\0|1\t2\t\0\0n\0|1\t2\t\0o\0\0|1\t2\t\0|1\t2\t\0\0|1\t2\t\0\0\0|18446744073709551615\t1\ta\0|1\t0\t\xff\0";
        let bs = b"M\0|R100\0o\0|C100\0\0n\0|A\0\0|Z\0a\0|Mextra\0a\0|Rbad\0o\0n\0|M\0\xff\0";
        let bad_n = |c: &[u8]| parse_z_numstat(c).is_err();
        let bad_s = |c: &[u8]| parse_z_name_status(c).is_err();
        assert!(bn.split(|&b| b == b'|').all(bad_n));
        assert!(bs.split(|&b| b == b'|').all(bad_s));
        let pn = |b| parse_z_numstat(b).unwrap();
        let ps = |b| parse_z_name_status(b).unwrap();
        let (n1, s1) = (pn(b"1\t0\ta\0"), ps(b"M\0a\0"));
        let (dn, ds) = (pn(b"1\t0\ta\x002\t0\ta\0"), ps(b"M\0a\0M\0a\0"));
        let e =
            |a: &[_], b: &[_], k| assert!(merge_diff_inventories(a, b).unwrap_err().contains(k));
        e(&[], &s1, "missing --numstat");
        e(&n1, &[], "missing --name-status");
        e(&dn, &s1, "duplicate --numstat");
        e(&n1, &ds, "duplicate --name-status");
        let (rn, rs) = (pn(b"1\t0\t\0oa\0n\0"), ps(b"R100\0ob\0n\0"));
        e(&rn, &rs, "missing --numstat");
    }

    #[test]
    fn classifiers_stem_slug_and_path_validation_match_spec() {
        let ok = |s: &str, f: fn(&str) -> bool| assert!(s.split(' ').all(f));
        let no = |s: &str, f: fn(&str) -> bool| assert!(s.split(' ').all(|p| !f(p)));
        ok("tests/a.py src/test/a.rs p/__tests__/a.ts p/spec/a.rb p/specs/a.rb test_f.py f_test.py f_test.go f_test.rs f.test.ts f.spec.js", is_test_file);
        no("src/foo.py src/testing.py src/contest/a.rs", is_test_file);
        ok("Cargo.lock p/a/Cargo.lock docs/asset-counts.json docs/delivered-counts.json docs/by-domain/a.md a.generated.ts a.gen.go f_pb2.py f.pb.go INDEX.md", is_generated_file);
        no("src/foo.py README.md", is_generated_file);
        ok("README.md docs/g.rst n.txt s.adoc docs/p.html", is_doc_file);
        no("INDEX.md docs/INDEX.md src/lib.rs .md foo.", is_doc_file);
        let st = "src/foo.py tests/test_foo.py foo_test.rs foo_tests.rs foo.spec.ts foo.test.tsx foo.test.js foo.test.jsx foo.spec.js foo.test.py foo.spec.py test_foo_test.py";
        assert!(st.split(' ').all(|p| canonical_stem(p) == "foo"));
        assert!(canonical_stem("Cargo.toml") == "cargo" && canonical_stem(".env") == ".env");
        assert!(slugify("p/a: Foo__Bar!") == "p-a-foo-bar" && slugify("!!!") == "slice");
        assert!(slugify("").as_str() == "slice" && slugify(&"a".repeat(40)).len() == 32);
        ok("src/lib.rs README.md a/b/c.py", is_valid_rel_path);
        let bp = "|/etc/p|../a|a/../b|a/./b|.|..|a//b|a/|a\0b|a\\b|\\a";
        assert!(bp.split('|').all(|p| !is_valid_rel_path(p)));
    }

    #[test]
    fn tarjan_scc_handles_dag_cycles_disconnected_and_self_loop() {
        let t = |x: &[&[usize]]| tarjan_scc(&es(x)).unwrap();
        assert!(t(&[]).is_empty() && t(&[&[0]]) == [[0]] && t(&[&[1], &[2], &[0]]) == [[0, 1, 2]]);
        assert!(
            t(&[&[1], &[2], &[]]) == [[2], [1], [0]]
                && t(&[&[1], &[0], &[0]]) == [vec![0, 1], vec![2]]
        );
        assert!(
            t(&[&[1], &[0], &[], &[4], &[3]]) == [vec![0, 1], vec![2], vec![3, 4]]
                && tarjan_scc(&es(&[&[1]])).is_err()
        );
    }

    #[test]
    fn condense_cycles_and_topo_order_preserve_edges_and_tie_break() {
        let u1 = us("C,,beta,b.py|C,,alpha,a.py|C,,cons,c.py|C,,base,s.py");
        let (gs, gd) = condense_cycles(&u1, &es(&[&[1], &[0, 3], &[1], &[]])).unwrap();
        let pos = |n| gs.iter().position(|g| g.name == n).unwrap();
        let (cyc, base, cons) = (pos("alpha + beta"), pos("base"), pos("cons"));
        assert!((gs.len(), &*gs[cyc].primary_path) == (3, "a.py") && gs[cyc].is_cycle);
        assert!(gs[cyc].cycle_members == ["alpha", "beta"] && gs[cyc].members == [1, 0]);
        assert!(gd[cyc].contains(&base) && gd[cons].contains(&cyc));
        assert!(topo_order(&gs, &gd).unwrap() == [base, cyc, cons]);
        let dm = us("C,,e,e|C,,f,f|C,,b,b|C,,a,a");
        let (dg, dd) = condense_cycles(&dm, &es(&[&[1], &[2, 3], &[], &[]])).unwrap();
        let tu = us("D,,r,r|G,,l,l|T,,t,t|C,b,a,ba|C,a,z,az|C,a,a,aa");
        let (tg, td) = condense_cycles(&tu, &es(&[&[], &[], &[], &[], &[], &[]])).unwrap();
        let (sg, sd) = condense_cycles(&us("C,,a,a"), &es(&[&[0]])).unwrap();
        let o: Vec<&str> = topo_order(&dg, &dd)
            .unwrap()
            .iter()
            .map(|&i| &*dg[i].name)
            .collect();
        assert!(o == ["a", "b", "f", "e"]);
        assert!(topo_order(&tg, &td).unwrap() == [5, 4, 3, 2, 1, 0]);
        assert!(!sg[0].is_cycle && sd[0].is_empty());
        assert!(condense_cycles(&u1[..1], &es(&[])).is_err());
        assert!(topo_order(&gs[..2], &es(&[&[1], &[0]])).is_err());
        assert!(topo_order(&gs[..1], &es(&[&[0]])).is_err());
    }
}
