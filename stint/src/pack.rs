//! Storage for the two extremes: very large files and very many small ones.
//!
//! Large files are cut into chunks at boundaries chosen by their content, so
//! a small edit to a big file stores only the chunks around the edit. Small
//! objects can be gathered into pack files, so tens of thousands of them do
//! not each occupy a disk block.

use crate::store::*;
use crate::work::{out, Out};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const CHUNK_OVER: u64 = 4 << 20; // files larger than this are chunked
const MIN: usize = 64 << 10;
const MAX: usize = 1 << 20;
const MASK: u64 = (1 << 18) - 1; // a boundary about every 256 KiB

#[derive(Serialize, Deserialize)]
pub struct Chunked {
    pub size: u64,
    pub chunks: Vec<String>,
}

fn gear() -> [u64; 256] {
    let mut t = [0u64; 256];
    for (i, v) in t.iter_mut().enumerate() {
        let h = blake3::hash(&[b's', b't', b'i', b'n', b't', i as u8]);
        *v = u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap());
    }
    t
}

impl Repo {
    /// Stores a large file as content-defined chunks, reading it as a stream.
    pub fn put_chunked(&self, path: &Path) -> Res<String> {
        let table = gear();
        let mut f = fs::File::open(path)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut cur: Vec<u8> = Vec::with_capacity(MAX);
        let mut list = Chunked { size: 0, chunks: vec![] };
        let mut h: u64 = 0;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            list.size += n as u64;
            for &b in &buf[..n] {
                cur.push(b);
                h = (h << 1).wrapping_add(table[b as usize]);
                if (cur.len() >= MIN && h & MASK == 0) || cur.len() >= MAX {
                    list.chunks.push(self.put("blob", &cur)?);
                    cur.clear();
                    h = 0;
                }
            }
        }
        if !cur.is_empty() {
            list.chunks.push(self.put("blob", &cur)?);
        }
        self.put_json("chunked", &list)
    }
}

// ---- packs ----

const REC: usize = 32 + 8 + 4;

#[derive(Debug, Clone)]
pub struct Pack {
    path: PathBuf,
    index: Vec<u8>, // sorted records: 32-byte id, u64 offset, u32 length
}

fn hex_to_bytes(h: &str) -> Option<[u8; 32]> {
    if h.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

impl Pack {
    fn find(&self, id: &[u8; 32]) -> Option<(u64, u32)> {
        let n = self.index.len() / REC;
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let rec = &self.index[mid * REC..mid * REC + REC];
            match rec[..32].cmp(&id[..]) {
                std::cmp::Ordering::Equal => {
                    return Some((u64::from_le_bytes(rec[32..40].try_into().unwrap()), u32::from_le_bytes(rec[40..44].try_into().unwrap())));
                }
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }
}

impl Repo {
    fn load_packs(&self) -> Vec<Pack> {
        let mut v = vec![];
        if let Ok(rd) = fs::read_dir(self.dir.join("packs")) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().map(|x| x == "idx").unwrap_or(false) {
                    if let Ok(index) = fs::read(&p) {
                        v.push(Pack { path: p.with_extension("pack"), index });
                    }
                }
            }
        }
        v
    }

    /// The compressed bytes of a packed object, if any pack holds it.
    pub fn packed(&self, hash: &str) -> Option<Vec<u8>> {
        let id = hex_to_bytes(hash)?;
        for attempt in 0..2 {
            if self.packs.borrow().is_none() || attempt == 1 {
                // A second look covers a pack written by another process
                // after this one loaded its list.
                let fresh = self.load_packs();
                let same = self.packs.borrow().as_ref().map(|p| p.len() == fresh.len()).unwrap_or(false);
                if attempt == 1 && same {
                    return None;
                }
                *self.packs.borrow_mut() = Some(fresh);
            }
            let packs = self.packs.borrow();
            for p in packs.as_ref().unwrap() {
                if let Some((off, len)) = p.find(&id) {
                    let mut f = fs::File::open(&p.path).ok()?;
                    f.seek(SeekFrom::Start(off)).ok()?;
                    let mut buf = vec![0u8; len as usize];
                    f.read_exact(&mut buf).ok()?;
                    return Some(buf);
                }
            }
        }
        None
    }

    /// Gathers loose objects into one pack file. Objects stay immutable and
    /// are still verified against their names on every read.
    pub fn pack_loose(&self) -> Res<(usize, u64)> {
        let mut found: Vec<([u8; 32], PathBuf)> = vec![];
        if let Ok(rd) = fs::read_dir(self.dir.join("objects")) {
            for sub in rd.flatten() {
                let Ok(inner) = fs::read_dir(sub.path()) else { continue };
                for e in inner.flatten() {
                    let name = format!("{}{}", sub.file_name().to_string_lossy(), e.file_name().to_string_lossy());
                    if let Some(id) = hex_to_bytes(&name) {
                        found.push((id, e.path()));
                    }
                }
            }
        }
        if found.is_empty() {
            return Ok((0, 0));
        }
        found.sort();
        let name = new_id("p");
        let dir = self.dir.join("packs");
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".tmp-{name}"));
        let mut out = std::io::BufWriter::new(fs::File::create(&tmp)?);
        let mut index = Vec::with_capacity(found.len() * REC);
        let mut off = 0u64;
        let mut done = vec![];
        for (id, path) in &found {
            let Ok(data) = fs::read(path) else { continue };
            out.write_all(&data)?;
            index.extend_from_slice(id);
            index.extend_from_slice(&off.to_le_bytes());
            index.extend_from_slice(&(data.len() as u32).to_le_bytes());
            off += data.len() as u64;
            done.push(path);
        }
        out.flush()?;
        out.get_ref().sync_all()?;
        drop(out);
        fs::rename(&tmp, dir.join(format!("{name}.pack")))?;
        // The index appears last and atomically; only then are loose copies removed.
        write_atomic(&dir.join(format!("{name}.idx")), &index, 0o444)?;
        for p in &done {
            let _ = fs::remove_file(p);
        }
        *self.packs.borrow_mut() = None;
        Ok((done.len(), off))
    }
}

/// Reads and verifies everything reachable from the repository's current
/// state and its whole operation log.
pub fn cmd_fsck(r: &Repo) -> Res<Out> {
    use std::collections::BTreeSet;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut problems: Vec<String> = vec![];
    let (mut ops, mut commits, mut files) = (0usize, 0usize, 0usize);
    let mut todo: Vec<String> = vec![];
    let mut id = r.head_id()?;
    let mut views = BTreeSet::new();
    while !id.is_empty() {
        match r.op(&id) {
            Ok(op) => {
                ops += 1;
                views.insert(op.view.clone());
                id = op.parent;
            }
            Err(e) => {
                problems.push(format!("operation {}: {}", short(&id), e.error));
                break;
            }
        }
    }
    for vh in &views {
        match r.get_json::<View>(vh, "view") {
            Ok(v) => {
                todo.extend(v.lines.values().cloned());
                for w in v.workspaces.values() {
                    todo.push(w.head.clone());
                    todo.push(w.base.clone());
                }
                for t in v.tasks.values() {
                    for a in &t.attempts {
                        todo.push(a.head.clone());
                        todo.push(a.landed.clone());
                    }
                }
            }
            Err(e) => problems.push(format!("view {}: {}", short(vh), e.error)),
        }
    }
    let mut trees: BTreeSet<String> = BTreeSet::new();
    while let Some(h) = todo.pop() {
        if h.is_empty() || !seen.insert(h.clone()) {
            continue;
        }
        match r.commit(&h) {
            Ok(c) => {
                commits += 1;
                trees.insert(c.tree);
                todo.extend(c.parents);
                for e in c.evidence {
                    if seen.insert(e.clone()) {
                        if let Err(err) = r.get(&e) {
                            problems.push(format!("evidence {}: {}", short(&e), err.error));
                        }
                    }
                }
            }
            Err(e) => problems.push(format!("state {}: {}", short(&h), e.error)),
        }
    }
    for t in &trees {
        match r.get_tree(t) {
            Ok(flat) => {
                for (p, e) in flat {
                    if seen.insert(e.h.clone()) {
                        files += 1;
                        if let Err(err) = r.blob(&e.h) {
                            problems.push(format!("file {p}: {}", err.error));
                        }
                    }
                }
            }
            Err(e) => problems.push(format!("tree {}: {}", short(t), e.error)),
        }
        r.trees.borrow_mut().clear();
    }
    let text = format!("Checked {ops} operation(s), {commits} saved state(s), {} tree(s), {files} distinct file content(s).", trees.len());
    if problems.is_empty() {
        return out(format!("{text}\nEverything is intact."), json!({"intact": true, "operations": ops, "states": commits, "trees": trees.len(), "contents": files}));
    }
    Err(Fail { error: format!("{text}\n{} problem(s):\n  {}", problems.len(), problems.join("\n  ")), next: vec![] })
}

pub fn cmd_pack(r: &Repo) -> Res<Out> {
    let (n, bytes) = r.pack_loose()?;
    out(format!("Packed {n} object(s) into one file ({bytes} bytes)."), json!({"objects": n, "bytes": bytes}))
}
