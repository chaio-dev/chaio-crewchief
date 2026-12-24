//! stint: source control built for agent loops.

mod gitbridge;
mod history;
mod mcp;
mod merge;
mod pack;
mod remote;
mod store;
mod tree;
mod verify;
mod work;

use serde_json::json;
use std::path::{Path, PathBuf};
use store::*;
use work::*;

pub fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

pub fn take_opt(args: &mut Vec<String>, names: &[&str]) -> Option<String> {
    for (i, a) in args.iter().enumerate() {
        for n in names {
            if a == n && i + 1 < args.len() {
                let v = args.remove(i + 1);
                args.remove(i);
                return Some(v);
            }
            if let Some(v) = a.strip_prefix(&format!("{n}=")) {
                let v = v.to_string();
                args.remove(i);
                return Some(v);
            }
        }
    }
    None
}

const HELP: &str = "stint: source control built for agent loops

Your files are saved as a checkpoint every time any stint command runs, so
there is nothing to stage or commit, and every operation can be undone.
Set STINT_AGENT (and STINT_HUMAN) so the record shows who did what.

Begin
  stint init                      Start tracking this directory (works beside Git)
  stint start \"<intent>\"          Open an isolated workspace for a piece of work
                                  (--name <short-name> to choose the directory name)
  stint start --here \"<intent>\"   Do the work in the current directory instead
  stint clone <remote> <dir>      Copy a repository from a remote directory

Work
  stint status                    What changed, what conflicts, which checks hold
  stint diff [path]               The change against the line
  stint diff --from <checkpoint>  What changed since a checkpoint
  stint intent \"<intent>\"         Restate what this task is for
  stint save [-m label]           Name the current state (saving itself is automatic)
  stint checkpoints               Every saved state of this workspace
  stint rewind <n|id>             Put the files back to a checkpoint
  stint sync                      Bring in what landed since you started
  stint sync --preview            Say what a sync would bring in and whether it conflicts
  stint resolve [path]            Declare a conflict settled (needed only when there are
                                  no markers to delete, or to overrule the marker test)
  stint fork [name]               Open a second attempt at the same task
  stint abandon -m \"<why>\"        Drop this attempt; the reason is kept for the next one
  stint resume <change>           Reopen an abandoned attempt

Prove and land
  stint check add <name> --run \"<cmd>\" [--inputs \"glob,glob\"] [--optional]
  stint check list | rm <name>
  stint verify [check...] [--rerun]   Run checks; unchanged inputs reuse their evidence
  stint land [-m \"<note>\"]          Sync, verify, and publish to the line atomically.
                                  The intent given to start is the title; -m adds a note.
                                  A change is known by one id (c...), printed when it lands.

Understand
  stint log                       What landed, why, and what proved it
  stint show [change]             One landed change: its story and its diff
  stint why <file>[:line]         The change, intent and evidence behind a line of code
  stint tasks                     Every task and attempt, including abandoned ones
  stint find <words>              Search intents and abandon reasons
  stint workspaces                All open workspaces

Fix mistakes
  stint undo [op]                 Reverse your own last operation (or any one from stint ops)
  stint ops                       The log of everything that has been done
  stint revert <change>           Prepare the reverse of a landed change

Share
  stint push <dir>                Send to a remote (any directory: shared folder, mount)
  stint pull <dir>                Bring in what others landed

Housekeeping
  stint pack                      Gather stored objects into one file (saves disk space)
  stint fsck                      Read and verify everything stored

Agents
  stint mcp                       Serve these commands as tools over MCP (stdio)
  --json                          On any command: machine-readable output with next steps

Exit status: 0 done; 1 refused (the message says what to do next);
2 done, but something needs attention (conflicts to settle, a failed check).
";

fn run(cmd: &str, mut args: Vec<String>, cwd: &Path) -> Res<Out> {
    match cmd {
        "help" | "--help" | "-h" => return out(HELP, json!({"help": HELP})),
        "version" | "--version" => return out(format!("stint {}", env!("CARGO_PKG_VERSION")), json!({"version": env!("CARGO_PKG_VERSION")})),
        "init" => return cmd_init(&args.first().map(PathBuf::from).unwrap_or_else(|| cwd.to_path_buf())),
        "clone" => {
            if args.len() < 2 {
                return fail("give the remote and the destination", &["stint clone /path/to/remote ./project"]);
            }
            return remote::cmd_clone(&args[0], &args[1]);
        }
        _ => {}
    }
    let (r, ws) = locate(cwd)?;
    let c = Ctx { r, ws };
    let msg = take_opt(&mut args, &["-m", "--message"]).unwrap_or_default();
    let first = args.first().cloned().unwrap_or_default();
    match cmd {
        "start" => {
            let here = take_flag(&mut args, "--here");
            let name = take_opt(&mut args, &["--name"]).unwrap_or_default();
            let intent = if msg.is_empty() { args.join(" ") } else { msg };
            cmd_start(&c, &intent, &name, here)
        }
        "fork" => cmd_fork(&c, &first),
        "resume" => cmd_resume(&c, &first),
        "status" | "st" => cmd_status(&c),
        "diff" => {
            let from = take_opt(&mut args, &["--from"]).unwrap_or_default();
            cmd_diff(&c, &args.first().cloned().unwrap_or_default(), &from)
        }
        "intent" => cmd_intent(&c, &if msg.is_empty() { args.join(" ") } else { msg }),
        "save" | "snap" => cmd_save(&c, &if msg.is_empty() { args.join(" ") } else { msg }),
        "checkpoints" => cmd_checkpoints(&c),
        "rewind" => {
            if first.is_empty() {
                return fail("say which checkpoint", &["stint checkpoints"]);
            }
            cmd_rewind(&c, &first)
        }
        "sync" => {
            if take_flag(&mut args, "--preview") {
                cmd_sync_preview(&c)
            } else {
                cmd_sync(&c)
            }
        }
        "show" => history::cmd_show(&c, &first),
        "resolve" => cmd_resolve(&c, &args),
        "abandon" => cmd_abandon(&c, &if msg.is_empty() { args.join(" ") } else { msg }),
        "workspaces" | "ws" => cmd_workspaces(&c),
        "verify" => {
            let rerun = take_flag(&mut args, "--rerun");
            verify::cmd_verify(&c, &args, rerun)
        }
        "check" | "checks" => verify::cmd_check(&c, &args),
        "land" => {
            let allow = take_flag(&mut args, "--allow-check-change");
            verify::cmd_land(&c, &if msg.is_empty() { args.join(" ") } else { msg }, allow)
        }
        "log" => history::cmd_log(&c, take_opt(&mut args, &["-n"]).and_then(|n| n.parse().ok()).unwrap_or(20)),
        "ops" => history::cmd_ops(&c, take_opt(&mut args, &["-n"]).and_then(|n| n.parse().ok()).unwrap_or(30)),
        "undo" => history::cmd_undo(&c, &first),
        "tasks" => history::cmd_tasks(&c),
        "find" => history::cmd_find(&c, &args.join(" ")),
        "why" => history::cmd_why(&c, &first),
        "revert" => history::cmd_revert(&c, &first),
        "pack" => pack::cmd_pack(&c.r),
        "fsck" | "check-integrity" => pack::cmd_fsck(&c.r),
        "push" => remote::cmd_push(&c, &first),
        "pull" => remote::cmd_pull(&c, &first),
        _ => fail(format!("unknown command: {cmd}"), &["stint help"]),
    }
}

/// One entry point shared by the command line and the MCP server.
pub fn dispatch(argv: Vec<String>, cwd: &Path) -> Res<Out> {
    let mut args = argv;
    if args.is_empty() {
        return run("help", vec![], cwd);
    }
    let cmd = args.remove(0);
    run(&cmd, args, cwd)
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let as_json = take_flag(&mut args, "--json");
    let dir = take_opt(&mut args, &["-C"]).map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if args.first().map(|s| s == "mcp").unwrap_or(false) {
        mcp::serve(&dir);
        return;
    }
    match dispatch(args, &dir) {
        Ok(o) => {
            if as_json {
                let mut d = o.data;
                if let Some(m) = d.as_object_mut() {
                    m.insert("ok".into(), json!(true));
                }
                println!("{d}");
            } else {
                println!("{}", o.text);
            }
            std::process::exit(o.code);
        }
        Err(f) => {
            if as_json {
                println!("{}", json!({"ok": false, "error": f.error, "next": f.next}));
            } else {
                eprintln!("stint: {}", f.error);
                if !f.next.is_empty() {
                    eprintln!("\nWhat you can do next:");
                    for n in &f.next {
                        eprintln!("  {n}");
                    }
                }
            }
            std::process::exit(1);
        }
    }
}
