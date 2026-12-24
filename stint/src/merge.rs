//! Line diff, three-way text merge and three-way tree merge.

use crate::store::*;
use crate::tree::*;
use std::collections::BTreeSet;

/// For each line of `a`, the index of the line of `b` it is matched to in a
/// longest common subsequence, or None. Myers' O(ND) algorithm.
pub fn lcs_match(a: &[&str], b: &[&str]) -> Vec<Option<usize>> {
    let (n, m) = (a.len(), b.len());
    let mut matched = vec![None; n];
    // Trim the common prefix and suffix; most edits are local.
    let mut pre = 0;
    while pre < n && pre < m && a[pre] == b[pre] {
        matched[pre] = Some(pre);
        pre += 1;
    }
    let mut suf = 0;
    while suf < n - pre && suf < m - pre && a[n - 1 - suf] == b[m - 1 - suf] {
        matched[n - 1 - suf] = Some(m - 1 - suf);
        suf += 1;
    }
    let (a2, b2) = (&a[pre..n - suf], &b[pre..m - suf]);
    let (n2, m2) = (a2.len() as isize, b2.len() as isize);
    if n2 == 0 || m2 == 0 {
        return matched;
    }
    let max = (n2 + m2) as usize;
    let off = max as isize;
    let mut v = vec![0isize; 2 * max + 2];
    let mut trace: Vec<Vec<isize>> = vec![];
    let mut d_end = 0isize;
    'outer: for d in 0..=(max as isize) {
        let mut row = vec![0isize; (2 * d + 1) as usize];
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]) {
                v[(off + k + 1) as usize]
            } else {
                v[(off + k - 1) as usize] + 1
            };
            let mut y = x - k;
            while x < n2 && y < m2 && a2[x as usize] == b2[y as usize] {
                x += 1;
                y += 1;
            }
            v[(off + k) as usize] = x;
            row[(k + d) as usize] = x;
            if x >= n2 && y >= m2 {
                trace.push(row);
                d_end = d;
                break 'outer;
            }
            k += 2;
        }
        trace.push(row);
    }
    let (mut x, mut y) = (n2, m2);
    let mut d = d_end;
    while d > 0 {
        let prev = &trace[(d - 1) as usize];
        let get = |kk: isize| -> isize {
            let idx = kk + (d - 1);
            if idx < 0 || idx > 2 * (d - 1) {
                -1
            } else {
                prev[idx as usize]
            }
        };
        let k = x - y;
        let pk = if k == -d || (k != d && get(k - 1) < get(k + 1)) { k + 1 } else { k - 1 };
        let px = get(pk);
        let py = px - pk;
        while x > px && y > py && x > 0 && y > 0 {
            x -= 1;
            y -= 1;
            matched[pre + x as usize] = Some(pre + y as usize);
        }
        x = px;
        y = py;
        d -= 1;
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        matched[pre + x as usize] = Some(pre + y as usize);
    }
    matched
}

pub fn split_lines(s: &str) -> Vec<&str> {
    s.split_inclusive('\n').collect()
}

/// Merges two edits of the same base text. Regions changed on only one side
/// are taken from that side. Regions changed differently on both sides are
/// written with conflict markers; the second value counts them.
pub fn merge3(base: &str, ours: &str, theirs: &str, ours_label: &str, theirs_label: &str) -> (String, usize) {
    merge3_with(base, ours, theirs, ours_label, theirs_label, false)
}

/// With `union`, regions changed on both sides keep both sides' lines (the
/// other side's first) instead of becoming a conflict. That is the right rule
/// for files that are lists: changelogs, export lists, registries.
pub fn merge3_with(base: &str, ours: &str, theirs: &str, ours_label: &str, theirs_label: &str, union: bool) -> (String, usize) {
    let (o, a, b) = (split_lines(base), split_lines(ours), split_lines(theirs));
    let (ma, mb) = (lcs_match(&o, &a), lcs_match(&o, &b));
    let mut out = String::new();
    let mut conflicts = 0;
    let (mut lo, mut la, mut lb) = (0usize, 0usize, 0usize);
    let mut emit = |oc: &[&str], ac: &[&str], bc: &[&str], out: &mut String| {
        if ac == bc || oc == bc {
            out.push_str(&ac.concat());
        } else if oc == ac {
            out.push_str(&bc.concat());
        } else if ac.len() >= oc.len() && !oc.is_empty() && ac[..oc.len()] == *oc {
            // We only added lines after this region; their change to the region stands.
            out.push_str(&bc.concat());
            out.push_str(&ac[oc.len()..].concat());
        } else if ac.len() >= oc.len() && !oc.is_empty() && ac[ac.len() - oc.len()..] == *oc {
            out.push_str(&ac[..ac.len() - oc.len()].concat());
            out.push_str(&bc.concat());
        } else if bc.len() >= oc.len() && !oc.is_empty() && bc[..oc.len()] == *oc {
            // They only added lines after this region; our change to the region stands.
            out.push_str(&ac.concat());
            out.push_str(&bc[oc.len()..].concat());
        } else if bc.len() >= oc.len() && !oc.is_empty() && bc[bc.len() - oc.len()..] == *oc {
            out.push_str(&bc[..bc.len() - oc.len()].concat());
            out.push_str(&ac.concat());
        } else if union {
            let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
            for l in bc.iter().chain(ac.iter()) {
                if seen.insert(l) {
                    out.push_str(l);
                    if !l.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
        } else {
            conflicts += 1;
            let block = |ls: &[&str]| {
                let mut s = ls.concat();
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s
            };
            out.push_str(&format!("<<<<<<< {ours_label}\n{}||||||| common ancestor\n{}=======\n{}>>>>>>> {theirs_label}\n", block(ac), block(oc), block(bc)));
        }
    };
    loop {
        // Length of the stable run where base, ours and theirs all agree.
        let mut i = 0;
        while lo + i < o.len() && ma[lo + i] == Some(la + i) && mb[lo + i] == Some(lb + i) {
            i += 1;
        }
        if i > 0 {
            out.push_str(&o[lo..lo + i].concat());
            lo += i;
            la += i;
            lb += i;
            continue;
        }
        // Unstable region: runs to the next base line matched on both sides.
        let next = (lo..o.len()).find(|&j| matches!((ma[j], mb[j]), (Some(x), Some(y)) if x >= la && y >= lb));
        match next {
            None => {
                if lo < o.len() || la < a.len() || lb < b.len() {
                    emit(&o[lo..], &a[la..], &b[lb..], &mut out);
                }
                break;
            }
            Some(j) => {
                let (na, nb) = (ma[j].unwrap(), mb[j].unwrap());
                emit(&o[lo..j], &a[la..na], &b[lb..nb], &mut out);
                lo = j;
                la = na;
                lb = nb;
            }
        }
    }
    (out, conflicts)
}

pub struct MergeResult {
    pub tree: Flat,
    pub conflicts: Vec<String>,
    pub hints: Vec<String>,
}

impl Repo {
    /// Three-way merge of whole trees. It never fails: conflicts are written
    /// into the result and listed.
    pub fn merge_trees(&self, base: &Flat, ours: &Flat, theirs: &Flat, ours_label: &str, theirs_label: &str) -> Res<MergeResult> {
        // Merge rules come from the line's side, so a workspace cannot grant itself a looser rule.
        let union = crate::verify::config_of(self, theirs).map(|c| c.union_matcher()).unwrap_or_default();
        let mut res = MergeResult { tree: Flat::new(), conflicts: vec![], hints: vec![] };
        let paths: BTreeSet<&String> = base.keys().chain(ours.keys()).chain(theirs.keys()).collect();
        for p in paths {
            let (b, o, t) = (base.get(p), ours.get(p), theirs.get(p));
            if o == t {
                if let Some(e) = o {
                    res.tree.insert(p.clone(), e.clone());
                }
            } else if b == o {
                if let Some(e) = t {
                    res.tree.insert(p.clone(), e.clone());
                }
            } else if b == t {
                if let Some(e) = o {
                    res.tree.insert(p.clone(), e.clone());
                }
            } else if o.is_none() || t.is_none() {
                let keep = o.or(t).unwrap();
                res.tree.insert(p.clone(), keep.clone());
                res.conflicts.push(format!("{p} (modified on one side, deleted on the other; kept the modified file)"));
            } else {
                let (o, t) = (o.unwrap(), t.unwrap());
                if o.m == "l" || t.m == "l" {
                    res.tree.insert(p.clone(), o.clone());
                    res.conflicts.push(format!("{p} (symlink changed on both sides; kept ours)"));
                    continue;
                }
                let (od, td) = (self.blob(&o.h)?, self.blob(&t.h)?);
                let bd = match b {
                    Some(e) if e.m != "l" => self.blob(&e.h)?,
                    _ => vec![],
                };
                let (os, ts, bs) = (String::from_utf8(od), String::from_utf8(td), String::from_utf8(bd));
                let (Ok(os), Ok(ts), Ok(bs)) = (os, ts, bs) else {
                    res.tree.insert(p.clone(), o.clone());
                    res.conflicts.push(format!("{p} (binary file changed on both sides; kept ours)"));
                    continue;
                };
                if is_binary(os.as_bytes()) || is_binary(ts.as_bytes()) {
                    res.tree.insert(p.clone(), o.clone());
                    res.conflicts.push(format!("{p} (binary file changed on both sides; kept ours)"));
                    continue;
                }
                let (merged, n) = merge3_with(&bs, &os, &ts, ours_label, theirs_label, union.matches(p));
                let h = self.put("blob", merged.as_bytes())?;
                let mode = if b.map(|e| e.m == o.m).unwrap_or(false) { t.m.clone() } else { o.m.clone() };
                res.tree.insert(p.clone(), Entry { m: mode, h });
                if n > 0 {
                    res.conflicts.push(format!("{p} ({n} conflicting region(s), marked in the file)"));
                    if bs.is_empty() || merged.contains("||||||| common ancestor\n=======") {
                        res.hints.push(format!("{p}: both sides only added lines at the same place. If this file is a list, say so once and it will merge by itself from then on: stint merge-rule add \"{p}\" union"));
                    }
                }
            }
        }
        Ok(res)
    }

    /// Renders the difference between two trees as text.
    pub fn render_diff(&self, a: &Flat, b: &Flat, only: &str) -> Res<(String, Vec<FileChange>)> {
        let mut text = String::new();
        let mut files = vec![];
        for ch in diff_flat(a, b) {
            if !only.is_empty() && ch.path != only && !ch.path.starts_with(&format!("{}/", only.trim_end_matches('/'))) {
                continue;
            }
            let ad = match a.get(&ch.path) {
                Some(e) => self.blob(&e.h)?,
                None => vec![],
            };
            let bd = match b.get(&ch.path) {
                Some(e) => self.blob(&e.h)?,
                None => vec![],
            };
            match (String::from_utf8(ad.clone()), String::from_utf8(bd.clone())) {
                (Ok(x), Ok(y)) if !is_binary(&ad) && !is_binary(&bd) => text.push_str(&unified_diff(&ch.path, &x, &y)),
                _ => text.push_str(&format!("--- {0}\n+++ {0}\n(binary file {1}, {2} -> {3} bytes)\n", ch.path, ch.status, ad.len(), bd.len())),
            }
            files.push(ch);
        }
        Ok((text.trim_end().to_string(), files))
    }
}

/// The path part of a recorded conflict.
pub fn conflict_path(c: &str) -> &str {
    c.split(" (").next().unwrap_or(c)
}

pub fn has_markers(data: &[u8]) -> bool {
    String::from_utf8_lossy(data).lines().any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> "))
}

/// A compact line diff with three lines of context.
pub fn unified_diff(path: &str, a: &str, b: &str) -> String {
    let (al, bl) = (split_lines(a), split_lines(b));
    let m = lcs_match(&al, &bl);
    let mut rows: Vec<(char, &str)> = vec![];
    let mut j = 0;
    for (i, line) in al.iter().enumerate() {
        match m[i] {
            None => rows.push(('-', line)),
            Some(t) => {
                while j < t {
                    rows.push(('+', bl[j]));
                    j += 1;
                }
                rows.push((' ', line));
                j += 1;
            }
        }
    }
    while j < bl.len() {
        rows.push(('+', bl[j]));
        j += 1;
    }
    let mut keep = vec![false; rows.len()];
    for (i, r) in rows.iter().enumerate() {
        if r.0 != ' ' {
            for k in i.saturating_sub(3)..(i + 4).min(rows.len()) {
                keep[k] = true;
            }
        }
    }
    let mut out = format!("--- {path}\n+++ {path}\n");
    // Line numbers of each row on both sides, so hunks say where they are.
    let (mut la, mut lb) = (1usize, 1usize);
    let mut at = Vec::with_capacity(rows.len());
    for r in &rows {
        at.push((la, lb));
        if r.0 != '+' {
            la += 1;
        }
        if r.0 != '-' {
            lb += 1;
        }
    }
    let mut i = 0;
    while i < rows.len() {
        if !keep[i] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < rows.len() && keep[j] {
            j += 1;
        }
        let na = rows[i..j].iter().filter(|r| r.0 != '+').count();
        let nb = rows[i..j].iter().filter(|r| r.0 != '-').count();
        out.push_str(&format!("@@ -{},{na} +{},{nb} @@\n", at[i].0, at[i].1));
        for r in &rows[i..j] {
            out.push(r.0);
            out.push_str(r.1.trim_end_matches('\n'));
            out.push('\n');
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_edits_in_different_places() {
        let base = "a\nb\nc\nd\ne\n";
        let (m, n) = merge3(base, "A\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n", "o", "t");
        assert_eq!((m.as_str(), n), ("A\nb\nc\nd\nE\n", 0));
    }

    #[test]
    fn marks_edits_to_the_same_line() {
        let (m, n) = merge3("a\nb\nc\n", "a\nX\nc\n", "a\nY\nc\n", "o", "t");
        assert_eq!(n, 1);
        assert_eq!(m, "a\n<<<<<<< o\nX\n||||||| common ancestor\nb\n=======\nY\n>>>>>>> t\nc\n");
    }

    #[test]
    fn identical_edits_do_not_conflict() {
        let (m, n) = merge3("a\nb\n", "a\nZ\n", "a\nZ\n", "o", "t");
        assert_eq!((m.as_str(), n), ("a\nZ\n", 0));
    }

    #[test]
    fn insertions_and_deletions_combine() {
        let base = "1\n2\n3\n4\n5\n6\n";
        let (m, n) = merge3(base, "0\n1\n2\n3\n4\n5\n6\n", "1\n2\n3\n4\n6\n7\n", "o", "t");
        assert_eq!((m.as_str(), n), ("0\n1\n2\n3\n4\n6\n7\n", 0));
    }

    /// Property check: for random edits, a merge where one side is unchanged
    /// must equal the other side, and the diff must reproduce its input.
    #[test]
    fn merge_properties_hold_for_random_edits() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut rnd = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..400 {
            let len = rnd(30) as usize;
            let base: Vec<String> = (0..len).map(|_| format!("line{}\n", rnd(8))).collect();
            let mut edit = |src: &Vec<String>| {
                let mut v = src.clone();
                for _ in 0..rnd(5) {
                    let pos = rnd(v.len() as u64 + 1) as usize;
                    match rnd(3) {
                        0 => v.insert(pos.min(v.len()), format!("new{}\n", rnd(50))),
                        1 if !v.is_empty() => {
                            v.remove(pos.min(v.len() - 1));
                        }
                        _ if !v.is_empty() => {
                            let p = pos.min(v.len() - 1);
                            v[p] = format!("chg{}\n", rnd(50));
                        }
                        _ => {}
                    }
                }
                v
            };
            let a = edit(&base);
            let b = edit(&base);
            let (bs, as_, bs2) = (base.concat(), a.concat(), b.concat());
            assert_eq!(merge3(&bs, &as_, &bs, "o", "t"), (as_.clone(), 0));
            assert_eq!(merge3(&bs, &bs, &bs2, "o", "t"), (bs2.clone(), 0));
            assert_eq!(merge3(&bs, &as_, &as_, "o", "t"), (as_.clone(), 0));
            // The LCS must be a valid, increasing matching of equal lines.
            let (al, bl) = (split_lines(&as_), split_lines(&bs2));
            let m = lcs_match(&al, &bl);
            let mut last: Option<usize> = None;
            for (i, x) in m.iter().enumerate() {
                if let Some(j) = x {
                    assert_eq!(al[i], bl[*j]);
                    assert!(last.map(|l| *j > l).unwrap_or(true));
                    last = Some(*j);
                }
            }
        }
    }
}
