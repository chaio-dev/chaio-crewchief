//! End-to-end tests: each one drives the real binary in a temporary directory.

use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

static N: AtomicU32 = AtomicU32::new(0);

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("stint-test-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::canonicalize(d).unwrap()
}

fn raw(dir: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_stint")).args(args).current_dir(dir).env("STINT_HUMAN", "tester").env_remove("STINT_AGENT").output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let (good, text) = raw(dir, args);
    assert!(good, "stint {args:?} failed in {}:\n{text}", dir.display());
    text
}

fn bad(dir: &Path, args: &[&str]) -> String {
    let (good, text) = raw(dir, args);
    assert!(!good, "stint {args:?} should have been refused:\n{text}");
    text
}

fn js(dir: &Path, args: &[&str]) -> Value {
    let mut a = args.to_vec();
    a.push("--json");
    let (_, text) = raw(dir, &a);
    serde_json::from_str(text.trim()).unwrap_or_else(|e| panic!("bad json from {args:?}: {e}\n{text}"))
}

fn start(dir: &Path, intent: &str) -> PathBuf {
    PathBuf::from(js(dir, &["start", intent])["path"].as_str().unwrap())
}

fn repo(name: &str) -> PathBuf {
    let d = tmp(name);
    fs::write(d.join("a.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
    fs::write(d.join("b.txt"), "bee\n").unwrap();
    ok(&d, &["init"]);
    d
}

fn read(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap()
}

#[test]
fn work_lands_and_home_follows() {
    let d = repo("land");
    let w = start(&d, "Change two");
    fs::write(w.join("a.txt"), "one\nTWO\nthree\nfour\nfive\n").unwrap();
    assert_eq!(read(d.join("a.txt")), "one\ntwo\nthree\nfour\nfive\n", "work is isolated until it lands");
    let out = ok(&w, &["land"]);
    assert!(out.contains("Landed"), "{out}");
    assert_eq!(read(d.join("a.txt")), "one\nTWO\nthree\nfour\nfive\n");
    assert!(!w.join("a.txt").exists(), "a landed workspace is emptied");
    assert!(bad(&w, &["status"]).contains("finished"));
    assert!(ok(&d, &["log"]).contains("Change two"));
    assert!(bad(&d, &["land", "-m", "x"]).contains("nothing to land"));
}

#[test]
fn everything_is_saved_and_can_be_rewound() {
    let d = repo("rewind");
    let w = start(&d, "Experiment");
    fs::write(w.join("a.txt"), "v1\n").unwrap();
    ok(&w, &["status"]);
    fs::write(w.join("a.txt"), "v2\n").unwrap();
    fs::write(w.join("new.txt"), "n\n").unwrap();
    ok(&w, &["save", "-m", "second"]);
    fs::remove_file(w.join("b.txt")).unwrap();
    fs::write(w.join("a.txt"), "v3 broken\n").unwrap();
    let cps = js(&w, &["checkpoints"]);
    let list = cps["checkpoints"].as_array().unwrap();
    assert_eq!(list.len(), 4, "three saves and the starting point: {cps}");
    ok(&w, &["rewind", "1"]);
    assert_eq!(read(w.join("a.txt")), "v2\n");
    assert!(w.join("b.txt").exists() && w.join("new.txt").exists());
    // The rewind is itself a checkpoint: go back to the broken state.
    ok(&w, &["rewind", "1"]);
    assert_eq!(read(w.join("a.txt")), "v3 broken\n");
    assert!(!w.join("b.txt").exists());
}

#[test]
fn parallel_edits_to_different_places_merge() {
    let d = repo("merge");
    let (w1, w2) = (start(&d, "Edit top"), start(&d, "Edit bottom"));
    fs::write(w1.join("a.txt"), "ONE\ntwo\nthree\nfour\nfive\n").unwrap();
    fs::write(w2.join("a.txt"), "one\ntwo\nthree\nfour\nFIVE\n").unwrap();
    ok(&w1, &["land"]);
    ok(&w2, &["land"]);
    assert_eq!(read(d.join("a.txt")), "ONE\ntwo\nthree\nfour\nFIVE\n");
}

#[test]
fn conflicts_are_saved_and_block_only_landing() {
    let d = repo("conflict");
    let (w1, w2) = (start(&d, "First"), start(&d, "Second"));
    fs::write(w1.join("a.txt"), "one\nAAA\nthree\nfour\nfive\n").unwrap();
    fs::write(w2.join("a.txt"), "one\nBBB\nthree\nfour\nfive\n").unwrap();
    fs::write(w2.join("other.txt"), "kept\n").unwrap();
    ok(&w1, &["land"]);
    let refusal = js(&w2, &["land"]);
    assert_eq!(refusal["ok"], false);
    assert!(!refusal["next"].as_array().unwrap().is_empty(), "a refusal says what to do next");
    let text = read(w2.join("a.txt"));
    assert!(text.contains("<<<<<<<") && text.contains("AAA") && text.contains("BBB"));
    // Work continues with the conflict present: saving and other commands still work.
    ok(&w2, &["save", "-m", "still working"]);
    assert_eq!(js(&w2, &["status"])["conflicts"].as_array().unwrap().len(), 1);
    fs::write(w2.join("a.txt"), "one\nAAA and BBB\nthree\nfour\nfive\n").unwrap();
    ok(&w2, &["land"]);
    assert_eq!(read(d.join("a.txt")), "one\nAAA and BBB\nthree\nfour\nfive\n");
    assert_eq!(read(d.join("other.txt")), "kept\n");
}

#[test]
fn delete_against_edit_needs_an_explicit_decision() {
    let d = repo("moddel");
    let (w1, w2) = (start(&d, "Delete b"), start(&d, "Edit b"));
    fs::remove_file(w1.join("b.txt")).unwrap();
    fs::write(w2.join("b.txt"), "bee two\n").unwrap();
    ok(&w1, &["land"]);
    assert!(bad(&w2, &["land"]).contains("deleted on the other"));
    ok(&w2, &["resolve", "b.txt"]);
    ok(&w2, &["land"]);
    assert_eq!(read(d.join("b.txt")), "bee two\n");
}

#[test]
fn checks_gate_landing_and_evidence_is_reused() {
    let d = repo("checks");
    ok(&d, &["check", "add", "count", "--run", "echo ran >> ../../../runs.log 2>/dev/null || echo ran >> runs.log; test $(wc -l < a.txt) -ge 5", "--inputs", "a.txt"]);
    ok(&d, &["land", "-m", "Require at least five lines in a.txt"]);
    // A change that does not touch the check's inputs reuses the evidence.
    let w = start(&d, "Touch b only");
    fs::write(w.join("b.txt"), "changed\n").unwrap();
    let r = js(&w, &["land"]);
    assert_eq!(r["checks"][0]["reused"], true, "{r}");
    // A change that breaks the check is refused, with the output.
    let w = start(&d, "Shorten a");
    fs::write(w.join("a.txt"), "one\n").unwrap();
    let r = js(&w, &["land"]);
    assert_eq!(r["ok"], false);
    assert!(r["error"].as_str().unwrap().contains("check \"count\" failed"), "{r}");
    assert_eq!(read(d.join("a.txt")).lines().count(), 5, "the line is untouched");
    // Fix it and it lands.
    fs::write(w.join("a.txt"), "1\n2\n3\n4\n5\n6\n").unwrap();
    let r = js(&w, &["land"]);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["checks"][0]["reused"], false);
}

#[test]
fn a_change_cannot_quietly_remove_the_check_that_judges_it() {
    let d = repo("weaken");
    ok(&d, &["check", "add", "guard", "--run", "grep -q one a.txt"]);
    ok(&d, &["land", "-m", "Guard a.txt"]);
    let w = start(&d, "Break and hide");
    fs::write(w.join("a.txt"), "nothing\n").unwrap();
    ok(&w, &["check", "rm", "guard"]);
    assert!(bad(&w, &["land"]).contains("removes or alters the check"));
    ok(&w, &["land", "--allow-check-change"]);
    assert!(ok(&d, &["log"]).contains("Checks changed by this change: guard"));
}

#[test]
fn undo_reverses_landing_abandoning_and_itself() {
    let d = repo("undo");
    let w = start(&d, "Risky change");
    fs::write(w.join("a.txt"), "risky\n").unwrap();
    ok(&w, &["land"]);
    assert_eq!(read(d.join("a.txt")), "risky\n");
    let out = ok(&d, &["undo"]);
    assert!(out.contains("Undid: Land"), "{out}");
    assert_eq!(read(d.join("a.txt")), "one\ntwo\nthree\nfour\nfive\n", "the line and home are back");
    assert_eq!(read(w.join("a.txt")), "risky\n", "the workspace is back with its work");
    // Undo the undo: the change is landed again.
    ok(&d, &["undo", &js(&d, &["ops"])["operations"][0]["id"].as_str().unwrap().to_string()]);
    assert_eq!(read(d.join("a.txt")), "risky\n");
    // Abandon, then undo the abandon.
    let w = start(&d, "Second thoughts");
    fs::write(w.join("b.txt"), "draft\n").unwrap();
    ok(&w, &["abandon", "-m", "Not needed"]);
    assert!(!w.join("b.txt").exists());
    ok(&d, &["undo"]);
    assert_eq!(read(w.join("b.txt")), "draft\n");
}

#[test]
fn abandoned_attempts_keep_their_reason_and_can_resume() {
    let d = repo("abandon");
    let w = start(&d, "Speed up parsing");
    fs::write(w.join("a.txt"), "cache\n").unwrap();
    assert!(bad(&w, &["abandon"]).contains("say why"));
    let change = js(&w, &["status"])["change"].as_str().unwrap().to_string();
    ok(&w, &["abandon", "-m", "Cache made cold starts slower"]);
    assert!(ok(&d, &["find", "cold starts"]).contains("Speed up parsing"));
    let w2 = PathBuf::from(js(&d, &["resume", &change])["path"].as_str().unwrap());
    assert_eq!(read(w2.join("a.txt")), "cache\n");
    ok(&w2, &["land"]);
    assert_eq!(read(d.join("a.txt")), "cache\n");
}

#[test]
fn why_explains_a_line_with_intent_evidence_and_dead_ends() {
    let d = repo("why");
    ok(&d, &["check", "add", "t", "--run", "true"]);
    ok(&d, &["land", "-m", "Add a check"]);
    let w = start(&d, "Rename three to tres");
    let alt = PathBuf::from(js(&w, &["fork"])["path"].as_str().unwrap());
    fs::write(alt.join("a.txt"), "one\ntwo\n3\nfour\nfive\n").unwrap();
    ok(&alt, &["abandon", "-m", "Digits confused the parser"]);
    fs::write(w.join("a.txt"), "one\ntwo\ntres\nfour\nfive\n").unwrap();
    ok(&w, &["land"]);
    let y = js(&d, &["why", "a.txt:3"]);
    assert_eq!(y["origin"]["intent"], "Rename three to tres");
    assert_eq!(y["origin"]["evidence"][0]["result"], "pass");
    assert_eq!(y["origin"]["abandoned_attempts"][0]["reason"], "Digits confused the parser");
    let y = js(&d, &["why", "a.txt:1"]);
    assert_eq!(y["origin"]["kind"], "root");
}

#[test]
fn revert_goes_through_the_same_door_as_any_change() {
    let d = repo("revert");
    let w = start(&d, "Bad idea");
    fs::write(w.join("a.txt"), "one\nBAD\nthree\nfour\nfive\n").unwrap();
    let change = js(&w, &["land"])["change"].as_str().unwrap().to_string();
    let w = start(&d, "Later work");
    fs::write(w.join("a.txt"), "one\nBAD\nthree\nfour\nfive\nsix\n").unwrap();
    ok(&w, &["land"]);
    let rv = PathBuf::from(js(&d, &["revert", &change])["path"].as_str().unwrap());
    ok(&rv, &["land"]);
    assert_eq!(read(d.join("a.txt")), "one\ntwo\nthree\nfour\nfive\nsix\n", "the bad change is gone, later work stays");
}

#[test]
fn secrets_are_never_stored() {
    let d = tmp("secrets");
    fs::write(d.join("app.txt"), "x\n").unwrap();
    fs::write(d.join(".env"), "TOKEN=hunter2-very-secret\n").unwrap();
    fs::create_dir_all(d.join("deploy")).unwrap();
    fs::write(d.join("deploy/server.pem"), "PRIVATE-KEY-MATERIAL\n").unwrap();
    assert!(ok(&d, &["init"]).contains("Withheld"));
    let w = start(&d, "Work");
    assert!(!w.join(".env").exists(), "secrets do not travel into workspaces");
    fs::write(w.join(".env.local"), "TOKEN=another-secret\n").unwrap();
    fs::write(w.join("app.txt"), "y\n").unwrap();
    ok(&w, &["land"]);
    assert!(d.join(".env").exists(), "the home copy is left alone");
    // No stored object contains the secret text.
    let mut found = false;
    for sub in fs::read_dir(d.join(".stint/objects")).unwrap().flatten() {
        for f in fs::read_dir(sub.path()).unwrap().flatten() {
            let mut out = Vec::new();
            let mut dec = flate2::read::ZlibDecoder::new(fs::File::open(f.path()).unwrap());
            std::io::Read::read_to_end(&mut dec, &mut out).unwrap();
            let s = String::from_utf8_lossy(&out);
            found |= s.contains("hunter2") || s.contains("PRIVATE-KEY") || s.contains("another-secret");
        }
    }
    assert!(!found);
}

#[test]
fn many_agents_landing_at_once_all_land_exactly_once() {
    let d = tmp("race");
    for i in 0..12 {
        fs::write(d.join(format!("f{i}.txt")), "base\n").unwrap();
    }
    ok(&d, &["init"]);
    ok(&d, &["check", "add", "all", "--run", "sleep 0.05; ! grep -L . f*.txt | grep -q ."]);
    ok(&d, &["land", "-m", "Add check"]);
    let spaces: Vec<PathBuf> = (0..12).map(|i| start(&d, &format!("Agent {i}"))).collect();
    let handles: Vec<_> = spaces
        .into_iter()
        .enumerate()
        .map(|(i, w)| {
            std::thread::spawn(move || {
                fs::write(w.join(format!("f{i}.txt")), format!("agent {i}\n")).unwrap();
                raw(&w, &["land"])
            })
        })
        .collect();
    for h in handles {
        let (good, text) = h.join().unwrap();
        assert!(good, "{text}");
    }
    for i in 0..12 {
        assert_eq!(read(d.join(format!("f{i}.txt"))), format!("agent {i}\n"));
    }
    let log = js(&d, &["log", "-n", "100"]);
    assert_eq!(log["history"].as_array().unwrap().len(), 14, "12 changes, the check, and the root");
}

#[test]
fn a_folder_is_a_complete_remote() {
    let d = repo("remote-a");
    let hub = tmp("hub");
    ok(&d, &["push", hub.to_str().unwrap()]);
    let e = tmp("remote-b");
    ok(&e, &["clone", hub.to_str().unwrap(), e.to_str().unwrap()]);
    assert_eq!(read(e.join("b.txt")), "bee\n");
    // Fast-forward both ways.
    fs::write(e.join("b.txt"), "bee from e\n").unwrap();
    ok(&e, &["land", "-m", "Edit b in the clone"]);
    ok(&e, &["push", hub.to_str().unwrap()]);
    ok(&d, &["pull", hub.to_str().unwrap()]);
    assert_eq!(read(d.join("b.txt")), "bee from e\n");
    assert!(ok(&d, &["log"]).contains("Edit b in the clone"), "history and intent travel");
    // Both sides land different files: a clean merge.
    fs::write(d.join("a.txt"), "ONE\ntwo\nthree\nfour\nfive\n").unwrap();
    ok(&d, &["land", "-m", "Top in d"]);
    fs::write(e.join("b.txt"), "bee again\n").unwrap();
    ok(&e, &["land", "-m", "b in e"]);
    ok(&d, &["push", hub.to_str().unwrap()]);
    assert!(bad(&e, &["push", hub.to_str().unwrap()]).contains("stint pull"));
    assert!(ok(&e, &["pull", hub.to_str().unwrap()]).contains("merged cleanly"));
    assert_eq!(read(e.join("a.txt")), "ONE\ntwo\nthree\nfour\nfive\n");
    assert_eq!(read(e.join("b.txt")), "bee again\n");
    ok(&e, &["push", hub.to_str().unwrap()]);
    // Both sides change the same line: the merge becomes a workspace with the conflict saved.
    ok(&d, &["pull", hub.to_str().unwrap()]);
    fs::write(d.join("a.txt"), "ONE\ntwo\nD\nfour\nfive\n").unwrap();
    ok(&d, &["land", "-m", "three in d"]);
    fs::write(e.join("a.txt"), "ONE\ntwo\nE\nfour\nfive\n").unwrap();
    ok(&e, &["land", "-m", "three in e"]);
    ok(&d, &["push", hub.to_str().unwrap()]);
    let p = js(&e, &["pull", hub.to_str().unwrap()]);
    let mw = PathBuf::from(p["merge_workspaces"][0]["path"].as_str().unwrap());
    assert!(read(mw.join("a.txt")).contains("<<<<<<<"));
    fs::write(mw.join("a.txt"), "ONE\ntwo\nD+E\nfour\nfive\n").unwrap();
    ok(&mw, &["land"]);
    ok(&e, &["push", hub.to_str().unwrap()]);
    ok(&d, &["pull", hub.to_str().unwrap()]);
    assert_eq!(read(d.join("a.txt")), "ONE\ntwo\nD+E\nfour\nfive\n");
}

#[test]
fn damage_to_stored_data_is_detected() {
    let d = repo("corrupt");
    fs::write(d.join("a.txt"), "changed\n").unwrap();
    ok(&d, &["land", "-m", "Change"]);
    // Flip bytes in every object; nothing may be read back silently wrong.
    let mut n = 0;
    for sub in fs::read_dir(d.join(".stint/objects")).unwrap().flatten() {
        for f in fs::read_dir(sub.path()).unwrap().flatten() {
            let mut b = fs::read(f.path()).unwrap();
            let mid = b.len() / 2;
            b[mid] ^= 0xff;
            let mut perm = fs::metadata(f.path()).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(f.path(), perm).unwrap();
            fs::write(f.path(), b).unwrap();
            n += 1;
        }
    }
    assert!(n > 3);
    let out = bad(&d, &["log"]);
    assert!(out.contains("corrupt") || out.contains("integrity"), "{out}");
}

#[test]
fn works_beside_git_and_mirrors_landed_changes() {
    let d = tmp("git");
    let git = |args: &[&str]| {
        let o = Command::new("git").args(args).current_dir(&d).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    git(&["init", "-q", "."]);
    fs::write(d.join("a.txt"), "one\n").unwrap();
    git(&["add", "."]);
    git(&["-c", "user.email=t@example.com", "-c", "user.name=t", "commit", "-qm", "first"]);
    ok(&d, &["init"]);
    let w = start(&d, "Add a second line");
    fs::write(w.join("a.txt"), "one\ntwo\n").unwrap();
    ok(&w, &["land"]);
    assert_eq!(git(&["show", "stint/main:a.txt"]), "one\ntwo");
    let msg = git(&["log", "-1", "--format=%B", "stint/main"]);
    assert!(msg.starts_with("Add a second line") && msg.contains("Stint-Change: c"), "{msg}");
    assert_eq!(git(&["rev-list", "--count", "stint/main"]), "2", "the mirror continues the Git history");
    assert_eq!(git(&["status", "--porcelain", "--untracked-files=all"]).lines().filter(|l| l.contains(".stint")).count(), 0);
}

#[test]
fn agents_can_drive_it_over_mcp() {
    let d = repo("mcp");
    let mut child = Command::new(env!("CARGO_BIN_EXE_stint")).arg("mcp").current_dir(&d).env("STINT_HUMAN", "tester").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for (i, (m, p)) in [
            ("initialize", serde_json::json!({"protocolVersion": "2025-06-18"})),
            ("tools/list", serde_json::json!({})),
            ("tools/call", serde_json::json!({"name": "stint_start", "arguments": {"intent": "From MCP"}})),
            ("tools/call", serde_json::json!({"name": "stint_rewind", "arguments": {"target": "99"}})),
        ]
        .iter()
        .enumerate()
        {
            writeln!(stdin, "{}", serde_json::json!({"jsonrpc": "2.0", "id": i, "method": m, "params": p})).unwrap();
        }
    }
    let o = child.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8_lossy(&o.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[1]["result"]["tools"].as_array().unwrap().len() > 15);
    let path = lines[2]["result"]["structuredContent"]["path"].as_str().unwrap();
    assert!(Path::new(path).join("a.txt").exists());
    assert_eq!(lines[3]["result"]["isError"], true);
    assert!(!lines[3]["result"]["structuredContent"]["next"].as_array().unwrap().is_empty());
}
