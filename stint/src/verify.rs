//! Checks, evidence, and landing.
//!
//! A check is a command plus the files it depends on. Evidence is the result
//! of running a check, filed under a key made from the check and the content
//! of exactly those files. If none of them change, the evidence still holds
//! and the check does not run again.

use crate::store::*;
use crate::tree::*;
use crate::work::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

pub const CONFIG_FILE: &str = "stint.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckDef {
    pub run: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub checks: BTreeMap<String, CheckDef>,
    /// File pattern to merge rule. The only rule so far is "union".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub merge: BTreeMap<String, String>,
}

impl Config {
    pub fn union_matcher(&self) -> Matcher {
        let pats: Vec<&String> = self.merge.iter().filter(|(_, v)| v.as_str() == "union").map(|(k, _)| k).collect();
        Matcher::new(&pats)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Evidence {
    pub check: String,
    pub run: String,
    pub key: String,
    pub tree: String,
    pub result: String, // pass | fail
    pub exit: i32,
    pub duration_ms: u64,
    pub output: String, // blob id of the captured output
    pub by: Author,
    pub time: String,
}

pub fn config_of(r: &Repo, flat: &Flat) -> Res<Config> {
    match flat.get(CONFIG_FILE) {
        None => Ok(Config::default()),
        Some(e) => match serde_json::from_slice(&r.blob(&e.h)?) {
            Ok(c) => Ok(c),
            Err(err) => fail(format!("{CONFIG_FILE} is not valid: {err}"), &["stint check list"]),
        },
    }
}

/// The key under which evidence for a check is filed: the check itself plus
/// the content of every file it declared as an input.
pub fn check_key(name: &str, def: &CheckDef, flat: &Flat) -> String {
    let m = Matcher::new(&def.inputs);
    let mut h = blake3::Hasher::new();
    h.update(format!("check\0{name}\0{}\0", def.run).as_bytes());
    for (p, e) in flat {
        if m.is_empty() || m.matches(p) {
            h.update(format!("{p}\0{}\0{}\0", e.m, e.h).as_bytes());
        }
    }
    h.finalize().to_hex().to_string()
}

pub fn lookup(r: &Repo, key: &str) -> Option<(String, Evidence)> {
    let id = fs::read_to_string(r.dir.join("evidence").join(key)).ok()?;
    let id = id.trim().to_string();
    let ev: Evidence = r.get_json(&id, "evidence").ok()?;
    Some((id, ev))
}

/// The state of each check for a tree, without running anything.
pub fn check_states(r: &Repo, flat: &Flat) -> Vec<(String, String, bool)> {
    let Ok(cfg) = config_of(r, flat) else { return vec![("stint.json".into(), "invalid".into(), true)] };
    cfg.checks
        .iter()
        .map(|(name, def)| {
            let state = match lookup(r, &check_key(name, def, flat)) {
                Some((_, ev)) if ev.result == "pass" => "passed (evidence holds for these inputs)",
                Some(_) => "FAILED on these inputs",
                None => "not run on these inputs",
            };
            (name.clone(), state.to_string(), !def.optional)
        })
        .collect()
}

fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut start = s.len() - max;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("...{}", &s[start..])
}

fn run_check(c: &Ctx, w: &Workspace, name: &str, def: &CheckDef, key: &str, tree: &str) -> Res<(String, Evidence)> {
    let started = Instant::now();
    let res = Command::new("sh")
        .arg("-c")
        .arg(&def.run)
        .current_dir(&w.path)
        .env("STINT_WORKSPACE", &w.name)
        .env("STINT_CHECK", name)
        .stdin(Stdio::null())
        .output();
    let (exit, text) = match res {
        Ok(o) => {
            let mut t = String::from_utf8_lossy(&o.stdout).to_string();
            t.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code().unwrap_or(-1), t)
        }
        Err(e) => (-1, format!("could not start the check: {e}")),
    };
    let output = c.r.put("blob", tail(&text, 200_000).as_bytes())?;
    let ev = Evidence {
        check: name.into(),
        run: def.run.clone(),
        key: key.into(),
        tree: tree.into(),
        result: if exit == 0 { "pass".into() } else { "fail".into() },
        exit,
        duration_ms: started.elapsed().as_millis() as u64,
        output,
        by: whoami(),
        time: now(),
    };
    let id = c.r.put_json("evidence", &ev)?;
    write_atomic(&c.r.dir.join("evidence").join(key), id.as_bytes(), 0o644)?;
    Ok((id, ev))
}

pub struct CheckRun {
    pub name: String,
    pub id: String,
    pub ev: Evidence,
    pub reused: bool,
    pub required: bool,
}

impl CheckRun {
    fn json(&self) -> Value {
        json!({"check": self.name, "result": self.ev.result, "reused": self.reused, "required": self.required,
               "duration_ms": self.ev.duration_ms, "evidence": short(&self.id)})
    }
    fn line(&self) -> String {
        let how = if self.reused { "evidence reused, not re-run".to_string() } else { format!("ran in {} ms", self.ev.duration_ms) };
        format!("  {:<14} {}  ({how})", self.name, self.ev.result.to_uppercase())
    }
}

/// Runs the checks for a workspace state, reusing evidence where the inputs
/// are unchanged. `only` limits which checks; `rerun` ignores stored evidence.
pub fn verify(c: &Ctx, w: &Workspace, cfg: &Config, flat: &Flat, only: &[String], rerun: bool, include_optional: bool) -> Res<Vec<CheckRun>> {
    let tree = c.r.commit(&w.head)?.tree;
    // A check's declared inputs are a claim about what can affect it. A
    // change that touches a file no check claims falls outside every such
    // claim, so nothing proved earlier can be assumed to cover it: checks run
    // again on the real state. The result is filed under a key that includes
    // those files, so it is still reused when nothing changes.
    let claimed: Vec<Matcher> = cfg.checks.values().filter(|d| !d.inputs.is_empty()).map(|d| Matcher::new(&d.inputs)).collect();
    let all_claim = cfg.checks.values().any(|d| d.inputs.is_empty());
    let mut unclaimed = blake3::Hasher::new();
    let mut any_unclaimed = false;
    if !all_claim {
        let base = c.r.tree_of(&w.base)?;
        for ch in diff_flat(&base, flat) {
            if ch.path != CONFIG_FILE && !claimed.iter().any(|m| m.matches(&ch.path)) {
                any_unclaimed = true;
                let e = flat.get(&ch.path).map(|e| e.h.clone()).unwrap_or_default();
                unclaimed.update(format!("{}\0{e}\0", ch.path).as_bytes());
            }
        }
    }
    let extra = if any_unclaimed { unclaimed.finalize().to_hex().to_string() } else { String::new() };
    let mut runs = vec![];
    for (name, def) in &cfg.checks {
        if !only.is_empty() && !only.contains(name) {
            continue;
        }
        let mut key = check_key(name, def, flat);
        if !extra.is_empty() {
            key = blake3::hash(format!("{key}+{extra}").as_bytes()).to_hex().to_string();
        }
        let stored = lookup(&c.r, &key);
        match stored {
            // A stored failure is always re-run: the cause may have been outside the inputs.
            Some((id, ev)) if !rerun && ev.result == "pass" => runs.push(CheckRun { name: name.clone(), id, ev, reused: true, required: !def.optional }),
            _ => {
                if def.optional && !include_optional {
                    continue;
                }
                let (id, ev) = run_check(c, w, name, def, &key, &tree)?;
                runs.push(CheckRun { name: name.clone(), id, ev, reused: false, required: !def.optional });
            }
        }
    }
    Ok(runs)
}

pub fn cmd_verify(c: &Ctx, only: &[String], rerun: bool) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let flat = c.r.tree_of(&w.head)?;
    let cfg = config_of(&c.r, &flat)?;
    if cfg.checks.is_empty() {
        return fail(
            "no checks are defined yet",
            &["stint check add test --run \"cargo test\" --inputs \"src/**,Cargo.toml\""],
        );
    }
    for n in only {
        if !cfg.checks.contains_key(n) {
            return fail(format!("there is no check named {n:?}"), &["stint check list"]);
        }
    }
    let runs = verify(c, &w, &cfg, &flat, only, rerun, true)?;
    let failed: Vec<&CheckRun> = runs.iter().filter(|r| r.ev.result != "pass").collect();
    let mut s = String::new();
    for r in &runs {
        s += &r.line();
        s += "\n";
    }
    for f in &failed {
        let o = String::from_utf8_lossy(&c.r.blob(&f.ev.output)?).to_string();
        s += &format!("\n--- output of {} (exit {}) ---\n{}\n", f.name, f.ev.exit, tail(&o, 3000));
    }
    let data = json!({"ok": failed.is_empty(), "checks": runs.iter().map(|r| r.json()).collect::<Vec<_>>()});
    if !failed.is_empty() {
        s += "\nFix the failure and run stint verify again. Only checks whose inputs changed will re-run.";
        return attention(out(s, data));
    }
    out(s, data)
}

pub fn cmd_check(c: &Ctx, args: &[String]) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let path = Path::new(&w.path).join(CONFIG_FILE);
    let mut cfg: Config = match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Fail { error: format!("{CONFIG_FILE} is not valid: {e}"), next: vec![] })?,
        Err(_) => Config::default(),
    };
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let mut s = String::new();
            for (n, d) in &cfg.checks {
                let inputs = if d.inputs.is_empty() { "every file".to_string() } else { d.inputs.join(", ") };
                s += &format!("{n}{}\n  run:    {}\n  inputs: {inputs}\n", if d.optional { " (optional)" } else { "" }, d.run);
            }
            if s.is_empty() {
                s = "No checks defined. Add one with: stint check add <name> --run \"<command>\" [--inputs \"glob,glob\"]".into();
            }
            out(s, json!({"checks": cfg.checks}))
        }
        "add" => {
            let mut rest: Vec<String> = args[1..].to_vec();
            let run = crate::take_opt(&mut rest, &["--run"]).unwrap_or_default();
            let inputs = crate::take_opt(&mut rest, &["--inputs"]).unwrap_or_default();
            let optional = crate::take_flag(&mut rest, "--optional");
            let Some(name) = rest.first() else { return fail("give the check a name", &["stint check add test --run \"cargo test\""]) };
            if run.is_empty() {
                return fail("give the command to run", &["stint check add test --run \"cargo test\""]);
            }
            let inputs: Vec<String> = inputs.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            cfg.checks.insert(name.clone(), CheckDef { run, inputs, optional });
            fs::write(&path, serde_json::to_string_pretty(&cfg)? + "\n")?;
            out(format!("Check {name:?} written to {CONFIG_FILE}. It takes effect for everyone when this change lands."), json!({"checks": cfg.checks}))
        }
        "rm" => {
            let Some(name) = args.get(1) else { return fail("name the check to remove", &["stint check list"]) };
            if cfg.checks.remove(name).is_none() {
                return fail(format!("there is no check named {name:?}"), &["stint check list"]);
            }
            fs::write(&path, serde_json::to_string_pretty(&cfg)? + "\n")?;
            out(format!("Check {name:?} removed from {CONFIG_FILE}. Landing this needs --allow-check-change."), json!({"checks": cfg.checks}))
        }
        _ => fail(format!("unknown: stint check {sub}"), &["stint check list", "stint check add <name> --run <cmd>", "stint check rm <name>"]),
    }
}

pub fn cmd_merge_rule(c: &Ctx, args: &[String]) -> Res<Out> {
    let (w, _) = c.snapshot("", true)?;
    let path = Path::new(&w.path).join(CONFIG_FILE);
    let mut cfg: Config = match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Fail { error: format!("{CONFIG_FILE} is not valid: {e}"), next: vec![] })?,
        Err(_) => Config::default(),
    };
    match (args.first().map(|s| s.as_str()), args.get(1), args.get(2).map(|s| s.as_str())) {
        (Some("add"), Some(pat), Some("union")) => {
            cfg.merge.insert(pat.clone(), "union".into());
        }
        (Some("rm"), Some(pat), _) => {
            cfg.merge.remove(pat);
        }
        (None, _, _) | (Some("list"), _, _) => {
            let s: String = cfg.merge.iter().map(|(k, v)| format!("{k}: {v}\n")).collect();
            return out(if s.is_empty() { "No merge rules. Files that are lists can be declared with: stint merge-rule add \"CHANGELOG.md\" union".to_string() } else { s }, json!({"merge": cfg.merge}));
        }
        _ => return fail("usage: stint merge-rule add <pattern> union | rm <pattern> | list", &[]),
    }
    fs::write(&path, serde_json::to_string_pretty(&cfg)? + "\n")?;
    out(format!("Merge rules written to {CONFIG_FILE}. They apply to everyone once this change lands."), json!({"merge": cfg.merge}))
}

/// Lands the workspace's change on its line: sync, prove, then swap one pointer.
pub fn cmd_land(c: &Ctx, message: &str, allow_check_change: bool) -> Res<Out> {
    let pre_base = c.get_ws(&c.r.view()?)?.base;
    let implicit_task = new_id("t");
    let implicit_change = new_id("c");
    // Verify first, without holding anything: most of the time this is the
    // only verification needed, and many agents can do it at once.
    let mut ran_here: Vec<String> = vec![];
    {
        let (w0, _) = c.snapshot("", true)?;
        if !w0.conflicts.is_empty() {
            return Err(Fail {
                error: format!("cannot land yet.\n{}", conflict_text(&w0.conflicts)),
                next: vec!["edit the conflicted files and delete the markers".into(), "stint land".into()],
            });
        }
        let (w, _) = c.sync()?;
        if w.conflicts.is_empty() {
            let flat = c.r.tree_of(&w.head)?;
            if let Ok(cfg) = config_of(&c.r, &flat) {
                ran_here = verify(c, &w, &cfg, &flat, &[], false, false)?.into_iter().filter(|r| !r.reused).map(|r| r.id).collect();
            }
        }
    }
    // Then queue for the line. Landings on one line happen one at a time and in
    // turn, so no agent can be starved by others landing around it. If the line
    // moved while waiting, only checks whose inputs changed run again.
    let line = c.get_ws(&c.r.view()?)?.line;
    let _turn = c.r.lock_named(&format!("landing-{}.lock", line.replace('/', "-")))?;
    let started_at = pre_base;
    let mut brought_in = 0;
    for _try in 0..8 {
        let before = c.get_ws(&c.r.view()?)?.base;
        let (w, _) = c.sync()?;
        if w.base != before || w.base != started_at {
            brought_in = 0;
            let mut h = w.base.clone();
            while h != started_at && !h.is_empty() && brought_in < 500 {
                h = c.r.commit(&h)?.parents.first().cloned().unwrap_or_default();
                brought_in += 1;
            }
        }
        if !w.conflicts.is_empty() {
            return Err(Fail {
                error: format!("cannot land yet.\n{}", conflict_text(&w.conflicts)),
                next: vec!["edit the conflicted files".into(), "stint resolve   (for conflicts with no markers)".into(), "stint land".into()],
            });
        }
        let v = c.r.view()?;
        let tip = v.lines.get(&w.line).cloned().unwrap_or_default();
        let head = c.r.commit(&w.head)?;
        let tipc = c.r.commit(&tip)?;
        if head.tree == tipc.tree && w.merge_parent.is_empty() {
            return fail("nothing to land: this workspace matches the line", &["stint status"]);
        }
        let intent = v.tasks.get(&w.task).map(|t| t.intent.clone()).unwrap_or_default();
        if intent.is_empty() && message.trim().is_empty() {
            return fail("say what this change is for", &["stint land -m \"<what and why>\""]);
        }
        let flat = c.r.get_tree(&head.tree)?;
        let tip_cfg = config_of(&c.r, &c.r.get_tree(&tipc.tree)?)?;
        let cfg = config_of(&c.r, &flat)?;
        // The checks that guard the line come from the line. A change that
        // drops or alters one is changing the rules it is judged by.
        let weakened: Vec<String> = tip_cfg.checks.iter().filter(|(n, d)| cfg.checks.get(*n) != Some(*d)).map(|(n, _)| n.clone()).collect();
        if !weakened.is_empty() && !allow_check_change {
            return fail(
                format!(
                    "this change removes or alters the check(s) {} that guard line {}. That needs an explicit decision, ideally from someone other than its author.",
                    weakened.join(", "),
                    w.line
                ),
                &["stint land --allow-check-change", "stint diff stint.json"],
            );
        }
        let mut runs = verify(c, &w, &cfg, &flat, &[], false, false)?;
        for r in &mut runs {
            r.reused = r.reused && !ran_here.contains(&r.id);
        }
        let failed: Vec<&CheckRun> = runs.iter().filter(|r| r.required && r.ev.result != "pass").collect();
        if !failed.is_empty() {
            let mut detail = String::new();
            for bad in &failed {
                let o = String::from_utf8_lossy(&c.r.blob(&bad.ev.output)?).to_string();
                detail += &format!("\n--- check {:?} failed (exit {}) ---\n{}", bad.name, bad.ev.exit, tail(&o, 3000));
            }
            let names: Vec<String> = failed.iter().map(|r| format!("{:?}", r.name)).collect();
            return Err(Fail {
                error: format!("not landed: check {} failed.{detail}", names.join(", ")),
                next: vec!["fix the failure".into(), "stint verify".into(), "stint land".into()],
            });
        }
        let (task_id, change_id) = if w.task.is_empty() { (implicit_task.clone(), implicit_change.clone()) } else { (w.task.clone(), w.change.clone()) };
        let final_intent = if intent.is_empty() { message.to_string() } else { intent.clone() };
        let mut parents = vec![tip.clone()];
        if !w.merge_parent.is_empty() {
            parents.push(w.merge_parent.clone());
        }
        let mut msg = message.to_string();
        if !weakened.is_empty() {
            msg = format!("{msg}\nChecks changed by this change: {}", weakened.join(", ")).trim().to_string();
        }
        let cm = Commit {
            kind: if w.merge_parent.is_empty() { "landed".into() } else { "merge".into() },
            tree: head.tree.clone(),
            parents,
            change: change_id.clone(),
            task: task_id.clone(),
            intent: final_intent.clone(),
            message: msg,
            author: whoami(),
            time: now(),
            evidence: runs.iter().map(|r| r.id.clone()).collect(),
            attempt: w.head.clone(),
            ..Default::default()
        };
        let ch = c.r.put_json("commit", &cm)?;
        let mut landed = false;
        c.r.update(Op::new("land", format!("Land {change_id}: {final_intent}")).ws(&w.name), |v| {
            // The compare-and-swap: land only if the line is still where we verified against.
            if v.lines.get(&w.line) != Some(&tip) || v.workspaces.get(&c.ws).map(|x| &x.head) != Some(&w.head) {
                return Ok(false);
            }
            v.lines.insert(w.line.clone(), ch.clone());
            if w.task.is_empty() {
                v.tasks.insert(
                    task_id.clone(),
                    Task { id: task_id.clone(), intent: final_intent.clone(), created: now(), by: whoami(), attempts: vec![Attempt { workspace: w.name.clone(), change: change_id.clone(), status: "active".into(), by: whoami(), started: now(), ..Default::default() }] },
                );
            }
            let probe = Workspace { task: task_id.clone(), change: change_id.clone(), ..Default::default() };
            set_attempt(v, &probe, |a| {
                a.status = "landed".into();
                a.landed = ch.clone();
                a.head = w.head.clone();
                a.ended = now();
            });
            if w.name == "home" {
                let h = v.workspaces.get_mut("home").unwrap();
                h.base = ch.clone();
                h.head = ch.clone();
                h.task.clear();
                h.change.clear();
                h.merge_parent.clear();
            } else {
                v.workspaces.remove(&w.name);
            }
            landed = true;
            Ok(true)
        })?;
        if !landed {
            continue; // the line moved while we were verifying; sync and try again
        }
        let mut s = format!("Landed change {change_id} on line {}: {final_intent}\n", w.line);
        if brought_in > 0 {
            s += &format!("  Brought in {brought_in} change(s) that landed on the line while you worked, then verified the combined result.\n");
        }
        for r in &runs {
            s += &r.line();
            s += "\n";
        }
        let mirrored = crate::gitbridge::export_line(&c.r, &w.line);
        if let Some(g) = &mirrored {
            s += &format!("Mirrored to Git branch stint/{} as {}\n", w.line, short(g));
        }
        if w.name != "home" {
            let kept = clear_workspace_dir(&c.r, Path::new(&w.path), &flat);
            let ff = fast_forward_home(c, &w.line, &tip, &ch)?;
            s += &format!("This workspace is finished and its directory was emptied. Continue from: {}\n", c.r.root.display());
            if kept > 0 {
                s += &format!("{kept} file(s) stint does not store (secrets, ignored files) were left in {}\n", w.path);
            }
            if !ff {
                s += "The home directory has its own edits, so it was left as it is. Run stint sync there to pick this change up.\n";
            }
        }
        return out(
            s,
            json!({"landed": true, "change": change_id, "task": task_id, "commit": short(&ch), "line": w.line,
                   "checks": runs.iter().map(|r| r.json()).collect::<Vec<_>>(), "git": mirrored}),
        );
    }
    fail("the line kept moving while this change was being verified; try again", &["stint land"])
}

/// Moves the home directory forward to a new line state. This happens only
/// when it cannot surprise anyone: no file that changed on the line has been
/// touched in the home directory.
pub fn fast_forward_home(c: &Ctx, line: &str, _old_tip: &str, _new_tip: &str) -> Res<bool> {
    // Whoever gets here last brings home all the way to the current tip, so
    // home cannot be left behind by landings that finish out of order.
    let _turn = c.r.lock_named("home.lock")?;
    let v = c.r.view()?;
    let Some(home) = v.workspaces.get("home").cloned() else { return Ok(true) };
    let new_tip = &v.lines.get(line).cloned().unwrap_or_default();
    if home.line != line || home.base == *new_tip {
        return Ok(true);
    }
    let path = Path::new(&home.path);
    if !path.is_dir() || !home.conflicts.is_empty() {
        return Ok(false);
    }
    let (flat, _) = c.r.scan(path, "home")?;
    let (old, new) = (c.r.tree_of(&home.base)?, c.r.tree_of(new_tip)?);
    if diff_flat(&old, &new).iter().any(|ch| flat.get(&ch.path) != old.get(&ch.path)) {
        return Ok(false);
    }
    let hc = Ctx { r: c.r.clone(), ws: "home".into() };
    let (w, _) = hc.sync_as(true)?;
    Ok(w.conflicts.is_empty() && w.base == *new_tip)
}
