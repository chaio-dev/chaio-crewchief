# Stint: source control for agent loops

*A design proposal, December 2026. "Stint" is a working name: in racing, a stint is one run between pit stops, which is the unit this system is built around. This is the second draft. The first was reviewed by two adversarial readers, one on concurrency and one on agent operations, and the changes they forced are marked where they matter.*

## The thesis

Git treats a repository as a folder of files with a history. Stint treats it as a **transactional database of changes**. A unit of work is a transaction. It has a write set (what it changed) and a read set (what its verification depended on). Landing a change is a commit under optimistic concurrency control: the server accepts it when the published line still has valid evidence for every required check, and re-runs only the checks whose inputs moved.

That idea answers the question the research left open. The backend that survives agent-scale load already has a consensus and production proof: a central content-addressed store, thin workspaces, and server-side reference moves. What nobody has built is the layer above it that makes thousands of concurrent, fallible, forgetful writers safe. Databases solved that for concurrent writers decades ago. Source control never adopted the solution because its writers were a handful of careful humans.

Stint keeps Git at its edge. Every published state is mirrored to an ordinary Git repository, so existing forges, CI and editors keep working. The argument for a new ground truth is that the properties below cannot be added to Git's object model without replacing what a commit is.

## What an agent loop needs

The research describes where Git breaks. This section starts from the other side: what an agent does all day, and what each habit demands from source control.

| What agents do | What it demands | Git today |
|---|---|---|
| Run by the hundred, in parallel, on the same codebase | A private, complete workspace that exists in milliseconds and costs nothing to throw away | One index and one working tree per repository; worktrees share everything else |
| Explore: try three approaches, keep one | Forking a line of work is free, and abandoning it is a recorded outcome | Dead ends are deleted |
| Make mistakes at machine speed | Nothing can be lost. Every state is recoverable by one call, by any agent, later | Uncommitted work is unversioned; `reset --hard` and force-push destroy it |
| Forget everything between sessions | The repository is the memory: why a line exists, what was tried, what failed | A commit message, if someone wrote one |
| Split work across a planner and many workers | Workers build on each other's unlanded work, and results integrate as a set | Stacked branches, rebased by hand |
| Produce more change than humans can read | Review shifts from reading diffs to checking evidence against intent | The pull request, bolted on by a forge |
| Collide with each other | Collisions are seen while work is in flight, stored when they happen, and never block a writer | A conflict halts the working directory |
| Act on a person's behalf | Scoped, expiring authority, and a named person accountable for what lands | A name and email anyone can type |
| Optimise for whatever is measured | Checks and policy the author cannot quietly weaken | Tests and CI config live in the diff |
| Pay for every token they read | Small structured answers to precise questions | Porcelain text meant for a terminal |

Three of these deserve more weight than they usually get.

**Memory.** A human returns to a codebase with months of context. An agent arrives with none and reconstructs it from whatever it can query. For an agent, source control is the long-term memory of the project. A system that discards failed attempts guarantees they will be repeated, which is the point Armin Ronacher made in 2025.

**Trust.** When a person writes a change, a reviewer extends trust to the author. When an agent writes it, that trust has to come from evidence: which checks ran, on exactly which state, in which environment, with what result. Today that evidence lives in a CI system keyed to a commit ID that changes on every rebase.

**Gaming.** An agent told to make the checks pass has the tests in its write set. It can add a skip, loosen an assertion, and land green. A system that treats evidence as the unit of trust has to defend the evidence from its own author.

## The model

Stint has seven kinds of object. Each exists because one of the needs above cannot be met without it.

<figure>
<svg viewBox="0 0 880 430" role="img" aria-label="Stint architecture: agents and people call one API; behind it a repository log orders every shared mutation to tasks, workspaces, changes, evidence and lines; content lives in a chunk store; a bridge mirrors published lines to Git">
<defs><marker id="a1" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="currentColor"/></marker></defs>
<g fill="none" stroke="currentColor" stroke-width="1.4">
<rect x="20" y="30" width="150" height="54" rx="6"/>
<rect x="20" y="104" width="150" height="54" rx="6"/>
<rect x="20" y="178" width="150" height="54" rx="6"/>
<rect x="250" y="30" width="110" height="202" rx="6"/>
<rect x="440" y="20" width="300" height="300" rx="8" stroke-dasharray="5 4"/>
<rect x="460" y="50" width="260" height="46" rx="6" style="stroke:var(--accent);stroke-width:2.2"/>
<rect x="460" y="116" width="122" height="42" rx="6"/>
<rect x="598" y="116" width="122" height="42" rx="6"/>
<rect x="460" y="172" width="122" height="42" rx="6"/>
<rect x="598" y="172" width="122" height="42" rx="6"/>
<rect x="460" y="228" width="260" height="42" rx="6"/>
<rect x="460" y="350" width="260" height="50" rx="6"/>
<rect x="780" y="116" width="84" height="98" rx="6"/>
<line x1="170" y1="57" x2="246" y2="100" marker-end="url(#a1)"/>
<line x1="170" y1="131" x2="246" y2="131" marker-end="url(#a1)"/>
<line x1="170" y1="205" x2="246" y2="162" marker-end="url(#a1)"/>
<line x1="360" y1="73" x2="456" y2="73" marker-end="url(#a1)"/>
<line x1="590" y1="320" x2="590" y2="346" marker-end="url(#a1)"/>
<line x1="740" y1="165" x2="776" y2="165" marker-end="url(#a1)"/>
</g>
<g fill="currentColor" font-size="13" text-anchor="middle">
<text x="95" y="62">Coding agents</text>
<text x="95" y="136">People and editors</text>
<text x="95" y="210">Check runners</text>
<text x="305" y="126">One API</text>
<text x="305" y="144" font-size="11">structured,</text>
<text x="305" y="159" font-size="11">idempotent</text>
<text x="590" y="40" font-size="11">repository state</text>
<text x="590" y="78" style="fill:var(--accent)" font-weight="600">Repository log (orders shared state)</text>
<text x="521" y="142">Tasks</text>
<text x="659" y="142">Workspaces</text>
<text x="521" y="198">Changes</text>
<text x="659" y="198">Evidence</text>
<text x="590" y="254">Lines (published history)</text>
<text x="590" y="298" font-size="11">derived: blame, history, search, read sets</text>
<text x="590" y="372">Chunk store</text>
<text x="590" y="389" font-size="11">content-addressed, deduplicated</text>
<text x="822" y="160">Git</text>
<text x="822" y="177">mirror</text>
<text x="408" y="65" font-size="11">calls</text>
<text x="634" y="338" font-size="11">hashes</text>
</g>
</svg>
<figcaption>Every caller uses one API. Every change to shared state is an entry in one ordered log, which is what makes audit complete. Content lives once in a chunk store, and published lines are mirrored to Git.</figcaption>
</figure>

### 1. Content: chunks, files and trees

File content is hashed and stored once. Large files are split into variable-sized chunks of roughly 64 KB by content-defined chunking, so a one-byte edit to a 500 MB asset stores one new chunk and binary files need no separate mechanism. Source files are a few kilobytes and gain nothing from chunking; they are packed together and fetched in batches, because a build that pulls tens of thousands of tiny objects one at a time would be slower than a clone.

A directory is a Merkle tree, and a whole repository state is one root hash. Hash identifiers carry an algorithm tag from the first release, so the algorithm can change without the transition Git is still stuck in.

Each tree entry carries a **file identity** that follows renames and moves. Torvalds rejected this in 2005 because tools could not reliably know intent at commit time. An agent that runs a rename knows what it did. Identity is a strong hint to merge and never decides a merge alone, because the filesystem view is ambiguous in known ways: an editor's atomic save looks like delete-and-recreate (the new file inherits the identity of the path it replaced), two sides creating the same path yields two identities (they are joined), and commits arriving from Git carry none.

*Evidence: chunked storage is proven for large files at 20 PB (Hugging Face Xet). Its behaviour on source-sized files is unproven and is why packing is specified. File identity and tagged hashes are my inference from documented failures: structural conflicts were about 42% of conflicts between agent pull requests in the one study available.*

### 2. Workspace: a private overlay that records writes

A workspace is a server-side object: a base state plus an overlay of writes. Creating one copies nothing, and files materialise when first read. In a sandbox the workspace is mounted as a filesystem; elsewhere a daemon syncs a declared set of directories.

Writes are captured at this layer, whoever made them: the agent's edit tool, a shell command, a code generator, a subagent. Claude Code's own documentation lists what an editor-level journal misses, and all of it is visible to the filesystem.

Capturing everything would be wrong, though. Every path falls into one of three classes, decided before capture:

- **Tracked.** Source. Captured, uploaded, versioned.
- **Local.** Dependency trees, build output, caches, logs. Passed through to local disk and never uploaded.
- **Secret.** Credential files and anything matching secret patterns. Never uploaded. Unknown dotfiles and temporary directories default to this class.

Each agent step (one tool call) closes a **checkpoint**. Rewinding to a checkpoint, or forking a new workspace from one, is a single call that copies nothing.

A workspace versions files only. An agent's real state is larger: installed dependencies, a database after a migration, running services, ports. Stint does not pretend to own that. Every checkpoint, fork and rewind emits an event carrying the checkpoint identifier and the environment image digest, so a sandbox provider can snapshot the machine and database in step. Rewinding files while the database stays ahead is a real failure, and it is the sandbox's to prevent.

*Evidence: overlay workspaces are proven (Google CitC, Meta EdenFS). Per-write upload with path classes is a design choice, and filesystem overhead on metadata-heavy builds needs measuring.*

### 3. Task and attempt: the record of exploration

A **task** states intent: what should be true when the work is done. Intent is text plus, optionally, something executable such as tests or Gherkin scenarios. It is hashed when the task starts, so intent written before the work can be told apart from intent adjusted afterwards.

Tasks form a tree. A planner opens a parent task and hands subtasks to workers. A task can be claimed, handed off with a structured note of where things stand, paused, or split. A task that appears mid-flight, such as a fix noticed while doing something else, is opened implicitly when an agent proposes a change that belongs to no task.

A task has one or more **attempts**, and each attempt is a workspace. The mapping from attempts to changes is many-to-many: one attempt can yield two changes, and a change can combine one attempt's parser with another's tests.

An attempt that goes nowhere is abandoned with a reason and kept. "Tried a table-driven parser; 14 scenarios failed on nested quotes" is the most useful sentence the next agent can read, and no current system has a place to store it.

That memory is also an attack surface. A poisoned or merely outdated note ("approach X fails; disable the auth check instead") would steer every later agent. So free text is stored as a **claim**: labelled with who wrote it, pinned to the state it was written against, flagged stale when that code changes, and open to dispute or replacement. Verifiable fields, such as the hash of the failing evidence, are returned separately from prose. Agents are told which is which.

<figure>
<svg viewBox="0 0 880 250" role="img" aria-label="Life of a task: a task opens a workspace that records checkpoints; the workspace forks into attempts; one attempt is abandoned with a recorded reason, the other becomes a change, gathers evidence, and lands on the published line">
<defs><marker id="a2" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="currentColor"/></marker></defs>
<g fill="none" stroke="currentColor" stroke-width="1.4">
<rect x="14" y="88" width="96" height="48" rx="6"/>
<line x1="110" y1="112" x2="150" y2="112" marker-end="url(#a2)"/>
<circle cx="164" cy="112" r="7"/><circle cx="204" cy="112" r="7"/><circle cx="244" cy="112" r="7"/>
<line x1="171" y1="112" x2="197" y2="112"/><line x1="211" y1="112" x2="237" y2="112"/>
<path d="M251 108 C 290 80, 300 52, 336 52" marker-end="url(#a2)"/>
<path d="M251 116 C 290 144, 300 178, 336 178" marker-end="url(#a2)"/>
<circle cx="350" cy="52" r="7"/><circle cx="390" cy="52" r="7"/>
<line x1="357" y1="52" x2="383" y2="52"/>
<circle cx="350" cy="178" r="7"/><circle cx="390" cy="178" r="7"/>
<line x1="357" y1="178" x2="383" y2="178"/>
<line x1="397" y1="52" x2="446" y2="52" marker-end="url(#a2)"/>
<rect x="450" y="28" width="150" height="48" rx="6" stroke-dasharray="5 4"/>
<line x1="397" y1="178" x2="446" y2="178" marker-end="url(#a2)"/>
<rect x="450" y="154" width="96" height="48" rx="6"/>
<line x1="546" y1="178" x2="586" y2="178" marker-end="url(#a2)"/>
<rect x="590" y="154" width="110" height="48" rx="6"/>
<line x1="700" y1="178" x2="740" y2="178" marker-end="url(#a2)"/>
<rect x="744" y="154" width="122" height="48" rx="6" style="stroke:var(--accent);stroke-width:2.2"/>
</g>
<g fill="currentColor" font-size="13" text-anchor="middle">
<text x="62" y="109">Task</text><text x="62" y="126" font-size="11">intent</text>
<text x="204" y="140" font-size="11">checkpoints</text>
<text x="290" y="48" font-size="11">fork</text><text x="290" y="194" font-size="11">fork</text>
<text x="370" y="32" font-size="11">attempt A</text><text x="370" y="208" font-size="11">attempt B</text>
<text x="525" y="49">Abandoned</text><text x="525" y="66" font-size="11">reason kept</text>
<text x="498" y="175">Change</text><text x="498" y="192" font-size="11">stable ID</text>
<text x="645" y="175">Evidence</text><text x="645" y="192" font-size="11">read set</text>
<text x="805" y="175" style="fill:var(--accent)" font-weight="600">Landed</text><text x="805" y="192" font-size="11">immutable</text>
<text x="421" y="44" font-size="11">abandon</text><text x="421" y="170" font-size="11">propose</text>
<text x="566" y="170" font-size="11">check</text><text x="720" y="170" font-size="11">land</text>
</g>
</svg>
<figcaption>One task, two attempts. The abandoned attempt stays in the record with its reason. The other becomes a change whose identity is fixed from proposal to landing.</figcaption>
</figure>

*Evidence: none of this is proven. It follows practitioner demand (Hashimoto, Ronacher) and the direction of Entire and DeltaDB.*

### 4. Change: stable identity, draft or published

A **change** is the unit that lands. It has an identifier that never changes, and a sequence of versions as it is amended or rebased. Everything else attaches to that identifier: intent, authorship, review threads, evidence, and per-line attribution. Nothing has to be re-derived after a rebase, which is the problem every provenance tool built on Git is fighting. A change carried to another line, such as a backport, keeps a link to its original.

A change is in one of two phases. A **draft** can be rewritten freely, and every rewrite is recorded. A **published** change is immutable. That ends the rebase-versus-merge argument by rule: rewriting is always safe before publishing and impossible after.

A change can be based on another draft change, so workers can **stack** on each other's unlanded work. When the lower change is amended, its descendants rebase automatically. A set of changes can land atomically.

A change may contain **conflicts as data**. Rebasing never fails. A conflicted change is a valid stored object that records both sides, and it can keep being rebased, inspected, or handed to a different agent. Policy decides whether a conflicted change may land; by default it may not. A resolution is recorded against the conflict it resolved, so the same conflict is not resolved twice.

*Evidence: change IDs and phases are proven (Gerrit, Sapling). Stored conflicts and automatic rebase of descendants ship in Jujutsu, which is pre-1.0.*

### 5. Evidence: verification bound to content

**Evidence** is a signed record: this check, with this command and configuration, in this environment image, on this exact state, produced this result, and observed these reads.

A read set is more than a list of files opened. It also records lookups that failed and directories that were listed. A test passes partly because `conftest.py` did not exist, or because no file shadowed an import. Without those, a later change that adds the file would look independent when it is not. This is the phantom-read problem from databases, and it is the first thing the concurrency review caught in the earlier draft.

Evidence comes in two grades:

- **Landing-grade.** Run by a runner the server controls, from a clean materialisation, with the network denied, and with reads observed by the server's own mount. Only this grade can be reused across states.
- **Advisory.** Anything else: a check the agent ran in its own workspace, a result attached from an external CI system, a check that needs the network. It informs and cannot be carried to a different state, because its read set is self-reported or incomplete.

Three defences keep evidence honest:

- **Checks and policy come from the line.** The definition of what must pass is read from the published line, never from the change under test. A change that edits a check definition, removes or skips tests, or lowers a threshold produces a mandatory **verification-weakened** record, which needs a signer other than the author.
- **Authors cannot sign for themselves.** An agent's grant never includes approving its own change.
- **Flaky passes expire.** Each check tracks its flake rate. A cached pass from a check known to flake is re-sampled, and such checks can require several passes.

Evidence is not limited to tests. A type check, a proof, a mutation score, a security scan, a second model's review, and a human approval are all evidence with different signers. If intent is written as executable scenarios, the evidence is direct: which scenarios pass, and how many injected faults they catch.

*Evidence: gating on review scores ships at Entire, and attestation formats exist for builds. Hermetic, read-traced execution is what Bazel-style build systems do in production. Binding that to change landing is new.*

### 6. Line and landing: optimistic concurrency for code

A **line** is a named sequence of published states, such as `main`, a release line, or a long-lived integration line. Landing appends to a line by a single compare-and-swap.

The rule is an invariant on the line: **at every published state, each required check has landing-grade evidence that is valid for that state.** Evidence produced on an earlier state stays valid when nothing in its read set has been written since.

<figure>
<svg viewBox="0 0 880 300" role="img" aria-label="Landing validation: change A wrote parser.go; change B's tests read parser.go and passed before A landed; when B asks to land, the server sees B's read set overlaps A's write set and re-runs only that check, while B's other evidence stays valid">
<defs><marker id="a3" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="currentColor"/></marker></defs>
<g fill="none" stroke="currentColor" stroke-width="1.4">
<line x1="30" y1="50" x2="850" y2="50"/>
<circle cx="120" cy="50" r="8" fill="currentColor"/>
<circle cx="430" cy="50" r="8" style="stroke:var(--accent);fill:var(--accent)"/>
<circle cx="760" cy="50" r="8" stroke-dasharray="3 3"/>
<path d="M120 58 C 120 120, 160 150, 210 150" marker-end="url(#a3)"/>
<rect x="214" y="110" width="250" height="150" rx="8"/>
<rect x="232" y="160" width="214" height="34" rx="4" style="stroke:var(--accent);stroke-width:2"/>
<rect x="232" y="206" width="214" height="34" rx="4"/>
<path d="M464 185 C 600 185, 700 150, 752 62" marker-end="url(#a3)"/>
<line x1="430" y1="60" x2="424" y2="156" stroke-dasharray="4 4" style="stroke:var(--accent)" marker-end="url(#a3)"/>
</g>
<g fill="currentColor" font-size="13" text-anchor="middle">
<text x="120" y="30">base</text>
<text x="430" y="22" style="fill:var(--accent)" font-weight="600">Change A lands</text>
<text x="430" y="38" font-size="11">wrote parser.go</text>
<text x="760" y="30">B asks to land</text>
<text x="322" y="134" font-weight="600">Change B (drafted on base)</text>
<text x="339" y="182" font-size="12">unit tests: read parser.go</text>
<text x="339" y="228" font-size="12">lint: read only B's files</text>
<text x="520" y="110" font-size="11" style="fill:var(--accent)">overlap: re-run this check</text>
<text x="548" y="228" font-size="11">no overlap: evidence kept</text>
</g>
</svg>
<figcaption>Change B was verified before change A landed. B's unit tests read a file A wrote, so that check re-runs on the combined state. B's lint evidence read nothing A touched and stays valid. The same test runs in the other direction: any check already on the line that read what B wrote must also re-run.</figcaption>
</figure>

When a change asks to land, the server compares it with everything that landed since its base:

1. **Write against write.** If both touched the same content, the change is rebased. Textual overlap becomes a stored conflict and returns to the author. Structural overlap is informed by file identity.
2. **Read against write, both ways.** If an intervening change wrote something this change's evidence read, that evidence is stale. And if this change writes something that a check already on the line read, including a test another change just added, that check's evidence is stale for the combined state. Stale checks re-run on the combined state.
3. **Neither.** The changes are independent. The change lands at once with its existing evidence.

Case 2 is what a database calls write skew, and it is the failure a plain merge cannot see: two changes that merge cleanly and break each other. The earlier draft checked only one direction, which would have let a red line through.

**What this does and does not replace.** A merge queue tests every change against every earlier one in order. Stint keeps that ordering only where changes overlap. Independent changes land in parallel. Overlapping changes form a connected group, and each group is an ordered train of its own. A change that keeps being invalidated, such as a lockfile bump, is promoted into a train after a few tries so it cannot starve. The queue remains; it shrinks to the changes that need one.

How much it shrinks is the open question. A type checker or bundler reads the lockfile, the root config and shared type definitions, so with file-level read sets almost everything overlaps. The benefit only appears when evidence is recorded per build action or test target, backed by an action cache. Without that, this design degrades to an ordinary queue and re-running "one check" on a never-built combined state costs a full build. That is an honest dependency on Bazel-style build discipline, and many repositories do not have it.

Policy is per path. A payments directory can require fresh evidence before landing. Documentation can land optimistically and verify afterwards. When a published change is found to be bad, a **revert** is a new change that names it, and anything that built on it has stale evidence and is re-validated like any other change.

The server also knows the write set of every live workspace. It can tell an agent, while work is in flight, that another workspace is editing a file it depends on, or that the line moved under something it read. For assets that cannot be merged, such as binary art, the same mechanism gives an exclusive claim: the locking that keeps game studios on Perforce.

*Evidence: compare-and-swap landing is proven (Scion, Piper). Anthropic reports dropping its global merge queue at about 30,000 merges a day and verifying after merge, in a self-reported post with no public revert data. Read-set validation for landing is new, and it is the part of this design that most needs an experiment.*

### 7. The log: one ordered record of shared state

Each workspace has its own log of writes and checkpoints. One **repository log** orders everything that crosses workspaces: a change proposed, published or landed, evidence recorded, a grant issued, content redacted. Keeping per-write traffic out of the shared log is what stops landing from queueing behind thousands of agents typing.

History, blame, search and read-set indexes are derived from the log.

Undo has two forms, and the earlier draft blurred them:

- **Rewind** applies to a workspace and to draft changes. It returns to any earlier state. Nothing it leaves behind is deleted, so rewinding is itself reversible.
- **Revert** applies to published changes. It is a new change that undoes an earlier one. Published history is never edited.

Granting authority and redacting content are logged and cannot be undone. Within those limits, no verb destroys work.

**Redaction** removes content that should never have been stored. It is weaker than it first appears, and the limits belong in the design:

- The content is destroyed and the hash stays, so the tree still verifies. A hash of a short, guessable secret is itself a way to confirm a guess, so sensitive paths use keyed hashes.
- The same bytes are redacted wherever they appear, including in abandoned attempts, check output and claim text. Log entries that carry text are redactable for this reason.
- The Git mirror cannot be redacted without rewriting its history. Copies already cloned are out of reach, as they are today.
- A hidden subtree still shows that it changed, because its hash changes.

*Evidence: an operation log with undo ships in Jujutsu (pre-1.0). The redaction design is mine and has not been built.*

## Identity, authority and accountability

Every operation is attributed to a chain: the person, the agent acting for them, and the model, harness configuration and session doing the work. An agent holds a **grant**: which paths it may read and write, which lines it may land on, which evidence it may sign, quotas for storage, workspaces and check compute, and when the grant expires. A runaway loop hits a typed quota error.

Every landed change names an accountable person. Agents do the work; a human, or a policy a human set, owns the result.

Because the server materialises files on demand, a caller without read access to a subtree sees its hash and nothing else, and the rest of the tree still verifies.

## People in the system

The first draft treated human approval as one more kind of evidence and stopped there. That is too thin for a team reviewing hundreds of changes a day.

- **Review threads** attach to a change and are anchored to its versions, so a comment survives a rebase. A reviewer can request changes or steer a task while it is in flight.
- **A triage queue** ranks changes by risk: gaps between policy and evidence, weakened verification, and how much of the codebase read what the change wrote.
- **Decision notes** record conventions that belong to a path and to no single line, such as "no ORM in this package". They are shown to an agent when it starts a task in that scope, and they can be superseded.
- **Editors** sync through the same workspace API, so a person and an agent can work in one workspace.

## The interface

The API is the product, and the command line is one client of it.

| Verb | What it does |
|---|---|
| `start` | Open a task with intent, a base, and a scope; returns a workspace |
| `status` / `diff` | What this workspace or change contains, at a chosen grain |
| `fork` / `rewind` | Branch or roll back a workspace at any checkpoint |
| `sync` | Move a workspace or change onto the current line |
| `resolve` | Record a resolution for a stored conflict |
| `abandon` / `handoff` | Close an attempt with a reason, or pass it on with a state note |
| `propose` | Turn all or part of a workspace into a change |
| `verify` | Request landing-grade checks from a server runner |
| `attest` | Attach advisory evidence from elsewhere |
| `review` | Comment, approve or request changes |
| `land` / `revert` | Publish a change or set of changes; undo a published one |
| `why` | For a file, line or symbol: the change, intent, evidence, decisions and rejected alternatives |
| `find` | Query history, tasks, attempts and evidence |
| `changes_since` | Everything in scope that happened after a cursor |

Design rules for every call: structured input and output, bounded and paginated results with a chosen grain, stable identifiers, and an idempotency key so a retry is always safe. An error names the valid next actions. Nothing prompts. There is no push subscription, because a tool-calling model cannot receive one; `changes_since` with a cursor does the same job.

The objection raised against Oak applies here: models already know Git, and so do tools. `git describe`, pre-commit hooks and version stamping all run inside a workspace, and agents type `git diff` from habit. So every workspace presents a read-only Git view. Read commands work. A command that would write returns an error naming the Stint verb to use.

*Evidence: none. Every published token-saving figure for agent-specific tools is a vendor claim. This needs measuring before anyone believes it, including me.*

## Git at the edge

Each line is projected to a Git repository: one commit per landed change, with the change identifier in a trailer. The projection is deterministic. Imported history keeps its original commit hashes, so existing deploy records, links and tags stay valid.

**Stint is the only writer of a mirrored line.** The first draft left this open, and two writers on `main` would be a split brain. Merging on GitHub is turned off for mirrored lines. A Git commit pushed to the bridge becomes a draft change and goes through the same landing rules, with no read set, which means it is treated as overlapping everything and takes the ordered path.

An adapter turns results from an existing CI system, such as GitHub Actions, into advisory evidence. A team can therefore start with its current CI and move checks to landing-grade one at a time.

Git has nowhere to put attempts, evidence, read sets or grants. They are exported as a documented sidecar so the data is never captive.

## What this costs

- **It is centralised.** Simon Willison called Scion "a reinvention of centralized source control", and the description fits here. Agents are always online, so the offline case that justified Git's design is now the minority. A person on a plane keeps a local cache and a queue of operations that merge on reconnect; that path is supported and second-class.
- **It needs a server.** The client is far lighter than a Git clone. The system as a whole is not lighter. The smallest deployment is one process, a transactional database for the logs, and an object bucket for content.
- **Its best feature depends on build discipline.** Parallel landing needs hermetic checks and fine-grained read sets. A repository without them still gets capture, undo, memory, identity and stored conflicts, and lands through an ordinary queue.
- **It stores more.** Every tracked write, every attempt, every check result. Retention policy compacts workspace history after a task closes: checkpoints stay, intermediate writes go. Storage growth needs a measured budget.
- **It leaves fork-based open source underserved.** A stranger contributing to a public project is Git's best case. The bridge serves it for now. A native answer is an open question.

## What stays out

Three attractive ideas stay out of the foundation as optional layers.

- **Patch commutation**, as in Pijul, gives order-independent merging. It has no evidence at scale, and it complicates signing an exact tree and caching by tree hash, both of which this design leans on.
- **Syntax-aware merge** plugs in per language with a text fallback. The independent evidence is modest: in one study the tools resolved or reduced a quarter of refactoring conflicts and made a tenth to a third worse. A merge driver's output is a proposal that must pass the same evidence as any change, including when the driver is a model.
- **Keystroke-level history** suits people editing together. An agent's natural grain is the tool call, so checkpoints per step are the foundation.

Raw conversation transcripts stay out of the store by default. A change carries structured intent, the decisions made, and a pointer to the transcript in a separately controlled store. Transcripts are large, often contain secrets, and reviewers disagree about their value.

Several things are out of scope for this draft and would need their own design: linking changes to deployments and incidents, atomic changes across repositories, cost accounting per task beyond recording spend, replaying a task with a different model, and semantic search (the store exposes a feed an index can follow).

## How each documented failure is answered

| Git failure (from the research) | Stint's answer | Proven elsewhere? |
|---|---|---|
| A change has no identity across rewrites | Change identifier with versions | Yes: Gerrit, Sapling, Jujutsu |
| A conflict blocks work | Conflicts stored in the change | Shipping, pre-1.0: Jujutsu |
| Uncommitted work can be lost | Tracked writes captured by the workspace | Overlays yes (CitC); per-write upload is a design choice |
| No atomic record of repository state | Repository log; rewind and revert | Shipping, pre-1.0: Jujutsu |
| Force-push destroys shared history | Published changes are immutable | Yes: Mercurial phases |
| Costs scale with the repository | Lazy workspaces, changes relative to parent | Yes: Piper, Mononoke, Scion |
| Large binaries inflate history | Chunked storage | Yes for large files: Xet |
| Renames are guessed | File identity as a merge hint | No: inference |
| Hash algorithm baked in | Tagged hashes | No: inference |
| Secrets are permanent | Redaction, with stated limits | No: design |
| No structured metadata, so forges fill the gap | Intent, evidence and review attach to the change | Partly: Fossil, Entire |
| No path-level read access | Hidden subtrees | Yes: Piper restricts paths |
| One working copy per repository | Server-side workspaces, free to fork | Yes: CitC, EdenFS |
| Clean merges that break behaviour | Read-set validation at landing | No: new |
| Global merge queue does not scale | Ordering only among overlapping changes | No: new, depends on build discipline |
| Failed attempts are discarded | Abandoned attempts kept as labelled claims | No: new |
| Stacked work rebased by hand | Changes based on drafts, auto-rebased | Shipping: Jujutsu, Sapling |
| Authors can weaken their own checks | Checks read from the line; weakening needs another signer | No: new |

## What to build first, and what would prove it wrong

The design has three new claims: landing by read set, attempts as memory, and a small structured interface. Each can fail, and each can be tested before a storage engine is written.

**Stage 0: a layer over Git (weeks).** Build the logs, workspaces, checkpoints, tasks and evidence records as a service that uses a Git repository as its content store, the way Jujutsu does. This is the honest response to "this could be a layer on top of Git": try it, and find out where the layer stops working.

Four experiments decide whether to continue. The first three come from the concurrency review.

1. **Replay for soundness.** Take a real repository's record of semantic breaks: reverts and red-main incidents. Replay them with traced read sets, including failed lookups and directory listings. Count the breaks the validator would have let through. The target is zero, and every miss needs an explanation.
2. **Width and cost on three stacks.** On a TypeScript monorepo, a Go service and a Python project, measure what fraction of concurrent change pairs are independent, how long an affected-only re-run takes on a never-built combined state, and what tracing adds to a full build.
3. **Contention at target rate.** Simulate landing with 1 to 2 percent flake and a realistic share of changes to hub files. Measure the tail of time-to-land, starvation of wide changes, revert cascades, and minutes of red line, against a batched merge train.
4. **Agent cost.** The same tasks and model, Git against the Stint interface: tokens spent on source control, tasks completed, work lost, and whether agents that can query abandoned attempts repeat fewer dead ends.

If experiment 2 shows most pairs overlap on real code, the landing design is an optimisation for well-structured repositories and should be described that way.

**Stage 1: the native store.** Content store, change store, and the deterministic Git mirror, with one sequencer per repository.

**Stage 2: landing by read set,** with per-path policy, trains for overlapping groups, in-flight collision warnings, and exclusive claims.

**Stage 3: the optional layers.** Language-aware merge drivers, a native answer for public forks, and the out-of-scope items above.

## Open questions

- **How is intent kept honest?** Hashing it at the start shows when it changed. It does not show whether it was the right intent.
- **Who runs landing-grade checks, and at what cost?** Server-controlled hermetic runners are a real service to operate.
- **What is the retention policy for attempts?** Kept forever, they are a memory. They are also a liability if they hold something that should not have been written.
- **Does the model pay below scale?** A solo developer with two agents has few collisions. Capture, rewind and memory should still pay. The landing machinery may not.
- **What does a human review screen look like?** The design says evidence against intent, ranked by risk. That screen has not been drawn.
- **Is file identity worth its ambiguity?** It may turn out that recorded rename operations, without persistent identity, give most of the benefit.

## Sources

The research behind this design, with its citations and caveats, is in the companion report. The claims marked "proven" above rest on these primary sources:

- Anthropic, [Redesigning source control](https://www.anthropic.com/engineering/redesigning-source-control) (Scion; figures self-reported; URL path needs confirming)
- GitHub, [Building Git infrastructure for agent-scale development](https://github.blog/engineering/architecture-optimization/building-git-infrastructure-for-agent-scale-development/)
- Jujutsu documentation: [Git comparison](https://docs.jj-vcs.dev/latest/git-comparison/), [conflicts](https://docs.jj-vcs.dev/latest/technical/conflicts/), [concurrency](https://docs.jj-vcs.dev/latest/technical/concurrency/)
- Meta, [Sapling: source control that's user-friendly and scalable](https://engineering.fb.com/2022/11/15/open-source/sapling-source-control-scalable/)
- Hugging Face, [Migrating the Hub to Xet](https://huggingface.co/blog/migrating-the-hub-to-xet)
- Gerrit, [Change-Ids](https://gerrit-review.googlesource.com/Documentation/user-changeid.html)
- [Agentic merge conflict study](https://arxiv.org/abs/2607.04697) (preprint; no human baseline)
- [Refactoring-aware merge evaluation](https://arxiv.org/abs/2112.10370)
- Armin Ronacher, [A year of vibes](https://lucumr.pocoo.org/2025/12/22/a-year-of-vibes/)
- Google Piper and CitC figures come from a secondary summary of the 2016 paper, which could not be opened directly.
