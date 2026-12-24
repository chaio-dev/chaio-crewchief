//! A repository is a directory of immutable, content-addressed objects plus one
//! mutable pointer (`head`) to the latest operation. Every operation records the
//! complete view of the repository, so any earlier state can be restored.

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FORMAT: &str = "stint-1 blake3";

/// An error that tells the caller what it can do next.
#[derive(Debug, Clone, Serialize)]
pub struct Fail {
    pub error: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(msg: impl Into<String>, next: &[&str]) -> Res<T> {
    Err(Fail { error: msg.into(), next: next.iter().map(|s| s.to_string()).collect() })
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Fail { error: e.to_string(), next: vec![] }
    }
}
impl From<serde_json::Error> for Fail {
    fn from(e: serde_json::Error) -> Self {
        Fail { error: format!("corrupt record: {e}"), next: vec![] }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Author {
    pub human: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub agent: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
}

impl std::fmt::Display for Author {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.human)?;
        if !self.agent.is_empty() {
            write!(f, " via {}", self.agent)?;
        }
        if !self.model.is_empty() {
            write!(f, " ({})", self.model)?;
        }
        Ok(())
    }
}

pub fn whoami() -> Author {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let mut human = env("STINT_HUMAN");
    if human.is_empty() {
        human = env("USER");
    }
    if human.is_empty() {
        human = env("LOGNAME");
    }
    if human.is_empty() {
        human = std::process::Command::new("id").arg("-un").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    }
    if human.is_empty() {
        human = "unknown".into();
    }
    Author { human, agent: env("STINT_AGENT"), model: env("STINT_MODEL") }
}

/// A state of the tree with its story. Checkpoints in a workspace and landed
/// changes on a line share this shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Commit {
    pub kind: String, // root | snapshot | landed | merge
    pub tree: String,
    pub parents: Vec<String>,
    pub change: String,
    pub task: String,
    pub intent: String,
    pub message: String,
    pub author: Author,
    pub time: String,
    pub evidence: Vec<String>,
    pub attempt: String, // checkpoint chain that produced a landed change
    pub base: String,    // for a checkpoint: the line state it was taken against
    pub reverts: String,
    pub conflicts: Vec<String>,
    pub git: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub name: String,
    pub path: String,
    pub line: String,
    pub task: String,
    pub change: String,
    pub base: String, // commit on the line this workspace was last synced to
    pub head: String, // latest checkpoint
    pub conflicts: Vec<String>,
    pub merge_parent: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attempt {
    pub workspace: String,
    pub change: String,
    pub status: String, // active | landed | abandoned
    pub reason: String,
    pub head: String,
    pub landed: String,
    pub by: Author,
    pub started: String,
    pub ended: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub intent: String,
    pub created: String,
    pub by: Author,
    pub attempts: Vec<Attempt>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub lines: BTreeMap<String, String>,
    pub workspaces: BTreeMap<String, Workspace>,
    pub tasks: BTreeMap<String, Task>,
}

/// A view as stored: tasks are split into pieces (see `Repo::put_view`).
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredView {
    lines: BTreeMap<String, String>,
    workspaces: BTreeMap<String, Workspace>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    tasks: BTreeMap<String, Task>,
    task_pieces: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Op {
    pub parent: String,
    pub view: String,
    pub kind: String,
    pub desc: String,
    pub workspace: String,
    pub auto: bool, // automatic save, skipped by undo
    pub undid: String,
    pub author: Author,
    pub time: String,
}

impl Op {
    pub fn new(kind: &str, desc: impl Into<String>) -> Op {
        Op { kind: kind.into(), desc: desc.into(), ..Default::default() }
    }
    pub fn ws(mut self, name: &str) -> Op {
        self.workspace = name.into();
        self
    }
    pub fn auto(mut self, a: bool) -> Op {
        self.auto = a;
        self
    }
}

// ---- time and ids ----

pub fn now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_id(prefix: &str) -> String {
    let mut b = [0u8; 5];
    let ok = fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok();
    if !ok {
        let seed = format!(
            "{:?}{}{}",
            SystemTime::now().duration_since(UNIX_EPOCH),
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        );
        b.copy_from_slice(&blake3::hash(seed.as_bytes()).as_bytes()[..5]);
    }
    format!("{prefix}{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

pub fn short(h: &str) -> &str {
    if h.len() > 10 {
        &h[..10]
    } else {
        h
    }
}

// ---- repository ----

#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf, // directory that contains .stint
    pub dir: PathBuf,  // root/.stint
    /// Trees already read or written by this process, by tree id.
    pub trees: std::cell::RefCell<std::collections::HashMap<String, crate::tree::Flat>>,
    /// Ids of view pieces this process has read or written, so an unchanged
    /// piece is never written twice.
    pub known: std::cell::RefCell<std::collections::HashSet<String>>,
    /// Task pieces already parsed by this process. Most pieces are the same
    /// from one view to the next, so each is read once.
    pub pieces: std::cell::RefCell<std::collections::HashMap<String, std::rc::Rc<BTreeMap<String, Task>>>>,
    pub piece_maps: std::cell::RefCell<std::collections::HashMap<String, std::rc::Rc<BTreeMap<String, String>>>>,
    /// Pack indexes, loaded on first use.
    pub packs: std::cell::RefCell<Option<Vec<crate::pack::Pack>>>,
}

pub fn hash_of(kind: &str, data: &[u8]) -> String {
    let mut h = blake3::Hasher::new();
    h.update(format!("{kind} {}\0", data.len()).as_bytes());
    h.update(data);
    h.finalize().to_hex().to_string()
}

pub fn write_atomic(path: &Path, data: &[u8], mode: u32) -> Res<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_file_name(format!(
        ".tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    }
    let _ = mode;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

impl Repo {
    pub fn at(root: &Path) -> Repo {
        Repo { root: root.to_path_buf(), dir: root.join(".stint"), trees: Default::default(), packs: Default::default(), known: Default::default(), pieces: Default::default(), piece_maps: Default::default() }
    }

    fn obj_path(&self, hash: &str) -> PathBuf {
        self.dir.join("objects").join(&hash[..2]).join(&hash[2..])
    }

    pub fn has(&self, hash: &str) -> bool {
        hash.len() > 2 && (self.obj_path(hash).exists() || self.packed(hash).is_some())
    }

    pub fn put(&self, kind: &str, data: &[u8]) -> Res<String> {
        let hash = hash_of(kind, data);
        let p = self.obj_path(&hash);
        if p.exists() || self.packed(&hash).is_some() {
            return Ok(hash);
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(format!("{kind} {}\0", data.len()).as_bytes())?;
        enc.write_all(data)?;
        write_atomic(&p, &enc.finish()?, 0o444)?;
        Ok(hash)
    }

    /// Reads an object and verifies it against its own name.
    pub fn get(&self, hash: &str) -> Res<(String, Vec<u8>)> {
        if hash.len() < 3 {
            return fail(format!("bad object id {hash:?}"), &[]);
        }
        let packed: Vec<u8> = match fs::read(self.obj_path(hash)) {
            Ok(b) => b,
            Err(_) => match self.packed(hash) {
                Some(b) => b,
                None => return fail(format!("object {} is missing", short(hash)), &[]),
            },
        };
        let mut raw = Vec::new();
        if ZlibDecoder::new(&packed[..]).read_to_end(&mut raw).is_err() {
            return fail(format!("object {} is corrupt", short(hash)), &[]);
        }
        let Some(i) = raw.iter().position(|&b| b == 0) else {
            return fail(format!("object {} is corrupt", short(hash)), &[]);
        };
        let header = String::from_utf8_lossy(&raw[..i]).to_string();
        let kind = header.split(' ').next().unwrap_or("").to_string();
        let data = raw[i + 1..].to_vec();
        if hash_of(&kind, &data) != hash {
            return fail(format!("object {} failed its integrity check", short(hash)), &[]);
        }
        Ok((kind, data))
    }

    pub fn put_json<T: Serialize>(&self, kind: &str, v: &T) -> Res<String> {
        self.put(kind, &serde_json::to_vec(v)?)
    }

    pub fn get_json<T: DeserializeOwned>(&self, hash: &str, kind: &str) -> Res<T> {
        let (k, data) = self.get(hash)?;
        if k != kind {
            return fail(format!("object {} is a {k}, not a {kind}", short(hash)), &[]);
        }
        Ok(serde_json::from_slice(&data)?)
    }

    pub fn commit(&self, hash: &str) -> Res<Commit> {
        self.get_json(hash, "commit")
    }

    /// File content. Large files are stored as a list of chunks, so an edit
    /// to a big file stores only the chunks that changed.
    pub fn blob(&self, hash: &str) -> Res<Vec<u8>> {
        let (kind, data) = self.get(hash)?;
        if kind != "chunked" {
            return Ok(data);
        }
        let list: crate::pack::Chunked = serde_json::from_slice(&data)?;
        let mut out = Vec::with_capacity(list.size as usize);
        for c in &list.chunks {
            out.extend_from_slice(&self.get(c)?.1);
        }
        Ok(out)
    }

    /// Expands a unique object-id prefix.
    pub fn resolve(&self, prefix: &str) -> Res<String> {
        if prefix.len() == 64 {
            return Ok(prefix.to_string());
        }
        if prefix.len() < 4 || !prefix.chars().all(|c| c.is_ascii_hexdigit()) {
            return fail(format!("{prefix:?} is not an id; give at least 4 hex characters"), &[]);
        }
        let mut found = vec![];
        if let Ok(rd) = fs::read_dir(self.dir.join("objects").join(&prefix[..2])) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&prefix[2..]) {
                    found.push(format!("{}{}", &prefix[..2], name));
                }
            }
        }
        found.extend(self.packed_prefix(prefix));
        found.sort();
        found.dedup();
        match found.len() {
            1 => Ok(found.remove(0)),
            0 => fail(format!("nothing matches id {prefix:?}"), &[]),
            n => fail(format!("id {prefix:?} is ambiguous ({n} matches)"), &[]),
        }
    }

    // ---- head, lock, view ----

    /// Takes an exclusive lock that the operating system releases if this
    /// process dies, so a crash can never leave the repository stuck.
    pub fn lock_named(&self, name: &str) -> Res<fs::File> {
        let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join(name))?;
        f.lock()?;
        Ok(f)
    }

    pub fn head_id(&self) -> Res<String> {
        match fs::read_to_string(self.dir.join("head")) {
            Ok(s) => Ok(s.trim().to_string()),
            Err(_) => fail("not a stint repository (no head)", &["stint init"]),
        }
    }

    pub fn op(&self, id: &str) -> Res<Op> {
        self.get_json(id, "op")
    }

    pub fn view_of(&self, op: &Op) -> Res<View> {
        self.get_view(&op.view)
    }

    /// Reads a view. Tasks are kept in a small tree of pieces keyed by a hash
    /// of the task id, so recording an operation stores only the pieces that
    /// changed instead of the whole task list.
    pub fn get_view(&self, hash: &str) -> Res<View> {
        let sv: StoredView = self.get_json(hash, "view")?;
        let mut v = View { lines: sv.lines, workspaces: sv.workspaces, tasks: sv.tasks };
        for mid_id in sv.task_pieces.values() {
            let cached = self.piece_maps.borrow().get(mid_id).cloned();
            let mid = match cached {
                Some(m) => m,
                None => {
                    let m: std::rc::Rc<BTreeMap<String, String>> = std::rc::Rc::new(self.get_json(mid_id, "taskmap")?);
                    self.known.borrow_mut().insert(mid_id.clone());
                    self.piece_maps.borrow_mut().insert(mid_id.clone(), m.clone());
                    m
                }
            };
            for leaf_id in mid.values() {
                let cached = self.pieces.borrow().get(leaf_id).cloned();
                let leaf = match cached {
                    Some(l) => l,
                    None => {
                        let l: std::rc::Rc<BTreeMap<String, Task>> = std::rc::Rc::new(self.get_json(leaf_id, "tasks")?);
                        self.known.borrow_mut().insert(leaf_id.clone());
                        self.pieces.borrow_mut().insert(leaf_id.clone(), l.clone());
                        l
                    }
                };
                v.tasks.extend(leaf.iter().map(|(k, t)| (k.clone(), t.clone())));
            }
        }
        Ok(v)
    }

    fn put_known(&self, kind: &str, data: &[u8]) -> Res<String> {
        let id = hash_of(kind, data);
        if !self.known.borrow().contains(&id) {
            self.put(kind, data)?;
            self.known.borrow_mut().insert(id.clone());
        }
        Ok(id)
    }

    pub fn put_view(&self, v: &View) -> Res<String> {
        let mut leaves: BTreeMap<String, BTreeMap<&String, &Task>> = BTreeMap::new();
        for (id, t) in &v.tasks {
            let key = blake3::hash(id.as_bytes()).to_hex()[..2].to_string();
            leaves.entry(key).or_default().insert(id, t);
        }
        let mut mids: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (key, leaf) in &leaves {
            let id = self.put_known("tasks", &serde_json::to_vec(leaf)?)?;
            mids.entry(key[..1].to_string()).or_default().insert(key[1..].to_string(), id);
        }
        let mut sv = StoredView { lines: v.lines.clone(), workspaces: v.workspaces.clone(), ..Default::default() };
        for (k, mid) in &mids {
            sv.task_pieces.insert(k.clone(), self.put_known("taskmap", &serde_json::to_vec(mid)?)?);
        }
        self.put_json("view", &sv)
    }

    pub fn view(&self) -> Res<View> {
        self.view_of(&self.op(&self.head_id()?)?)
    }

    /// Applies `f` to the latest view under the lock and records one operation.
    /// `f` returns false to finish without recording anything. Slow work
    /// (hashing files, running checks) belongs outside `f`.
    pub fn update<F>(&self, mut op: Op, f: F) -> Res<String>
    where
        F: FnOnce(&mut View) -> Res<bool>,
    {
        let _guard = self.lock_named("lock")?;
        let parent = self.head_id()?;
        let mut v = self.view_of(&self.op(&parent)?)?;
        if !f(&mut v)? {
            return Ok(parent);
        }
        op.view = self.put_view(&v)?;
        op.parent = parent;
        op.time = now();
        op.author = whoami();
        let id = self.put_json("op", &op)?;
        write_atomic(&self.dir.join("head"), format!("{id}\n").as_bytes(), 0o644)?;
        drop(_guard);
        // Now and then, gather loose objects into a pack so their number stays bounded.
        if id.starts_with("00") || id.starts_with("01") {
            if let Ok(_p) = self.lock_named("pack.lock") {
                let _ = self.pack_loose();
            }
        }
        Ok(id)
    }

    /// Walks the first-parent history of a line or workspace head.
    pub fn first_parents(&self, mut h: String, limit: usize) -> Res<Vec<(String, Commit)>> {
        let mut out = vec![];
        while !h.is_empty() && out.len() < limit {
            let c = self.commit(&h)?;
            let next = c.parents.first().cloned().unwrap_or_default();
            out.push((h, c));
            h = next;
        }
        Ok(out)
    }
}

#[derive(Serialize, Deserialize)]
pub struct WsMarker {
    pub repo: String,
    pub name: String,
}

/// Walks up from `dir` to find the repository and the workspace `dir` is in.
pub fn locate(dir: &Path) -> Res<(Repo, String)> {
    let dir = fs::canonicalize(dir)?;
    let mut d: &Path = &dir;
    loop {
        if let Ok(b) = fs::read(d.join(".stint-ws")) {
            if let Ok(m) = serde_json::from_slice::<WsMarker>(&b) {
                return Ok((Repo::at(Path::new(&m.repo)), m.name));
            }
        }
        if d.join(".stint").join("head").is_file() {
            return Ok((Repo::at(d), "home".into()));
        }
        match d.parent() {
            Some(p) => d = p,
            None => return fail("not inside a stint repository", &["stint init"]),
        }
    }
}
