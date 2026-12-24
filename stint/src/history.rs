//! Reading the record: history, the operation log, undo, and `why`.

use crate::merge::*;
use crate::store::*;
use crate::tree::*;
use crate::verify::Evidence;
use crate::work::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn evidence_summary(r: &Repo, ids: &[String]) -> Vec<Value> {
    ids.iter()
        .filter_map(|id| r.get_json::<Evidence>(id, "evidence").ok())
        .map(|e| json!({"check": e.check, "result": e.result, "time": e.time, "by": e.by.to_string()}))
        .collect()
}

fn describe(r: &Repo, v: &View, id: &str, c: &Commit) -> Value {
    let mut others = vec![];
    if let Some(t) = v.tasks.get(&c.task) {
        for a in &t.attempts {
            if a.status == "abandoned" {
                others.push(json!({"change": a.change, "reason": a.reason, "by": a.by.to_string(), "ended": a.ended}));
            }
        }
    }
    json!({"commit": short(id), "kind": c.kind, "change": c.change, "task": c.task, "intent": c.intent, "message": c.message,
           "author": c.author.to_string(), "time": c.time, "evidence": evidence_summary(r, &c.evidence), "abandoned_attempts": others})
}

fn describe_text(d: &Value) -> String {
    let g = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let id = if g("change").is_empty() { g("commit") } else { g("change") };
    let mut s = format!("{id}  {}  {}\n", g("time"), g("author"));
    let title = if g("intent").is_empty() { g("message") } else { g("intent") };
    s += &format!("  {}\n", title);
    if !g("message").is_empty() && g("message") != title {
        s += &format!("  note: {}\n", g("message").replace('\n', "\n        "));
    }
    if !g("change").is_empty() {
        s += &format!("  task {}  state {}\n", g("task"), g("commit"));
    }
    let ev: Vec<String> = d["evidence"].as_array().map(|a| a.iter().map(|e| format!("{}={}", e["check"].as_str().unwrap_or(""), e["result"].as_str().unwrap_or(""))).collect()).unwrap_or_default();
    if !ev.is_empty() {
        s += &format!("  evidence: {}\n", ev.join(", "));
    }
    for a in d["abandoned_attempts"].as_array().cloned().unwrap_or_default() {
        s += &format!("  tried and abandoned ({}): {}\n", a["change"].as_str().unwrap_or(""), a["reason"].as_str().unwrap_or(""));
    }
    s
}

pub fn cmd_log(c: &Ctx, limit: usize) -> Res<Out> {
    let v = c.r.view()?;
    let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
    let tip = v.lines.get(&line).cloned().unwrap_or_default();
    let mut s = String::new();
    let mut data = vec![];
    for (id, cm) in c.r.first_parents(tip, limit)? {
        let d = describe(&c.r, &v, &id, &cm);
        s += &describe_text(&d);
        data.push(d);
    }
    out(s, json!({"line": line, "history": data}))
}

pub fn cmd_ops(c: &Ctx, limit: usize) -> Res<Out> {
    let mut id = c.r.head_id()?;
    let mut s = String::new();
    let mut data = vec![];
    while !id.is_empty() && data.len() < limit {
        let op = c.r.op(&id)?;
        if !op.auto {
            s += &format!("{}  {}  {:<9} {}  ({})\n", short(&id), op.time, op.kind, op.desc, op.author);
            data.push(json!({"id": short(&id), "time": op.time, "kind": op.kind, "desc": op.desc, "by": op.author.to_string()}));
        }
        id = op.parent;
    }
    s += "Reverse one with: stint undo <id>   More history: stint ops -n <count>";
    out(s, json!({"operations": data}))
}

/// Entry-level three-way: put back what the operation changed, unless
/// something else has changed the same entry since.
fn unapply<V: Clone + PartialEq>(cur: &mut BTreeMap<String, V>, before: &BTreeMap<String, V>, after: &BTreeMap<String, V>, label: &str, skipped: &mut Vec<String>) {
    let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for k in keys {
        let (a, b) = (before.get(k), after.get(k));
        if a == b {
            continue;
        }
        if cur.get(k) == b {
            match a {
                Some(x) => {
                    cur.insert(k.clone(), x.clone());
                }
                None => {
                    cur.remove(k);
                }
            }
        } else {
            skipped.push(format!("{label} {k}"));
        }
    }
}

pub fn cmd_undo(c: &Ctx, target: &str, anyone: bool, allow_check_change: bool) -> Res<Out> {
    // Save every workspace first, so undo can never be the thing that loses work.
    let head = c.r.head_id()?;
    let (tid, top) = if target.is_empty() {
        // With many agents in one repository, "the last operation" means the
        // caller's own last operation, never somebody else's.
        let me = whoami();
        let mut undone = BTreeSet::new();
        let mut id = head.clone();
        let mut found = None;
        while !id.is_empty() {
            let op = c.r.op(&id)?;
            if op.kind == "undo" {
                undone.insert(op.undid.clone());
            } else if !op.auto && op.kind != "init" && !undone.contains(&id) && op.author == me {
                found = Some((id.clone(), op));
                break;
            }
            id = op.parent;
        }
        match found {
            Some(x) => x,
            None => return fail("you have no operation left to undo (undo reverses your own last operation; name one from stint ops to reverse another)", &["stint ops"]),
        }
    } else {
        let id = c.r.resolve(target)?;
        let op = c.r.op(&id)?;
        (id, op)
    };
    if top.parent.is_empty() {
        return fail("the creation of the repository cannot be undone", &[]);
    }
    if top.author != whoami() && !anyone {
        return fail(
            format!("that operation was done by {} ({}). Undoing someone else's work needs to be deliberate.", top.author, top.desc),
            &[&format!("stint undo {} --anyone", short(&tid)), "stint revert <change>   (for a landed change: reverses it without rewriting what happened)"],
        );
    }
    let after = c.r.view_of(&top)?;
    let before = c.r.view_of(&c.r.op(&top.parent)?)?;
    // Save the directories this undo will touch first, so undo can never be
    // the thing that loses work.
    let v0 = c.r.view()?;
    for (name, w) in &v0.workspaces {
        let touched = before.workspaces.get(name) != after.workspaces.get(name) || name == "home" || *name == c.ws;
        if touched && Path::new(&w.path).is_dir() {
            let _ = Ctx { r: c.r.clone(), ws: name.clone() }.snapshot("", true);
        }
    }
    let mut skipped = vec![];
    let mut pre = View::default();
    let mut post = View::default();
    let mut op = Op::new("undo", format!("Undo: {}", top.desc));
    op.undid = tid.clone();
    // Undo is held to the same rule as landing: it may not quietly remove
    // or alter a check that guards a line.
    for (line, tip_after) in &after.lines {
        let Some(tip_before) = before.lines.get(line) else { continue };
        if tip_before == tip_after || allow_check_change {
            continue;
        }
        let now_cfg = crate::verify::config_of(&c.r, &c.r.tree_of(tip_after)?)?;
        let then_cfg = crate::verify::config_of(&c.r, &c.r.tree_of(tip_before)?)?;
        let weakened: Vec<&String> = now_cfg.checks.iter().filter(|(n, d)| then_cfg.checks.get(*n) != Some(*d)).map(|(n, _)| n).collect();
        if !weakened.is_empty() {
            return fail(
                format!("undoing \"{}\" would remove or alter the check(s) {:?} that guard line {line}. That needs an explicit decision.", top.desc, weakened),
                &[&format!("stint undo {} --allow-check-change", short(&tid))],
            );
        }
    }
    // All or nothing: an operation is reversed completely or not at all, so
    // the record can never describe half of it.
    let mut holders: Vec<String> = vec![];
    c.r.update(op, |cur| {
        // A landing can be taken back only while nobody has picked it up. Once
        // another workspace is based on it, taking it back would leave that
        // workspace carrying the change back in.
        for (line, tip_after) in &after.lines {
            if before.lines.get(line) == Some(tip_after) || cur.lines.get(line) != Some(tip_after) {
                continue;
            }
            for (n, w) in &cur.workspaces {
                if w.base == *tip_after && n != "home" && before.workspaces.get(n) == after.workspaces.get(n) {
                    holders.push(n.clone());
                }
            }
        }
        if !holders.is_empty() {
            return Ok(false);
        }
        pre = cur.clone();
        unapply(&mut cur.lines, &before.lines, &after.lines, "line", &mut skipped);
        unapply(&mut cur.workspaces, &before.workspaces, &after.workspaces, "workspace", &mut skipped);
        unapply(&mut cur.tasks, &before.tasks, &after.tasks, "task", &mut skipped);
        if !skipped.is_empty() {
            return Ok(false);
        }
        post = cur.clone();
        Ok(true)
    })?;
    if !holders.is_empty() {
        return fail(
            format!("cannot undo \"{}\": workspace(s) {:?} have already brought that state in. Nothing was changed.", top.desc, holders),
            &["stint revert <change>   (reverses the change as a new change; history stays true)"],
        );
    }
    if !skipped.is_empty() {
        let landed = top.kind == "land";
        let mut next = vec!["stint ops".to_string()];
        if landed {
            next.insert(0, format!("stint revert {}   (reverses the change as a new change; history stays true)", top.desc.split(&[' ', ':'][..]).nth(1).unwrap_or("<change>")));
        }
        return Err(Fail {
            error: format!("cannot undo \"{}\": {} changed again afterwards, so reversing it would overwrite later work. Nothing was changed.", top.desc, skipped.join(", ")),
            next,
        });
    }
    // Make the directories on disk agree with the restored view.
    let names: BTreeSet<&String> = pre.workspaces.keys().chain(post.workspaces.keys()).collect();
    for name in names {
        match (pre.workspaces.get(name), post.workspaces.get(name)) {
            (None, Some(w)) => c.create_workspace_dir(w)?,
            (Some(w), None) => {
                if name != "home" {
                    clear_workspace_dir(&c.r, Path::new(&w.path), &c.r.tree_of(&w.head).unwrap_or_default());
                }
            }
            (Some(a), Some(b)) if a.head != b.head => c.r.materialize(Path::new(&b.path), &c.r.tree_of(&a.head)?, &c.r.tree_of(&b.head)?)?,
            _ => {}
        }
    }
    let mut stale = vec![];
    for (line, new_tip) in &post.lines {
        let Some(old_tip) = pre.lines.get(line) else { continue };
        if old_tip == new_tip {
            continue;
        }
        crate::gitbridge::export_line(&c.r, line);
        // Directories that were following the line follow it back, unless they
        // hold edits of their own.
        if !crate::verify::fast_forward_home(c, line, old_tip, new_tip)? {
            stale.push("home".to_string());
        }
    }
    let mut s = format!("Undid: {}", top.desc);
    if !stale.is_empty() {
        s += "\nThe home directory has its own edits and still includes the undone state. Run stint sync there to drop it.";
    }
    s += "\nThis undo is itself in the log (stint ops) and can be undone.";
    out(s, json!({"undid": short(&tid), "desc": top.desc}))
}

pub fn cmd_tasks(c: &Ctx) -> Res<Out> {
    let v = c.r.view()?;
    let mut tasks: Vec<&Task> = v.tasks.values().collect();
    tasks.sort_by(|a, b| b.created.cmp(&a.created));
    let mut s = String::new();
    for t in &tasks {
        s += &format!("{}  {}  {}\n", t.id, t.created, t.intent);
        for a in &t.attempts {
            let extra = match a.status.as_str() {
                "abandoned" => format!(": {}", a.reason),
                "landed" => format!(" as {}", short(&a.landed)),
                _ => format!(" in workspace {}", a.workspace),
            };
            s += &format!("    {} {}{} ({})\n", a.change, a.status, extra, a.by);
        }
    }
    if s.is_empty() {
        s = "No tasks yet. Begin one with: stint start \"<intent>\"".into();
    }
    out(s, json!({"tasks": tasks}))
}

pub fn cmd_find(c: &Ctx, query: &str) -> Res<Out> {
    if query.trim().is_empty() {
        return fail("give some words to look for", &["stint find retry"]);
    }
    let q = query.to_lowercase();
    let v = c.r.view()?;
    let mut hits = vec![];
    let mut s = String::new();
    for t in v.tasks.values() {
        let mut matched = t.intent.to_lowercase().contains(&q);
        for a in &t.attempts {
            if a.reason.to_lowercase().contains(&q) {
                matched = true;
            }
        }
        if matched {
            s += &format!("task {}  {}\n", t.id, t.intent);
            for a in &t.attempts {
                if a.status == "abandoned" {
                    s += &format!("    abandoned {}: {}\n", a.change, a.reason);
                } else {
                    s += &format!("    {} {}\n", a.status, a.change);
                }
            }
            hits.push(json!({"kind": "task", "task": t}));
        }
    }
    for (line, tip) in &v.lines {
        for (id, cm) in c.r.first_parents(tip.clone(), 100_000)? {
            if cm.message.to_lowercase().contains(&q) && !v.tasks.get(&cm.task).map(|t| t.intent.to_lowercase().contains(&q)).unwrap_or(false) {
                s += &format!("commit {} on {line}  {}\n", short(&id), cm.message.lines().next().unwrap_or(""));
                hits.push(json!({"kind": "commit", "line": line, "commit": short(&id), "message": cm.message}));
            }
        }
    }
    if s.is_empty() {
        s = format!("Nothing recorded mentions {query:?}.");
    }
    out(s, json!({"query": query, "hits": hits}))
}

impl Repo {
    /// Every landed state reachable from a line tip, including those that
    /// arrived through a merge with another repository. Newest first.
    pub fn all_landed(&self, tip: &str) -> Res<Vec<(String, Commit)>> {
        let mut out = vec![];
        let mut seen = BTreeSet::new();
        let mut todo = std::collections::VecDeque::from([tip.to_string()]);
        while let Some(h) = todo.pop_front() {
            if h.is_empty() || !seen.insert(h.clone()) {
                continue;
            }
            let c = self.commit(&h)?;
            if c.kind == "snapshot" {
                continue;
            }
            todo.extend(c.parents.iter().cloned());
            out.push((h, c));
        }
        Ok(out)
    }

    /// Looks one path up in a stored tree without reading the whole tree.
    pub fn file_at(&self, commit: &Commit, path: &str) -> Res<Option<Entry>> {
        #[derive(serde::Deserialize)]
        struct E {
            n: String,
            m: String,
            h: String,
        }
        let mut tree = commit.tree.clone();
        let parts: Vec<&str> = path.split('/').collect();
        for (i, part) in parts.iter().enumerate() {
            let ents: Vec<E> = self.get_json(&tree, "tree")?;
            let Some(e) = ents.into_iter().find(|e| e.n == *part) else { return Ok(None) };
            let last = i == parts.len() - 1;
            if last {
                return Ok(if e.m == "d" { None } else { Some(Entry { m: e.m, h: e.h }) });
            }
            if e.m != "d" {
                return Ok(None);
            }
            tree = e.h;
        }
        Ok(None)
    }

    /// For each line of a file at `tip`, the commit on the line that introduced it.
    pub fn blame(&self, tip: &str, path: &str) -> Res<(Vec<String>, Vec<String>)> {
        let chain = self.first_parents(tip.to_string(), usize::MAX)?;
        let Some((_, first)) = chain.first() else { return fail("the line is empty", &[]) };
        let Some(entry) = self.file_at(first, path)? else { return fail(format!("{path} is not on the line"), &["stint status"]) };
        let text = String::from_utf8_lossy(&self.blob(&entry.h)?).to_string();
        let lines: Vec<String> = split_lines(&text).iter().map(|s| s.to_string()).collect();
        let n = lines.len();
        let mut pos: Vec<Option<usize>> = (0..n).map(Some).collect();
        let mut owner = vec![String::new(); n];
        let mut cur_entry = Some(entry);
        let mut at_merge: Vec<(usize, usize, usize)> = vec![]; // (line, chain index, position in that state's file)
        for (i, (id, _)) in chain.iter().enumerate() {
            let parent_entry = match chain.get(i + 1) {
                Some((_, pc)) => self.file_at(pc, path)?,
                None => None,
            };
            if parent_entry.is_none() {
                for k in 0..n {
                    if pos[k].is_some() {
                        owner[k] = id.clone();
                        pos[k] = None;
                    }
                }
                break;
            }
            if parent_entry != cur_entry {
                let cur_text = String::from_utf8_lossy(&self.blob(&cur_entry.as_ref().unwrap().h)?).to_string();
                let par_text = String::from_utf8_lossy(&self.blob(&parent_entry.as_ref().unwrap().h)?).to_string();
                let m = lcs_match(&split_lines(&cur_text), &split_lines(&par_text));
                for k in 0..n {
                    if let Some(j) = pos[k] {
                        match m.get(j).copied().flatten() {
                            Some(pj) => pos[k] = Some(pj),
                            None => {
                                owner[k] = id.clone();
                                pos[k] = None;
                                if chain[i].1.parents.len() > 1 {
                                    at_merge.push((k, i, j));
                                }
                            }
                        }
                    }
                }
            }
            cur_entry = parent_entry;
            if pos.iter().all(|p| p.is_none()) {
                break;
            }
        }
        // Lines that first appear at a merge came from the other side: follow it.
        let mut by_merge: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for (k, i, j) in at_merge {
            by_merge.entry(i).or_default().push((k, j));
        }
        for (i, wanted) in by_merge {
            let (_, mc) = &chain[i];
            let Some(here) = self.file_at(mc, path)? else { continue };
            let Ok((other_lines, other_owner)) = self.blame(&mc.parents[1], path) else { continue };
            let here_text = String::from_utf8_lossy(&self.blob(&here.h)?).to_string();
            let other_text = other_lines.concat();
            let m = lcs_match(&split_lines(&here_text), &split_lines(&other_text));
            for (k, j) in wanted {
                if let Some(pj) = m.get(j).copied().flatten() {
                    owner[k] = other_owner[pj].clone();
                }
            }
        }
        Ok((lines, owner))
    }
}

#[derive(Serialize)]
struct Range {
    from: usize,
    to: usize,
    commit: String,
}

/// Answers "why is this here?" for a file or one line of it: the change that
/// put it there, what it was for, what proved it, and what was tried instead.
pub fn cmd_why(c: &Ctx, spec: &str) -> Res<Out> {
    if spec.is_empty() {
        return fail("name a file, or a file and line", &["stint why src/main.rs:42"]);
    }
    let (path, line_no) = match spec.rsplit_once(':') {
        Some((p, l)) if l.parse::<usize>().is_ok() => (p.to_string(), l.parse::<usize>().ok()),
        _ => (spec.to_string(), None),
    };
    let v = c.r.view()?;
    let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
    let tip = v.lines.get(&line).cloned().unwrap_or_default();
    let (lines, owner) = c.r.blame(&tip, &path)?;
    if let Some(n) = line_no {
        if n == 0 || n > lines.len() {
            return fail(format!("{path} has {} line(s) on line {line}", lines.len()), &[]);
        }
        let id = &owner[n - 1];
        let d = describe(&c.r, &v, id, &c.r.commit(id)?);
        let s = format!("{path}:{n}  {}\n{}", lines[n - 1].trim_end(), describe_text(&d));
        return out(s, json!({"path": path, "line": n, "text": lines[n - 1].trim_end(), "origin": d}));
    }
    let mut ranges: Vec<Range> = vec![];
    for (i, id) in owner.iter().enumerate() {
        match ranges.last_mut() {
            Some(r) if r.commit == *id => r.to = i + 1,
            _ => ranges.push(Range { from: i + 1, to: i + 1, commit: id.clone() }),
        }
    }
    let mut s = String::new();
    let mut origins = BTreeMap::new();
    for r in &mut ranges {
        let d = describe(&c.r, &v, &r.commit, &c.r.commit(&r.commit)?);
        let title = if d["intent"].as_str().unwrap_or("").is_empty() { d["message"].clone() } else { d["intent"].clone() };
        s += &format!("lines {:>4}-{:<4} {}  {}\n", r.from, r.to, short(&r.commit), title.as_str().unwrap_or(""));
        origins.insert(short(&r.commit).to_string(), d);
        r.commit = short(&r.commit).to_string();
    }
    s += &format!("Ask about one line for the full story: stint why {path}:<line>");
    out(s, json!({"path": path, "ranges": ranges, "origins": origins}))
}

/// Prints a file as it is on the line, or as it was at a landed change.
pub fn cmd_cat(c: &Ctx, path: &str, at: &str) -> Res<Out> {
    if path.is_empty() {
        return fail("name a file", &["stint cat src/main.rs", "stint cat src/main.rs --at <change>"]);
    }
    let v = c.r.view()?;
    let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
    let tip = v.lines.get(&line).cloned().unwrap_or_default();
    let commit = if at.is_empty() {
        c.r.commit(&tip)?
    } else {
        match c.r.first_parents(tip, usize::MAX)?.into_iter().find(|(id, cm)| cm.change == at || (at.len() >= 4 && id.starts_with(at))) {
            Some((_, cm)) => cm,
            None => return fail(format!("no landed change on line {line} matches {at:?}"), &["stint log"]),
        }
    };
    match c.r.file_at(&commit, path)? {
        Some(e) => {
            let text = String::from_utf8_lossy(&c.r.blob(&e.h)?).to_string();
            out(text.clone(), json!({"path": path, "content": text}))
        }
        None => fail(format!("{path} is not on line {line}{}", if at.is_empty() { String::new() } else { format!(" at {at}") }), &[]),
    }
}

/// Shows one landed change: its story and its diff.
pub fn cmd_show(c: &Ctx, what: &str) -> Res<Out> {
    let v = c.r.view()?;
    let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
    let tip = v.lines.get(&line).cloned().unwrap_or_default();
    let chain = c.r.all_landed(&tip)?;
    let found = if what.is_empty() { chain.first() } else { chain.iter().find(|(id, cm)| cm.change == what || (what.len() >= 4 && id.starts_with(what))) };
    let Some((id, cm)) = found else { return fail(format!("no landed change on line {line} matches {what:?}"), &["stint log"]) };
    let before = match cm.parents.first() {
        Some(p) => c.r.tree_of(p)?,
        None => Flat::new(),
    };
    let (text, files) = c.r.render_diff(&before, &c.r.get_tree(&cm.tree)?, "")?;
    let d = describe(&c.r, &v, id, cm);
    out(format!("{}\n{text}", describe_text(&d)), json!({"change": d, "files": files, "diff": text}))
}

/// Opens a workspace holding the reverse of a landed change. Landing that
/// workspace is the revert; published history is never edited.
pub fn cmd_revert(c: &Ctx, what: &str) -> Res<Out> {
    for _ in 0..20 {
        match revert_once(c, what) {
            Err(f) if f.error == "the line moved" => continue,
            other => return other,
        }
    }
    fail("the line kept moving while preparing the revert; try again", &[])
}

fn revert_once(c: &Ctx, what: &str) -> Res<Out> {
    let v = c.r.view()?;
    let line = v.workspaces.get(&c.ws).map(|w| w.line.clone()).unwrap_or_else(|| "main".into());
    let tip = v.lines.get(&line).cloned().unwrap_or_default();
    let chain = c.r.all_landed(&tip)?;
    let Some((id, cm)) = chain.iter().find(|(id, cm)| cm.change == what || (what.len() >= 4 && id.starts_with(what))) else {
        return fail(format!("no landed change on line {line} matches {what:?}"), &["stint log"]);
    };
    let Some(parent) = cm.parents.first() else { return fail("the first state of a line cannot be reverted", &[]) };
    let m = c.r.merge_trees(&c.r.get_tree(&cm.tree)?, &c.r.tree_of(&tip)?, &c.r.tree_of(parent)?, "line as it is now", "before the change")?;
    let tree = c.r.put_tree(&m.tree)?;
    let title = if cm.intent.is_empty() { cm.message.clone() } else { cm.intent.clone() };
    let intent = format!("Revert {}: {}", if cm.change.is_empty() { short(id).to_string() } else { cm.change.clone() }, title);
    let task = Task { id: new_id("t"), intent: intent.clone(), created: now(), by: whoami(), attempts: vec![] };
    let change = new_id("c");
    let snap = Commit {
        kind: "snapshot".into(),
        tree,
        parents: vec![tip.clone()],
        change: change.clone(),
        task: task.id.clone(),
        message: format!("Reverse of {}", short(id)),
        author: whoami(),
        time: now(),
        base: tip.clone(),
        conflicts: m.conflicts.clone(),
        ..Default::default()
    };
    let sh = c.r.put_json("commit", &snap)?;
    let mut made = Workspace::default();
    c.r.update(Op::new("revert", intent.clone()), |v| {
        if v.lines.get(&line) != Some(&tip) {
            return fail("the line moved", &[]);
        }
        let mut nm = format!("revert-{}", if cm.change.is_empty() { short(id) } else { &cm.change });
        let want = nm.clone();
        let mut i = 2;
        while v.workspaces.contains_key(&nm) {
            nm = format!("{want}-{i}");
            i += 1;
        }
        let w = Workspace { name: nm.clone(), path: c.ws_dir(&nm).to_string_lossy().into(), line: line.clone(), task: task.id.clone(), change: change.clone(), base: tip.clone(), head: sh.clone(), conflicts: m.conflicts.clone(), ..Default::default() };
        v.workspaces.insert(nm.clone(), w.clone());
        let mut t = task.clone();
        t.attempts.push(Attempt { workspace: nm, change: change.clone(), status: "active".into(), head: sh.clone(), by: whoami(), started: now(), ..Default::default() });
        v.tasks.insert(t.id.clone(), t);
        made = w;
        Ok(true)
    })?;
    c.create_workspace_dir(&made)?;
    let mut s = format!("Prepared the reverse of {} in workspace {}\n  {}\nRun stint land there to publish the revert; the line's checks apply to it like any change.", if cm.change.is_empty() { short(id) } else { &cm.change }, made.name, made.path);
    let data = json!({"workspace": made.name, "path": made.path, "task": task.id, "change": change, "conflicts": m.conflicts});
    if !m.conflicts.is_empty() {
        s += "\n";
        s += &conflict_text(&m.conflicts);
        return attention(out(s, data));
    }
    out(s, data)
}
