# Git's origin and why earlier version control systems lost to it

Research date: 24 December 2026. Quote provenance: quotations below were extracted from the cited pages through a summarising fetch tool that capped quotes at roughly 125 characters. They are short and should be checked against the source page before being published as verbatim. Community transcripts of the 2007 talk are not official.

## 1. What was the BitKeeper story, and how quickly was Git written?

### Takeaway
The kernel used proprietary BitKeeper from 2002 under a free-of-charge licence with non-compete strings. Andrew Tridgell's reverse-engineering of the wire protocol in early 2005 led BitMover to withdraw that licence, and Linus Torvalds had a self-hosting replacement within about four days of starting to code and a kernel-usable one in about ten.

### Cited Findings
- 1991–2002: kernel changes "were passed around as patches and archived files"; in 2002 the project began using BitKeeper, a proprietary DVCS — [Pro Git, "A Short History of Git"](https://git-scm.com/book/en/v2/Getting-Started-A-Short-History-of-Git)
- BitKeeper (Larry McVoy, BitMover) was designed with Linus's needs in mind. The free licence restricted developers from contributing to other version control systems, and the client sent commit metadata to BitMover's servers — [LWN, 2016 retrospective](https://lwn.net/Articles/686986)
- Early 2005: Andrew Tridgell reverse-engineered the BitKeeper wire protocol to build a compatible client; BitMover then withdrew the free licences for kernel developers and free-software projects — [LWN, 2016](https://lwn.net/Articles/686986)
- McVoy claimed Tridgell's client violated the licence's non-compete clause; Tridgell said he had never agreed to a licence — [InfoWorld](https://www.infoworld.com/article/2211030/linus-torvalds-bitkeeper-blunder.html) (search-result summary only; page not fetched)
- 6 April 2005, Linus's "Kernel SCM saga.." post to LKML: the conflict over BK usage had run "the last month or two"; "don't blame BitMover"; "I'm personally very happy with BK, and with Larry"; he names Monotone "the most viable alternative" and says "Don't bother telling me about subversion." He wants to keep BitKeeper's fine-grained changeset tracking and its submaintainer workflow — [LWN reprint of the LKML post, 6 Apr 2005](https://lwn.net/Articles/130681)
- Timeline: development began 3 April 2005; announced 6 April; self-hosting 7 April; first merge of multiple branches 18 April; 6.7 patches per second on the kernel tree by 29 April; Linux 2.6.12 released under Git on 16 June; maintenance handed to Junio Hamano 26 July; Git 1.0 on 21 December 2005 — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- Linus in 2025: "it was about 10 days until I could use it for the kernel", with thinking that began in late 2004; "even that version was superior to CVS" — [GitHub Blog, "Git turns 20: A Q&A with Linus Torvalds", 7 Apr 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus in 2025 on BitKeeper: "it was light years ahead of anything else I've tried"; the licence was "you can use this for open source, but you can't reverse engineer it" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus in 2007: BitKeeper was "the first source control system that I ever felt was worth using at all"; Git's flows borrow from it, but "I wanted to make it clear that it wasn't a BitKeeper clone" — [community transcript of the Google Tech Talk, May 2007](https://gist.github.com/dukeofgaming/2150263)
- Linus says he spent about four months on Git out of its 20 years and credits Junio Hamano and the other contributors — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/) (as summarised in search results)
- Mercurial (Matt Mackall) was written in the same weeks in response to the same event — [LWN, 2016](https://lwn.net/Articles/686986)
- BitKeeper itself was open-sourced under Apache 2 on 9 May 2016 — [LWN, 2016](https://lwn.net/Articles/686986)

### Inferences
- Git was an emergency replacement for one project's maintainer workflow, written by a filesystem developer in days. Its data model was settled before anyone designed a user interface, which fits the later split between a simple core and a hard-to-learn command set.
- "Ten days" understates the design time: Linus says the ideas date from late 2004, and three years on BitKeeper had already defined the workflow he wanted.
- Avoiding BitKeeper's licence trouble is one reason Git deliberately differs from BitKeeper internally while copying its workflow.

### Gaps
- The original LKML post on lore.kernel.org returned HTTP 403; the LWN reprint was used instead.
- Wikipedia gives 26 July 2005 for the hand-over to Junio; Junio says "the end of July 2005". These agree, but the primary mailing-list message was not fetched.
- I did not fetch Tridgell's or McVoy's own accounts, or LWN's April 2005 news reporting.

## 2. What explicit design goals did Linus state?

### Takeaway
The stated goals were speed, a distributed BitKeeper-like workflow, strong protection against corruption, and doing the opposite of CVS. Pro Git adds simple design, support for thousands of parallel branches, and efficient handling of kernel-sized projects.

### Cited Findings
- Design criteria: patching should take no more than three seconds; support a distributed, BitKeeper-like workflow; strong safeguards against corruption, accidental or malicious; and "Take the Concurrent Versions System (CVS) as an example of what *not* to do", making the opposite choice when in doubt — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- Pro Git's list: "Speed; Simple design; Strong support for non-linear development (thousands of parallel branches); Fully distributed; Able to handle large projects like the Linux kernel efficiently (speed and data size)" — [Pro Git](https://git-scm.com/book/en/v2/Getting-Started-A-Short-History-of-Git)
- 2007 talk, on CVS: "I did end up using CVS for 7 years at a commercial company, and I hate it with a passion"; Git takes a "'what would CVS never ever do'-kind of approach" — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2007, on distribution: "If you're not distributed, you are not worth using, it's that simple." A central repository creates a commit-access divide that distribution removes — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2007, on trust: "The whole point of being distributed is I don't have to trust you." He trusts a few maintainers who trust others, so authority spreads through a network of trust — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2007, on speed: "It's no longer doing the same thing faster, it's allowing you to work in a completely different manner." Merges should be fast enough that people merge often — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2007, on integrity: "you can verify the data you get back out is the exact same data you put in"; SHA-1 is a consistency check, not a security feature — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2007, on merging: "Branching is not the issue, merging is"; branches are "completely useless unless you merge them" — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- 2025, on the performance target: "I could apply a patch series in basically half a minute, even when it was like 50, 100 patches"; speed is "a quality-of-life thing" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- 2025: "I knew I needed it to be distributed, but it needed to be really, really stable"; "absolutely everything was protected by a really good hash"; "every repository is the same and equal" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- 2025: "I came at it from a file system person's standpoint"; "there's a fundamental core simplicity to the design and then there's the complexity of implementation" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)

### Inferences
- The performance target was defined by one operation: a maintainer applying a series of emailed patches. That is a human-in-the-loop, batch-of-patches workload, not many concurrent writers.
- "I don't have to trust you" describes a social model in which each human owns a repository and pulls by choice. Access control, identity and review were left out of the tool on purpose, and hosting services later added them.
- Usability and learnability were not among the stated goals.

### Gaps
- The exact wording and original source of the "three seconds" criterion and the "what not to do" line were taken from Wikipedia, not from the primary LKML or interview source.
- The singjupost and gist transcripts were not checked against the video.

## 3. What were the concrete technical failings of CVS and Subversion?

### Takeaway
CVS versioned individual files with no atomic multi-file commit, no renames and merges it could not repeat. Subversion fixed atomicity and renames but kept the central server and shipped without merge tracking until 1.5 in 2008, so it solved branching and not merging.

### Cited Findings
- Generations: first (RCS, SCCS) had no networking, one file at a time, locks only; second (CVS, SourceSafe, Subversion, TFS) had a central server and "Users must merge the current revisions into their work before they are allowed to commit"; third (Bazaar, Git, Mercurial) is distributed, changeset-based, and commits before merging — [Eric Sink, "Version Control by Example"](https://ericsink.com/vcbe/html/history_of_version_control.html)
- CVS commits could fail part-way through, and files in one commit got independently generated timestamps, so a date-based checkout could return half of a large change — [Simon Tatham, "Pros and Cons of Subversion over CVS"](https://tartarus.org/~simon/cvs-vs-svn.html) (search-result summary)
- Subversion's goals page: no part of a commit takes effect until the whole commit succeeds; revision numbers are per commit, not per file; CVS "only versions file contents" while Subversion versions directories, copies and renames; branches and tags are cheap copies taking "a small, constant amount of space" — [Subversion 1.1.1 project page](https://svn.apache.org/repos/asf/subversion/tags/1.1.1/www/index.html) (search-result summary)
- Linus, 2007: CVS can merge a branch only once before it loses track of what happened — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- Linus, 2007: "I see Subversion as being the most pointless project ever started"; its "CVS done right" slogan left it nowhere to go because, in his view, CVS cannot be done right — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- Linus, 2025: "SVN came around, but it's just CVS in another guise"; "SCCS is almost worse than CVS" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Subversion added merge tracking in 1.5 through the `svn:mergeinfo` property. The release notes call it "foundational", say merges can be slow, and require both client and server at 1.5 — [Subversion 1.5 release notes](https://subversion.apache.org/docs/release-notes/1.5.html)
- History-sensitive merging was an explicit non-goal of the 1.5 design, and mergeinfo could not represent merges across repository URLs — [Subversion merge-tracking design notes](https://svn.apache.org/repos/asf/subversion/trunk/notes/merge-tracking/design.html)
- A May 2005 mailing-list post argued that SVN "does not improve on CVS's rather poor across branch merging capabilities" — [haskell-cafe, 2 May 2005](https://mailman.haskell.org/archives/list/haskell-cafe@haskell.org/message/4NPSSWAPNWID256GZ5DN3XIPMVAUJYKS) (search-result summary)

### Inferences
- The central-server model made commit access a scarce privilege, which is a governance failing as much as a technical one. For a project with thousands of contributors and one integrator it could not work.
- Subversion optimised the cheap half (creating a branch) and left the expensive half (merging it back repeatedly) to the user until 2008, by which time Git and GitHub existed.
- Second-generation tools required network access for nearly every operation; Git's local history removed that cost.

### Gaps
- The Tatham, Subversion goals and haskell-cafe items are from search summaries; the pages were not fetched in full.
- I found no source in this pass for the Subversion 1.5 release date (I recall June 2008) or for performance numbers comparing CVS/SVN to Git.
- Perforce, ClearCase, Visual SourceSafe and GNU arch were not researched.

## 4. Why did Git beat Mercurial, Bazaar, Monotone and Darcs, and what role did GitHub play?

### Takeaway
The distributed systems of 2005–2008 were close in capability. Git won on a mix of raw speed, Linus's and the kernel's credibility, Android's corporate pull and above all GitHub's network effect; Linus himself attributes the outcome to network effects.

### Cited Findings
- Linus, 2025: "I think SCMs, there is a very strong network effect"; "the pain of having two different SCMs for two different projects to work on is just not worth it"; easy hosting followed from the design: "the whole design of Git is designed around making it easy to copy" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus, 2007: "Hg (Mercurial) is pretty good, but git is better"; on Monotone: "I tried it for a day and realized that I cannot use it" because of performance — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- Scott Chacon (GitHub cofounder) says Git beat Mercurial on "PR": Linus's Google talk gave it credibility, Android (1.0 in September 2008) pushed it into Google, Motorola, Qualcomm, Ericsson and Broadcom, and the Ruby community adopted GitHub early — [Chacon, "Why GitHub Actually Won"](https://blog.gitbutler.com/why-github-actually-won)
- December 2008: GitHub hosted about 27,000 public repositories against just over 1,000 on Bitbucket — [Chacon](https://blog.gitbutler.com/why-github-actually-won)
- Google Code added Mercurial in early 2009 and Git only in 2011; SourceForge added Git and Mercurial in early 2009; Bitbucket added Git in 2011; Google Code shut down in 2015 and pointed users to GitHub — [Chacon](https://blog.gitbutler.com/why-github-actually-won)
- GitHub made hosting user-centric instead of project-centric and favoured a pull model over a push model; before it, contributing meant generating patch files and uploading them to trackers such as Trac — [Chacon](https://blog.gitbutler.com/why-github-actually-won)
- An LWN commenter notes Git, Mercurial and Bazaar were close in mindshare and features, and Mercurial at one point seemed ahead with Python, Mozilla, OpenJDK and OpenOffice — [LWN comment thread](https://lwn.net/Articles/643648/) (search-result summary)
- Atlassian: Git's branching was long the "killer feature", while Mercurial recommended a clone per branch — [Atlassian, "Git vs. Mercurial: why Git?"](https://www.atlassian.com/blog/git/git-vs-mercurial-why-git) (search-result summary)
- Mozilla's tests found Git diffed large repositories about an order of magnitude faster than Mercurial and Bazaar — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- An Emacs developer's 2015 summary: Bazaar was too slow — [emacs-devel, Oct 2015](https://lists.nongnu.org/archive/html/emacs-devel/2015-10/msg02487.html) (search-result summary)
- Stack Overflow surveys: Git use rose from 69.3% in 2015 to 93.9% in 2022, with Subversion at 5.2% in 2022; an Eclipse survey had Git at 42.9% in May 2014 — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)

### Inferences
- Git did not win on usability; Mercurial was widely regarded as easier. It won because the hosting layer above it became the place where open source happened, and a version control system is only as useful as the number of collaborators who already use it.
- The hosting layer, not Git, supplied pull requests, review, identity, permissions and issues. Git's success therefore says less about its data model than adoption figures suggest.
- A successor has to interoperate with Git repositories and hosts to get past the same network effect. Linus's "two SCMs is not worth the pain" is the barrier to entry stated by the incumbent.

### Gaps
- No retrospective by a Mercurial, Bazaar, Monotone or Darcs developer was fetched. The evidence for why each lost is mostly from Git-side or forum sources, and Chacon is an interested party.
- Unverified from my background knowledge: Monotone pioneered SHA-1 content-addressed history and influenced Git's design; Darcs's patch theory suffered exponential-time merges in some conflict cases; Bazaar was tied to Canonical and Launchpad; Facebook and Mozilla used Mercurial at scale for years; GitHub launched publicly in April 2008. None was confirmed in this pass.
- Chacon's claim that Linus thinks GitHub was why Git won is second-hand.

## 5. Which core data-model decisions were driven by 2005 constraints or kernel-workflow needs?

### Takeaway
Git's model is a content-addressed filesystem of whole-tree snapshots with history as a hash-linked DAG, and nearly every choice traces to one of three things: a maintainer applying emailed patches fast, not trusting disks or servers, and refusing to record anything a later tool could infer.

### Cited Findings
- Snapshots, not per-file history: Git records whole directory-tree snapshots, and Linus rejected the idea of a file keeping its identity across revisions — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- Linus, 2007: "It never ever tracks a single file"; the unit of history is the whole project, which makes single-file history more expensive than in CVS — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- Renames: on 15 April 2005 Linus rejected recording rename and copy data in commits, because it ignores different paths to the same state, cannot be done well at commit time and freezes an imperfect algorithm into history. He proposed doing the analysis at search time, and wrote "any SCM that tries to track renames is fundamentally broken unless it does so for internal reasons" — [git mailing list, "Re: Merge with git-pasky II", 15 Apr 2005](https://public-inbox.org/git/Pine.LNX.4.58.0504150753440.7211@ppc970.osdl.org/)
- The cost of that choice: rename detection uses CPU every time history is read and can fail when a file is renamed and edited in one commit; the workaround is to commit them separately — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- The intended benefit, 2007: Git can "tell you the history of that function even across that move. Not a file move" — [2007 talk transcript](https://gist.github.com/dukeofgaming/2150263)
- Hash chain: a commit's ID depends on all history before it, so published history cannot be changed unnoticed — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- SHA-1 purpose: "SHA-1 hashes were never about the security. It was about finding corruption" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Branches: "A branch is essentially a reference to a single commit" — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- Packfiles: objects are first written as individual files, then periodically packed with delta compression; packs and their indexes carry SHA-1 checksums — [Wikipedia, "Git"](https://en.wikipedia.org/wiki/Git)
- Filesystem mindset: Linus compares the design to Unix, "everything is a process, everything is a file, you pipe things between things" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Scale target: "Able to handle large projects like the Linux kernel efficiently (speed and data size)" — [Pro Git](https://git-scm.com/book/en/v2/Getting-Started-A-Short-History-of-Git)

### Inferences
Assumptions of 2005 that the design bakes in, each drawn from the findings above:
- **The author is a human and the transport is email.** The benchmark was applying 50–100 patches in half a minute. Commits carry a free-text message and an author string, with no structured intent, provenance or machine-readable link to a task or test result.
- **One writer per working copy.** A repository has a single index and a single checked-out tree. Many agents working at once in one checkout was not a case anyone considered.
- **Storage is untrusted more than it is expensive.** Whole-file snapshots were chosen for integrity and simplicity, and packfile delta compression was added afterwards to recover space. Linus's motive for the hash was corruption detection on 2005 disks and mirrors.
- **No trusted server.** Every clone is equal and complete. Partial views, access control and server-side queries are absent from the core, which is why full clones of large histories are heavy.
- **Text source code is the content.** The kernel is C text. Diffs and merges are line-based, and large binaries were outside the kernel's needs.
- **Infer, don't record.** Renames, code movement and branch membership are not stored. A branch is a movable pointer with no identity or history of its own, so "which branch was this commit made on" has no answer once the pointer moves.
- **Kernel-sized was the upper bound.** The scale goal named the kernel, not a monorepo orders of magnitude larger.
- **The index exists for the integrator.** It served fast patch application and merge resolution for a maintainer, and later became the user-visible staging area.

The rename argument is the one most relevant to an agent-first design: Linus's objection was that commit-time tools were too weak to record intent well. An agent that performs a refactor knows the intent exactly, so the 2005 premise no longer holds for that case.

### Gaps
- No primary source was fetched for the index's original purpose, the choice of zlib and loose objects, the packfile design history, or line-based diff as a deliberate decision. The index and line-diff bullets above are my inferences and are labelled as such.
- I could not confirm from a primary source that disk or network cost drove any specific choice. The sources fetched point to integrity and speed, so the "expensive disk/network" premise in the brief is unconfirmed.
- Large-file and monorepo limits (LFS, partial clone, sparse checkout) were out of scope here and belong to the pain-points research.

## 6. What have Linus and Junio said in retrospect?

### Takeaway
Neither names a flaw in the core model. Linus regrets the churn SHA-1 caused and a detail of index sorting; Junio regrets a command-line syntax and says the index could be made hierarchical. Linus has not tried newer systems.

### Cited Findings
- Linus, 2025: "SHA-1 I regret in the sense that I think it caused a lot of pointless churn" (the SHA-256 transition) — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus, 2025: "I think I made a mistake in how the index file entries are sorted"; he calls such details "stupid" and says "All the complexities are elsewhere in the end" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus, 2025: he has not tried Pijul, Jujutsu or Piper, because "Git does everything that I need" — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/)
- Linus describes himself as a casual user of about five commands: merge, blame, log, commit and pull — [GitHub Blog, 2025](https://github.blog/open-source/git/git-turns-20-a-qa-with-linus-torvalds/) (as summarised in search results)
- SHA-1 remains Git's default 20 years on, with SHA-256 optional — [DevClass, 11 Apr 2025](https://devclass.com/2025/04/11/20-years-of-git-never-a-big-thing-for-me-says-inventor-linus-torvalds/) (search-result summary)
- Linus, 2007, credited Junio as the person who made Git "more approachable for mere mortals" — [The New Stack, 2025](https://thenewstack.io/linus-torvalds-reflects-on-20-years-of-git/) (search-result summary; page returned 403)
- Junio, 2020: joined about a week after the announcement, "very impressed by the simplicity of the design and the clarity of the code" — [GitHub Blog, "Celebrating 15 years of Git", 7 Apr 2020](https://github.blog/open-source/git/celebrating-15-years-of-git-an-interview-with-git-maintainer-junio-hamano/)
- Junio, 2020, on what he would change from 2005: "the command line should explicitly check for and forbid 'diff A..B' notation"; it "cannot be easily taken away, unfortunately" — [GitHub Blog, 2020](https://github.blog/open-source/git/celebrating-15-years-of-git-an-interview-with-git-maintainer-junio-hamano/)
- Junio, 2020: proudest of "rename and rewrite detection in the diff engine" and blame's cross-file line tracking; thinks internals such as a hierarchical index could be redone but would be disruptive; "I think the best features are yet to come" — [GitHub Blog, 2020](https://github.blog/open-source/git/celebrating-15-years-of-git-an-interview-with-git-maintainer-junio-hamano/)

### Inferences
- The creators' regrets are about encodings and syntax, not the model. Criticism of the model (user interface, large files, monorepo scale, lost branch identity, conflict handling) comes from users and from successor projects, so it has to be sourced elsewhere.
- Junio's remark that a bad syntax "cannot be easily taken away" and the long SHA-256 migration both show how costly it is to change a format or interface once millions depend on it. A new system should version its formats and hash algorithm from day one.
- Linus being a five-command user who has not tried alternatives means his satisfaction reflects the integrator role Git was built for, not the experience of other roles.

### Gaps
- I found no 2025 (20th-anniversary) interview in which Junio Hamano discusses what he would do differently; the most recent Junio source is from April 2020.
- The New Stack article returned HTTP 403, and the DevClass and GitLab anniversary pieces were not fetched.
- I found no statement from Linus or Junio about AI agents and version control in the pages read.
