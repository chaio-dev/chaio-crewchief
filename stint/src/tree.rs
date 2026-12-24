//! Trees: reading a working directory into content-addressed objects and
//! writing a tree back out.

use crate::store::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// One file in a tree. Mode is "f" (file), "x" (executable) or "l" (symlink).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub m: String,
    pub h: String,
}

/// A whole tree in memory: slash-separated path to entry.
pub type Flat = BTreeMap<String, Entry>;

#[derive(Serialize, Deserialize)]
struct TreeEnt {
    n: String,
    m: String, // "d" marks a subtree
    h: String,
}

#[derive(Default)]
struct Node {
    files: BTreeMap<String, Entry>,
    dirs: BTreeMap<String, Node>,
}

impl Repo {
    /// Stores a flat tree as nested directory objects, so unchanged
    /// directories are shared between states.
    pub fn put_tree(&self, flat: &Flat) -> Res<String> {
        let mut root = Node::default();
        for (p, e) in flat {
            let mut n = &mut root;
            let parts: Vec<&str> = p.split('/').collect();
            for d in &parts[..parts.len() - 1] {
                n = n.dirs.entry(d.to_string()).or_default();
            }
            n.files.insert(parts[parts.len() - 1].to_string(), e.clone());
        }
        let id = self.put_node(&root)?;
        self.trees.borrow_mut().insert(id.clone(), flat.clone());
        Ok(id)
    }

    fn ents(&self, hash: &str) -> Res<Vec<TreeEnt>> {
        if hash.is_empty() {
            return Ok(vec![]);
        }
        self.get_json(hash, "tree")
    }

    /// Lists the files that differ between two stored trees, reading only the
    /// directories that differ. The cost follows the size of the change, not
    /// the size of the repository.
    pub fn diff_trees(&self, a: &str, b: &str) -> Res<Vec<FileChange>> {
        let mut out = vec![];
        self.diff_nodes(a, b, "", &mut out)?;
        out.sort_by(|x, y| x.path.cmp(&y.path));
        Ok(out)
    }

    fn diff_nodes(&self, a: &str, b: &str, prefix: &str, out: &mut Vec<FileChange>) -> Res<()> {
        if a == b {
            return Ok(());
        }
        let (ea, eb) = (self.ents(a)?, self.ents(b)?);
        let ma: BTreeMap<&str, &TreeEnt> = ea.iter().map(|e| (e.n.as_str(), e)).collect();
        let mb: BTreeMap<&str, &TreeEnt> = eb.iter().map(|e| (e.n.as_str(), e)).collect();
        let names: std::collections::BTreeSet<&str> = ma.keys().chain(mb.keys()).copied().collect();
        for n in names {
            let (x, y) = (ma.get(n), mb.get(n));
            let path = format!("{prefix}{n}");
            let dir = |e: Option<&&TreeEnt>| e.filter(|e| e.m == "d").map(|e| e.h.clone()).unwrap_or_default();
            let file = |e: Option<&&TreeEnt>| e.filter(|e| e.m != "d").map(|e| (e.m.clone(), e.h.clone()));
            let (dx, dy) = (dir(x), dir(y));
            if !dx.is_empty() || !dy.is_empty() {
                self.diff_nodes(&dx, &dy, &format!("{path}/"), out)?;
            }
            match (file(x), file(y)) {
                (None, Some(_)) => out.push(FileChange { path, status: "added".into() }),
                (Some(_), None) => out.push(FileChange { path, status: "deleted".into() }),
                (Some(p), Some(q)) if p != q => out.push(FileChange { path, status: "modified".into() }),
                _ => {}
            }
        }
        Ok(())
    }

    fn put_node(&self, n: &Node) -> Res<String> {
        let mut ents: Vec<TreeEnt> = n.files.iter().map(|(k, e)| TreeEnt { n: k.clone(), m: e.m.clone(), h: e.h.clone() }).collect();
        for (k, d) in &n.dirs {
            ents.push(TreeEnt { n: k.clone(), m: "d".into(), h: self.put_node(d)? });
        }
        ents.sort_by(|a, b| a.n.cmp(&b.n));
        self.put_json("tree", &ents)
    }

    pub fn get_tree(&self, hash: &str) -> Res<Flat> {
        if let Some(f) = self.trees.borrow().get(hash) {
            return Ok(f.clone());
        }
        let mut flat = Flat::new();
        if !hash.is_empty() {
            self.read_node(hash, "", &mut flat)?;
        }
        self.trees.borrow_mut().insert(hash.to_string(), flat.clone());
        Ok(flat)
    }

    fn read_node(&self, hash: &str, prefix: &str, flat: &mut Flat) -> Res<()> {
        let ents: Vec<TreeEnt> = self.get_json(hash, "tree")?;
        for e in ents {
            if e.m == "d" {
                self.read_node(&e.h, &format!("{prefix}{}/", e.n), flat)?;
            } else {
                flat.insert(format!("{prefix}{}", e.n), Entry { m: e.m, h: e.h });
            }
        }
        Ok(())
    }

    pub fn tree_of(&self, commit: &str) -> Res<Flat> {
        if commit.is_empty() {
            return Ok(Flat::new());
        }
        self.get_tree(&self.commit(commit)?.tree)
    }
}

// ---- glob matching (gitignore-style) ----

fn glob(p: &[u8], s: &[u8]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    if p.starts_with(b"**/") {
        if glob(&p[3..], s) {
            return true;
        }
        return (0..s.len()).any(|i| s[i] == b'/' && glob(&p[3..], &s[i + 1..]));
    }
    if p.starts_with(b"**") {
        return (0..=s.len()).any(|i| glob(&p[2..], &s[i..]));
    }
    match p[0] {
        b'*' => {
            let mut i = 0;
            loop {
                if glob(&p[1..], &s[i..]) {
                    return true;
                }
                if i >= s.len() || s[i] == b'/' {
                    return false;
                }
                i += 1;
            }
        }
        b'?' => !s.is_empty() && s[0] != b'/' && glob(&p[1..], &s[1..]),
        c => !s.is_empty() && s[0] == c && glob(&p[1..], &s[1..]),
    }
}

#[derive(Clone, Default)]
pub struct Matcher {
    pats: Vec<(String, bool)>, // pattern, anchored
}

impl Matcher {
    pub fn new<S: AsRef<str>>(lines: &[S]) -> Matcher {
        let mut pats = vec![];
        for l in lines {
            let l = l.as_ref().trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with('!') {
                continue;
            }
            let body = l.trim_end_matches('/');
            let anchored = body.contains('/');
            pats.push((body.trim_start_matches('/').to_string(), anchored));
        }
        Matcher { pats }
    }

    pub fn is_empty(&self) -> bool {
        self.pats.is_empty()
    }

    /// True if the path, or any directory above it, matches a pattern.
    pub fn matches(&self, rel: &str) -> bool {
        let mut ends: Vec<usize> = rel.match_indices('/').map(|(i, _)| i).collect();
        ends.push(rel.len());
        for (pat, anchored) in &self.pats {
            for &e in &ends {
                let cand = &rel[..e];
                let subject = if *anchored { cand } else { cand.rsplit('/').next().unwrap_or(cand) };
                if glob(pat.as_bytes(), subject.as_bytes()) {
                    return true;
                }
            }
        }
        false
    }
}

/// Files that look like credentials are never captured, in any workspace.
pub fn secret_matcher() -> Matcher {
    Matcher::new(&[".env", ".env.*", "*.env", "*.pem", "*.key", "id_rsa", "id_ed25519", "*.p12", "*.pfx", ".netrc", "credentials", "credentials.json", ".npmrc", ".pypirc"])
}

/// Recognises credentials by what they look like, whatever the file is called.
/// Deliberately narrow: only shapes that are almost never anything else.
pub fn looks_secret(data: &[u8]) -> Option<&'static str> {
    if data.len() > 1 << 20 {
        return None;
    }
    let Ok(s) = std::str::from_utf8(data) else { return None };
    let run = |from: &str, min: usize, ok: fn(char) -> bool| -> bool {
        s.match_indices(from).any(|(i, _)| s[i + from.len()..].chars().take_while(|c| ok(*c)).count() >= min)
    };
    let alnum: fn(char) -> bool = |c| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if s.contains("-----BEGIN") && s.contains("PRIVATE KEY-----") {
        return Some("a private key");
    }
    if run("ghp_", 30, alnum) || run("github_pat_", 30, alnum) || run("gho_", 30, alnum) {
        return Some("a GitHub token");
    }
    if run("sk-ant-", 20, alnum) || run("sk-proj-", 20, alnum) {
        return Some("an API key");
    }
    if run("AKIA", 16, |c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return Some("an AWS access key");
    }
    if run("xoxb-", 20, alnum) || run("xoxp-", 20, alnum) {
        return Some("a Slack token");
    }
    let lower = s.to_ascii_lowercase();
    for name in ["aws_secret_access_key", "api_key", "apikey", "secret_key", "auth_token", "access_token", "password"] {
        for (i, _) in lower.match_indices(name) {
            // name, optional quote, = or :, then a long unbroken value
            let rest = lower[i + name.len()..].trim_start_matches(['"', '\'', ' ']);
            if let Some(v) = rest.strip_prefix('=').or_else(|| rest.strip_prefix(':')) {
                let v = v.trim_start_matches([' ', '"', '\'']);
                let len = v.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_/+.".contains(*c)).count();
                let has_digit = v.chars().take(len).any(|c| c.is_ascii_digit());
                if len >= 20 && has_digit {
                    return Some("a credential assignment");
                }
            }
        }
    }
    None
}

fn load_ignore(dir: &Path) -> Matcher {
    // Tool droppings that are never source, ignored even with no ignore file.
    let mut lines: Vec<String> = ["__pycache__", "*.pyc", "node_modules", ".DS_Store"].iter().map(|s| s.to_string()).collect();
    for name in [".gitignore", ".stintignore"] {
        if let Ok(s) = fs::read_to_string(dir.join(name)) {
            lines.extend(s.lines().map(|l| l.to_string()));
        }
    }
    Matcher::new(&lines)
}

// ---- scanning a working directory ----

#[derive(Serialize, Deserialize, Clone)]
struct StatEntry {
    s: u64,
    t: i128,
    h: String,
    a: i128, // when the hash was taken
}

fn nanos(t: SystemTime) -> i128 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as i128).unwrap_or(0)
}

struct Scanner<'a> {
    repo: &'a Repo,
    ignore: Matcher,
    secrets: Matcher,
    cache: BTreeMap<String, StatEntry>,
    next: BTreeMap<String, StatEntry>,
    flat: Flat,
    withheld: Vec<String>,
    dirty: bool,
    allow: Matcher,
}

impl Scanner<'_> {
    fn walk(&mut self, dir: &Path, prefix: &str) -> Res<()> {
        let mut names: Vec<_> = match fs::read_dir(dir) {
            Ok(rd) => rd.flatten().collect(),
            Err(_) => return Ok(()), // vanished while we were walking
        };
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let name = e.file_name().to_string_lossy().to_string();
            if name == ".stint" || name == ".git" || name == ".stint-ws" {
                continue;
            }
            let rel = format!("{prefix}{name}");
            if self.ignore.matches(&rel) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
            if meta.is_dir() {
                self.walk(&e.path(), &format!("{rel}/"))?;
                continue;
            }
            if self.secrets.matches(&rel) {
                self.withheld.push(rel);
                continue;
            }
            if meta.file_type().is_symlink() {
                let target = fs::read_link(e.path())?;
                let h = self.repo.put("blob", target.to_string_lossy().as_bytes())?;
                self.flat.insert(rel, Entry { m: "l".into(), h });
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let mode = if is_exec(&meta) { "x" } else { "f" };
            let mt = meta.modified().map(nanos).unwrap_or(0);
            if let Some(c) = self.cache.get(&rel) {
                // Trust the cached hash only when the file has been quiet for a
                // while before we hashed it; otherwise a same-instant edit could hide.
                if c.s == meta.len() && c.t == mt && c.a - mt > 2_000_000_000 {
                    self.flat.insert(rel.clone(), Entry { m: mode.into(), h: c.h.clone() });
                    self.next.insert(rel, c.clone());
                    continue;
                }
            }
            self.dirty = true;
            let h = if meta.len() > crate::pack::CHUNK_OVER {
                let Ok(h) = self.repo.put_chunked(&e.path()) else { continue };
                h
            } else {
                let Ok(data) = fs::read(e.path()) else { continue };
                if let Some(kind) = looks_secret(&data) {
                    if !self.allow.matches(&rel) {
                        self.withheld.push(format!("{rel} (contains what looks like {kind})"));
                        continue;
                    }
                }
                self.repo.put("blob", &data)?
            };
            self.flat.insert(rel.clone(), Entry { m: mode.into(), h: h.clone() });
            self.next.insert(rel, StatEntry { s: meta.len(), t: mt, h, a: nanos(SystemTime::now()) });
        }
        Ok(())
    }
}

#[cfg(unix)]
fn is_exec(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}
#[cfg(not(unix))]
fn is_exec(_: &fs::Metadata) -> bool {
    false
}

impl Repo {
    /// Reads a working directory into a flat tree, storing new file content as
    /// blobs. Returns the tree and the paths withheld as probable secrets.
    pub fn scan(&self, dir: &Path, cache_name: &str) -> Res<(Flat, Vec<String>)> {
        let cache_path = self.dir.join("cache").join(format!("{cache_name}.json"));
        let cache = fs::read(&cache_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut sc = Scanner {
            repo: self,
            ignore: load_ignore(dir),
            secrets: secret_matcher(),
            cache,
            next: BTreeMap::new(),
            flat: Flat::new(),
            withheld: vec![],
            dirty: false,
            allow: Matcher::new(&fs::read_to_string(dir.join(".stintallow")).unwrap_or_default().lines().collect::<Vec<_>>()),
        };
        let had = sc.cache.len();
        sc.walk(dir, "")?;
        sc.dirty |= sc.next.len() != had;
        if sc.dirty {
            if let Ok(b) = serde_json::to_vec(&sc.next) {
                let _ = write_atomic(&cache_path, &b, 0o644);
            }
        }
        Ok((sc.flat, sc.withheld))
    }

    /// Changes `dir` from tree `from` to tree `to`, touching only paths that
    /// differ. Files stint does not track are left alone.
    pub fn materialize(&self, dir: &Path, from: &Flat, to: &Flat) -> Res<()> {
        for p in from.keys() {
            if !to.contains_key(p) {
                let full = dir.join(p);
                let _ = fs::remove_file(&full);
                let mut d = full.parent();
                while let Some(x) = d {
                    if x == dir || fs::remove_dir(x).is_err() {
                        break;
                    }
                    d = x.parent();
                }
            }
        }
        for (p, e) in to {
            let full = dir.join(p);
            if from.get(p) == Some(e) && fs::symlink_metadata(&full).is_ok() {
                continue;
            }
            let data = self.blob(&e.h)?;
            if let Some(parent) = full.parent() {
                if fs::create_dir_all(parent).is_err() {
                    // A file sits where a directory is needed.
                    let mut x = parent;
                    while x != dir {
                        if fs::symlink_metadata(x).map(|m| !m.is_dir()).unwrap_or(false) {
                            let _ = fs::remove_file(x);
                        }
                        match x.parent() {
                            Some(up) => x = up,
                            None => break,
                        }
                    }
                    fs::create_dir_all(parent)?;
                }
            }
            if fs::symlink_metadata(&full).map(|m| m.is_dir()).unwrap_or(false) {
                fs::remove_dir_all(&full)?;
            }
            if e.m == "l" {
                let _ = fs::remove_file(&full);
                #[cfg(unix)]
                std::os::unix::fs::symlink(String::from_utf8_lossy(&data).to_string(), &full)?;
                continue;
            }
            let _ = fs::remove_file(&full);
            write_atomic(&full, &data, if e.m == "x" { 0o755 } else { 0o644 })?;
        }
        Ok(())
    }
}

// ---- comparing trees ----

#[derive(Debug, Clone, Serialize)]
pub struct FileChange {
    pub path: String,
    pub status: String, // added | modified | deleted
}

pub fn diff_flat(a: &Flat, b: &Flat) -> Vec<FileChange> {
    let mut out = vec![];
    for (p, e) in b {
        match a.get(p) {
            None => out.push(FileChange { path: p.clone(), status: "added".into() }),
            Some(old) if old != e => out.push(FileChange { path: p.clone(), status: "modified".into() }),
            _ => {}
        }
    }
    for p in a.keys() {
        if !b.contains_key(p) {
            out.push(FileChange { path: p.clone(), status: "deleted".into() });
        }
    }
    out.sort_by(|x, y| x.path.cmp(&y.path));
    out
}

pub fn is_binary(b: &[u8]) -> bool {
    b[..b.len().min(8000)].contains(&0)
}
