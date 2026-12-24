//! Sync with a remote. A remote is nothing but a directory holding the same
//! objects and one head pointer, so a shared folder, a mounted bucket or a
//! USB stick is a complete remote. There is no server process.

use crate::store::*;
use crate::tree::Flat;
use crate::work::*;
use serde_json::json;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

fn remote_repo(path: &Path) -> Repo {
    let inner = path.join(".stint");
    let dir = if inner.join("head").exists() { inner } else { path.to_path_buf() };
    Repo { root: path.to_path_buf(), dir, trees: Default::default(), packs: Default::default(), known: Default::default(), pieces: Default::default(), piece_maps: Default::default() }
}

fn copy_dir_missing(src: &Path, dst: &Path, nested: bool) -> Res<usize> {
    let mut n = 0;
    let Ok(rd) = fs::read_dir(src) else { return Ok(0) };
    for e in rd.flatten() {
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_name().to_string_lossy().starts_with(".tmp-") {
            continue;
        }
        if from.is_dir() {
            if nested {
                n += copy_dir_missing(&from, &to, false)?;
            }
            continue;
        }
        if !to.exists() || !nested && src.ends_with("evidence") {
            write_atomic(&to, &fs::read(&from)?, 0o444)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Copies every object the destination lacks. Objects are immutable and named
/// by their content, so this is always safe and can be interrupted and re-run.
fn transfer(from: &Repo, to: &Repo) -> Res<usize> {
    let mut n = copy_dir_missing(&from.dir.join("objects"), &to.dir.join("objects"), true)?;
    n += copy_dir_missing(&from.dir.join("packs"), &to.dir.join("packs"), false)?;
    *to.packs.borrow_mut() = None;
    copy_dir_missing(&from.dir.join("evidence"), &to.dir.join("evidence"), false)?;
    Ok(n)
}

fn ancestors(r: &Repo, start: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut q = VecDeque::from([start.to_string()]);
    while let Some(h) = q.pop_front() {
        if h.is_empty() || !seen.insert(h.clone()) {
            continue;
        }
        if let Ok(c) = r.commit(&h) {
            if c.kind == "snapshot" {
                continue;
            }
            q.extend(c.parents);
        }
    }
    seen
}

fn is_ancestor(r: &Repo, a: &str, b: &str) -> bool {
    a.is_empty() || (r.has(a) && ancestors(r, b).contains(a))
}

fn merge_base(r: &Repo, a: &str, b: &str) -> String {
    let anc = ancestors(r, a);
    let mut q = VecDeque::from([b.to_string()]);
    let mut seen = BTreeSet::new();
    while let Some(h) = q.pop_front() {
        if h.is_empty() || !seen.insert(h.clone()) {
            continue;
        }
        if anc.contains(&h) {
            return h;
        }
        if let Ok(c) = r.commit(&h) {
            q.extend(c.parents);
        }
    }
    String::new()
}

fn merge_tasks(into: &mut View, from: &View) {
    for (id, t) in &from.tasks {
        match into.tasks.get_mut(id) {
            None => {
                into.tasks.insert(id.clone(), t.clone());
            }
            Some(mine) => {
                for a in &t.attempts {
                    match mine.attempts.iter_mut().find(|x| x.change == a.change) {
                        None => mine.attempts.push(a.clone()),
                        Some(x) => {
                            if x.status == "active" && a.status != "active" || a.ended > x.ended {
                                *x = a.clone();
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn cmd_push(c: &Ctx, remote: &str) -> Res<Out> {
    if remote.is_empty() {
        return fail("name the remote directory", &["stint push /path/to/shared/folder"]);
    }
    // Save first, so work in progress travels with the push as a backup.
    let v0 = c.r.view()?;
    for (name, w) in &v0.workspaces {
        if Path::new(&w.path).is_dir() {
            let _ = Ctx { r: c.r.clone(), ws: name.clone() }.snapshot("", true);
        }
    }
    let path = Path::new(remote);
    fs::create_dir_all(path)?;
    let rr = remote_repo(path);
    fs::create_dir_all(rr.dir.join("objects"))?;
    let local = c.r.view()?;
    // Learn the remote's state before sending, so divergence is caught with nothing changed.
    if rr.dir.join("head").exists() {
        transfer(&rr, &c.r)?;
        let rv = rr.view()?;
        for (line, lt) in &local.lines {
            if let Some(rt) = rv.lines.get(line) {
                if rt != lt && !is_ancestor(&c.r, rt, lt) {
                    return fail(
                        format!("the remote's line {line} has changes this repository does not have"),
                        &[&format!("stint pull {remote}"), &format!("stint push {remote}")],
                    );
                }
            }
        }
    }
    let sent = transfer(&c.r, &rr)?;
    let mut moved = vec![];
    if !rr.dir.join("head").exists() {
        fs::write(rr.dir.join("format"), format!("{FORMAT}\n"))?;
        let mut v = View::default();
        v.lines = local.lines.clone();
        v.tasks = local.tasks.clone();
        moved = v.lines.keys().cloned().collect();
        let mut op = Op::new("push", "Receive first push");
        op.view = rr.put_view(&v)?;
        op.time = now();
        op.author = whoami();
        let id = rr.put_json("op", &op)?;
        write_atomic(&rr.dir.join("head"), format!("{id}\n").as_bytes(), 0o644)?;
    } else {
        // The remote's own lock and head swap make this safe against other pushers.
        rr.update(Op::new("push", "Receive push"), |rv| {
            for (line, lt) in &local.lines {
                match rv.lines.get(line) {
                    Some(rt) if rt == lt => {}
                    Some(rt) if !is_ancestor(&c.r, rt, lt) => {
                        return fail(format!("the remote's line {line} moved while pushing"), &[&format!("stint pull {remote}")]);
                    }
                    _ => {
                        rv.lines.insert(line.clone(), lt.clone());
                        moved.push(line.clone());
                    }
                }
            }
            merge_tasks(rv, &local);
            Ok(true)
        })?;
    }
    out(
        format!("Pushed to {remote}: {sent} new object(s), line(s) advanced: {}.", if moved.is_empty() { "none".to_string() } else { moved.join(", ") }),
        json!({"remote": remote, "objects": sent, "lines": moved}),
    )
}

pub fn cmd_pull(c: &Ctx, remote: &str) -> Res<Out> {
    let rr = remote_repo(Path::new(remote));
    if !rr.dir.join("head").exists() {
        return fail(format!("{remote} is not a stint remote"), &[&format!("stint push {remote}")]);
    }
    let got = transfer(&rr, &c.r)?;
    let rv = rr.view()?;
    let local = c.r.view()?;
    let mut notes = vec![];
    let mut moved: Vec<(String, String, String)> = vec![];
    let mut conflicted: Vec<(String, String, String, Flat, Vec<String>)> = vec![];
    for (line, rt) in &rv.lines {
        let lt = local.lines.get(line).cloned().unwrap_or_default();
        if &lt == rt || is_ancestor(&c.r, rt, &lt) {
            continue;
        }
        if is_ancestor(&c.r, &lt, rt) {
            moved.push((line.clone(), lt, rt.clone()));
            continue;
        }
        // Both sides landed changes. Merge them; store conflicts if there are any.
        let base = merge_base(&c.r, &lt, rt);
        let m = c.r.merge_trees(&c.r.tree_of(&base)?, &c.r.tree_of(&lt)?, &c.r.tree_of(rt)?, "this repository", "the remote")?;
        // A merge of two verified lines is a new, unverified state. It goes
        // into a workspace and lands through the checks like any change.
        conflicted.push((line.clone(), lt, rt.clone(), m.tree, m.conflicts));
    }
    let mut made_ws = vec![];
    let final_moves = moved.clone();
    let mut snaps = vec![];
    for (line, lt, rt, tree, conflicts) in &conflicted {
        let th = c.r.put_tree(tree)?;
        let task = Task { id: new_id("t"), intent: format!("Merge line {line} from {remote}"), created: now(), by: whoami(), attempts: vec![] };
        let change = new_id("c");
        let snap = Commit { kind: "snapshot".into(), tree: th, parents: vec![lt.clone()], change: change.clone(), task: task.id.clone(), message: "Merge with conflicts".into(), author: whoami(), time: now(), base: lt.clone(), conflicts: conflicts.clone(), ..Default::default() };
        let sh = c.r.put_json("commit", &snap)?;
        snaps.push((line.clone(), lt.clone(), rt.clone(), task, change, sh, conflicts.clone()));
    }
    c.r.update(Op::new("pull", format!("Pull from {remote}")), |v| {
        for (line, old, new) in &final_moves {
            if v.lines.get(line).cloned().unwrap_or_default() != *old {
                return fail("the line moved while pulling; pull again", &[]);
            }
            v.lines.insert(line.clone(), new.clone());
        }
        merge_tasks(v, &rv);
        for (line, lt, rt, task, change, sh, conflicts) in &snaps {
            let mut nm = format!("merge-{line}");
            let want = nm.clone();
            let mut i = 2;
            while v.workspaces.contains_key(&nm) {
                nm = format!("{want}-{i}");
                i += 1;
            }
            let w = Workspace { name: nm.clone(), path: c.ws_dir(&nm).to_string_lossy().into(), line: line.clone(), task: task.id.clone(), change: change.clone(), base: lt.clone(), head: sh.clone(), conflicts: conflicts.clone(), merge_parent: rt.clone() };
            v.workspaces.insert(nm.clone(), w.clone());
            let mut t = task.clone();
            t.attempts.push(Attempt { workspace: nm, change: change.clone(), status: "active".into(), head: sh.clone(), by: whoami(), started: now(), ..Default::default() });
            v.tasks.insert(t.id.clone(), t);
            made_ws.push(w);
        }
        Ok(true)
    })?;
    for w in &made_ws {
        c.create_workspace_dir(w)?;
        if !w.conflicts.is_empty() {
            notes.push(format!(
                "Line {} was changed here and on the remote, and the changes conflict. The merge is saved in workspace {}:\n  {}\nSettle the conflicts there and run stint land.",
                w.line, w.name, w.path
            ));
            continue;
        }
        // No conflicts: land the merge now, through the checks.
        let mc = Ctx { r: c.r.clone(), ws: w.name.clone() };
        match crate::verify::cmd_land(&mc, "", false) {
            Ok(o) => notes.push(format!("Line {} was changed here and on the remote. The two merged cleanly and the result passed the checks:\n{}", w.line, o.text)),
            Err(f) => notes.push(format!(
                "Line {} was changed here and on the remote. They merged without conflicts, but the combined result did not pass, so it was NOT landed. It is in workspace {}:\n  {}\n{}",
                w.line, w.name, w.path, f.error
            )),
        }
    }
    for (line, old, new) in &final_moves {
        crate::gitbridge::export_line(&c.r, line);
        if !crate::verify::fast_forward_home(c, line, old, new)? {
            notes.push(format!("Line {line} advanced. The home directory has its own edits; run stint sync there."));
        } else {
            notes.push(format!("Line {line} advanced to {}.", short(new)));
        }
    }
    if notes.is_empty() {
        notes.push("Already up to date.".into());
    }
    out(
        format!("Pulled from {remote}: {got} new object(s).\n{}", notes.join("\n")),
        json!({"remote": remote, "objects": got, "lines": final_moves.iter().map(|m| m.0.clone()).collect::<Vec<_>>(),
               "merge_workspaces": made_ws.iter().map(|w| json!({"name": w.name, "path": w.path, "conflicts": w.conflicts})).collect::<Vec<_>>()}),
    )
}

pub fn cmd_clone(remote: &str, dest: &str) -> Res<Out> {
    let rr = remote_repo(Path::new(remote));
    if !rr.dir.join("head").exists() {
        return fail(format!("{remote} is not a stint remote"), &[]);
    }
    let dest_path = Path::new(dest);
    if dest_path.join(".stint").exists() {
        return fail(format!("{dest} already holds a stint repository"), &[]);
    }
    fs::create_dir_all(dest_path)?;
    let dest_path = fs::canonicalize(dest_path)?;
    let r = Repo::at(&dest_path);
    fs::create_dir_all(r.dir.join("objects"))?;
    fs::write(r.dir.join("format"), format!("{FORMAT}\n"))?;
    let got = transfer(&rr, &r)?;
    let rv = rr.view()?;
    let Some(tip) = rv.lines.get("main").cloned() else { return fail("the remote has no line named main", &[]) };
    let mut v = View::default();
    v.lines = rv.lines.clone();
    v.tasks = rv.tasks.clone();
    v.workspaces.insert("home".into(), Workspace { name: "home".into(), path: dest_path.to_string_lossy().into(), line: "main".into(), base: tip.clone(), head: tip.clone(), ..Default::default() });
    let mut op = Op::new("init", format!("Clone from {remote}"));
    op.view = r.put_view(&v)?;
    op.time = now();
    op.author = whoami();
    let id = r.put_json("op", &op)?;
    write_atomic(&r.dir.join("head"), format!("{id}\n").as_bytes(), 0o644)?;
    r.materialize(&dest_path, &Flat::new(), &r.tree_of(&tip)?)?;
    out(format!("Cloned {remote} into {} ({got} object(s)).", dest_path.display()), json!({"root": dest_path, "objects": got}))
}
