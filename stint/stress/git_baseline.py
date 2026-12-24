#!/usr/bin/env python3
"""The same landing workload done with plain Git, for comparison.

Each simulated agent: make a worktree and branch, insert a token line, commit,
then land by rebasing onto main, running the check, and moving main with a
compare-and-swap (git update-ref new old). Conflicts are settled by keeping
both sides. This is the careful way to do it with Git; it is not a strawman.

usage: git_baseline.py <dir> [agents] [changes-per-agent] [check-ms]
"""
import os, random, shutil, subprocess, sys, threading, time, collections

ROOT = os.path.abspath(sys.argv[1])
AGENTS = int(sys.argv[2]) if len(sys.argv) > 2 else 12
CHANGES = int(sys.argv[3]) if len(sys.argv) > 3 else 40
CHECK_MS = int(sys.argv[4]) if len(sys.argv) > 4 else 0
FILES = 40
counts = collections.Counter()
lat = collections.defaultdict(list)
lock = threading.Lock()
ENV = dict(os.environ, GIT_AUTHOR_NAME="a", GIT_AUTHOR_EMAIL="a@example.com", GIT_COMMITTER_NAME="a", GIT_COMMITTER_EMAIL="a@example.com", GIT_EDITOR="true")


def git(cwd, *args, ok=(0,)):
    t = time.time()
    p = subprocess.run(["git", *args], cwd=cwd, env=ENV, capture_output=True, text=True)
    with lock:
        lat[args[0]].append(time.time() - t)
        if p.returncode not in ok:
            counts["git errors: " + (p.stderr.strip().split("\n")[0][:70] or args[0])] += 1
    return p.returncode, p.stdout.strip()


def settle(ws):
    for f in os.listdir(os.path.join(ws, "mod")):
        p = os.path.join(ws, "mod", f)
        text = open(p).read()
        if "<<<<<<< " not in text:
            continue
        out, mode, ours = [], None, []
        for line in text.splitlines(keepends=True):
            if line.startswith("<<<<<<< "): mode, ours = "ours", []
            elif line.startswith("=======") and mode: mode = "theirs"
            elif line.startswith(">>>>>>> ") and mode: mode = None
            elif mode == "ours": ours.append(line); out.append(line)
            elif mode == "theirs":
                if line not in ours: out.append(line)
            else: out.append(line)
        open(p, "w").writelines(out)


def agent(i):
    rng = random.Random(i)
    for n in range(CHANGES):
        t0 = time.time()
        br, ws = f"a{i}-{n}", os.path.join(ROOT, "wt", f"a{i}-{n}")
        if git(ROOT, "worktree", "add", "-q", "-b", br, ws, "main")[0] != 0:
            continue
        p = os.path.join(ws, f"mod/file{rng.randrange(FILES):02d}.txt")
        lines = open(p).readlines()
        lines.insert(rng.randrange(len(lines) + 1), f"TOKEN-{i:02d}-{n:04d}\n")
        open(p, "w").writelines(lines)
        git(ws, "commit", "-qam", f"change {i} {n}")
        landed = False
        for attempt in range(30):
            _, old = git(ROOT, "rev-parse", "refs/heads/main")
            rc, _ = git(ws, "rebase", "-q", old, ok=(0, 1))
            if rc != 0:
                with lock: counts["conflict rounds"] += 1
                settle(ws)
                git(ws, "add", "-A")
                if git(ws, "rebase", "--continue", ok=(0, 1))[0] != 0:
                    git(ws, "rebase", "--abort", ok=(0, 1, 128))
                    break
            if subprocess.run(["python3", "check.py"], cwd=ws).returncode != 0:
                break
            _, new = git(ws, "rev-parse", "HEAD")
            if git(ROOT, "update-ref", "refs/heads/main", new, old, ok=(0, 1, 128))[0] == 0:
                landed = True
                break
            with lock: counts["retries because main moved"] += 1
        with lock:
            counts["landed" if landed else "gave up"] += 1
            lat["whole change"].append(time.time() - t0)
        git(ROOT, "worktree", "remove", "--force", ws, ok=(0, 1, 128))
        git(ROOT, "branch", "-qD", br, ok=(0, 1))


shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "mod"))
for f in range(FILES):
    open(os.path.join(ROOT, f"mod/file{f:02d}.txt"), "w").writelines(f"file {f} line {k}\n" for k in range(200))
open(os.path.join(ROOT, "check.py"), "w").write("import os,sys,time\ntime.sleep(%f)\nsys.exit(1 if any('<<<<<<<' in open('mod/'+f).read() for f in os.listdir('mod')) else 0)\n" % (CHECK_MS / 1000))
git(ROOT, "init", "-q", "-b", "main"); git(ROOT, "add", "-A"); git(ROOT, "commit", "-qm", "init")
t = time.time()
ths = [threading.Thread(target=agent, args=(i,)) for i in range(AGENTS)]
[x.start() for x in ths]; [x.join() for x in ths]
wall = time.time() - t
git(ROOT, "checkout", "-q", "-f", "main")
body = "".join(open(os.path.join(ROOT, "mod", f)).read() for f in os.listdir(os.path.join(ROOT, "mod")))
tokens = [l for l in body.splitlines() if l.startswith("TOKEN")]
pct = lambda xs, p: sorted(xs)[min(len(xs) - 1, int(len(xs) * p))] * 1000
print(f"\n=== git: {AGENTS} agents x {CHANGES} changes, check takes {CHECK_MS} ms ===")
print(f"wall {wall:.1f}s   landed {counts['landed']}   {counts['landed'] / wall:.1f} landings/s   git commands {sum(len(v) for k, v in lat.items() if k != 'whole change')}")
for k, v in sorted(counts.items()): print(f"  {k:<74} {v}")
print(f"whole change (worktree to landed): p50 {pct(lat['whole change'], .5):.0f} ms  p95 {pct(lat['whole change'], .95):.0f} ms")
print(f"tokens on main: {len(tokens)} (distinct {len(set(tokens))}); landed {counts['landed']}")
size = sum(os.path.getsize(os.path.join(dp, f)) for dp, _, fs in os.walk(os.path.join(ROOT, ".git")) for f in fs)
print(f"stored: {size / 1e6:.1f} MB")
