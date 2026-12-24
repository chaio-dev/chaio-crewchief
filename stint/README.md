# Stint

Source control built for agent loops. One small binary, one hidden folder, no server.

Stint keeps what made Git win (it is local, fast, content-addressed, needs nothing but a folder, and anyone can copy a whole repository) and changes the parts that were designed for people typing commands by hand in 2005.

```
stint init                         # start tracking this directory; works beside an existing Git repository
stint start "Add retry to uploads" # get an isolated workspace directory for one piece of work
# ...edit files in that directory. There is nothing to stage or commit...
stint land                         # bring in what others landed, run the checks, publish atomically
```

That is the whole everyday loop. Everything else is for when something goes wrong, or when you want to know why something is the way it is.

## What is different from Git

| | Git | Stint |
|---|---|---|
| Saving work | You stage, then commit, or it is not saved | Every stint command saves the working directory as a checkpoint |
| Parallel work | Branches plus worktrees, set up by hand | `stint start` gives each task its own directory |
| Conflicts | Stop the operation until resolved | Saved into the files and the record; only landing waits for them |
| Mistakes | Reflog, reset, revert, each with its own rules | `stint undo` reverses any operation; `stint rewind` goes back to any checkpoint |
| Checks | Outside Git, in hooks and CI | Defined in the repository; landing runs them and records the evidence |
| Re-running checks | Every time | Only when the files a check depends on have changed |
| Why is this line here? | `blame`, then `log`, then search for the pull request and the CI run | `stint why file:line` gives the intent, the author, the evidence, and what was tried and dropped |
| Failed attempts | Deleted branches, lost | Kept with the reason, searchable with `stint find` |
| Large files | Whole file stored again on every edit; needs LFS | Stored as content-defined chunks; an edit stores only the chunks around it |
| Output | Text for people | `--json` on every command; refusals list what to do next; `stint mcp` serves the commands as tools |

## The model in one paragraph

A repository is a folder of immutable objects named by the hash of their content, plus one pointer to the latest *operation*. Each operation records the complete state of the repository: where each *line* (a published history, like `main`) points, which *workspaces* are open, and every *task* with its *attempts*. Because every operation holds the whole state, any earlier state can be restored, and sharing a repository is copying objects and swapping one pointer. A remote is just another folder.

## Commands

Run `stint help` for the full list. The ones worth knowing first:

- `stint status` shows what changed, whether the line has moved, which checks hold, and which other open workspaces are changing the same files.
- `stint check add tests --run "cargo test" --inputs "src/**,Cargo.toml"` defines a check. The definition lives in `stint.json`, which is tracked like any file.
- `stint sync --preview` says what bringing in the line would do, without doing it.
- `stint fork` opens a second attempt at the same task. `stint abandon -m "why"` drops one and keeps the reason.
- `stint why src/lib.rs:42`, `stint log`, `stint show <change>`, `stint cat <file>` read the record.
- `stint undo`, `stint rewind <checkpoint>`, `stint revert <change>` fix mistakes. Undo is refused when later work depends on what it would take back; revert is for that.
- `stint push <folder>`, `stint pull <folder>`, `stint clone <folder> <dir>` share a repository.
- `stint merge-rule add CHANGELOG.md union` tells stint a file is a list, so two people adding lines no longer conflict.

Exit status is 0 when done, 1 when refused (the message says what to do next), and 2 when done but something needs attention (conflicts to settle, a failed check).

## Rules stint enforces

- A change lands only if every required check passes on the state that will actually be published: your work combined with everything that landed while you worked.
- A change that removes or alters a check that guards the line needs `--allow-check-change`. So does an undo that would do the same.
- Evidence from an earlier run is reused only when every file the check declared as an input is unchanged. If a change touches a file that no check claims, checks run again.
- A merge of two repositories' lines is a new state. It lands through the checks like any change, never around them.
- Files that look like credentials, by name or by content, are never stored and never deleted. Put a path in `.stintallow` if stint is wrong about it.

## With Git

Run `stint init` inside a Git repository and both work side by side. Stint starts from the current Git commit, hides its folder from Git, and mirrors every landed change to the Git branch `stint/<line>` with the intent as the commit message and the change id and check results as trailers. Push that branch anywhere Git goes.

## Build and test

```
cargo build --release          # the binary is target/release/stint
cargo test --release           # unit tests and end-to-end tests that drive the real binary
python3 stress/swarm.py target/release/stint /tmp/swarm 16 60
python3 stress/git_baseline.py /tmp/gitbase 16 40
```

Pure Rust with four dependencies (blake3, flate2, serde, serde_json). No C toolchain needed. Unix only so far.

## Known limits

- Checks run in the workspace directory, not in a sealed sandbox. A check that reads a file stint does not store, or depends on the machine's environment, can pass in one place and fail in another.
- Landings on one line happen one at a time. Verification that had to be repeated because the line moved is the bottleneck when many agents land at once.
- Opening a workspace copies the files. That is quick for tens of thousands of files and slow for millions; there is no virtual or sparse workspace yet.
- `stint status` reads the metadata of every file. There is no file-system watcher.
- A remote is a folder. There is no network protocol and no access control; use a shared or synced folder, or the Git mirror.
- History is immutable and there is no command to purge a file from it.
- Locking uses the operating system's file locks, which are unreliable on some network file systems.
