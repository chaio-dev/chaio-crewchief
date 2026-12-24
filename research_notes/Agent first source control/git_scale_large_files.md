# Git at scale: monorepos, large/binary files, long history — and what big organisations built instead

Notes compiled 24 Dec 2026. Every figure carries its own date because many are old. "Unverified" means I could not open the primary source in this session (the CACM site and ACM DL returned 403); "vendor claim" means the number comes from a party selling a product.

## 1. What are Git's documented scaling limits?

### Takeaway
Git's core costs scale with the wrong things: clone/fetch scale with total history, `status`/checkout scale with working-tree file count, and server maintenance (repack, bitmaps) scales with total object count. Every large organisation that stayed on Git had to change those to "scale with what the user touched", and vanilla Git on the Windows repo (2017) took 30 minutes to hours per command.

### Cited Findings
- Microsoft Windows repo (May 2017): "about 300GB", ~3.5M files, ~4,000 engineers; previously spread across 40+ Source Depot depots. — [Brian Harry, "The largest Git repo on the planet", 24 May 2017](https://devblogs.microsoft.com/bharry/the-largest-git-repo-on-the-planet/)
- Same repo, daily activity (2017): 8,421 pushes/day, 2,500 pull requests with 6,600 reviewers per work day, 4,352 active topic branches, 1,760 official builds/day, 250,000+ reachable commits in 4 months. — [Brian Harry, 2017](https://devblogs.microsoft.com/bharry/the-largest-git-repo-on-the-planet/)
- With vanilla Git before GVFS, many commands on that repo took "30 minutes up to hours" and a few never completed. With GVFS: 80th-percentile clone 127 seconds, most commands under 20 seconds, `status` "almost 5X faster" after moving from O(hydrated files) to O(modified files). Harry's stated target for `status` was under 1 second, not yet met. — [Brian Harry, 2017](https://devblogs.microsoft.com/bharry/the-largest-git-repo-on-the-planet/)
- Geography mattered even with virtualisation: a clone from North Carolina took "almost 25 minutes" without a Git proxy and 70 seconds with one; Microsoft deployed 20 proxies worldwide. — [Brian Harry, 2017](https://devblogs.microsoft.com/bharry/the-largest-git-repo-on-the-planet/)
- Facebook (Jan 2014): Git "scans every file" for status, so it slows as file counts grow; Perforce avoids this by making users declare which files they will edit. Facebook's repo was then many times larger than the Linux kernel, which they put at 17 million lines and 44,000 files (2013). — [Meta Engineering, "Scaling Mercurial at Facebook", 7 Jan 2014](https://engineering.fb.com/2014/01/07/core-infra/scaling-mercurial-at-facebook/)
- Linux kernel repo (Nov 2022): 5.5 GB, about three-quarters of it history. — [Meta Engineering, Sapling announcement, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Clone benchmarks (Sept 2025, vendor post promoting its own script, so indicative only): Linux kernel 7.5 GB total, standard clone 6 min 29 s, `.git` 5.9 GB; Chromium 60.9 GB total, standard clone 95 min 12 s, `.git` 55.7 GB. With shallow + blobless partial clone + sparse checkout: 46 s / 284 MB for Linux and 6 min 41 s / 850 MB for Chromium. `scalar clone` took 2 min 21 s and 13 min 3 s respectively. — [GitLab blog, 10 Sept 2025](https://about.gitlab.com/blog/supercharge-your-git-workflows)
- Server side, history walks: counting all objects in the Linux kernel repo took more than 33 seconds without reachability bitmaps and 1.57 seconds with them (2021). — [GitHub, "Scaling monorepo maintenance", 2021](https://blog.github.com/open-source/git/scaling-monorepo-maintenance/)
- Server side, maintenance: GitHub's repack job was "hitting our self-imposed timeouts on larger repositories" because repacking everything into one pack was expensive and bitmaps only worked with a single pack. The fix was multi-pack index + on-disk reverse index + multi-pack bitmaps + geometric repacking (each pack at least twice the objects of the next; a full all-into-one repack only once every eight). Results: average repack per repository from "around 1 minute" to 15 seconds; "on average 5.67 CPU days every hour" saved; reverse indexes cut p50 fetch CPU on `Homebrew/homebrew-core` by ~80%. — [GitHub, 2021](https://blog.github.com/open-source/git/scaling-monorepo-maintenance/)
- Sparse-checkout itself had a scaling bug: non-cone pattern matching was quadratic and could take about 40 minutes on one large example, which is why "cone mode" (directory-only patterns) was created. — [GitHub, "The Story of Scalar", 13 Oct 2022](https://blog.github.com/open-source/git/the-story-of-scalar/)
- Sapling's answer to O(history) operations: Segmented Changelog downloads the shape of the commit graph in "just a few megabytes", answers ancestry in O(number of merges), and lets log/blame bisect in O(log n) rather than O(n). — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)

### Inferences
- The three independent bottlenecks are (a) working-tree scans, (b) full-history transfer, (c) server-side whole-repo repacking. Each fix that worked made the cost proportional to the change rather than to the repository.
- Git's on-disk indexes (index file, pack `.idx`, commit-graph, multi-pack-index, bitmaps, reverse index) were all bolted on after the fact as caches over a format that has no native index; a new design can make these first-class rather than derived.
- A 95-minute clone falling to under 7 minutes by *not downloading most of the repository* shows the useful unit is "the files and history I need now", which presumes a reachable server.

### Gaps
- I did not find a primary source this session for the Git index-file cost on multi-million-file trees (the index is rewritten in full on update; this motivated split index, untracked cache and sparse index). This is my recollection, not verified here.
- A GitLab issue reports git-sizer output attributed to Chromium (23.5M commits, 1.63 TiB of blobs, 447k files in checkout). The commit count looks far too high for Chromium and I could not open the issue to check which repo or whether sizes are uncompressed; treat as unverified. — [GitLab issue](https://gitlab.com/gitlab-org/quality/quality-engineering/team-tasks/-/issues/2141)
- The per-command before/after table in Brian Harry's post is an image, so individual checkout/status/commit timings were not extractable.
- No current (2025–2026) size for the Windows repo was found.

## 2. Large and binary files: why Git handles them badly, and the limits of LFS, git-annex, partial clone and promisor remotes

### Takeaway
Git stores whole objects, tries to zlib/delta-compress content that is already compressed, and ties every blob permanently into history, so large binaries inflate clones and server CPU and can only be removed by rewriting history. Git LFS moves the bytes elsewhere but deduplicates only at whole-file level and is opt-in per path; Git's own design doc admits users under-use it and find it hard.

### Cited Findings
- GitLab's statistics, quoted in Git's own design doc: more than 75% of repository disk space is used by blobs larger than 1 MB, often binary. — [Git docs, "Large Object Promisors"](https://git-scm.com/docs/large-object-promisors)
- The same document lists the problems Git has with large blobs: users don't use LFS-type tools as much as they should; the server, not the user, should decide where objects are stored; large poorly-compressible blobs are expensive on fast SSD storage when object storage would be cheaper; Git wastes memory and CPU trying to delta/zlib-compress already-compressed content when building packfiles; once a large blob is committed, removing it may require rewriting history; LFS-like tools make it hard to change which blobs are handled separately; and they are hard to set up and use correctly. — [Git docs, "Large Object Promisors"](https://git-scm.com/docs/large-object-promisors)
- Git LFS has no sub-file deduplication: "if you make a 1 byte change and push a 500 MB file again, you'll use another 500 MB of storage". — [GitHub Docs, LFS storage and bandwidth](https://docs.github.com/enterprise-cloud@latest/repositories/working-with-files/managing-large-files/about-storage-and-bandwidth-usage)
- GitHub's LFS per-file caps: 2 GB (Free, Pro), 4 GB (Team), 5 GB (Enterprise Cloud); larger files are rejected. — [GitHub Docs, About Git LFS](https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-git-large-file-storage)
- GitHub LFS quotas: current billing docs list 10 GiB storage and bandwidth for Free/Pro and 250 GiB for Team; older pages say 1 GiB, so sources conflict by date. Downloads (including CI and forks) count against the repository owner's bandwidth, and with a $0 budget LFS is blocked for the rest of the month when exhausted. — [GitHub Docs, Git LFS billing](https://docs.github.com/en/billing/concepts/product-billing/git-lfs)
- Partial clone already exists: `git clone --filter=blob:limit=<size>` and multiple promisor remotes are in released Git. — [Git docs, "Large Object Promisors"](https://git-scm.com/docs/large-object-promisors)
- Promisor remotes are not a full LFS replacement by the Git project's own account: the Large Object Promisor (LOP) effort explicitly excludes chunking, deduplication, pluggable object databases, transfer optimisation and any change to client-side object representation. — [Git docs, "Large Object Promisors"](https://git-scm.com/docs/large-object-promisors)
- Why game studios stay on Perforce (sources are mostly vendors): binaries live in the same depot as code; exclusive checkout prevents two people editing an unmergeable asset, where otherwise "someone loses their work"; locking and access control are enforced by the server. Perforce claims 19 of the top 20 game studios use it (vendor claim). — [Perforce, version control for binary files](https://www.perforce.com/blog/vcs/version-control-for-binary-files); [Sourcegraph, Perforce vs Git](https://sourcegraph.com/blog/perforce-vs-git)
- The counter-claim that Git + LFS + sparse checkout handles terabyte repositories comes from a vendor selling a Git client for game teams. — [Anchorpoint blog](https://anchorpoint.app/blog/git-vs-perforce-for-game-development)

### Inferences
- The structural problem is that the *client author* decides, per path and in advance, what counts as "large" (`.gitattributes`), and that decision is baked into history. LOP's core idea — the server decides by size threshold, with no history rewrite — is the right direction and a new system can adopt it from day one.
- Whole-file addressing is the root cause of LFS's storage cost; sub-file chunking (section 6) removes it.
- Locking is a workflow requirement for unmergeable assets, not a storage feature. It needs an always-reachable authority, which a server-first design already has.

### Gaps
- No verified numbers found for typical AAA depot sizes (commonly described as multiple terabytes); I found only vendor marketing, and no petabyte-scale case study.
- git-annex limits were not researched in this session; no sourced findings.
- The costs of blobless partial clone on history-heavy commands (`blame`, `log -p` fetching blobs one batch at a time) are my recollection; not verified here.
- Git LFS does have a locking API (`git lfs lock`); how well it is enforced across hosts was not verified here.

## 3. Google Piper + CitC

### Takeaway
Google replaced a single Perforce server with Piper, a centralised repository on Spanner replicated by Paxos across 10 data centres, and paired it with CitC, a cloud-backed FUSE workspace where only modified files exist locally and every write is snapshotted. In 2016 it held 86 TB and about 2 billion lines, with bots making more commits than humans.

### Cited Findings
All figures below are from Potvin & Levenberg, CACM July 2016, as summarised by Wikipedia with page references; I could not open the paper itself (403), so treat page-level detail as second-hand.
- Scale (2016): 86 TB, about two billion lines of code, nine million files — two orders of magnitude larger than the Linux kernel repository. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system)), citing [the CACM paper](https://cacm.acm.org/research/why-google-stores-billions-of-lines-of-code-in-a-single-repository/)
- Activity (2016): 25,000 developers making 16,000 changes per day, plus 24,000 commits per day by automated systems; daily read requests counted in the billions. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system))
- History: Google ran a single Perforce instance with proprietary caching for over 10 years before Piper. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system))
- Storage: Piper ran first on Bigtable, later Spanner; distributed across 10 data centres worldwide and replicated with Paxos. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system))
- CitC: a cloud backend plus a local FUSE filesystem that overlays the developer's changes on the full repository. The average workspace has fewer than 10 files stored locally. Every file write is a snapshot, so earlier states can be restored without the developer taking snapshots. Being always connected lets developers switch machines, share in-progress code, and use build/test systems on it. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system))
- Workflow: trunk-based development without personal branches; branches mainly for releases. Commits require review in Critique. Less than 1% of files were access-controlled; all operations are logged; accidentally committed files can be purged. — [Wikipedia, Piper](https://en.wikipedia.org/wiki/Piper_(source_control_system))
- The paper's abstract describes the repository as "a common source of truth for tens of thousands of developers around the world". — [Google Research publication page](https://research.google/pubs/why-google-stores-billions-of-lines-of-code-in-a-single-repository/)
- Over 80% of Piper users were using CitC at the time of the paper (search-result summary of the paper; not opened). — [CACM paper](https://cacm.acm.org/research/why-google-stores-billions-of-lines-of-code-in-a-single-repository/)

### Inferences
- In 2016 bots already out-committed humans 24,000 to 16,000 per day. Google's architecture was effectively "agent-heavy" a decade ago, and it chose: central server, no local history, virtual workspace, automatic snapshots, trunk. That is the closest existing precedent for an agent-first system.
- "Every write is a snapshot" removes the commit as the unit of safety; the commit becomes a unit of *review/publication* only. That maps well onto agents, which need cheap undo and observers who can see work in progress.
- "Fewer than 10 files locally" means workspace creation is O(1), so thousands of concurrent workspaces (one per agent task) are cheap.
- Purgeable history is a deliberate feature; Git's hash chain makes it a rewrite.

### Gaps
- Primary paper not readable this session; total commit count (I recall ~35 million) and peak queries per second (I recall ~800,000) are recollections and not verified.
- No public post-2016 figures for Piper were found; Google's current scale is unknown from these sources.
- The costs the paper lists (tooling investment, codebase complexity, dependency sprawl) were not extracted.

## 4. Meta: Mercurial over Git, then Sapling, EdenFS, Mononoke, Commit Cloud, stacked diffs

### Takeaway
Meta chose Mercurial in ~2012–2014 because it was easier to extend than Git, then spent ten years turning it into Sapling: lazy history, file-monitor-based status, a virtual filesystem (EdenFS), a Rust server (Mononoke), and automatic upload of every commit. Their monorepo reached tens of millions of files, commits and branches by 2022.

### Cited Findings
- Why not Git (2014): Facebook's SVN-plus-Git-mirror setup was expected to become a bottleneck; Git's internals were judged too hard to rework for an ambitious scaling project; Mercurial was mostly Python, extensible, and its community reviewed patches with scale in mind. Facebook contributed "over 500 patches to Mercurial over the last year and a half". — [Meta Engineering, 7 Jan 2014](https://engineering.fb.com/2014/01/07/core-infra/scaling-mercurial-at-facebook/)
- Scale then (2014): thousands of commits a day, tens of thousands of files changing daily, hundreds of thousands of files. — [Meta Engineering, 7 Jan 2014](https://engineering.fb.com/2014/01/07/core-infra/scaling-mercurial-at-facebook/)
- Watchman integration (hgwatchman): after a beta comparing Watchman's answers with real filesystem scans on all engineers' machines, Mercurial `status` ran "more than 5x faster than Git's status command". — [Meta Engineering, 7 Jan 2014](https://engineering.fb.com/2014/01/07/core-infra/scaling-mercurial-at-facebook/)
- remotefilelog: clone and pull download only commit metadata, with file contents fetched on demand from a memcache tier. Clones and pulls became "10x faster, bringing them down from minutes to seconds"; server network load dropped "by more than 10x"; large rebases 2x faster; checkout slightly slower. The post states this suits environments with reliable, low-latency connections. — [Meta Engineering, 7 Jan 2014](https://engineering.fb.com/2014/01/07/core-infra/scaling-mercurial-at-facebook/)
- Scale by Nov 2022: tens of millions of files, tens of millions of commits, tens of millions of branches. Sapling by then had its own storage formats, wire protocols and algorithms. — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Lazy everything: cloning downloads almost no history; commits, trees and files are fetched as needed, so a repository of terabytes is usable without downloading it. With the server's per-file history, `sl log FILE` finishes in under a second; smartlog stays under a second regardless of repository size. — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Sparse profiles are committed into the repository, so engineers get updated sparse configurations automatically on checkout or rebase. — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Commit Cloud: commits are uploaded as soon as they are made, so a colleague can run `sl goto HASH` to get your code. — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Stacked commits and recovery are first-class: `absorb`, `amend --to`, `restack`, `fold`, `split`, `undo`/`redo`/`unamend`/`hide`; mutation history (from Mercurial's Evolve) lets Sapling rebuild stacks after repeated edits; no staging area. — [Meta Engineering, 15 Nov 2022](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- EdenFS: a virtual filesystem for monorepos with millions of files that fetches file data lazily; FUSE on Linux, FUSE or NFSv3 on macOS, Projected File System on Windows; integrates with Watchman for change events. — [Sapling repo, EdenFS overview](https://github.com/facebook/sapling/blob/main/eden/fs/docs/Overview.md)
- Mononoke: the Rust server, meant to handle thousands of commits per hour across millions of files; used in production at Meta but not supported (or readily buildable) externally. — [Mononoke README](https://github.com/facebook/sapling/blob/main/eden/mononoke/README.md)

### Inferences
- Meta's 2014 post states the trade explicitly: lazy fetching assumes a reliable low-latency server. The user's premise (server always reachable) is exactly the condition under which Meta's design wins.
- Tens of millions of *branches* implies branches are cheap server-side records rather than refs every client must enumerate; Git's ref advertisement and ref storage could not do this, which is part of what reftable later addressed.
- Automatic upload of every commit plus mutation history gives full recoverability without user action — directly useful for agents, whose work should never exist only on an ephemeral machine.
- Sparse config living in the repository (versioned, shared) is better than per-clone local state for agents that start from nothing.

### Gaps
- The Sapling internals docs URL I tried returned 404; no verified detail on Commit Cloud's design beyond the announcement.
- Current (2026) open-source status of EdenFS/Mononoke outside Meta not re-checked beyond the READMEs.
- The widely repeated account that Git maintainers told Facebook to split its repository is not in the 2014 post; unverified.

## 5. Microsoft: GVFS / VFS for Git, Scalar, and what was upstreamed

### Takeaway
Microsoft first virtualised the working tree (GVFS) to make Git work on Windows, then abandoned virtualisation for Office when macOS kernel support disappeared, and re-achieved most of the benefit with sparse-checkout cone mode, a filesystem monitor, partial clone and background maintenance — all of which ended up in core Git as Scalar (v2.38, Oct 2022).

### Cited Findings
- GVFS/VFS for Git virtualised the filesystem to load files lazily; it required the microsoft/git fork and Azure Repos (the GVFS protocol). — [GitHub, "The Story of Scalar", 13 Oct 2022](https://blog.github.com/open-source/git/the-story-of-scalar/)
- The Office monorepo needed macOS; the port stalled after Apple deprecated the kernel features used for filesystem virtualisation. — [GitHub, "The Story of Scalar"](https://blog.github.com/open-source/git/the-story-of-scalar/)
- The pivot worked because Office has a rigorous dependency system, so developers could list the directories they need. Cone-mode sparse-checkout plus the filesystem-monitor hook brought `git status` to about three to four seconds, close to VFS for Git. — [GitHub, "The Story of Scalar"](https://blog.github.com/open-source/git/the-story-of-scalar/)
- Scalar dropped the mount process; object download moved into Git via a helper that batches missing-object requests (the old per-object hook could not batch). `scalar clone` falls back to partial clone on non-GVFS remotes, so it works with any Git server. — [GitHub, "The Story of Scalar"](https://blog.github.com/open-source/git/the-story-of-scalar/)
- Upstreaming: background maintenance moved into Git (around 2.31, March 2021); Scalar was rewritten in C in fewer than 3,000 lines, landed in `contrib/`, then became part of core Git in v2.38.0 (October 2022). — [GitHub, "The Story of Scalar"](https://blog.github.com/open-source/git/the-story-of-scalar/)
- Server-side upstreamed pieces from GitHub: multi-pack index, on-disk reverse index, multi-pack reachability bitmaps, geometric repacking. — [GitHub, "Scaling monorepo maintenance", 2021](https://blog.github.com/open-source/git/scaling-monorepo-maintenance/)
- Even in 2025, `scalar clone` was 48–81% slower than an aggressive shallow+partial+sparse clone in one vendor benchmark, mostly because Scalar keeps commit and tree history. — [GitLab blog, 10 Sept 2025](https://about.gitlab.com/blog/supercharge-your-git-workflows)

### Inferences
- Two routes reach "cost proportional to what you touch": virtualise the filesystem (Google, Meta, early Microsoft) or declare your scope up front (Scalar cone mode, Perforce client views). Virtualisation is transparent but depends on fragile OS hooks; declared scope is portable but needs a dependency graph. Agents can declare scope cheaply (a build graph or the task tells them), and many agent workspaces are remote containers where the platform controls the kernel, which removes the macOS obstacle.
- Microsoft's upstreaming shows Git can absorb scale features, but each is an opt-in config and a derived cache; the default experience is unchanged.

### Gaps
- I could not open a primary source this session for the individual upstreamed features and their versions (commit-graph, multi-pack-index, builtin FSMonitor, sparse index, partial clone); my recollection of version numbers is not verified here.
- No current status found for VFS for Git on the Windows repo (whether Windows still uses virtualisation in 2026).

## 6. Newer storage ideas: chunking, virtual workspaces, data versioning, game-industry systems

### Takeaway
The systems that handle large binaries well all share three ideas: centralised content-addressed storage on cheap object storage, sub-file chunking for deduplication, and lazy hydration of sparse workspaces. In June 2026 Epic open-sourced Lore, a Rust VCS built on exactly this combination, but it is pre-1.0 and its locking is still on the roadmap.

### Cited Findings
- Hugging Face Xet: content-defined chunking splits files into variable-sized chunks with boundaries set by the data; chunks are about 64 KB; deduplication is at byte/chunk level where Git LFS is at file level. Xet repositories still use the Git LFS pointer-file format, and a "Git LFS Bridge" serves old clients by reconstructing files. — [Hugging Face Hub docs, Xet](https://huggingface.co/docs/hub/xet/index); [Hugging Face, "Migrating the Hub from Git LFS to Xet", 15 Jul 2025](https://huggingface.co/blog/migrating-the-hub-to-xet)
- Xet benchmark (Nov 2024, vendor's own, CORD-19 dataset with 50 incremental updates): average download 51 min → 19 min, upload 47 → 24 min, storage 8.9 GB → 3.52 GB; described as a consistent ~50% improvement. — [Hugging Face, "From Files to Chunks", Nov 2024](https://huggingface.co/blog/from-files-to-chunks)
- Xet migration scale (as of Jul 2025): about 500,000 repositories and 20 PB moved in six months; over 1 million users; single-account migrations of 6.1 PB across 42,000 repos; throughput peaks near 300 Gb/s. Infrastructure named: a content-addressed store over S3, DynamoDB, CDN; Rust client `xet-core`. — [Hugging Face, 15 Jul 2025](https://huggingface.co/blog/migrating-the-hub-to-xet)
- Xet is being written up as an IETF Internet-Draft (draft-denis-xet, revisions Dec 2025–Jun 2026). — [IETF datatracker](https://datatracker.ietf.org/doc/html/draft-denis-xet-04)
- Epic Games Lore (announced June 2026 at State of Unreal; MIT; Rust): "a centralized, content-addressed version control system"; Merkle tree with an immutable hash-chained revision history; large files split into reusable indexed chunks; "on-demand hydration and sparse workspaces"; branches are lightweight mutable references; service-backed with caching in front of durable storage. It began as Unreal Revision Control, used internally and in Unreal Editor for Fortnite. Pre-1.0, formats may change; "scalable locking" is listed as a future roadmap item; no scale numbers published. — [Lore README](https://raw.githubusercontent.com/EpicGames/lore/main/README.md); [The Register, 17 Jun 2026](https://theregister.com/devops/2026/06/17/git-good-with-epic-games-new-open-source-vcs-lore/5257978)
- Diversion: cloud-native VCS aimed at game studios as a Perforce alternative; real-time sync and conflict notification before a conflict happens; claims 400K files committed in under a minute (vendor claim, unverified). — [Diversion product page](https://www.diversion.dev/product)
- Dolt: MySQL-compatible SQL database with Git-style branch/merge/diff; stores data in content-addressed prolly trees so unchanged subtrees share hashes, giving row-level versioning and cheap diffs. — [DoltHub blog, how Dolt stores table data](https://www.dolthub.com/blog/2020-04-01-how-dolt-stores-table-data); [DoltHub, fast merge, 16 Jul 2025](https://dolthub.com/blog/2025-07-16-announcing-fast-merge)
- lakeFS: Git-like branches, commits, merges and reverts layered on object storage such as S3; branching is zero-copy (metadata pointers, copy-on-write). — [lakeFS, DVC vs Git vs Dolt vs lakeFS](https://lakefs.io/blog/dvc-vs-git-vs-dolt-vs-lakefs/)
- Plastic SCM / Unity Version Control vs Perforce: each vendor disputes the other's scalability; Perforce notes Plastic's per-changeset model requires the whole workspace to be up to date before commit. Both offer locking. — [Perforce, Plastic SCM vs Perforce](https://www.perforce.com/blog/vcs/plastic-scm-vs-perforce)

### Inferences
- Convergent design across unrelated teams (Google 2016, Meta 2022, Hugging Face 2025, Epic 2026): **central content-addressed store + lazy/sparse workspace + cheap pointer branches**. None of them kept "every clone has full history". This is strong evidence for which ideas worked.
- Chunk-level content addressing (≈64 KB CDC) gives roughly 2x storage/transfer savings on iterated binaries in the one published benchmark; it also makes the server, not the user, the place where "large file" policy lives — no pointer files or `.gitattributes` needed in a native design.
- Hugging Face's migration path (keep the LFS pointer format, bridge old clients) is a practical lesson: a new system needs a Git-compatible facade to be adopted.
- Prolly trees show that content-defined chunking generalises from blobs to *sorted structured data* (directories, tables), giving diffs proportional to the change. A directory tree or metadata index stored this way avoids Git's rewrite-the-whole-tree-object cost for huge directories.
- Locking remains the unsolved piece even in Lore; an always-online system can offer leases/intent signals (who is editing what) rather than hard locks, which also suits many concurrent agents.

### Gaps
- No reliable sources found on restic/borg chunking parameters, DVC, Oxen, Perforce Helix streams, or the "Git is not a database" argument in this session; nothing cited for them.
- Diversion's storage architecture is not publicly documented in what I found.
- The AWS blog post on Lore's storage design would not render; Lore's chunking method (content-defined vs fixed) and backing store are unconfirmed.
- No independent benchmark of Xet, Lore or Diversion found; all numbers are the vendors' own.

## 7. Recent Git work on scale (2023–2026) and Git 3.0

### Takeaway
Git is still adding scale features (reftable, geometric maintenance, path-walk repacking, `git last-modified`, large-object promisors), and Git 3.0 will flip defaults to SHA-256 and reftable and require Rust — but as of late 2026 it has no fixed date, and none of this work changes the object model or adds chunking.

### Cited Findings
- Git 3.0 (LWN, 18 Sept 2026): defaults move to SHA-256 and reftable; Rust becomes mandatory to build Git; SHA-1/files-backend repositories stay fully supported. The December 2026 release was to be numbered 2.98 as a signal, 2.99 planned for April 2027 as a long-term-support release with 3.0 alongside it (reported from a Patrick Steinhardt talk; Junio Hamano had not formally announced). — [LWN, "Looking forward to Git 2.56 — and 3.0", 18 Sept 2026](https://lwn.net/SubscriberLink/1094575/2385e98583715c2b/)
- Git's own breaking-changes page says there is no planned release date for the breaking version yet. — [Git docs, BreakingChanges](https://git-scm.com/docs/BreakingChanges)
- SHA-256 has been non-experimental since Git 2.42 (2023); GitLab has supported SHA-256 repositories since 2024 and Forgejo supports them; GitHub did not as of Sept 2026, which blocks the transition. — [LWN, 18 Sept 2026](https://lwn.net/SubscriberLink/1094575/2385e98583715c2b/)
- Reftable has been optional since Git 2.45; Git 2.51 (Aug 2025) marked it as the 3.0 default for new repositories behind a build flag. — [LWN, 18 Sept 2026](https://lwn.net/SubscriberLink/1094575/2385e98583715c2b/); [GitLab, What's new in Git 2.51.0, 18 Aug 2025](https://about.gitlab.com/blog/what-s-new-in-git-2-51-0/)
- Conflict: a Sept 2026 article says SHA-256 is only the default when Git is built with `WITH_BREAKING_CHANGES`, still true in Git 2.55; some other sources describe it as already the default. — [DeployHQ, Sept 2026](https://www.deployhq.com/blog/git-3-0-on-the-horizon-what-git-users-need-to-know-about-the-next-major-release)
- Git 2.51 (Aug 2025): "path walk" object collection for repacking; cruft-pack handling changes. — [GitHub, Highlights from Git 2.51](https://github.blog/open-source/git/highlights-from-git-2-51/)
- Git 2.52 (Nov 2025): `git last-modified` (per-path last-touching commit, about 5.5x faster than `ls-tree` + `log` in GitHub's benchmark); `git maintenance` gained a "geometric" strategy. — [GitHub, Highlights from Git 2.52](https://github.blog/open-source/git/highlights-from-git-2-52/); [Git 2.52 release notes](https://www.kernel.org/pub/software/scm/git/docs/RelNotes/2.52.0.adoc)
- `git replay` (server-side rebase without a working tree) was still experimental in Git 2.53 and now updates refs itself in a transaction by default. — [Git 2.53 release notes](https://chromium.googlesource.com/external/gitster/git-htmldocs.git/+/4e52e762bc7809ce2cd375fcce650ca39efcf4e8/RelNotes/2.53.0.adoc)
- Large Object Promisors (design doc first shipped with Git 2.49, updated through 2.52): server offloads blobs above a size threshold to a separate promisor remote backed by object storage via a remote helper; a `promisor-remote` protocol-v2 capability advertises it at clone so clients fetch large blobs directly; no history rewrite needed to change the threshold. Old clients force the main server to proxy the blobs. — [Git docs, "Large Object Promisors"](https://git-scm.com/docs/large-object-promisors)

### Inferences
- Git's direction of travel confirms the pain points (ref storage, repack cost, large blobs, working-tree-free operations) but each fix is incremental and opt-in, and the LOP document rules out chunking and deduplication. The room for a new system is in the object model, not in more caches.
- `git replay` and `git last-modified` are both "do it on the server without a checkout" features — the kind of operation agents and forges need most.
- The SHA-256 transition has taken years and still waits on one forge; any new system should make its hash algorithm and formats versioned and negotiable from the start.

### Gaps
- Whether the December 2026 release actually shipped as 2.98 was not confirmed.
- bundle-URI status and adoption: no source found this session.
- Implementation status of the `promisor-remote` capability in released versions is unclear from the design doc alone.
- The final 28,000 characters of the LWN article (mostly comments) were not read.
