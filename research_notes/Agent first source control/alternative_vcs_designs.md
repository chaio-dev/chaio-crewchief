# Alternative Version Control Designs: Data Models, Theory, Costs, and Adoption (status as of December 2026)

Reader notes:
- Every bullet under "Cited Findings" was checked against the linked page in this research session (Dec 24, 2026), unless marked **[secondary]** (third-party blog/aggregator, not confirmed against a primary source) or **[vendor-reported]** (the project's own numbers).
- Items I know only from background knowledge and did not verify this session are listed under "Gaps", labelled "unverified background". Do not present them as sourced facts.

---

## 1. Jujutsu (jj): working-copy-as-commit, change IDs, first-class conflicts, operation log, concurrency, adoption

### Takeaway
jj keeps Git's content-addressed commit storage but changes the layer above it: the working copy is itself a commit, a stable *change ID* identifies a commit "as it evolves over time", conflicts are stored inside commits as an algebra of trees, descendants are rebased automatically, and every repo mutation is an entry in a mergeable operation log (which gives undo and lock-free concurrency). As of December 2026 it is still pre-1.0 (0.4x releases, roughly monthly), and its creator left Google in September 2026 to become CTO of a jj-based startup (ERSC).

### Cited Findings
**Data model**
- "The working copy is automatically committed." The working copy is treated like any other commit. — [jj docs: Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- "There's no index (staging area)." Its role is taken by ordinary commits plus commands that move changes between commits (`jj split`, `jj squash -i`). — [jj docs: Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- "Conflicts can be committed." Commands do not fail on merge conflicts; the docs say this covers most `git rerere` use cases. — [jj docs: Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- "Descendant commits are automatically rebased." Bookmarks and the working copy are updated too. — [jj docs: Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- "The operation log replaces reflogs." It records atomic updates to all refs at once (the docs compare this to Subversion's improvement over RCS per-file history) and powers undo. — [jj docs: Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- Glossary definitions: "A change is a commit as it evolves over time." "A change ID is a unique identifier for a change." "A divergent change is a change that has more than one visible commit." "A commit that is abandoned or rewritten stops being visible and is labeled as 'hidden'." Operation = "A snapshot of the visible commits and bookmarks at a given point in time"; "The operation log is the DAG formed by operation objects"; "A view is a snapshot of bookmarks and their targets, anonymous heads, and working-copy commits." "A backend is an implementation of the storage layer." — [jj docs: Glossary](https://docs.jj-vcs.dev/latest/glossary/)

**First-class conflicts (how they are stored)**
- A conflicted commit stores an ordered list of trees rather than one: "There will always be an odd number of trees linked from the commit." First tree is a base; each following pair is a diff applied to it. A 3-way merge of A and C with base B is stored as A+(C−B). — [jj docs: Conflicts (technical)](https://docs.jj-vcs.dev/latest/technical/conflicts/)
- Conflicts are expressions of adds and removes that simplify algebraically: rebasing conflicted commit C+(B−A) onto D gives D+((C+(B−A))−C) = D+(B−A), "a regular three-way merge with no trace of C". This "lets the user keep old commits rebased to head without resolving conflicts and still not get messy recursive conflicts." — [jj docs: Conflicts (technical)](https://docs.jj-vcs.dev/latest/technical/conflicts/)
- Stated motivation: most DVCSs force resolution before the merge can finish; jj records the conflict so you can "resolve the conflict when you feel like it." — [jj docs: Conflicts (technical)](https://docs.jj-vcs.dev/latest/technical/conflicts/)

**Concurrency model**
- jj avoids lock files: "Unlike those DVCSs, Jujutsu treats concurrent edits the same whether they're made locally or remotely." — [jj docs: Concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)
- Each operation records a view and points to parent operation(s); "The operation cannot fail to commit (except for disk failures and such)." When the op log has multiple heads, jj 3-way-merges the view objects; e.g. a bookmark moved to different commits concurrently is recorded as a *conflicted bookmark* and the user can keep working. — [jj docs: Concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)
- Operation/view objects are content-addressed so they are written without locks; "Writing the new file is what makes the operation visible." — [jj docs: Concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)
- Design goal includes surviving sync by rsync/NFS/Dropbox ("no changes to the repo will be lost"), with caveats: with the Git backend "repository corruption is possible because the backend is not entirely lock-free" (recoverable with `jj debug reindex`), and "such use of Jujutsu is not currently thoroughly tested." — [jj docs: Concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)

**Change-ID interoperability**
- jj and GitButler agreed to store change IDs as a Git commit *header* named `change-id` (32-char reverse-hex). Gerrit has an accepted design doc to read the Change-Id from that header when no footer is present. — [Gerrit design doc: Support Jujutsu](https://www.gerritcodereview.com/design-docs/support-jujutsu-solution.html); [git mailing list thread](https://spinics.net/lists/git/msg499176.html)
- This is a cross-project convention, not a Git standard; plain `git rebase` does not preserve the header, and jj's Gerrit doc says the two Change-Ids "aren't natively compatible yet". — [git mailing list thread](https://spinics.net/lists/git/msg499176.html); [jj Gerrit doc (0.41 copy)](https://docs.rs/crate/jj-cli/0.41.0/source/docs/gerrit.md)

**Adoption / status (2026)**
- Releases are still 0.x; v0.44.0 is the newest release seen (GitHub releases page / Gentoo ebuild). No 1.0 release or announced date found. — [jj releases](https://github.com/jj-vcs/jj/releases); [Gentoo ebuild jj-0.44.0](https://ftp.fau.de/gentoo-portage/dev-vcs/jj/jj-0.44.0.ebuild)
- **[secondary]** Martin von Zweigbergk left Google and joined East River Source Control (ERSC) as CTO on September 1, 2026; ERSC's tagline is "source control for humans and machines"; ERSC Storage was entering private beta that month; the platform reportedly speaks both git and jj protocols. — [byteiota, Sep 21 2026](https://byteiota.com/?p=23311); [zeli.app story](https://zeli.app/story/49525297); [HN thread](https://hn.nuxt.dev/item/49525297)
- **[secondary]** GitHub stars ~27,000 as of Sept 2026 (up from ~10,000 in late 2024); a JJCon 2026 talk cited five GUIs, five TUIs, editor plugins, and forge integrations with GitHub, Radicle and Tangled. — [byteiota, Sep 21 2026](https://byteiota.com/?p=23311). A search summary of GitHub-hosted listings gave ~32,000 stars — the two figures conflict or are from different dates. — [jj GitHub](https://github.com/jj-vcs/jj)
- **[secondary]** Google "uses jj internally" — stated by blogs with no usage numbers; not confirmed from a Google source this session. — [byteiota, Sep 21 2026](https://byteiota.com/?p=23311)
- Git itself is copying jj's UX: at FOSDEM 2026, Patrick Steinhardt (GitLab Git team lead) said Git is learning from jj's UI (malleable history, automatic descendant updates, conflicts as data) and planned `git history split` / `git history reword` for Git 2.54. Quote on jj's approach: "You stop treating them as precious artifacts and rather start treating them as drafts that you can freely edit." — [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/)

### Inferences
- jj demonstrates that the *commit object format* is not Git's main problem; the missing pieces are (a) an identity that survives rewriting, (b) conflicts as storable data, and (c) a transactional log of whole-repo state. All three were added without changing Git's object store — strong evidence they are the right minimal additions for any successor.
- The op-log design (content-addressed immutable operations, merge-on-divergence, conflicts surfaced as data rather than lock failures) is directly applicable to many concurrent agents acting on one repository: no agent ever blocks or fails on a lock; divergence is recorded and reconciled later.
- Auto-snapshotting the working copy removes the "uncommitted/lost work" state class — useful for agents that crash or get interrupted mid-task.
- The change-id header episode shows the cost of retrofitting: three projects must coordinate out-of-band, and stock Git tooling still drops the header on rebase.

### Gaps
- No primary-source confirmation this session of the scale of jj use inside Google (unverified background: Google has presented internal jj-on-Piper/CitC backends at Git Merge and JJCon; no current user counts found).
- No 1.0 roadmap/date found.
- ERSC's own blog post was not retrieved; funding and product details are unverified.
- Unverified background: jj's native (non-Git) backend remains experimental and is not recommended for real use; jj has no first-class support for Git submodules or LFS parity. Not checked this session.

---

## 2. Pijul and Darcs: patch theory, commutation, conflicts as state, associativity, performance, maturity

### Takeaway
Patch-based systems make the *change* (not the snapshot) the primary object: independent changes commute, so cherry-picking doesn't alter identity and merging is associative by construction, with conflicts recorded as ordinary repository state. Darcs proved the UX but suffered exponential-time merges; Pijul fixed the complexity with a graph-of-lines model (and is formally a CRDT) but remains at 1.0-beta with negligible adoption after ~5 years of beta.

### Cited Findings
**Pijul**
- "In Pijul, for any two changes A and B, either A and B can be applied in any order, or A depends on B, or B depends on A." Pulled changes do not change identity when imported, so maintainers "can simply pull only the changes they are interested in." — [Pijul manual: Why Pijul?](https://pijul.org/manual/why_pijul.html)
- Change application is "an associative operation"; Git does not guarantee "the associative change property" even without conflicts, because 3-way merge is "a heuristic algorithm" — diff3 "is ambiguous" and "might lead to an arbitrary reshuffling of files"; Git "can sometimes shuffle lines around" because it tracks versions rather than changes. — [Pijul manual: Why Pijul?](https://pijul.org/manual/why_pijul.html)
- "Conflicts are a regular thing in the internal representation of a Pijul repository"; both sides are applied without resolution, which "guarantees no information ever gets lost". By contrast Git "refuses to commit any changes to the repository until conflicts get manually resolved." — [Pijul manual: Why Pijul?](https://pijul.org/manual/why_pijul.html)
- Data model: a repository is "a directed graph G=(V,E) of lines of text"; changes add vertices/edges; deletions relabel edges (alive→dead) rather than remove them — the system "is append-only". Vertices are identified by (hash of introducing change, position), so a line keeps its identity wherever the change is applied. — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Conflict types fall out of graph shape: two alive vertices with no path between them (order conflict), cycles, and "zombie" vertices (edit inside deleted context); plus file-tree conflicts (parallel renames, duplicate names, cyclic moves). — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Pijul states it implements a "conflict-free replicated datatype"; a simpler rule (e.g. delete-wins) would still be a CRDT but would not model conflicts accurately. — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Dependencies: a change depends on changes that introduced its context lines; hooks can add semantic dependencies on top. — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Cost/complexity: naive apply/output "would depend linearly on the size of the graph"; "pseudo-edges" keep the alive subgraph connected to avoid full traversals. — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Version identity must be order-independent because independent changes commute; Pijul uses a homomorphic-hash-like scheme (multiply state by change hash; forging requires solving discrete log). — [Pijul manual: Theory](https://pijul.org/manual/theory.html)
- Maturity: beta announced January 2022 ("all the core features we wanted for 1.0 are implemented"). — [Pijul blog, 2022-01-08](https://pijul.org/posts/2022-01-08-beta). Latest packaged version seen: 1.0.0-beta.11 (AUR update dated 2026-04-26); no 1.0 final found. — [AUR pijul log](https://aur.archlinux.org/cgit/aur.git/log/?h=pijul)

**Darcs**
- "The darcs 1 merge algorithm has the property that certain merges... are exponential in time with respect to the size of the conflict"; Darcs 2 reduced but did not eliminate this; the FAQ says fixing the underlying patch theory problems "will potentially take a very long time". — [Darcs FAQ: Performance](https://darcs.net/FAQ/Performance)
- Pijul's characterization: Darcs' exponential merge "might cause it to take several hours to merge even a two-lines change"; "Conflicting changes always commute in Pijul and never commute in Darcs." — [Pijul manual: Why Pijul?](https://pijul.org/manual/why_pijul.html)
- Darcs 2.18 ships "preliminary UNSTABLE support for a new patch theory named 'darcs-3'", based on Ian Lynagh's "camp", claimed to reduce worst-case commutation/merge from exponential to quadratic in number of patches. — [darcs changelog (Hackage)](https://hackage.haskell.org/package/darcs/changelog)

### Inferences
- The valuable ideas are separable from the implementations: (1) stable identity for a change regardless of where it is applied (same goal as jj change IDs, but stronger — true cherry-pick identity), (2) line identity = (change, offset), which gives rename/move-proof anchors, (3) conflict = a state of the data structure rather than a failed operation.
- Cost: no cheap notion of "the version at commit X" (state = unordered set of changes), harder to reason about, and history is a partial order of changes rather than a simple DAG of snapshots — this complicates bisect, signing "this exact tree", and CI caching keyed by tree hash.
- For agents, order-independent merge of independent changes is attractive (N agents' non-overlapping changes merge deterministically regardless of arrival order), but jj-style "conflict algebra on snapshots" achieves much of the practical benefit while staying Git-compatible.

### Gaps
- No independent, current performance benchmarks of Pijul vs Git on large repos found this session.
- No adoption numbers for Pijul or Darcs found; (unverified background: no notable large projects use Pijul besides Pijul itself; Darcs use is confined to parts of the Haskell community).
- The category-theoretic framing (merge = pushout in a category of files; "graggles", Mimram & Di Giusto 2013) is not on the current Pijul theory page; unverified background only.

---

## 3. Fossil: integrated project artifacts, SQLite storage, autosync, no history rewriting

### Takeaway
Fossil bundles code, tickets, wiki, forum and chat into one replicated SQLite file, syncs on every commit by default, and deliberately forbids rebasing; its designers argue Git's key/value store makes simple history questions (e.g. "what came after this commit?") needlessly hard. It is the opposite philosophical pole from jj: history is a permanent record, not a draft.

### Cited Findings
- "Git provides file versioning services only"; Fossil adds wiki, ticketing, forum, chat and RBAC in one self-contained web UI ("GitHub-in-a-box"). — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- "Fossil stores its objects in a SQLite database file which provides ACID transactions and a high-level query language." Git's key/value store requires "much more procedural code" for the same queries. — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- "it is difficult to find the descendants of check-ins in Git." "Git lets you see 'what came before,' but Fossil makes it just as easy to also see 'what came after.'" Detached heads are "simply impossible". — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- "the default is to rely on autosync mode instead, in which each commit syncs immediately to its parent repository" — intended to stop developers going dark and delivering large batches. — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- "There is no rebasing mechanism in Fossil, on purpose." `amend` adds a correction record rather than replacing data; shunning/purge are deliberately limited. — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- "Git promotes the Linux kernel's bazaar development style"; "Where Git encourages siloed development, Fossil fights against it." Advice: ask "Is my project more like Linux or more like SQLite?" Branch names sync to all clones. — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)

### Inferences
- Two reusable ideas: (a) a relational/queryable index over history as a first-class interface (agents benefit from queries, not porcelain-scraping), and (b) versioning the surrounding artifacts (issues, review discussion) in the same replicated store as the code. Radicle (COBs) and Zed DeltaDB (conversation + code) are later takes on (b).
- Fossil's "amend = append a correction record" and jj/Sapling's "rewrite + keep predecessor in op log/mutation store" converge: both keep the old state; they differ only in whether the *default view* shows it.
- Autosync-on-commit is the same always-online assumption that Google CitC, Grace, and Anthropic's Scion make explicit.

### Gaps
- No adoption figures found; (unverified background: primary users are SQLite, Tcl/Tk, and Fossil itself). Scale limits on large repos/binaries not researched this session.

---

## 4. Sapling and Mercurial changeset evolution: stacks, smartlog, mutation/obsolescence markers

### Takeaway
Mercurial introduced *phases* (public = immutable, draft = rewritable) and *obsolescence markers* (old→new commit relations that can be exchanged) so history rewriting becomes safe and shareable; Sapling re-implemented this as lightweight "mutation records" plus local "visibility", which power stack restacking and the smartlog. The upstream Mercurial feature is still labelled experimental after more than a decade.

### Cited Findings
- Sapling: ancestors of remote bookmarks are public (immutable); ancestors of visible heads are draft. "When a commit is created or modified, Sapling automatically removes any old versions of the commits from this set, and adds the new ones to it." Visibility is local: "if you hide a commit, it is only hidden for you." — [Sapling internals: Visibility and mutation](https://sapling-scm.com/docs/dev/internals/visibility-and-mutation/)
- Each rewrite (amend, rebase…) stores a mutation record (how the new commit came to exist, who, when). Used for: showing "obsolete" commits in smartlog, choosing restack destinations after a mid-stack edit, `predecessors`/`successors` revsets, and sharing draft-commit history via the Sapling server. — [Sapling internals: Visibility and mutation](https://sapling-scm.com/docs/dev/internals/visibility-and-mutation/)
- Sapling says its mutation tracking is "similar to some parts of the Evolve extension of Mercurial" but "designed to be more lightweight to allow scaling to very large repositories with millions of modified commits." — [Sapling internals: Visibility and mutation](https://sapling-scm.com/docs/dev/internals/visibility-and-mutation/)
- Mercurial: an obsolescence marker registers "a relation between an old obsoleted changeset and its newer version"; the markers form a DAG and, unlike strip, can be propagated between repositories. Rewriting is refused on immutable (public-phase) changesets; mutable ones are draft or secret. — [Mercurial wiki: ChangesetEvolution](https://www.mercurial-scm.org/wiki/ChangesetEvolution); [Mercurial evolution terminology](https://mercurial-scm.org/doc/evolution/obs-terms.html)
- Status: Mercurial's help topic is titled "Safely rewriting history (EXPERIMENTAL)" and config lives under `[experimental]`; hg-evolve says full implementation "is still in progress". — [Mercurial help: evolution](https://mercurial-scm.org/help/topics/evolution)
- Meta context: Sapling "started from Mercurial as a distributed source control system" then moved to client-server; server (Mononoke) is Rust and open source; uses a lazy commit graph and Commit Cloud. — [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)
- Mononoke's "Bonsai" changeset model (changesets list changed files relative to parent rather than pointing at a full tree) was adopted by Anthropic's Scion. — [Anthropic Engineering, Oct 13 2026](https://www.anthropic.com/engineering/redesigning-source-control)

### Inferences
- Three independent lineages (Mercurial evolve → Sapling mutation; Gerrit Change-Id; jj change ID + op log) all converged on the same missing concept: **an identity and lineage for a logical change that survives rewriting**. Git has no slot for it; this is the most consistently cited data-model gap.
- "Phases" (public/immutable vs draft/mutable) is the clean answer to "rewriting is dangerous": rewriting is always safe for unpublished work and forbidden for published work. jj has the same idea as "immutable commits".
- Sapling's split of *shared* mutation history vs *local* visibility is a useful distinction for multi-agent settings: lineage is global truth; what each actor chooses to see is local.

### Gaps
- Smartlog/stack UI specifics and `sl undo` were not on the fetched page; not cited.
- Adoption of Sapling outside Meta: no numbers found.

---

## 5. Semantic / structural approaches: AST diff/merge, Unison, refactoring-aware merge

### Takeaway
Structured merge works as a *layer over* snapshot VCS (merge drivers using tree-sitter) and measurably reduces spurious conflicts, but gains in rigorous studies are modest (refactoring-aware tools fully resolve only single-digit percentages of hard cases and sometimes make things worse), and all tools fall back to line-merge on parse errors. Unison is the radical alternative: store code as hashed syntax trees with names as metadata, eliminating whole conflict classes at the price of abandoning text files and the existing toolchain.

### Cited Findings
**Mergiraf (tree-sitter structured merge driver)**
- Pipeline: line-based merge first ("If the line-based merge succeeds without any conflicts, it is returned as merge output"); otherwise parse base/left/right with tree-sitter, match nodes with the GumTree classic algorithm, encode trees as Parent-Child-Successor triples and merge (3DM-style), with special handling for "commutative parents" (e.g. import lists, where order doesn't matter). — [Mergiraf architecture](https://mergiraf.org/architecture.html)
- Limits: "If a parsing error occurs in any of the three revisions, the algorithm aborts and falls back on line-based merging"; delete-vs-modify needs an extra check; matching left↔right is deliberately conservative because false matches distort results. — [Mergiraf architecture](https://mergiraf.org/architecture.html)

**Weave (entity-level merge, Ataraxy Labs)**
- Parses three versions with tree-sitter, extracts functions/classes/methods, matches by name and structural hash, merges per entity rather than per line. — [Weave README](https://github.com/Ataraxy-Labs/weave)
- **[vendor-reported, small synthetic benchmark]** 31 scenarios, 7 languages: weave 31/31 clean, mergiraf (v0.16.3) 26/31, git 15/31. On replays of real git/git merges, 25 of 39 "wins" matched the human merge. Not independently replicated. — [Weave README](https://github.com/Ataraxy-Labs/weave); [Weave benchmarks](https://ataraxy-labs.github.io/weave/benchmarks.html)

**Refactoring-aware merging (academic)**
- Ellis, Nadi, Dig — 2,001 merge scenarios with refactoring-related conflicts from 20 open-source Java projects: RefMerge resolved or reduced conflicts in 497 (25%) while *increasing* conflicting LOC in 214 (11%); IntelliMerge resolved/reduced 478 (24%) but increased conflicting LOC in 597 (30%). — [arXiv 2112.10370](https://arxiv.org/abs/2112.10370)
- Complete resolution was rare: RefMerge fully resolved 143 scenarios (7%), IntelliMerge 78 (4%) (thesis version of the same study). — [U. Alberta thesis](https://era.library.ualberta.ca/items/0d853ee0-018d-45a1-a0ac-c999ad10d9f5/download/a3be61a9-5d6b-4e15-88c9-5957d0a85211)
- IntelliMerge's own evaluation (Shen et al.; 1,070 merge scenarios, 10 Java projects): 58.90% fewer conflicts than git merge — author-reported. — [IntelliMerge paper, doi:10.1145/3360596](https://doi.org/10.1145/3360596)

**Unison (content-addressed code)**
- "Each Unison definition is identified by a hash of its syntax tree" (512-bit SHA3); "names are just separately stored metadata that don't affect the function's hash." — [Unison: The big idea](https://www.unison-lang.org/docs/the-big-idea/)
- Consequences claimed: "instant non-breaking renames" (vs. text renames producing "a huge textual diff and possibly lots of conflicts"); "we can parse and typecheck definitions once, and then store the results in a cache which is never invalidated"; "it's perfectly fine to have two different `Email` types floating around the codebase"; "A Unison codebase is never in a broken state, even midway through a refactoring"; "The Unison codebase is a proper database which knows the type of everything it stores." — [Unison: The big idea](https://www.unison-lang.org/docs/the-big-idea/)

### Inferences
- The realistic design is layered: keep a language-agnostic byte/line store as ground truth, and make *diff, merge, and blame pluggable per language* (tree-sitter), with deterministic fallback. Every working tool does this; none replaces the text store.
- The independent RefMerge/IntelliMerge study is a caution: "semantic" merge can *add* conflicts or wrong merges (false matches). For agents, a merge that is occasionally silently wrong is worse than an honest conflict — so structured merge results should be verified (build/tests) or recorded as provisional.
- Unison's deeper lesson is about *identity*: entities (functions) get stable IDs independent of name and file location. A VCS could track entity-level identity (function X moved/renamed) as metadata without requiring a new language — that is what Weave-style tools approximate heuristically.
- Agents shift the cost balance: an LLM can resolve many textual conflicts cheaply (Anthropic says "Claude usually fixes conflicts faster than humans can spot them" — see §6), which lowers the value of perfect auto-merge and raises the value of *storing* conflicts as data so they can be resolved asynchronously.

### Gaps
- Difftastic, SemanticDiff, and GumTree primary sources were not fetched; (unverified background: Difftastic is diff-only by design and its author documents that structural *merge* is out of scope; GumTree is the Falleri et al. 2014 AST differencing algorithm that Mergiraf reuses).
- No large independent study of Mergiraf/Weave on real-world merges found.
- The IntelliMerge venue was reported by search as ACM TOSEM; the DOI prefix suggests PACMPL/OOPSLA 2019 — venue unverified.
- Unison adoption numbers and its own merge/branch workflow details not researched.

---

## 6. Real-time, CRDT, continuous-snapshot, and new-entrant systems (Zed/DeltaDB, Eg-walker, Ink & Switch, CitC, Grace, Radicle, ERSC, Scion and others)

### Takeaway
2026 produced a wave of "post-Git" systems driven explicitly by agent workloads, in two families: (1) **fine-grained history** — record every operation between commits with stable anchors and CRDT replication (Zed DeltaDB, building on CRDT/Eg-walker research); and (2) **server-centric, always-online stores** — cheap incremental changesets, virtual/sparse working copies, history as an API (Google Piper/CitC, Meta Sapling/Mononoke, Grace, and Anthropic's Scion, which moved a monorepo doing 30,000+ merges/day off Git). Most are closed, beta, or explicitly not general-purpose.

### Cited Findings
**CRDTs / keystroke-granularity history**
- Zed's buffer CRDT (Nathan Sobo, Dec 2022): assign a unique ID to every insertion; a logical position is an (insertion id, offset) pair — an "anchor" — that stays valid as text changes. — [Zed blog: CRDTs](https://zed.dev/blog/crdts)
- Eg-walker (Gentle & Kleppmann, EuroSys 2025, best-artifact award): stores the *event graph* of edits on disk and builds a temporary CRDT only while merging concurrent branches; in steady state only the plain text is in memory, using "an order of magnitude less memory" than CRDTs and loading "orders of magnitude faster"; merging long-running branches is orders of magnitude faster than OT (example: 1 hour with OT vs 24 ms). Scope: plain text. — [arXiv 2409.14252](https://arxiv.org/abs/2409.14252); [Kleppmann talk page](https://martin.kleppmann.com/2025/04/02/eg-walker-collaborative-text.html)
- Loro documents an Eg-walker-based "replayable event graph" design. — [Loro docs](https://loro.dev/docs/advanced/replayable_event_graph)
- Pijul also describes itself as a CRDT (see §2). — [Pijul manual: Theory](https://pijul.org/manual/theory.html)

**Zed DeltaDB (announced June 11, 2026)**
- A new version control system that records "every operation in between" commits as fine-grained deltas with stable identity; references anchor to deltas rather than line numbers; it "embeds conflict-free replicated worktrees" so many people and agents can edit the same files concurrently across machines; agent messages and the edits they produced are stored side by side; worktrees can be mounted to disk for ordinary tools. — [Zed blog: Software Is Made Between Commits](https://zed.dev/blog/introducing-deltadb)
- Critique of Git: "Git, organized around discrete commits, was never designed to support this." "GitHub doesn't let you talk about code until after you commit and push," and "by then our most important conversations are usually already over." "Pull requests, review threads, and inline comments exist to reattach a discussion to code after the fact because the discussion and the code lived in separate places." — [Zed blog: Software Is Made Between Commits](https://zed.dev/blog/introducing-deltadb)
- Positioning/status: does not replace Git/CI, which "stay for what they're good at: running checks and connecting you to the rest of the world"; at announcement a beta was "ready in a few weeks" (waitlist). — [Zed blog: Software Is Made Between Commits](https://zed.dev/blog/introducing-deltadb)

**Google Piper / CitC (continuous cloud workspaces)**
- Piper stores ~2 billion lines / 9 million source files / 86 TB (2015 figures). Most developers use Clients in the Cloud (CitC): workspaces appear as directories with the developer's changes "overlaid on top of the full Piper repository"; "Working state is thus available to other tools, including the cloud-based build system, the automated test infrastructure, and the code browsing, editing, and review tools." Google practices trunk-based development with (virtually) no branches apart from release branches. — [Potvin & Levenberg, CACM 2016](https://research.google/pubs/why-google-stores-billions-of-lines-of-code-in-a-single-repository/)
- Google built Piper around 2011–2012 after hitting Perforce's scaling limits. — [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)

**Anthropic Scion (announced Oct 13, 2026; closed source)**
- Six stated principles: "Clients are always online."; "Client-server asymmetry."; "A comprehensive source control service can power many novel applications."; "Everything must be horizontally scalable." ("there is no fully materialized copy of the repo anywhere, even on the server"); "Commits must be cheap, incremental, and lock-free." (cost should "scale with the size of the change, not the overall size of the repo"); "The working copy is optional, and sparse by design." — [Anthropic Engineering: Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control)
- Data model: the unit is a *changeset*, an entry in a write-ahead log that lists files changed relative to its first parent with content-addressed blob pointers (not a pointer to a full tree); changesets are created server-side; moving a ref is a compare-and-swap on one Spanner row and is decoupled from creating changesets; refs are discouraged except main/release. Blame, path history, and commit-graph skip lists are *derived data* computed recursively from parents, eagerly or lazily. Clients use sparse and virtualized checkouts backed by tiered caches (>99% hit rate per tier). — [Anthropic Engineering: Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control)
- Why Git failed for them: "the properties that make git excellent for distributed, offline work were actively undermining our ability to scale"; shallow/sparse/partial clones and several hundred mirrors became unoperable. Numbers (self-reported): ~2,500 merges/day (May 2026) → 30,000+/day (Sept 2026); ~100 GB main history; 25+ GB compressed working copy; ~25 million CI checkouts/day; Scion infrastructure ~200x smaller than the mirror fleet; checkouts ~two orders of magnitude faster; built and migrated by seven people in five months. — [Anthropic Engineering: Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control)
- Stated limits: "by no means a suitable replacement for git for general use"; no public release planned; no global merge lock, so concurrent changes can semantically conflict — handled by post-merge/pre-deploy testing. — [Anthropic Engineering: Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control)
- Staff run ~10–15 Claude agents each; Scion is Rust on Spanner + GCS; review tool "Antique" (Go/React); Mononoke's creator alleged the design copied Mononoke ("There is no chance that this was an unintentional homage"); Anthropic's post credits Mononoke/Bonsai (updated Oct 15). — [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)

**Other 2026 entrants (names only confirmed)**
- Entire (git-compatible; founded by former GitHub CEO Thomas Dohmke), Cursor Origin (git-compatible, "built for AI scale"), Code Storage (The Pierre Company, git-compatible). — [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)
- ERSC (jj-based hosting; see §1). — **[secondary]** [zeli.app story](https://zeli.app/story/49525297)

**Grace (Scott Arbeit)**
- Self-described as "a version control system designed and built for the AI Era"; centralized; written in F#; can be used side-by-side with Git in the same directory; README warns it is not ready to be relied on as a production VCS (README copy undated). — [Grace README](https://raw.githubusercontent.com/ScottArbeit/Grace/main/README.md)

**Radicle**
- Radicle 1.0 released September 10, 2024 (after RC1 on March 26, 2024); 1.1.0 on December 5, 2024. Peer-to-peer gossip/sync over Git; issues, patches, and code review are "Collaborative Objects" (COBs) "which keeps all artifacts in the repository", implemented as Git objects; public-key identities. — [Radicle 1.0.0 announcement](https://radicle.xyz/2024/09/10/radicle-1.0.0); [Radicle 1.1.0](https://radicle.xyz/2024/12/05/radicle-1.1.0)

**Git's own response**
- Git 3.0 plans SHA-256 and reftable (binary, atomic ref updates) as defaults; large-object promisors shipped in 2.50; a pluggable object-database interface arrived in 2.53. GitLab found ~75% of its storage is binary files over 1 MB. Steinhardt's position: Git must evolve rather than be replaced. — [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/)

### Inferences
- The two families answer different questions and are composable: fine-grained operation history (DeltaDB/Eg-walker) addresses *what happens between commits and why*; server-centric changeset logs (Scion/Piper/Mononoke) address *scale and many concurrent writers*. A new design can have a durable op/event log as ground truth with snapshots/changesets as derived checkpoints.
- Eg-walker's key trick — persist only the event graph, materialize CRDT state transiently when concurrent branches must merge — removes the classic objection that CRDT metadata is too heavy to keep for whole codebases.
- CRDT auto-merge guarantees *convergence*, not *correctness*: concurrently edited code can converge to something that doesn't compile. Pijul's remark that a simpler CRDT "would not model conflicts accurately" and Scion's reliance on post-merge testing both point to the same requirement: semantic validation (build/test) must be part of the merge model, not an afterthought.
- Every large-scale system drops Git's "every clone has everything, offline" premise. Agents in cloud sandboxes are always online, so the offline-first tax (full history locally, pack negotiation) buys them nothing; an API-first server where blame/history/diff are queries is a better fit.
- Capturing agent conversation/intent alongside edits (DeltaDB) is a genuinely new data-model element with no Git analogue besides commit messages.
- Caution on evidence: DeltaDB (beta), Entire, Cursor Origin, Code Storage, ERSC, Grace are early or closed; Scion's numbers are self-reported and it is explicitly not general-purpose.

### Gaps
- Ink & Switch Patchwork/Upwelling: the fetched page was only an index (it lists a 2024 "Version Control" notebook and a "Universal Version Control" research area); no findings retrieved. Unverified background: Upwelling (2023) explored private drafts + real-time collaboration for writers; Patchwork (2024) explored branches/diffs/history for arbitrary documents on Automerge.
- Automerge and Diamond Types primary sources not fetched (Diamond Types is Joseph Gentle's Rust implementation behind Eg-walker — unverified this session).
- Whether DeltaDB records literally per-keystroke is not stated in the announcement; its beta availability after June 2026 not confirmed.
- CitC periodic-snapshot mechanics are not described in the CACM article excerpts retrieved; (unverified background: CitC snapshots workspace state so earlier states can be recovered).
- Grace design details (save/checkpoint/commit/promote reference types, auto-save on file change, single-step promotion instead of merge) are unverified background — the design doc URL returned 404; current 2026 activity level unknown.
- No details retrieved on Entire, Cursor Origin, or Code Storage data models.
- Radicle status after 1.1.0 not checked.

---

## 7. Stacked-change and review-centric models; trunk-based development

### Takeaway
Review-centric tools (Gerrit, Phabricator, Graphite, Sapling) treat the unit of work as a small *change* that is amended in place and stacked on other changes, which requires an identity that survives amend/rebase — Git lacks one, so each tool bolts on its own (Gerrit's Change-Id footer; now a shared `change-id` header). Trunk-based development argues the deeper problem is long-lived branches themselves; the largest engineering orgs run one trunk with short-lived changes.

### Cited Findings
- Trunk-based development: "A source-control branching model, where developers collaborate on code in a single branch called 'trunk'"; "Shared branches off mainline/main/trunk are bad at any release cadence."; short-lived feature branches exist only for "code-review and build checking (CI)"; core CI requirement is committing to trunk at least once every 24 hours; feature flags and branch-by-abstraction replace long branches; cited practitioners include Google (single monorepo trunk, ~35,000 developers/QA automators) and Facebook. — [trunkbaseddevelopment.com](https://trunkbaseddevelopment.com/)
- Google: (virtually) no branches apart from release branches; in 2014 ~15 million lines changed in ~250,000 files per week. — [Potvin & Levenberg, CACM 2016](https://research.google/pubs/why-google-stores-billions-of-lines-of-code-in-a-single-repository/)
- Gerrit identifies a change across amended patch sets via a `Change-Id` footer in the commit message. — [Gerrit: Change-Ids](https://gerrit-review.googlesource.com/Documentation/user-changeid.html)
- Gerrit/jj/GitButler convergence on a `change-id` commit header (see §1); GitButler previously used a `gitbutler-change-id` footer. — [Gerrit design doc: Support Jujutsu](https://www.gerritcodereview.com/design-docs/support-jujutsu-solution.html)
- Fossil makes the same anti-silo argument at the tool level (autosync, synced branch names). — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- Scion discourages refs except main/release and has no global merge lock; correctness relies on post-merge and pre-deploy testing. — [Anthropic Engineering: Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control)
- Zed's critique that PRs "reattach a discussion to code after the fact". — [Zed blog](https://zed.dev/blog/introducing-deltadb)

### Inferences
- "Branch" in Git conflates three things: a name, a unit of review, and an isolation boundary. Stacked-change systems separate them: the unit of review is one change with stable identity and a list of revisions (patch sets); isolation is a cheap workspace; names are optional. jj's anonymous heads + change IDs is the same decomposition at the VCS level.
- At agent volume (tens of thousands of merges/day), serial merge queues stop scaling; Scion's answer is optimistic landing + post-merge testing + automated revert/bisect via API. A next-gen design should make "land optimistically, verify, auto-revert" a first-class, cheap operation, which requires cheap reverts and good change identity.
- The trunk-based argument and the patch-theory argument agree from opposite directions: merge pain grows with divergence time, so either shrink divergence (TBD, autosync, CitC) or make merges order-independent (Pijul). Agents make the first cheap (continuous rebase is free when a machine does it — jj auto-rebase).

### Gaps
- Phabricator (Differential "revisions", now community-maintained as Phorge), Graphite, and GitHub/GitLab merge queues/merge trains were not researched from primary sources this session; no adoption numbers found.
- No empirical study retrieved quantifying long-lived-branch cost (unverified background: DORA/Accelerate research associates trunk-based development with higher delivery performance).

---

## 8. What designers say Git's *unfixable* (data-model) limitations are

### Takeaway
Across independent designers the same handful of structural complaints recur: no identity for a change across rewrites; conflicts are a failed process state rather than data; snapshots-only loses everything between commits (and the surrounding conversation); 3-way merge is a heuristic with no algebraic guarantees; the object store is hard to query; refs/working copy/index lack a single transactional log; and the "every clone is complete and offline" premise fights scale and always-online agents. Note the split verdict: Git maintainers and Anthropic both say Git should evolve rather than be replaced for general use.

### Cited Findings
- **No stable change identity.** jj defines a change as "a commit as it evolves over time" with its own ID; Mercurial/Sapling add obsolescence/mutation records; Gerrit adds Change-Id; the cross-tool header is still not preserved by `git rebase`. — [jj Glossary](https://docs.jj-vcs.dev/latest/glossary/); [Sapling internals](https://sapling-scm.com/docs/dev/internals/visibility-and-mutation/); [git mailing list thread](https://spinics.net/lists/git/msg499176.html)
- **Conflicts are not data.** Git "refuses to commit any changes to the repository until conflicts get manually resolved" (Pijul); jj: "Conflicts can be committed." — [Pijul: Why Pijul?](https://pijul.org/manual/why_pijul.html); [jj Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/)
- **Merge is heuristic, not associative.** Git "runs a heuristic algorithm called three-way merge or diff3", which "is ambiguous" and "might lead to an arbitrary reshuffling of files"; Git does not guarantee the associative change property. — [Pijul: Why Pijul?](https://pijul.org/manual/why_pijul.html)
- **No atomic, whole-repo operation history.** jj: "The operation log replaces reflogs" (atomic across all refs; enables undo). Git's answer is reftable (atomic ref updates) in Git 3.0. — [jj Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/); [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/)
- **Lock-based local concurrency.** jj is lock-free by design and notes the Git backend "is not entirely lock-free". — [jj Concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)
- **Store is not queryable; forward history is hard.** "it is difficult to find the descendants of check-ins in Git"; key/value store needs "much more procedural code". — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki)
- **Only file versioning.** "Git provides file versioning services only" (issues/review/discussion live elsewhere). — [Fossil vs Git](https://fossil-scm.org/home/doc/trunk/www/fossil-v-git.wiki); Radicle and Zed respond by putting them in the store — [Radicle 1.0.0](https://radicle.xyz/2024/09/10/radicle-1.0.0); [Zed blog](https://zed.dev/blog/introducing-deltadb)
- **Commit granularity loses the process.** "Git, organized around discrete commits, was never designed to support this." — [Zed blog](https://zed.dev/blog/introducing-deltadb)
- **Text/line model.** Renames in text produce "a huge textual diff and possibly lots of conflicts"; code is "fundamentally, structured information". — [Unison: The big idea](https://www.unison-lang.org/docs/the-big-idea/)
- **Decentralized/offline premise vs. scale.** "the properties that make git excellent for distributed, offline work were actively undermining our ability to scale"; commit cost should "scale with the size of the change, not the overall size of the repo". "The bottleneck, now, is all of the developer infrastructure built for human scale: source control, builds, and CI." — [Anthropic Engineering](https://www.anthropic.com/engineering/redesigning-source-control); [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)
- **Large binaries.** ~75% of GitLab's storage is binary files >1 MB; Git is adding large-object promisors and a pluggable ODB. — [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/)
- **Usability.** "Git was very hard to use back then; but to be quite honest, Git's still hard to use nowadays." (Patrick Steinhardt, Git contributor). — [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/)
- **Counter-position.** Steinhardt: Git must evolve rather than be replaced because too many projects depend on it. Anthropic: Scion is "by no means a suitable replacement for git for general use"; most teams don't need to leave Git, and the goal is to influence Git's evolution. — [LWN, Feb 11 2026](https://lwn.net/Articles/1057561/); [Anthropic Engineering](https://www.anthropic.com/engineering/redesigning-source-control); [Pragmatic Engineer, Oct 22 2026](https://newsletter.pragmaticengineer.com/i/221604900/big-tech-moved-off-git-long-ago)

### Inferences
- "Unfixable" is too strong for most items: jj shows change identity, conflict storage, op log and undo can all be layered over Git's object store; Git 3.0 addresses refs, hashes and large objects. What is hard to retrofit is anything requiring *all* tools to agree on new semantics (change-id preservation, conflicts in commits visible to stock Git) — a coordination problem more than a storage one.
- Genuinely structural (not layerable without a different ground truth): order-independent/associative merge (needs patch/graph model), sub-commit operation history with stable anchors (needs event log/CRDT), and a server-side horizontally scaled changeset log with no materialized repo (needs dropping the clone model).
- Candidate building blocks, ranked by evidence of working in practice: (1) stable change IDs + lineage/mutation records [jj, Sapling, Gerrit — production]; (2) operation log with undo and lock-free merge of concurrent operations [jj — production-ish, pre-1.0]; (3) conflicts as storable data [jj, Pijul]; (4) public/draft phases [Mercurial, Sapling, jj]; (5) server-side cheap changesets + derived data + virtual working copies + API-first [Piper, Mononoke, Scion — production at giant scale, closed or hard to adopt]; (6) pluggable structural diff/merge with fallback [Mergiraf/Weave — working, modest gains]; (7) event-graph fine-grained history with anchors [Eg-walker, DeltaDB — research/beta]; (8) co-versioned discussion/intent [Fossil, Radicle, DeltaDB]; (9) patch commutation/associative merge [Pijul — elegant, unproven at scale]; (10) content-addressed semantic code [Unison — requires language buy-in].

### Gaps
- No direct quotes retrieved from Martin von Zweigbergk's or Pierre-Étienne Meunier's conference talks; positions above are from their projects' documentation.
- Linus Torvalds'/Junio Hamano's views on these criticisms were out of scope here (covered by other researchers, presumably).
- No source found that systematically separates "data-model" from "UI" limitations of Git; the classification above is my inference.
