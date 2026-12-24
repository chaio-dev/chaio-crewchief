# Git pain points and design criticisms (excluding repo-scale / large-file performance)

Conventions used throughout:

- **Layer tag** on each pain point says where it comes from, because this list is meant to become a requirements list:
  - `[MODEL]` = Git's core data model (content-addressed snapshots, commit DAG, refs, no change identity). A new porcelain cannot fix it.
  - `[PORCELAIN]` = CLI / naming / defaults / docs. Fixable on top of the same object store (jj, Gitless, GitButler prove this).
  - `[BOTH]` = a model decision that the CLI then exposes badly.
  - `[ECOSYSTEM]` = left out of Git by design, filled in by forges (GitHub/GitLab/Gerrit).
- **(unfetched)** after a link means I did not open that page in this session; the claim is from my prior knowledge and the URL is the canonical location. Treat those as needing a spot-check before quoting. Everything without that mark was read this session.
- Today is December 2026. "Status" notes say what has been partly fixed.

## 1. What are the famous critiques?

### Takeaway
The same short list of complaints recurs from 2012 to 2026 across independent critics: too many exposed concepts, an inconsistent CLI, an unsafe/hard-to-undo history model, and missing project-level features. The academic work (MIT, 2013 and 2016) and the alternative VCS projects (Fossil, Pijul, Jujutsu) agree that the deepest problems are conceptual, not cosmetic, but they disagree on how much of the data model must change.

### Cited Findings

**Steve Bennett, "10 things I hate about Git" (24 Feb 2012; updates 3 Aug and 3 Sep 2012)** — the canonical UX rant. All from [stevebennett.me](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/):
- (1) Complex information model `[BOTH]`: "The information model is complicated – and you need to know all of it." Git needs a working tree, index, local repo, remote repo, remotes, commits, treeishes, branches and stash, where Subversion needs about three concepts.
- (2) CLI syntax `[PORCELAIN]`: "The command line syntax is completely arbitrary and inconsistent." Examples: `git pull` = fetch + merge, but create-and-switch is `git checkout -b`; passing filenames changes what `git commit` does.
- (3) Documentation `[PORCELAIN]`: man pages "describe the commands from the perspective of a computer scientist, not a user" (`git-push`: "Update remote refs along with associated objects").
- (4) Model sprawl `[BOTH]`: "It keeps growing, like a cancer" — refs, tags, reflog, fast-forward, detached HEAD, remote branches, tracking, namespaces.
- (5) Leaky abstraction `[BOTH]`: "Git doesn't so much have a leaky abstraction as **no** abstraction."
- (6) Optimised for maintainers, not contributors `[BOTH]`: "a 4 handle, dual boiler espresso machine – when all they need is instant."
- (7) Unsafe version control `[MODEL]`: "Git breaks this promise" [that a VCS never loses committed work]; `git push -f origin master`, `git push origin +master`, and rebase-then-push all destroy shared history.
- (8) VCS maintenance pushed onto every contributor `[BOTH]`.
- (9) "Git history is a bunch of lies" `[MODEL]`: "rebase encourages you to lie in order to provide other developers with a 'clean', 'uncluttered' history."
- (10) Simple tasks need many commands `[PORCELAIN/ECOSYSTEM]`: SVN contribution is edit + commit; a GitHub contribution is roughly seven or more steps.
- In his August 2012 update Bennett conceded that comparing SVN-with-commit-access to Git-without was "isn't fair".

**Santiago Perez De Rosso & Daniel Jackson (MIT CSAIL)** — the main academic critique.
- "What's wrong with Git? A conceptual design analysis" (Onward! 2013) is an early-stage report: conceptual analysis of Git plus an outline of Gitless — [MIT DSpace 1721.1/105233](https://dspace.mit.edu/handle/1721.1/105233).
- "Purposes, Concepts, Misfits, and a Redesign of Git" (OOPSLA 2016) is the full version with an evaluation — [MIT DSpace 1721.1/106271](https://dspace.mit.edu/handle/1721.1/106271).
- The 2016 paper's misfits, as summarised by Adrian Colyer — [the morning paper, 25 Oct 2016](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/):
  1. Saving changes mid-task without creating an incomplete commit `[BOTH]`
  2. Switching branches with uncommitted changes `[BOTH]`
  3. Detached head when going back to an old commit `[BOTH]`
  4. Renaming a file that also has significant other changes `[MODEL]`
  5. Add a new file, keep editing, commit — the commit holds the version as first added, not the latest `[BOTH]` (index)
  6. Untracking a previously tracked file `[BOTH]`
  7. Empty directories need a token file `[MODEL]`
- Evaluation: an analysis of 2,400 Git-related Stack Overflow questions (as of 18 July 2016) and a user study with 11 participants for one hour each; the sample is too small for quantitative conclusions — [the morning paper](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/).
- Gitless redesign: removed the staging area and the stash, cut the number of file classifications (dropping "assume unchanged"), and redefined branch so each branch keeps its own working state — [the morning paper](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/). Gitless ran on top of Git's object store, so these fixes are porcelain-level. The project is no longer active — per search summary of [MIT CSAIL's Gitless page](https://www.csail.mit.edu/research/gitless-simple-version-control-system-built-top-git).

**Julia Evans (2023)** — crowd-sourced, non-hostile, very concrete.
- "Confusing git terminology" (1 Nov 2023) — [jvns.ca](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/). All `[PORCELAIN]` unless noted:
  - `HEAD` vs "heads" ("a `head` is a branch, `HEAD` is the current branch").
  - "ours"/"theirs" flip meaning between merge and rebase.
  - "Your branch is up to date with 'origin/main'" only reflects the last fetch, not the remote's real state `[BOTH]` (remote-tracking refs are a local cache).
  - `HEAD^` vs `HEAD~` vs `HEAD^2`; `..` vs `...` mean different things in `log` and `diff`.
  - "index", "staged" and "cached" name the same thing; `--cached` and `--index` behave inconsistently.
  - "reset", "revert", "restore" overlap; `checkout` both switches branches and discards file changes.
  - "track" is used three ways (untracked files, remote-tracking branch, track a remote branch).
  - refspecs, "tree-ish", "reference"/"symbolic reference", "fast-forward", reflog, `rebase --onto` (three branch names).
  - Also listed as confusing: submodules, cone mode, the stash, push and pull not being opposites, `origin main` vs `origin/main`.
- "git rebase: what can go wrong?" (6 Nov 2023) — [jvns.ca](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/). See section 3.

**xkcd 1597 "Git" (30 Oct 2015)** — the cultural shorthand. Cueball: "This is git. It tracks collaborative work on projects through a beautiful distributed graph theory tree model." Asked how to use it: "No idea. Just memorize these shell commands and type them to sync up. If you get errors, save your work elsewhere, delete the project, and download a fresh copy." — [explainxkcd](https://www.explainxkcd.com/wiki/index.php/1597:_Git)

**Katie Sylor-Miller, "Oh Shit, Git!?!" (2016–2025)** — a recovery cookbook whose existence is the critique. Opens: "Git is hard: screwing up is easy, and figuring out how to fix your mistakes is fucking impossible." Entries: committed to the wrong branch; committed to master instead of a new branch; need to amend; `git diff` shows nothing because changes are staged; undo a commit from five commits ago; undo changes to one file; and the first entry is reflog as the "magic time machine". Last entry, "Fuck this noise, I give up", is delete and re-clone — the same answer as xkcd — [ohshitgit.com](https://ohshitgit.com/)

**D. Richard Hipp, "Fossil Versus Git"** (living document; the copy read references Ubuntu 26.04) — [fossil-scm.org](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki):
- `[ECOSYSTEM]` "Git provides file versioning services only"; wiki, tickets, forum are third-party.
- `[MODEL]` Storage is a "bespoke key/value" pack format rather than a queryable relational store, so questions need "much more procedural code".
- `[MODEL]` "it is difficult to find the descendants of check-ins in Git" (parent pointers only).
- `[MODEL]` Unreferenced leaves become detached, "difficult to locate and subject to garbage collection"; detached HEAD "has caused grief for untold millions of Git users."
- `[MODEL]` Branch names are local labels, not synced history (Fossil: "Unlike in Git, branch names in Fossil are not purely local labels").
- `[BOTH]` Rebase changes the repo "even though you haven't tested the change yet"; undoing needs "something drastic like git reset --hard".
- `[MODEL/culture]` "Git strives to record what the development of a project should have looked like had there been no mistakes" — "history according to the victors".
- `[BOTH]` One working tree per repo is the default; worktrees have "several known problems".
- `[PORCELAIN]` merge, cherry-pick and revert are three commands with about 1,400 lines of mutually redundant man pages; Fossil has one command with flags.
- `[MODEL]` SHA-256: no interoperability between SHA-1 and SHA-256 repos; "we are now in the tenth year of this situation"; GitHub support lacking.
- Footprint: Git on Ubuntu 26.04 is 25 MiB across 940 files; Git for Windows 44.7 MiB vs 2.24 MiB for Fossil. "Git is a foreign citizen on Windows."

**Pijul, "Why Pijul?"** — the theoretical critique of snapshot merging — [pijul.org manual](https://pijul.org/manual/why_pijul.html). All `[MODEL]`:
- "Git deals only with snapshots (or versions)"; such systems "only track versions rather than the changes that happen between the versions", so commits are stitched together from contents rather than from the edits made.
- Three-way merge "doesn't guarantee the associative change property" even without conflicts, and can "sometimes shuffle lines around" (Alice adds lines at the top, Bob inserts in the middle; Git/SVN/Mercurial can swap them).
- Conflicts block: Git "refuses to commit any changes to the repository until conflicts get manually resolved"; "there is no natural way to solve a conflict once and for all." `rerere` only "tries to simulate that in some cases."
- Pijul's own counter-example about patch systems: Darcs can "take several hours to merge even a two-lines change" — so patch theory has its own failure mode.

**Jujutsu (jj) "Git comparison"** — the practical critique from Google engineers — [docs.jj-vcs.dev](http://docs.jj-vcs.dev/latest/git-comparison/):
- Git's index "makes the CLI unnecessarily complicated"; jj has none because "The working copy is automatically committed."
- "No commands fail because of merge conflicts. The conflicts are instead recorded in commits and you can resolve them later."
- Rewriting a commit means "all its descendants commits will automatically be rebased on top."
- "The operation log is similar to reflogs, but is much more powerful" — it "keeps track of atomic updates to all refs at once" and powers undo.
- No "current branch"; detached HEAD "is the normal state", safe because jj "keeps track of all visible heads... so the commits won't get lost or garbage-collected."
- Git has "historically handled" changes inside merge commits ("evil merges") poorly.
- jj is Git-storage-compatible, which is evidence that index, blocking conflicts, undo and detached-HEAD hazards are fixable above the object store.

**Benjamin Pollack (ex-Fog Creek/Kiln, Mercurial side), "Unorthodocs: Abandon your DVCS and Return to Sanity" (27 Feb 2015)** — [bitquabit.com](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/):
- `[MODEL]` "the only thing that a DVCS gets you, by definition, is that everyone gets a copy of the full offline history" — which he wanted "a grand total of maybe about six times" in about twelve years.
- `[MODEL]` DVCS limits forced "chunk up your project into a gazillion repos" (submodules, Google `repo`), sold as best practice: "let's stop claiming that they're free."
- `[ECOSYSTEM]` Git won because "GitHub let coders cleanly publish code portfolios"; developers believe "they can't get work done if GitHub goes down."
- `[PORCELAIN]` "if you say something's hard, and everyone starts screaming at you... then it's **really** hard."
- `[ECOSYSTEM]` PR workflow overhead: "250,000+ open PRs that haven't been touched in at least two months."

**Linus Torvalds' own admissions** — GitHub Q&A with Taylor Blau, published 7 Apr 2025 — [GitHub Blog](https://blog.github.com/open-source/git/git-turns-20-a-qa-with-linus-torvalds/):
- "SHA-1 I regret in the sense that I think it caused a lot of pointless churn." "SHA-1 hashes were never about the security. It was about finding corruption."
- "I think I made a mistake in how the index file entries are sorted."
- Early reception: "people were complaining that it was kind of hard to use, not intuitive enough."
- On naming: "the main reason was I just didn't like CVS very much, so I did things differently on purpose sometimes."
- He says he would like more unified bug tracking.
- He calls himself a casual user of a handful of commands (merge, blame, log, commit, pull) — per search summary of [The New Stack](https://thenewstack.io/linus-torvalds-reflects-on-20-years-of-git/).
- Original self-description of Git: a "stupid (but extremely fast) directory content manager" — per search summary of [Linux Foundation 10-year interview](https://www.linuxfoundation.org/blog/blog/10-years-of-git-an-interview-with-git-creator-linus-torvalds); "information manager from hell" — per search summary of [DevClass](https://devclass.com/?p=7456).

### Inferences
- xkcd (2015) and Oh Shit Git (2016) converge on the same last resort: copy your work out, delete, re-clone. That is the user-visible symptom of having no simple, global undo.
- Critics split into two camps, and the split maps onto the layer tags. Gitless and jj say "keep the object store, replace the porcelain". Pijul and Fossil say "the store itself is wrong" (snapshots without change identity; key/value without queryability or built-in project artefacts).
- Bennett's point 6 (built for the maintainer who merges from many sources) becomes newly relevant with agents: in agentic work almost every actor is a high-volume contributor and integration is continuous, so the maintainer-centric trade-off may now be the wrong one in the opposite direction too — integration, not authoring, is the bottleneck.

### Gaps
- I could not open the two MIT PDFs (404/405), so the misfit list and study numbers come from Colyer's summary, not the paper. The 2013 paper's own six-item list ("unversioned files", "file rename", etc.) was not verified.
- The requested Greg Kroah-Hartman / kernel-maintainer critique of workflow pain was not found; I ran no search that surfaced one. Kernel workflow complaints I know of are about email patches and tooling (b4, patchwork) rather than Git's model; unverified.
- Linus on rename tracking (his 2005 argument that renames should be detected from content, not recorded) is well known but was not in the 2025 interview and I did not fetch the mailing-list post.
- No named Mercurial-core-developer critique (e.g. Gregory Szorc's posts on Git's staging area and branch-heavy workflows) was fetched.

## 2. UX / conceptual problems

### Takeaway
The index, detached HEAD, overloaded verbs and the reflog-only safety net are each documented by at least three independent sources. Most are porcelain problems already solved by jj and Gitless on Git's own storage; what is model-level is that unreferenced commits are garbage and that there is no single atomic history of repository state to undo against.

### Cited Findings

| # | Pain point | Layer | Concrete failure mode | Sources |
|---|---|---|---|---|
| U1 | Staging area / index | BOTH | Add a file, keep editing, commit: the old version is committed. `git diff` shows nothing because changes are staged. Three names (index/staged/cached), inconsistent flags. | [Colyer on Perez De Rosso & Jackson](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/); [ohshitgit](https://ohshitgit.com/); [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/); [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/) |
| U2 | Detached HEAD | BOTH | Check out an old commit, commit on it, switch away: commits are unreachable and eventually garbage-collected. `pull`/`push` stop behaving. | [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki); [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/); [Colyer](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/) |
| U3 | Overloaded commands (`checkout`, `reset`) | PORCELAIN | `checkout` switches branches and also discards file changes; reset/revert/restore overlap. | [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/); [Bennett](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/) |
| U4 | Inconsistent flags and syntax | PORCELAIN | `HEAD^`/`HEAD~`, `..`/`...` differing between `log` and `diff`, `origin main` vs `origin/main`, refspecs. | [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/); [Bennett](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/) |
| U5 | Uncommitted work is not versioned; stash as a side channel | BOTH | Cannot switch branches with dirty changes; cannot save mid-task without a junk commit; stash is a separate stack with its own conflicts. | [Colyer](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/); [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/) |
| U6 | Reflog is the only safety net | BOTH | Recovery means reading `git reflog` and `reset --hard HEAD@{n}`. Reflog is per-ref and local, not one atomic log of repo state. | [ohshitgit](https://ohshitgit.com/); [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/) |
| U7 | Easy to lose work | MODEL | "permanently lost a week of work" after a bad rebase; force-push destroys shared history. | [Evans rebase post](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/); [Bennett](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/) |
| U8 | Stale view of the remote | BOTH | "Your branch is up to date" is true only as of the last fetch. | [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/) |
| U9 | One working tree per repo by default | BOTH | Parallel work needs worktrees, which have "several known problems". | [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki) |
| U10 | Jargon and docs written from the implementation's viewpoint | PORCELAIN | tree-ish, porcelain, pickaxe, cone mode, refspec. | [Evans](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/); [Bennett](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/) |

Status of fixes:
- `git switch` and `git restore` were added to split `checkout` (Git 2.23, August 2019) — [git-switch docs](https://git-scm.com/docs/git-switch) (unfetched). Evans' 2023 post still lists `checkout` and reset/revert/restore as confusing — [jvns.ca](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/) — so the split did not end the complaint.
- jj removes the index, makes the working copy a commit, makes detached HEAD the normal safe state, and replaces reflog with an operation log that powers undo — [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/).

### Inferences
- U1, U3, U4, U10 are pure surface and matter little to an agent that can memorise flags. U2, U5, U6, U7 matter more for agents, not less: an agent acts fast, in parallel, and often without a human watching, so "unreferenced work is garbage" and "undo is archaeology" are the dangerous ones.
- U9 (one working tree) is an agent-era problem the 2012–2016 critics barely mention: many concurrent agents need many cheap isolated workspaces from one repository.
- Requirement implied: every state of every workspace is recorded automatically, nothing reachable only by reflog, and undo is a single operation against one atomic log.

### Gaps
- No quantitative measure of how often work is actually lost in Git; the evidence is anecdote ("several people", per Evans).
- Did not verify the Git 2.23 date for `switch`/`restore` this session.

## 3. Merge and history problems

### Takeaway
The model-level core is that Git stores snapshots and derives changes on demand, so a change has no identity: it cannot be followed across rebase, cherry-pick or rename, conflicts cannot be stored or resolved once, and merges are computed by a line-based algorithm that knows nothing about code. Gerrit's Change-Id, `rerere`, and rename heuristics are all bolt-ons for this one gap.

### Cited Findings

- **M1. Conflicts are a blocking working-directory state** `[MODEL]`. Git "writes conflicts into the working directory and refuses to commit any changes to the repository until conflicts get manually resolved" — [Pijul](https://pijul.org/manual/why_pijul.html). jj's counter-design: "No commands fail because of merge conflicts. The conflicts are instead recorded in commits and you can resolve them later" — [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/).
- **M2. Repeated conflict resolution** `[MODEL]`. "hellish loop where you have to fix the same merge conflict 10 times" during rebase — [Evans](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/). "there is no natural way to solve a conflict once and for all"; `rerere` only simulates it "in some cases" — [Pijul](https://pijul.org/manual/why_pijul.html). jj says storing conflicts in commits covers most `rerere` use cases — [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/).
- **M3. Three-way merge is not associative and can silently reorder lines** `[MODEL]` — a correct-looking merge with no conflict reported can differ depending on merge order — [Pijul](https://pijul.org/manual/why_pijul.html).
- **M4. Rebase hazards** `[BOTH]`, all from [Evans, 6 Nov 2023](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/):
  - undoing a rebase is hard (reflog);
  - force-pushing to a shared branch loses others' commits;
  - force-push makes review harder: "it's hard for them to tell what you changed since the last time you saw it";
  - metadata such as `Co-Authored-By` is lost;
  - rebasing "can result in some intermediate commits that are broken and don't pass the tests";
  - typing `git commit --amend` instead of `git rebase --continue`;
  - splitting a commit a few commits back is hard;
  - long-lived branches need repeated painful rebases;
  - rebase interacts badly with merge commits.
- **M5. Rebase-vs-merge is a values dispute the tool does not settle** `[MODEL]`. Bennett: rebase "encourages you to lie" — [stevebennett.me](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/). Fossil: Git records "what the development of a project should have looked like had there been no mistakes" — [fossil-scm.org](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki). One team in Evans' survey needs merge commits so any branch merge can be reverted easily — [jvns.ca](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/).
- **M6. Force-push destroys shared history** `[MODEL]` — three one-line ways to do it — [Bennett](https://stevebennett.me/2012/02/24/10-things-i-hate-about-git/). Mitigation `--force-with-lease` exists — [git-push docs](https://git-scm.com/docs/git-push) (unfetched).
- **M7. No stable change identity across rewrites** `[MODEL]`. A commit ID changes on every amend or rebase. Gerrit adds a `Change-Id:` trailer via a commit-msg hook because the Change-Id "is independent of the commit id", so Gerrit "can automatically associate a new version of a change back to its original review, even across cherry-picks and rebases"; pushes without one are rejected by default — [Gerrit Change-Id docs](https://gerrit-review.googlesource.com/Documentation/user-changeid.html).
- **M8. Cherry-pick loses identity** `[MODEL]`. Follows from M7: a cherry-picked commit is a new unrelated object, so Git cannot tell the same change is on two branches. Gerrit's Change-Id exists partly for this — [Gerrit docs](https://gerrit-review.googlesource.com/Documentation/user-changeid.html). Pijul's design keeps a change's identity when it is applied elsewhere or unrecorded — [Pijul](https://pijul.org/manual/why_pijul.html).
- **M9. No first-class rename/move tracking** `[MODEL]`. Renaming a file that also has significant content changes breaks history-following, because renames are inferred by similarity, not recorded — [Colyer on Perez De Rosso & Jackson](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/).
- **M10. Line-based textual merge does not understand code** `[MODEL for merge / PORCELAIN for diff display]`. In agent-authored PRs, "nearly 42% of conflicts were structural (modify/delete or add/add)" and 84.4% of conflicted files were source code rather than manifests — [Xu, Subramanian, Karthik, arXiv 2607.04697, July 2026](https://arxiv.org/abs/2607.04697). Humans resolve 81% of conflicting chunks using only text already inside the chunk, which suggests most textual conflicts are mechanically resolvable — [Ghiotto et al. via It Will Never Work in Theory](https://neverworkintheory.org/2021/08/12/on-the-nature-of-merge-conflicts.html).
- **M11. Hard to find descendants; branch membership is not recorded** `[MODEL]`. Commits point only to parents; a commit does not record which branch it was made on — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki).
- **M12. "Evil merges"** `[MODEL/PORCELAIN]`. Changes made inside a merge commit are handled poorly by Git tooling; jj defines a merge commit's changes relative to the auto-merged parents — [jj docs](http://docs.jj-vcs.dev/latest/git-comparison/).
- **M13. Merge/rebase/cherry-pick commit immediately, before testing** `[PORCELAIN]` — unless `--no-commit` is passed — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki).

### Inferences
- M2, M7, M8, M9 are one requirement stated four ways: **changes need a durable identity separate from the content hash of the snapshot they produce.** Gerrit (Change-Id trailer) and jj (change IDs) both retrofit it; Pijul builds on it.
- M1 + M2 imply a second requirement: **conflicts as stored data, not a blocking mode**, so that a resolution is itself a recorded, reusable change. For agents this is large: a blocked working directory stalls an unattended agent, whereas a recorded conflict can be handed to another agent or a human later.
- M10 plus the 2026 agent data suggest that structure-aware (AST or symbol-level) merge is worth more in an agentic system than it was for humans, since modify/delete and add/add conflicts are exactly what a line-based merge cannot reason about.
- M5 implies the tool should keep both the true record (what happened) and a curated view (what reviewers read), rather than forcing a choice between lying and clutter.

### Gaps
- Pijul's page does not itself argue the cherry-pick-identity point; M8's framing is mine, supported by Gerrit's docs.
- I did not find or fetch the 2025 discussions about a standard `change-id` commit header shared by jj, Gerrit and GitButler; the search returned nothing on it. I believe such a proposal reached the Git mailing list in 2025, but this is unverified.
- No source was fetched on semantic/AST merge tools (e.g. Mergiraf, Difftastic, SemanticMerge) or their measured benefit.
- No data on how widely `rerere` is enabled.

## 4. Structural problems

### Takeaway
Git deliberately versions only file content, so everything else a project needs (review, issues, CI results, access control, identity of people and changes) lives in a forge, which is where the lock-in comes from. Its immutable, hash-chained history also makes any committed secret effectively permanent, and the hash itself has been in transition for roughly a decade.

### Cited Findings

- **S1. Submodules** `[BOTH]`. A submodule checkout lands in detached HEAD and commits made there can be left dangling; critique titled "Why your company shouldn't use Git submodules" (2012) — per search summary of [codingkilledthecat](https://codingkilledthecat.wordpress.com/2012/04/28/why-your-company-shouldnt-use-git-submodules/). Git developers confirm "'submodule update' always detaches the submodule HEAD" — per search summary of [git list, 2017](https://public-inbox.org/git/20170724180312.GE13924@aiede.mtv.corp.google.com/). Evans lists submodules as not working the way users expect — [jvns.ca](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/). Pollack frames submodules and Google `repo` as workarounds for DVCS scaling limits — [bitquabit](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/).
- **S2. No built-in review / issues / CI metadata → forge lock-in** `[ECOSYSTEM, rooted in MODEL]`. "Git provides file versioning services only" — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki). Developers assume "they can't get work done if GitHub goes down" — [Pollack](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/). Torvalds himself wants more unified bug tracking — [GitHub Blog, 2025](https://blog.github.com/open-source/git/git-turns-20-a-qa-with-linus-torvalds/). Review identity has to be smuggled in as a commit-message trailer — [Gerrit](https://gerrit-review.googlesource.com/Documentation/user-changeid.html).
- **S3. Secrets committed are effectively permanent** `[MODEL]`. GitGuardian's 2026 report found about 28.65 million new hardcoded secrets in public GitHub commits in 2025, up 34% year over year; 64% of secrets confirmed valid in 2022 were still exploitable in January 2026; AI-service secrets were up 81% (1,275,105); 24,008 unique secrets were found in MCP config files; internal repos were six times more likely than public ones to contain secrets — per search summary of [GitGuardian State of Secrets Sprawl 2026](https://blog.gitguardian.com/the-state-of-secrets-sprawl-2026/). AI coding assistants were reported as roughly twice as likely to leak secrets — per headline of [SC World](https://www.scworld.com/news/ai-coding-assistants-twice-as-likely-to-leak-secrets-as-overall-leaks-rise-34) (not opened).
- **S4. SHA-1 and the slow SHA-256 transition** `[MODEL]`. Torvalds: "SHA-1 I regret in the sense that I think it caused a lot of pointless churn" — [GitHub Blog](https://blog.github.com/open-source/git/git-turns-20-a-qa-with-linus-torvalds/). Git published its transition plan in August 2018; "there is no interoperability between SHA-256 repositories and SHA-1 repositories"; GitHub support lacking; "tenth year of this situation" — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki). Status December 2026: Git's own BreakingChanges document says the default hash for new repositories "will be changed from 'sha1' to 'sha256'" in Git 3.0, that reftable will become the default ref backend, and that there is no planned release date yet — [git-scm.com BreakingChanges](https://git-scm.com/docs/BreakingChanges.html) (via search summary). Third-party articles conflict on timing and on whether the default has already flipped; one cites "Git 2.98", which does not match the 2.5x numbering in the official docs and looks unreliable — [commandlinux](https://commandlinux.com/news/git-2-98-lays-groundwork-for-git-3-0-with-sha-256-as-default-hash/).
- **S5. Empty directories cannot be tracked** `[MODEL]` (trees list entries; an empty tree is not stored in a parent) — requires a token file — [Colyer on Perez De Rosso & Jackson](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/).
- **S6. Tracked vs untracked vs ignored vs assume-unchanged file states** `[BOTH]` — untracking a tracked file is a misfit; Gitless dropped "assume unchanged" — [Colyer](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/).
- **S7. Windows and portability** `[BOTH]`. "Git is a foreign citizen on Windows, speaking to it only through a translator"; about a third of Git is POSIX shell — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki).
- **S8. Binary files** `[MODEL]`. "because blobs are usually compressed already, they usually don't compress or diff well at all"; every version is kept locally — [Pollack](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/). (Scale aspects are out of my scope.)
- **S9. Full history is mandatory by default** `[MODEL]` — the defining DVCS property is one Pollack says he needed about six times in twelve years — [Pollack](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/).
- **S10. Storage is not queryable** `[MODEL]` — answering history questions needs procedural graph walks rather than queries — [Fossil](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki).

Status of fixes: partial clone and sparse checkout address S9 for large repos — [git-sparse-checkout docs](https://git-scm.com/docs/git-sparse-checkout) (unfetched); Evans' respondents still found "cone mode" opaque — [jvns.ca](https://jvns.ca/blog/2023/11/01/confusing-git-terminology/).

### Inferences
- S3 is a direct consequence of the feature that makes Git trustworthy: history is a hash chain, so removing one blob means rewriting every descendant and coordinating every clone. A successor needs **redaction that does not invalidate history** (e.g. hashes over commitments, or content separable from the integrity chain). The 2026 numbers suggest agents make this worse, not better.
- S2 + M7: because Git has no place for structured metadata, review state, CI verdicts and provenance live in a proprietary database keyed by mutable commit hashes. For agents, provenance (which agent, which prompt, which model, which verification result) is first-class data that has nowhere to go in a Git commit except free text.
- S4 shows the cost of baking one hash algorithm into every object ID with no agility: a decade and still no interop. A successor should make the hash algorithm a versioned, swappable parameter from day one.

### Gaps (items in the brief for which I found no source this session)
- **No path-level / fine-grained read access control** `[MODEL]`: a clone gets everything reachable; hashes over whole trees make partial visibility hard. Widely stated, but no source fetched.
- **Commit messages as unstructured text** `[MODEL]`: only indirect evidence (Gerrit trailers, lost `Co-Authored-By`). Conventional Commits and trailers are the known workarounds; not fetched.
- **File permissions** (Git records only the executable bit) and **line endings** (`core.autocrlf`, `.gitattributes`) `[MODEL/PORCELAIN]`: not researched; the only related evidence is Fossil's Windows remark.
- **Subtrees**: only named as an alternative to submodules; no critique fetched.
- **SHAttered (Feb 2017 practical SHA-1 collision)** was not fetched; [shattered.io](https://shattered.io/) (unfetched).
- The actual Git 3.0 release status as of December 2026 is unresolved: official docs (as summarised) say no date; secondary sources say "late 2026". The report writer should not state that Git 3.0 has shipped.

## 5. Surveys and data quantifying these problems

### Takeaway
Hard numbers exist for merge conflicts (roughly 10–20% of merges in human open-source projects, and 20–42% between concurrent agent PRs) and for leaked secrets (about 29 million in 2025). For UX pain the evidence is mostly qualitative: a 2,400-question Stack Overflow analysis, an 11-person study, and crowd-sourced posts.

### Cited Findings

Merge conflicts:
- "as much as 10 to 20 percent of all merge attempts result in a merge conflict", with some projects reported near 50% — Ghiotto, Murta, Barros, van der Hoek, "On the Nature of Merge Conflicts: A Study of 2,731 Open Source Java Projects Hosted by GitHub", IEEE TSE (DOI 10.1109/TSE.2018.2871083), as reviewed by [It Will Never Work in Theory, 12 Aug 2021](https://neverworkintheory.org/2021/08/12/on-the-nature-of-merge-conflicts.html).
- From the same study's manual sample of 616 conflicting chunks: 35% resolved by keeping the incoming version, 21% by keeping the local version, 19% needed new code, and 81% were resolved using only content already in the chunk; about 94% of conflicting chunks were 50 lines or fewer — [It Will Never Work in Theory](https://neverworkintheory.org/2021/08/12/on-the-nature-of-merge-conflicts.html).
- A related five-project analysis found 8%–21% of merge trials failing — per search summary citing [Ghiotto et al.](https://api.openalex.org/works/doi:10.1109%2FTSE.2018.2871083).
- Brindescu et al. studied 143 open-source projects and measured conflict impact through associated bug-fix commits — per search summary of [Brindescu et al., Empirical Software Engineering](https://www.ics.uci.edu/~iftekha/pdf/J4.pdf) (figures not retrieved).
- Leßenich et al. (ASE 2017): none of seven indicators developers proposed predicted conflict frequency — per search summary of [Leßenich et al.](https://www.se.cs.uni-saarland.de/publications/docs/LSA+17ase.pdf).
- **Agent-era data (July 2026):** in 33,596 agent-authored PRs across 2,807 repositories, 40.2% of repositories had temporally overlapping agent PR pairs, covering 79.4% of agent PRs. Replaying three-way merges on 747 co-active pairs gave a textual conflict rate of 41.7% for cross-agent pairs versus 19.8% for same-agent pairs; 84.4% of conflicted files were source code; nearly 42% of conflicts were structural (modify/delete or add/add) — [Xu, Subramanian, Karthik, arXiv 2607.04697](https://arxiv.org/abs/2607.04697). This is a preprint; no human-PR baseline is given in the abstract.

UX / conceptual:
- Perez De Rosso & Jackson analysed 2,400 Git-related Stack Overflow questions (as of 18 July 2016) and ran an 11-participant, one-hour user study of Gitless vs Git — [Colyer](https://blog.acolyer.org/2016/10/25/purposes-concepts-misfits-and-a-redesign-of-git/).
- Evans' rebase post is survey-like but uncounted: "several people... messed up a rebase and permanently lost a week of work" — [jvns.ca](https://jvns.ca/blog/2023/11/06/rebasing-what-can-go-wrong-/).
- The Stack Overflow question "How do I undo the most recent local commits in Git?" (question 927358) is about an accidental commit not yet pushed; its accepted answer is `git reset` — per search summary of [Sentry's mirror answer](https://sentry.io/answers/undo-the-most-recent-local-git-commits) and a [Kiwix SO mirror](https://dev.library.kiwix.org/content/stackoverflow_en_nopic_2021-08/questions/927358/how-do-i-undo-the-most-recent-local-commits-in-git).

Secrets:
- About 28.65 million new secrets in public GitHub commits in 2025 (+34%); 64% of 2022's valid secrets still valid in January 2026 — per search summary of [GitGuardian 2026](https://blog.gitguardian.com/the-state-of-secrets-sprawl-2026/).

Workflow overhead:
- "250,000+ open PRs that haven't been touched in at least two months" on GitHub as of early 2015 — [Pollack](https://www.bitquabit.com/post/unorthodocs-abandon-your-dvcs-and-return-to-sanity/).

### Inferences
- The human baseline (10–20% of merges conflict) and the agent figure (about 20% same-agent, about 42% cross-agent, on pairs that overlap in time) are not directly comparable, but the direction is clear: concurrency goes up sharply with agents, and conflict handling becomes the hot path rather than the exception.
- Since 81% of human resolutions reuse existing chunk text and 94% of chunks are small, a large share of conflicts look automatable — an argument for conflicts-as-data with automated or agent resolution rather than a blocking state.
- The most-voted Stack Overflow Git questions are, by reputation, dominated by "undo / delete / rename / discard" operations; this supports undo as a first-class requirement, but see Gaps on exact figures.

### Gaps
- **Stack Overflow vote and view counts could not be retrieved** (stackoverflow.com is blocked for fetching here, and search gave only an ambiguous mirror score). From memory, and unverified: the top Git-tagged questions are "undo the most recent local commits" (roughly 26k+ votes, among the highest-voted questions on the whole site), "delete a Git branch locally and remotely" (roughly 20k), "difference between git pull and git fetch" (roughly 13k), "rename a local Git branch", "undo `git add` before commit", "discard unstaged changes", and "force `git pull` to overwrite local files". The report writer should either verify these on Stack Exchange Data Explorer or describe them qualitatively.
- I did not retrieve the per-misfit breakdown of the 2,400 Stack Overflow questions or any quantitative outcome from the Gitless user study.
- No developer-survey figure (Stack Overflow Developer Survey, JetBrains, Git's own user survey) on Git satisfaction or difficulty was retrieved. I recall Git usage above 90% in the Stack Overflow surveys, but did not verify it.
- No study quantifying time or money cost of merge conflicts was retrieved; Brindescu's bug-association figures were not opened.
- I found no data on frequency of data loss from force-push or rebase.
