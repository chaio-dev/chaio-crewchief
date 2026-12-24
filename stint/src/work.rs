//! Workspace commands: where work happens before it lands.

use crate::merge::*;
use crate::store::*;
use crate::tree::*;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What every command returns: text for people, data for agents.
pub struct Out {
    pub text: String,
    pub data: Value,
    /// Exit status: 0 done, 2 done but something needs attention (conflicts
    /// to settle, a check that failed). Refusals are errors and exit 1.
    pub code: i32,
}

pub fn out(text: impl Into<String>, data: Value) -> Res<Out> {
    Ok(Out { text: text.into().trim_end().to_string(), data, code: 0 })
}

pub fn attention(o: Res<Out>) -> Res<Out> {
    o.map(|mut o| {
        o.code = 2;
        o
    })
}

pub struct Ctx {
    pub r: Repo,
    pub ws: String, // the workspace the command runs in
}

pub fn git(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Option<String> {
    if !dir.join(".git").exists() {
        return None;
    }
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    // Whole words only, so names are never cut mid-word.
    for word in s.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() && out.len() + 1 + word.len() > 28 {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word[..word.len().min(28)]);
    }
    if out.is_empty() {
        "work".into()
    } else {
        out
    }
}

fn free_name(v: &View, want: &str) -> String {
    let mut name = want.to_string();
    let mut i = 2;
    while v.workspaces.contains_key(&name) {
        name = format!("{want}-{i}");
        i += 1;
    }
    name
}

pub fn set_attempt<F: FnOnce(&mut Attempt)>(v: &mut View, w: &Workspace, f: F) {
    if let Some(t) = v.tasks.get_mut(&w.task) {
        if let Some(a) = t.attempts.iter_mut().find(|a| a.change == w.change) {
            f(a);
        }
    }
}

pub fn cmd_init(dir: &Path) -> Res<Out> {
    fs::create_dir_all(dir)?;
    let dir = fs::canonicalize(dir)?;
    let r = Repo::at(&dir);
    if r.dir.join("head").exists() {
        return fail("this directory is already a stint repository", &["stint status"]);
    }
    fs::create_dir_all(r.dir.join("objects"))?;
    fs::write(r.dir.join("format"), format!("{FORMAT}\n"))?;
    let (flat, withheld) = r.scan(&dir, "home")?;
    let tree = r.put_tree(&flat)?;
    let mut root = Commit { kind: "root".into(), tree, author: whoami(), time: now(), message: "Initial state".into(), ..Default::default() };
    let git_head = git(&dir, &["rev-parse", "HEAD"], &[]);
    if let Some(g) = &git_head {
        root.git = g.clone();
        root.message = format!("Imported from Git commit {}", short(g));
    }
    if dir.join(".git").exists() {
        let ex = dir.join(".git/info/exclude");
        let cur = fs::read_to_string(&ex).unwrap_or_default();
        if !cur.contains(".stint") {
            let _ = fs::create_dir_all(dir.join(".git/info"));
            let _ = fs::write(&ex, format!("{cur}\n# stint keeps its data here\n.stint/\n.stint-ws\n"));
        }
    }
    let ch = r.put_json("commit", &root)?;
    if let Some(g) = &git_head {
        write_atomic(&r.dir.join("gitmap").join(&ch), g.as_bytes(), 0o644)?;
    }
    let mut v = View::default();
    v.lines.insert("main".into(), ch.clone());
    v.workspaces.insert(
        "home".into(),
        Workspace { name: "home".into(), path: dir.to_string_lossy().into(), line: "main".into(), base: ch.clone(), head: ch, ..Default::default() },
    );
    let mut op = Op::new("init", "Create repository");
    op.view = r.put_view(&v)?;
    op.time = now();
    op.author = whoami();
    let id = r.put_json("op", &op)?;
    write_atomic(&r.dir.join("head"), format!("{id}\n").as_bytes(), 0o644)?;
    if flat.len() > 2000 {
        r.pack_loose()?;
    }
    let mut text = format!("Created a stint repository in {}\n{} file(s) on line main.", dir.display(), flat.len());
    if dir.join(".git").exists() {
        text += "\nGit is here too: landed changes are mirrored to the Git branch stint/main.";
    }
    if !withheld.is_empty() {
        text += &format!("\nWithheld as probable secrets (never stored): {}", withheld.join(", "));
    }
    out(text, json!({"root": dir, "files": flat.len(), "line": "main", "git": dir.join(".git").exists(), "withheld": withheld}))
}

impl Ctx {
    pub fn get_ws(&self, v: &View) -> Res<Workspace> {
        match v.workspaces.get(&self.ws) {
            Some(w) => Ok(w.clone()),
            None => fail(
                format!("workspace {:?} is finished (it was landed or abandoned), so there is nothing to do in this directory", self.ws),
                &[&format!("cd {}", self.r.root.display()), "stint workspaces", "stint undo"],
            ),
        }
    }

    pub fn ws_dir(&self, name: &str) -> PathBuf {
        self.r.dir.join("ws").join(name)
    }

    pub fn create_workspace_dir(&self, w: &Workspace) -> Res<()> {
        let tree = self.r.tree_of(&w.head)?;
        let path = Path::new(&w.path);
        fs::create_dir_all(path)?;
        let marker = WsMarker { repo: self.r.root.to_string_lossy().into(), name: w.name.clone() };
        fs::write(path.join(".stint-ws"), serde_json::to_vec(&marker)?)?;
        self.r.materialize(path, &Flat::new(), &tree)
    }

    /// Saves the working directory as a checkpoint if it changed. Called at the
    /// start of almost every command, so work is never unsaved for longer than
    /// the gap between two commands.
    pub fn snapshot(&self, label: &str, auto: bool) -> Res<(Workspace, Vec<String>)> {
        let v = self.r.view()?;
        let w = self.get_ws(&v)?;
        let path = Path::new(&w.path);
        if !path.is_dir() {
            return fail(format!("the directory of workspace {:?} is missing: {}", w.name, w.path), &[&format!("stint restore {}   (run from {})", w.name, self.r.root.display())]);
        }
        let (flat, withheld) = self.r.scan(path, &w.name)?;
        let tree = self.r.put_tree(&flat)?;
        let head = self.r.commit(&w.head)?;
        // A conflict clears itself once its markers are gone from the file.
        let mut left = vec![];
        for cf in &w.conflicts {
            let Some(e) = flat.get(conflict_path(cf)) else { continue };
            if cf.contains("marked in the file") && !has_markers(&self.r.blob(&e.h)?) {
                continue;
            }
            left.push(cf.clone());
        }
        if head.tree == tree && label.is_empty() && left.len() == w.conflicts.len() {
            return Ok((w, withheld));
        }
        let cm = Commit {
            kind: "snapshot".into(),
            tree,
            parents: vec![w.head.clone()],
            change: w.change.clone(),
            task: w.task.clone(),
            message: label.into(),
            author: whoami(),
            time: now(),
            conflicts: left.clone(),
            base: w.base.clone(),
            ..Default::default()
        };
        let ch = self.r.put_json("commit", &cm)?;
        let desc = if label.is_empty() { format!("Save {}", w.name) } else { format!("Save {}: {label}", w.name) };
        let mut result = w.clone();
        let name = self.ws.clone();
        self.r.update(Op::new("snapshot", desc).ws(&name).auto(auto), |v| {
            let Some(cur) = v.workspaces.get_mut(&name) else { return fail("the workspace disappeared while saving", &[]) };
            cur.head = ch.clone();
            cur.conflicts = left.clone();
            result = cur.clone();
            let w2 = cur.clone();
            set_attempt(v, &w2, |a| a.head = ch.clone());
            Ok(true)
        })?;
        Ok((result, withheld))
    }
}

pub fn cmd_start(c: &Ctx, intent: &str, name: &str, here: bool) -> Res<Out> {
    if intent.trim().is_empty() {
        return fail("say what this work is for", &["stint start \"Add retry to the uploader\""]);
    }
    if here {
        c.snapshot("", true)?;
    }
    let task = Task { id: new_id("t"), intent: intent.into(), created: now(), by: whoami(), attempts: vec![] };
    let change = new_id("c");
    let mut made = Workspace::default();
    c.r.update(Op::new("start", format!("Start: {intent}")), |v| {
        let w = if here {
            let Some(cur) = v.workspaces.get_mut(&c.ws) else { return fail("this workspace no longer exists", &["stint workspaces"]) };
            if !cur.task.is_empty() {
                return fail(
                    "this workspace is already working on a task",
                    &["stint status", "stint land", "stint abandon -m <reason>", "stint start <intent>   (without --here, for a separate workspace)"],
                );
            }
            cur.task = task.id.clone();
            cur.change = change.clone();
            cur.clone()
        } else {
            let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
            let nm = free_name(v, &if name.is_empty() { slug(intent) } else { name.to_string() });
            let tip = v.lines.get(&line).cloned().unwrap_or_default();
            let w = Workspace {
                name: nm.clone(),
                path: c.ws_dir(&nm).to_string_lossy().into(),
                line,
                task: task.id.clone(),
                change: change.clone(),
                base: tip.clone(),
                head: tip,
                ..Default::default()
            };
            v.workspaces.insert(nm, w.clone());
            w
        };
        let mut t = task.clone();
        t.attempts.push(Attempt { workspace: w.name.clone(), change: change.clone(), status: "active".into(), head: w.head.clone(), by: whoami(), started: now(), ..Default::default() });
        v.tasks.insert(t.id.clone(), t);
        made = w;
        Ok(true)
    })?;
    if !here {
        c.create_workspace_dir(&made)?;
    }
    let mut text = format!("Task {}: {intent}\nWorkspace {}\n  {}", task.id, made.name, made.path);
    if !here {
        text += "\nWork in that directory. Everything written there is saved each time a stint command runs.";
    }
    out(text, json!({"task": task.id, "change": change, "workspace": made.name, "path": made.path, "line": made.line}))
}

pub fn cmd_fork(c: &Ctx, name: &str) -> Res<Out> {
    let (src, _) = c.snapshot("", true)?;
    if src.task.is_empty() {
        return fail("this workspace has no task to fork a second attempt from", &["stint start \"<intent>\""]);
    }
    let change = new_id("c");
    let mut made = Workspace::default();
    c.r.update(Op::new("fork", format!("Fork {}", src.name)), |v| {
        let cur = c.get_ws(v)?;
        let nm = free_name(v, &if name.is_empty() { format!("{}-alt", cur.name) } else { name.to_string() });
        let w = Workspace { name: nm.clone(), path: c.ws_dir(&nm).to_string_lossy().into(), change: change.clone(), ..cur.clone() };
        v.workspaces.insert(nm.clone(), w.clone());
        if let Some(t) = v.tasks.get_mut(&cur.task) {
            t.attempts.push(Attempt { workspace: nm, change: change.clone(), status: "active".into(), head: cur.head.clone(), by: whoami(), started: now(), ..Default::default() });
        }
        made = w;
        Ok(true)
    })?;
    c.create_workspace_dir(&made)?;
    out(
        format!("Forked a second attempt at the same task.\nWorkspace {}\n  {}", made.name, made.path),
        json!({"workspace": made.name, "path": made.path, "change": change, "task": made.task}),
    )
}

/// Finds the line commit an attempt was last synced to, by walking its
/// checkpoints back to the first commit that is not a checkpoint.
fn base_of_attempt(r: &Repo, head: &str, fallback: &str) -> String {
    let mut h = head.to_string();
    for _ in 0..1_000_000 {
        let Ok(cm) = r.commit(&h) else { break };
        if cm.kind != "snapshot" {
            return h;
        }
        if !cm.base.is_empty() {
            return cm.base;
        }
        if cm.message.starts_with("Sync onto ") && cm.parents.len() > 1 {
            return cm.parents[1].clone();
        }
        match cm.parents.first() {
            Some(p) => h = p.clone(),
            None => break,
        }
    }
    fallback.to_string()
}

/// Reopens an abandoned attempt in a fresh workspace.
pub fn cmd_resume(c: &Ctx, change: &str) -> Res<Out> {
    let mut made = Workspace::default();
    c.r.update(Op::new("resume", format!("Resume {change}")), |v| {
        let tip = v.lines.get("main").cloned().unwrap_or_default();
        let mut found = None;
        for (tid, t) in &v.tasks {
            if let Some(a) = t.attempts.iter().find(|a| a.change == change) {
                found = Some((tid.clone(), a.clone()));
            }
        }
        let Some((tid, a)) = found else { return fail(format!("no attempt has change id {change}"), &["stint tasks"]) };
        if a.status != "abandoned" {
            return fail(format!("attempt {change} is {}, not abandoned", a.status), &["stint tasks"]);
        }
        let nm = free_name(v, &a.workspace);
        let w = Workspace {
            name: nm.clone(),
            path: c.ws_dir(&nm).to_string_lossy().into(),
            line: "main".into(),
            task: tid,
            change: change.into(),
            base: base_of_attempt(&c.r, &a.head, &tip),
            head: a.head.clone(),
            ..Default::default()
        };
        v.workspaces.insert(nm.clone(), w.clone());
        set_attempt(v, &w, |a| {
            a.status = "active".into();
            a.reason.clear();
            a.ended.clear();
            a.workspace = nm.clone();
        });
        made = w;
        Ok(true)
    })?;
    c.create_workspace_dir(&made)?;
    out(format!("Resumed attempt {change}.\nWorkspace {}\n  {}", made.name, made.path), json!({"workspace": made.name, "path": made.path}))
}

pub fn cmd_status(c: &Ctx) -> Res<Out> {
    let (w, withheld) = c.snapshot("", true)?;
    let v = c.r.view()?;
    let changes = c.r.diff_trees(&c.r.commit(&w.base)?.tree, &c.r.commit(&w.head)?.tree)?;
    let head = c.r.tree_of(&w.head)?;
    let behind = v.lines.get(&w.line) != Some(&w.base);
    let mut s = format!("Workspace {} on line {}\n", w.name, w.line);
    let intent = v.tasks.get(&w.task).map(|t| t.intent.clone()).unwrap_or_default();
    if intent.is_empty() {
        s += "No task yet. Land changes made here with: stint land -m \"<what and why>\"\n";
    } else {
        s += &format!("Task {}: {intent}\n", w.task);
    }
    let mut incoming = vec![];
    let mut overlap: Vec<String> = vec![];
    if behind {
        let tip = v.lines.get(&w.line).cloned().unwrap_or_default();
        s += "The line has moved since this workspace last synced:\n";
        for (id, cm) in c.r.first_parents(tip.clone(), 200)? {
            if id == w.base || cm.kind == "root" {
                break;
            }
            s += &format!("  incoming  {}  {}  ({})\n", if cm.change.is_empty() { short(&id) } else { &cm.change }, if cm.intent.is_empty() { &cm.message } else { &cm.intent }, cm.author);
            incoming.push(json!({"change": cm.change, "intent": cm.intent, "author": cm.author.to_string()}));
        }
        let theirs: std::collections::BTreeSet<String> = c.r.diff_trees(&c.r.commit(&w.base)?.tree, &c.r.commit(&tip)?.tree)?.into_iter().map(|f| f.path).collect();
        overlap = changes.iter().filter(|f| theirs.contains(&f.path)).map(|f| f.path.clone()).collect();
        if overlap.is_empty() {
            s += "  None of it touches the files you changed. Run: stint sync\n";
        } else {
            s += &format!("  It touches files you changed too: {}\n  See what would happen first with: stint sync --preview\n", overlap.join(", "));
        }
    } else {
        s += &format!("Up to date with line {}.\n", w.line);
    }
    // Early warning: other open workspaces changing the same files.
    let mut also = vec![];
    for (name, other) in &v.workspaces {
        if *name == w.name || changes.is_empty() {
            continue;
        }
        let (Ok(ob), Ok(oh)) = (c.r.commit(&other.base), c.r.commit(&other.head)) else { continue };
        let theirs: std::collections::BTreeSet<String> = c.r.diff_trees(&ob.tree, &oh.tree)?.into_iter().map(|f| f.path).collect();
        let shared: Vec<String> = changes.iter().filter(|f| theirs.contains(&f.path)).map(|f| f.path.clone()).collect();
        if !shared.is_empty() {
            let what = v.tasks.get(&other.task).map(|t| t.intent.clone()).unwrap_or_default();
            also.push(json!({"workspace": name, "intent": what, "files": shared}));
            s += &format!("Heads up: workspace {name} ({what}) is also changing {}\n", shared.join(", "));
        }
    }
    if changes.is_empty() {
        s += "No changes.\n";
    } else {
        s += &format!("{} file(s) changed:\n", changes.len());
        for ch in &changes {
            s += &format!("  {:<9} {}\n", ch.status, ch.path);
        }
    }
    for cf in &w.conflicts {
        s += &format!("  CONFLICT  {cf}\n");
    }
    let checks = crate::verify::check_states(&c.r, &head);
    for (name, state, _) in &checks {
        s += &format!("  check {name:<14} {state}\n");
    }
    if !withheld.is_empty() {
        s += &format!("Withheld as probable secrets (never stored): {}\n  If one of these is not a secret, list it in .stintallow\n", withheld.join(", "));
    }
    let checks_json: Vec<Value> = checks.iter().map(|(n, st, req)| json!({"name": n, "state": st, "required": req})).collect();
    out(
        s,
        json!({"workspace": w.name, "path": w.path, "line": w.line, "task": w.task, "intent": intent, "change": w.change,
               "behind": behind, "incoming": incoming, "incoming_overlap": overlap, "also_changing": also, "changes": changes, "conflicts": w.conflicts, "checks": checks_json, "withheld": withheld}),
    )
}

/// Changes the stated intent of the task this workspace is working on.
pub fn cmd_intent(c: &Ctx, intent: &str) -> Res<Out> {
    let w = c.get_ws(&c.r.view()?)?;
    if w.task.is_empty() || intent.trim().is_empty() {
        return fail("give the new intent, from inside a workspace that has a task", &["stint intent \"<what this work is for>\""]);
    }
    c.r.update(Op::new("intent", format!("Restate task {}: {intent}", w.task)).ws(&w.name), |v| {
        match v.tasks.get_mut(&w.task) {
            Some(t) => t.intent = intent.to_string(),
            None => return fail("the task disappeared", &[]),
        }
        Ok(true)
    })?;
    out(format!("Task {} is now: {intent}", w.task), json!({"task": w.task, "intent": intent}))
}

pub fn cmd_diff(c: &Ctx, paths: &[String], from: &str) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let from_tree = if from.is_empty() {
        c.r.tree_of(&w.base)?
    } else {
        let cps = checkpoints(c, &w, usize::MAX)?;
        let hit = match from.parse::<usize>() {
            Ok(n) if n < cps.len() && from.len() < 6 => Some(cps[n].full.clone()),
            _ => cps.iter().find(|cp| cp.full.starts_with(from) && from.len() >= 4).map(|cp| cp.full.clone()),
        };
        match hit {
            Some(h) => c.r.tree_of(&h)?,
            None => return fail(format!("no checkpoint in this workspace matches {from:?}"), &["stint checkpoints"]),
        }
    };
    let head = c.r.tree_of(&w.head)?;
    let (mut text, mut files) = (String::new(), vec![]);
    let all = [String::new()];
    for only in if paths.is_empty() { &all[..] } else { paths } {
        let (t, f) = c.r.render_diff(&from_tree, &head, only)?;
        if !t.is_empty() {
            text += &t;
            text.push('\n');
        }
        files.extend(f);
    }
    let text = text.trim_end().to_string();
    let shown = if text.is_empty() { "No changes.".to_string() } else { text.clone() };
    out(shown, json!({"files": files, "diff": text}))
}

pub fn cmd_save(c: &Ctx, label: &str) -> Res<Out> {
    let before = c.get_ws(&c.r.view()?)?.head;
    let (w, _) = c.snapshot(label, false)?;
    let text = if w.head == before { "Nothing new to save.".to_string() } else { format!("Saved checkpoint {}.", short(&w.head)) };
    out(text, json!({"checkpoint": short(&w.head), "saved": w.head != before}))
}

struct Checkpoint {
    full: String,
    time: String,
    label: String,
    changed: usize,
}

fn checkpoints(c: &Ctx, w: &Workspace, limit: usize) -> Res<Vec<Checkpoint>> {
    let mut list = vec![];
    let mut h = w.head.clone();
    let base_tree = c.r.commit(&w.base)?.tree;
    while list.len() < limit && !h.is_empty() {
        let cm = c.r.commit(&h)?;
        if cm.kind != "snapshot" {
            list.push(Checkpoint { full: h, time: cm.time, label: "(the line state this workspace started from)".into(), changed: 0 });
            break;
        }
        let parent = cm.parents.first().cloned().unwrap_or_default();
        let own_base = if cm.base.is_empty() { base_tree.clone() } else { c.r.commit(&cm.base)?.tree };
        let changed = c.r.diff_trees(&own_base, &cm.tree)?.len();
        let label = if cm.message.is_empty() { "(automatic)".to_string() } else { cm.message };
        list.push(Checkpoint { full: h, time: cm.time, label, changed });
        h = parent;
    }
    Ok(list)
}

pub fn cmd_checkpoints(c: &Ctx) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let cps = checkpoints(c, &w, 50)?;
    let mut s = String::new();
    let mut data = vec![];
    for (i, cp) in cps.iter().enumerate() {
        s += &format!("{i:<3} {}  {}  {} file(s) differ from the line  {}\n", short(&cp.full), cp.time, cp.changed, cp.label);
        data.push(json!({"n": i, "id": short(&cp.full), "time": cp.time, "files_changed": cp.changed, "label": cp.label}));
    }
    s += "Go back with: stint rewind <id or label>   (numbers work too, but they shift with every save)\nCompare with now: stint diff --from <id>";
    out(s, json!({"checkpoints": data}))
}

pub fn cmd_rewind(c: &Ctx, target: &str) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let cps = checkpoints(c, &w, usize::MAX)?;
    let found = match target.parse::<usize>() {
        Ok(n) if n < cps.len() && target.len() < 6 => Some(cps[n].full.clone()),
        _ => cps
            .iter()
            .find(|cp| cp.full.starts_with(target) && target.len() >= 4)
            .or_else(|| cps.iter().find(|cp| cp.label != "(automatic)" && cp.label.contains(target)))
            .map(|cp| cp.full.clone()),
    };
    let Some(full) = found else { return fail(format!("no checkpoint in this workspace matches {target:?}"), &["stint checkpoints"]) };
    let tc = c.r.commit(&full)?;
    // A checkpoint belongs with the line state it was taken against. Going
    // back to it must also go back to that base, or work that landed since
    // would look like something this workspace deleted.
    let target_base = if tc.kind != "snapshot" { full.clone() } else if tc.base.is_empty() { base_of_attempt(&c.r, &full, &w.base) } else { tc.base.clone() };
    let cur = c.r.tree_of(&w.head)?;
    let to = c.r.get_tree(&tc.tree)?;
    c.r.materialize(Path::new(&w.path), &cur, &to)?;
    // A rewind is a new checkpoint, so it can itself be rewound.
    let cm = Commit {
        kind: "snapshot".into(),
        tree: tc.tree.clone(),
        parents: vec![w.head.clone()],
        change: w.change.clone(),
        task: w.task.clone(),
        message: format!("Rewind to {}", short(&full)),
        author: whoami(),
        time: now(),
        base: target_base.clone(),
        conflicts: tc.conflicts.clone(),
        ..Default::default()
    };
    let ch = c.r.put_json("commit", &cm)?;
    c.r.update(Op::new("rewind", format!("Rewind {} to {}", w.name, short(&full))).ws(&w.name), |v| {
        let Some(cw) = v.workspaces.get_mut(&c.ws) else { return fail("the workspace disappeared", &[]) };
        cw.head = ch.clone();
        cw.base = target_base.clone();
        cw.conflicts = tc.conflicts.clone();
        let w2 = cw.clone();
        set_attempt(v, &w2, |a| a.head = ch.clone());
        Ok(true)
    })?;
    out(
        format!("Rewound {} to checkpoint {} ({} file(s) restored). The state you left is checkpoint 1.{}", w.name, short(&full), diff_flat(&cur, &to).len(),
            if target_base != w.base { "\nThat checkpoint was taken before your last sync, so this workspace is behind the line again; stint sync brings it forward." } else { "" }),
        json!({"workspace": w.name, "checkpoint": short(&full)}),
    )
}

impl Ctx {
    /// Brings the workspace onto the latest state of its line. Conflicts are
    /// written into the files and recorded; this never fails because of them.
    pub fn sync(&self) -> Res<(Workspace, bool)> {
        self.sync_as(false)
    }

    pub fn sync_as(&self, auto: bool) -> Res<(Workspace, bool)> {
        let (w, _) = self.snapshot("", true)?;
        let v = self.r.view()?;
        let tip = v.lines.get(&w.line).cloned().unwrap_or_default();
        if tip == w.base {
            return Ok((w, false));
        }
        if !w.conflicts.is_empty() {
            // Merging again over unsettled markers would nest them.
            return Err(Fail {
                error: format!("the line has moved again, but this workspace still has conflicts from the last sync. Settle those first.\n{}", conflict_text(&w.conflicts)),
                next: vec!["edit the conflicted files and delete the markers".into(), "stint sync".into()],
            });
        }
        let ours = self.r.tree_of(&w.head)?;
        let m = self.r.merge_trees(&self.r.tree_of(&w.base)?, &ours, &self.r.tree_of(&tip)?, "this workspace", &format!("line {}", w.line))?;
        self.r.materialize(Path::new(&w.path), &ours, &m.tree)?;
        let tree = self.r.put_tree(&m.tree)?;
        let conflicts = m.conflicts.clone();
        for h in &m.hints {
            eprintln!("hint: {h}");
        }
        let cm = Commit {
            kind: "snapshot".into(),
            tree,
            parents: vec![w.head.clone(), tip.clone()],
            change: w.change.clone(),
            task: w.task.clone(),
            message: format!("Sync onto {}", short(&tip)),
            author: whoami(),
            time: now(),
            base: tip.clone(),
            conflicts: conflicts.clone(),
            ..Default::default()
        };
        let ch = self.r.put_json("commit", &cm)?;
        let mut result = w.clone();
        self.r.update(Op::new("sync", format!("Sync {} onto line {}", w.name, w.line)).ws(&w.name).auto(auto), |v| {
            let Some(cw) = v.workspaces.get_mut(&self.ws) else { return fail("the workspace disappeared", &[]) };
            cw.head = ch.clone();
            cw.base = tip.clone();
            cw.conflicts = conflicts.clone();
            result = cw.clone();
            let w2 = cw.clone();
            set_attempt(v, &w2, |a| a.head = ch.clone());
            Ok(true)
        })?;
        Ok((result, true))
    }
}

/// Empties a finished workspace directory but leaves the directory itself, so
/// a shell or agent still standing in it is not left in a deleted directory.
/// Only files stint holds a copy of are removed. Anything it does not store
/// (withheld secrets, ignored files) is somebody's only copy and stays.
/// Returns how many such files were left.
pub fn clear_workspace_dir(r: &Repo, path: &Path, tracked: &Flat) -> usize {
    let _ = r.materialize(path, tracked, &Flat::new());
    fn count(p: &Path) -> usize {
        let Ok(rd) = fs::read_dir(p) else { return 0 };
        rd.flatten().map(|e| if e.path().is_dir() && !e.path().is_symlink() { count(&e.path()) } else if e.file_name() == ".stint-ws" { 0 } else { 1 }).sum()
    }
    count(path)
}

/// Recreates the directory of a workspace whose directory was deleted by hand.
pub fn cmd_restore(c: &Ctx, name: &str) -> Res<Out> {
    let v = c.r.view()?;
    let Some(w) = v.workspaces.get(name) else { return fail(format!("there is no open workspace named {name:?}"), &["stint workspaces"]) };
    if Path::new(&w.path).join(".stint-ws").exists() && name != "home" {
        return fail(format!("workspace {name} still has its directory: {}", w.path), &[]);
    }
    c.create_workspace_dir(w)?;
    out(format!("Restored workspace {name} from its last checkpoint:\n  {}", w.path), json!({"workspace": name, "path": w.path}))
}

thread_local! {
    /// The conflicts behind the latest refusal, for machine-readable output.
    pub static LAST_CONFLICTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn conflict_text(conflicts: &[String]) -> String {
    LAST_CONFLICTS.with(|c| *c.borrow_mut() = conflicts.to_vec());
    let mut s = format!("{} conflict(s) were saved, not lost:\n", conflicts.len());
    for cf in conflicts {
        s += &format!("  {cf}\n");
    }
    s += "Each marked region shows your side, the common ancestor, and the line's side.\nEdit the file and delete the marker lines; stint sees a conflict as settled once its markers are gone.\nYou can keep working, saving and running checks in the meantime.\n";
    s
}

/// Reports what a sync would do, changing nothing.
pub fn cmd_sync_preview(c: &Ctx) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let v = c.r.view()?;
    let tip = v.lines.get(&w.line).cloned().unwrap_or_default();
    if tip == w.base {
        return out(format!("Already up to date with line {}.", w.line), json!({"line_moved": false, "changed": false, "conflicts": [], "incoming_files": []}));
    }
    let (base, theirs) = (c.r.tree_of(&w.base)?, c.r.tree_of(&tip)?);
    let m = c.r.merge_trees(&base, &c.r.tree_of(&w.head)?, &theirs, "this workspace", &format!("line {}", w.line))?;
    let files = diff_flat(&base, &theirs);
    let mut s = format!("A sync would bring in {} file change(s) from line {}:\n", files.len(), w.line);
    for f in &files {
        s += &format!("  {:<9} {}\n", f.status, f.path);
    }
    if m.conflicts.is_empty() {
        s += "It would merge cleanly.";
    } else {
        s += &format!("It would leave {} conflict(s) to settle:\n", m.conflicts.len());
        for cf in &m.conflicts {
            s += &format!("  {cf}\n");
        }
    }
    s += "\nNothing was changed.";
    out(s, json!({"line_moved": true, "changed": false, "conflicts": m.conflicts, "incoming_files": files}))
}

pub fn cmd_sync(c: &Ctx) -> Res<Out> {
    let (w, moved) = c.sync()?;
    let mut text = if moved { format!("Synced {} onto the latest line {}.", w.name, w.line) } else { format!("Already up to date with line {}.", w.line) };
    if !w.conflicts.is_empty() {
        text = format!("Brought in the latest line {}, with conflicts.\n{}", w.line, conflict_text(&w.conflicts));
        return attention(out(text, json!({"workspace": w.name, "moved": moved, "conflicts": w.conflicts})));
    }
    out(text, json!({"workspace": w.name, "moved": moved, "conflicts": w.conflicts}))
}

/// Marks conflicts settled. Needed only for conflicts with no markers to
/// remove (a delete against an edit, or a binary file).
pub fn cmd_resolve(c: &Ctx, paths: &[String]) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let mut left = vec![];
    for cf in &w.conflicts {
        let p = conflict_path(cf);
        let hit = paths.is_empty() || paths.iter().any(|q| q == p);
        if hit && paths.is_empty() && cf.contains("marked in the file") {
            return fail(format!("{p} still contains conflict markers; edit the file to settle it"), &["stint status"]);
        }
        if !hit {
            left.push(cf.clone());
        }
    }
    c.r.update(Op::new("resolve", format!("Settle conflicts in {}", w.name)).ws(&w.name), |v| {
        let Some(cw) = v.workspaces.get_mut(&c.ws) else { return fail("the workspace disappeared", &[]) };
        cw.conflicts = left.clone();
        Ok(true)
    })?;
    out(format!("{} conflict(s) remain.", left.len()), json!({"conflicts": left}))
}

pub fn cmd_abandon(c: &Ctx, reason: &str) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let untouched = c.r.commit(&w.head)?.tree == c.r.commit(&w.base)?.tree;
    if reason.trim().is_empty() && !untouched {
        return fail(
            "say why, so the next attempt does not repeat this",
            &["stint abandon -m \"The cache made cold starts slower: 40ms -> 90ms\""],
        );
    }
    let reason = if reason.trim().is_empty() { "closed without changes" } else { reason };
    if w.task.is_empty() {
        return fail("this workspace has no task to abandon", &["stint rewind <checkpoint>   (to discard edits)"]);
    }
    c.r.update(Op::new("abandon", format!("Abandon {}: {reason}", w.name)).ws(&w.name), |v| {
        let cw = c.get_ws(v)?;
        set_attempt(v, &cw, |a| {
            a.status = "abandoned".into();
            a.reason = reason.into();
            a.ended = now();
            a.head = cw.head.clone();
        });
        if cw.name == "home" {
            let h = v.workspaces.get_mut("home").unwrap();
            h.task.clear();
            h.change.clear();
            h.head = h.base.clone();
            h.conflicts.clear();
        } else {
            v.workspaces.remove(&cw.name);
        }
        Ok(true)
    })?;
    let mut text = format!("Abandoned attempt {}. The reason and every checkpoint are kept.\nBring it back with: stint resume {}", w.change, w.change);
    if w.name == "home" {
        // The home directory is the person's own; roll its files back to the line.
        c.r.materialize(Path::new(&w.path), &c.r.tree_of(&w.head)?, &c.r.tree_of(&w.base)?)?;
    } else {
        let kept = clear_workspace_dir(&c.r, Path::new(&w.path), &c.r.tree_of(&w.head)?);
        if kept > 0 {
            text += &format!("\n{kept} file(s) stint does not store (secrets, ignored files) were left in {}", w.path);
        }
        let v = c.r.view()?;
        let siblings: Vec<&Workspace> = v.workspaces.values().filter(|o| o.task == w.task).collect();
        text += "\nThe workspace directory was emptied.";
        for o in &siblings {
            text += &format!("\nAnother attempt at this task is open in workspace {}: {}", o.name, o.path);
        }
        if siblings.is_empty() {
            text += &format!(" Continue from: {}", c.r.root.display());
        }
    }
    out(text, json!({"change": w.change, "task": w.task, "reason": reason}))
}

pub fn cmd_workspaces(c: &Ctx) -> Res<Out> {
    let v = c.r.view()?;
    let mut s = String::new();
    let mut list = vec![];
    for (name, w) in &v.workspaces {
        let intent = v.tasks.get(&w.task).map(|t| t.intent.clone()).unwrap_or_default();
        let gone = if Path::new(&w.path).is_dir() { "" } else { "   (directory missing: stint restore <name>)" };
        s += &format!("{} {:<28} {}\n    {}{gone}\n", if *name == c.ws { "*" } else { " " }, name, intent, w.path);
        list.push(json!({"name": name, "path": w.path, "task": w.task, "intent": intent, "line": w.line,
                         "behind": v.lines.get(&w.line) != Some(&w.base), "conflicts": w.conflicts.len()}));
    }
    out(s, json!({"workspaces": list}))
}
