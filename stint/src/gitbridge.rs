//! Git at the edge: every state that lands on a line is mirrored to an
//! ordinary Git branch, `stint/<line>`, so existing tools keep working.

use crate::store::*;
use crate::tree::Flat;
use std::fs;
use std::process::Command;

fn run(r: &Repo, env: &[(&str, String)], args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(&r.root);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn mapped(r: &Repo, commit: &str) -> Option<String> {
    fs::read_to_string(r.dir.join("gitmap").join(commit)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Mirrors the line to Git. Returns the Git commit of the line tip, or None
/// when there is no Git repository here. Failures are not fatal to stint.
pub fn export_line(r: &Repo, line: &str) -> Option<String> {
    if !r.root.join(".git").exists() {
        return None;
    }
    let tip = r.view().ok()?.lines.get(line)?.clone();
    // Collect commits back to the nearest one Git already has.
    let mut todo = vec![];
    let mut h = tip.clone();
    while !h.is_empty() && mapped(r, &h).is_none() {
        let c = r.commit(&h).ok()?;
        let next = c.parents.first().cloned().unwrap_or_default();
        todo.push((h, c));
        h = next;
    }
    for (id, c) in todo.into_iter().rev() {
        let work = r.dir.join("tmp").join(format!("export-{}", short(&id)));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).ok()?;
        r.materialize(&work, &Flat::new(), &r.get_tree(&c.tree).ok()?).ok()?;
        let index = r.dir.join("tmp").join(format!("index-{}", short(&id)));
        let _ = fs::remove_file(&index);
        let env = vec![
            ("GIT_DIR", r.root.join(".git").to_string_lossy().to_string()),
            ("GIT_WORK_TREE", work.to_string_lossy().to_string()),
            ("GIT_INDEX_FILE", index.to_string_lossy().to_string()),
            ("GIT_AUTHOR_NAME", c.author.to_string()),
            ("GIT_AUTHOR_EMAIL", "stint@localhost".to_string()),
            ("GIT_AUTHOR_DATE", c.time.clone()),
            ("GIT_COMMITTER_NAME", "stint".to_string()),
            ("GIT_COMMITTER_EMAIL", "stint@localhost".to_string()),
            ("GIT_COMMITTER_DATE", c.time.clone()),
        ];
        run(r, &env, &["add", "-A", "-f", "."])?;
        let tree = run(r, &env, &["write-tree"])?;
        let title = if c.intent.is_empty() { c.message.lines().next().unwrap_or("stint change").to_string() } else { c.intent.clone() };
        let mut msg = title;
        if !c.message.is_empty() && c.message != c.intent {
            msg += &format!("\n\n{}", c.message);
        }
        msg += "\n";
        if !c.change.is_empty() {
            msg += &format!("\nStint-Change: {}", c.change);
        }
        if !c.task.is_empty() {
            msg += &format!("\nStint-Task: {}", c.task);
        }
        for e in &c.evidence {
            if let Ok(ev) = r.get_json::<crate::verify::Evidence>(e, "evidence") {
                msg += &format!("\nStint-Evidence: {}={}", ev.check, ev.result);
            }
        }
        let mut args = vec!["commit-tree".to_string(), tree, "-m".to_string(), msg];
        for p in &c.parents {
            if let Some(g) = mapped(r, p) {
                args.push("-p".into());
                args.push(g);
            }
        }
        let argv: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let g = run(r, &env, &argv)?;
        write_atomic(&r.dir.join("gitmap").join(&id), g.as_bytes(), 0o644).ok()?;
        let _ = fs::remove_dir_all(&work);
        let _ = fs::remove_file(&index);
    }
    let g = mapped(r, &tip)?;
    run(r, &[], &["update-ref", &format!("refs/heads/stint/{line}"), &g])?;
    Some(g)
}
