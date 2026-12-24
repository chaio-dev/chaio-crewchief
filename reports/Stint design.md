# Stint design

## Summary

Stint is source control built for agent loops. It is a single Rust binary and a hidden folder. It needs no server and no database, works beside an existing Git repository, and mirrors everything it publishes to a Git branch.

This is the third draft and the first that is built. The earlier drafts put a database server at the centre; that was the wrong trade, because the property that made Git win is that a repository is just a folder you can copy. The third draft keeps that property and gets its extra power from one idea: **the whole state of a repository is one hash.**

The code is in `stint/` (about 4,600 lines of Rust, four dependencies). It was tested by ten independent agents, a scripted swarm of up to 24 simulated agents, and an adversarial agent whose only job was to break it. What they found, what was fixed, and what is still open are in the sections on [testing](#what-testing-found) and [limits](#known-limits).

## The everyday loop

```
stint init                           start tracking this directory
stint start "Add retry to uploads"   get an isolated workspace directory
...edit files; nothing to stage, nothing to commit...
stint land                           bring in others' work, run the checks, publish
```

Three commands. An agent never has to decide when to save, which branch it is on, or what to stage.

## What Git got right, and what Stint keeps

| Trait | Why it mattered | In Stint |
|---|---|---|
| Local and complete | No server, no permission, works offline | Same: a `.stint` folder |
| Content-addressed, immutable objects | Integrity is checkable, copies are safe | Same, with BLAKE3 |
| Cheap parallel lines of work | Branching stopped being an event | Workspaces: one directory per task |
| Fast | People stop avoiding the tool | Most commands take 15 to 70 ms |
| A remote is just another copy | Sharing needs no special infrastructure | A remote is a folder |
| Simple enough to start in a minute | Adoption | `init`, `start`, `land` |

## What Stint changes

### A repository is one hash

`.stint` holds immutable objects named by the hash of their content, and one small mutable file: the pointer to the latest *operation*. Every operation records the hash of the complete *view*: where each line points, which workspaces are open and what they hold, and every task with its attempts.

Git has this property for files (a commit hash names a whole tree) but not for the repository: branches, the staging area, stashes, worktrees and the reflog are loose mutable state. In Stint all of that is inside the hash. Three things follow.

- **Undo is general.** Any operation can be reversed, because the state before it is still there, complete.
- **Concurrency is one compare-and-swap.** Any number of agents can work at once; each update reads the pointer, builds a new view, and swaps the pointer if it has not moved.
- **Sync is copying objects and swapping a pointer.** No protocol is needed.

### Saving is not a decision

Every Stint command first saves the working directory as a checkpoint. `stint rewind` returns to any of them. Work is not lost by forgetting to commit, because there is no commit to forget.

### Work is organised by intent

`stint start "intent"` opens a *task*. A task has one or more *attempts*; `stint fork` opens another attempt at the same task, and `stint abandon -m "why"` drops one and keeps the reason. Abandoned attempts stay searchable (`stint find`), so the next agent can see that an approach was tried and why it failed. Git deletes this information when the branch is deleted.

### Conflicts are data

When work from two places touches the same lines, Stint writes both versions and their common ancestor into the file, records the conflict, and carries on. Nothing is half-finished and nothing blocks except landing. Stint refuses to merge again on top of unsettled conflicts, so markers never nest.

A file that is a list (a changelog, an index of exports) can be marked `union`, so two agents adding lines no longer conflict.

### Checks are part of the repository

Checks are defined in `stint.json`, which is tracked like any file:

```
stint check add tests --run "cargo test" --inputs "src/**,Cargo.toml"
```

`stint land` runs every required check on the state that will actually be published: this work combined with everything that landed in the meantime. Each result is stored as *evidence* and attached to the change.

Evidence is filed under a key made from the check's command and the content of its input files. When those are unchanged, the earlier result is reused instead of running the check again. This is what makes landing cheap when many agents land small changes.

Four rules keep that honest:

- A change that removes or alters a check needs `--allow-check-change`. So does an undo that would do the same.
- If a change touches a file that no check lists as an input, checks run again rather than reuse evidence.
- A merge of two repositories' lines lands through the checks, never around them.
- Two landings on one line happen one at a time, so each is checked against the true result.

### The record answers "why"

`stint why src/upload.rs:42` returns the intent behind the line, who wrote it, which checks passed, and what other attempts at the same task were dropped and why. With Git that is a blame, a log, a search for the pull request, and a search for the CI run.

### Built for agents to drive

- `--json` on every command.
- Every refusal lists the commands that would resolve it.
- Exit status 0 means done, 1 means refused, 2 means done but something needs attention.
- `stint status` shows which other open workspaces are changing the same files.
- `stint mcp` serves the commands as tools.
- Files that look like credentials, by name or content, are never stored.

### Storage

- Files over 4 MiB are split into content-defined chunks. A one-byte edit to a 400 MB file added about 1 MB.
- Loose objects are gathered into pack files automatically.
- The list of tasks is stored as a tree of small pieces, so an operation stores only the pieces it changed.

## Beside Git

`stint init` in a Git repository starts from the current commit and hides `.stint` from Git. Each landed change is written to the Git branch `stint/<line>` with the intent as the message and the change id and evidence as trailers. A team can adopt Stint one person at a time; everyone else sees ordinary Git commits.

## What testing found

### Method

- **Automated tests.** 5 unit tests (including a randomised merge test) and 25 end-to-end tests that drive the real binary. All pass.
- **Four agents built a project with it.** A Markdown library went from 2 to 39 passing tests. All four landed; nothing was lost.
- **Six agents worked one repository at full speed**, one of them adversarial. About 85 to 90 landings in four minutes.
- **A scripted swarm** (`stint/stress/swarm.py`) runs up to 24 simulated agents doing random starts, edits, landings, forks, rewinds, abandons, reverts and undos, then checks invariants.
- **A Git baseline** (`stint/stress/git_baseline.py`) does the same landing workload with worktrees, rebase and an atomic ref update.

### Correctness under the swarm

After each run the script checks that stored data is intact, every landed change is present exactly once, nothing abandoned, reverted or undone survives, the line passes its check, and the home directory matches the line.

| Run | Landed | Result |
|---|---|---|
| 24 agents, 80 actions each (first build) | 1,480 | All invariants held. Storage and speed were bad; see below |
| 16 agents, 60 actions each (final build, two seeds) | 648 and 671 | All invariants held, no unexpected failures |
| 8 agents, 200 ms check (final build) | 184 | All invariants held |

One intermediate run reported three undone changes still on the line. Two causes were found: undo checked whether another workspace had picked up a landing before taking the lock rather than under it, and the test's own conflict settler ignored the ancestor. Both were fixed and the two later runs were clean. That is evidence, not proof, that the race is gone.

### Speed

Measured on a 4-core cloud machine. Both tools were driven by Python, which adds process start time to both.

| Workload | Stint | Git (scripted) |
|---|---|---|
| 4 agents landing as fast as possible | 23.4 landings/s | 7.2 landings/s |
| 16 agents | 12 to 15 landings/s, none gave up | 6.0 landings/s, 53 of 640 gave up after 30 retries |
| 8 agents, check takes 200 ms | 3.8 landings/s | 2.8 landings/s, 8 of 176 gave up |
| Slow tail for one change, 16 agents | about 0.9 s | about 10 s |

Stint is ahead mainly because landings queue fairly instead of retrying, and because unchanged checks are not re-run. Git stores this history far more compactly: 6 MB against 35 to 78 MB for a similar run.

| Single operations | Stint | Git |
|---|---|---|
| Status, 12,000 files | 0.18 s | 0.03 s |
| Import 12,000 files (163 MB) | 1.9 s | about 4 s |
| New workspace, 12,000 files | 1.3 s | 1.2 s (worktree) |
| Land, 12,000 files | 0.43 s | |
| Status, 60,000 files | 0.7 to 0.8 s | |
| One-byte edit to a 400 MB file, landed | 1.4 s, about 1 MB added | whole file stored again |

### Problems the swarm exposed, now fixed

- **Storage grew with the square of history.** 1,480 landings used 1.6 GB, because each operation re-stored the whole task list. Storing tasks in pieces and packing automatically brought a same-size run to 98 MB.
- **Landing slowed as history grew.** A landing in the 11,000-operation repository took 0.41 s, most of it re-reading task pieces. Caching them brought it to 0.16 s, and the integrity check from 182 s to 29 s.
- **Twelve simultaneous landers starved each other.** Replaced retry with a fair queue per line.

### Holes the adversarial agent found, now closed

Each has a regression test unless noted.

1. A breaking file outside every check's inputs landed on reused evidence. Checks now run again when a change touches an unclaimed file.
2. Undoing another agent's landing rewound the shared line and left duplicates when others re-landed. Undo now needs `--anyone` for someone else's operation, is all-or-nothing, and is refused once another workspace has picked the landing up. The last rule is exercised by the swarm, not by its own test.
3. Undoing the landing that added checks removed them without the gate. Now gated.
4. A pull that merged two lines moved the line without running checks. The merge now lands through the checks or waits in a workspace.
5. Files Stint withholds as secrets were deleted when a workspace was emptied. They are now left in place.
6. Secrets were recognised by filename only. Common token and key shapes are now recognised by content.
7. A workspace directory deleted by hand could not be recovered. `stint restore` recreates it from the last checkpoint.

### What held

Syntax errors and failing tests were refused. Twenty simultaneous landings on one file gave one landing and nineteen clean conflicts with nothing lost. Killing the process at twelve points during a landing left no half-landed state and no stale lock. Odd filenames, symbolic links, a 50 MB file, and a file whose content is conflict markers all survived landing and reverting byte for byte.

## Known limits

- **Checks are not sealed.** They run in the workspace directory. A check that reads a file Stint does not store, or depends on the machine, can pass in one place and fail in another. Declared inputs are a claim Stint cannot verify; the unclaimed-file rule narrows the gap but does not close it.
- **One landing at a time per line.** With 24 agents and no pause between actions, the median landing waited 3.7 s in the queue. Landing several changes as one batch would help and is not built.
- **Killing the process after the landing is recorded but before home is updated** left the home directory behind until a manual `stint sync`. Reported by the adversarial agent; not yet reproduced or fixed.
- **Status is slower than Git** on large trees, and there is no file watcher.
- **A workspace is a copy of the files.** Fine for tens of thousands of files, not for millions.
- **A remote is a folder.** No network protocol, no access control.
- **No purge.** A secret that does get stored stays in history.
- **Unix only**, and file locks are unreliable on some network file systems.
- **No review step.** Checks gate landing; a person or second agent approving a change is not modelled.

## Next

1. Batch landing, so a queue of verified changes lands as one step.
2. Sealed check runs, recording what each check actually read.
3. A network remote and a way to purge history.
4. Workspaces that do not copy files.
