#!/usr/bin/env python3
"""Scripted swarm: many simulated agents hammer one stint repository.

Each agent loops over random actions (change, abandon, fork, rewind, revert,
undo, read). Every landed change inserts a unique token line, so at the end
the script can prove that no landed work was lost, nothing reverted survived,
and the stored data is intact.

usage: swarm.py <stint-binary> <dir> [agents] [actions-per-agent] [check-ms] [seed]
"""
import json, os, random, shutil, subprocess, sys, threading, time, collections, statistics

BIN, ROOT = sys.argv[1], os.path.abspath(sys.argv[2])
AGENTS = int(sys.argv[3]) if len(sys.argv) > 3 else 12
ACTIONS = int(sys.argv[4]) if len(sys.argv) > 4 else 40
CHECK_MS = int(sys.argv[5]) if len(sys.argv) > 5 else 0
SEED = int(sys.argv[6]) if len(sys.argv) > 6 else 1
FILES = 40

lat = collections.defaultdict(list)       # command -> [seconds]
timeline = []                             # (t, command, seconds)
counts = collections.Counter()
unexpected = []
present, absent = set(), set()
lock = threading.Lock()
T0 = time.time()


def stint(agent, cwd, *args, expect=(0,)):
    env = dict(os.environ, STINT_HUMAN="swarm", STINT_AGENT=agent)
    t = time.time()
    p = subprocess.run([BIN, *args, "--json"], cwd=cwd, env=env, capture_output=True, text=True)
    dt = time.time() - t
    try:
        data = json.loads(p.stdout) if p.stdout.strip() else {}
    except Exception:
        data = {"ok": False, "error": "unparseable output: " + p.stdout[:300] + p.stderr[:300]}
    with lock:
        lat[args[0]].append(dt)
        timeline.append((t - T0, args[0], dt))
        if p.returncode not in expect:
            unexpected.append((agent, args, p.returncode, (data.get("error") or p.stderr)[:400]))
    return p.returncode, data


def insert_token(path, rng, token):
    with open(path) as f:
        lines = f.readlines()
    lines.insert(rng.randrange(len(lines) + 1), token + "\n")
    with open(path, "w") as f:
        f.writelines(lines)


def settle(ws):
    """Settle conflicts the way a careful agent would here: keep both sides."""
    n = 0
    for dp, dn, fn in os.walk(ws):
        for name in fn:
            p = os.path.join(dp, name)
            try:
                text = open(p).read()
            except Exception:
                continue
            if "<<<<<<< " not in text:
                continue
            out, mode = [], None
            ours, base, theirs = [], [], []
            for line in text.splitlines(keepends=True):
                if line.startswith("<<<<<<< "):
                    mode, ours, base, theirs = "ours", [], [], []
                elif line.startswith("||||||| ") and mode:
                    mode = "base"
                elif line.startswith("=======") and mode:
                    mode = "theirs"
                elif line.startswith(">>>>>>> ") and mode:
                    # Read the ancestor: a line one side removed stays removed,
                    # a line either side added is kept.
                    out += [l for l in theirs if l in base and l in ours or l not in base]
                    out += [l for l in ours if l not in base and l not in theirs]
                    mode = None
                elif mode == "ours":
                    ours.append(line)
                elif mode == "base":
                    base.append(line)
                elif mode == "theirs":
                    theirs.append(line)
                else:
                    out.append(line)
            open(p, "w").writelines(out)
            n += 1
    return n


def land(agent, ws, tokens):
    """Land, settling conflicts as they come. Returns the change id or None."""
    for _ in range(6):
        rc, d = stint(agent, ws, "land", expect=(0, 1))
        if rc == 0:
            with lock:
                counts["landed"] += 1
                present.update(tokens)
            return d.get("change")
        err = d.get("error", "")
        if "conflict" in err:
            with lock:
                counts["conflict rounds"] += 1
            settle(ws)
            continue
        with lock:
            counts["land refused: " + err.split("\n")[0][:60]] += 1
        return None
    return None


def start(agent, rng, tag):
    rc, d = stint(agent, ROOT, "start", f"{agent} {tag} {rng.randrange(10**9)}")
    return d.get("path") if rc == 0 else None


def edit(ws, rng, token, shared=False):
    for _ in range(rng.choice([1, 1, 2])):
        insert_token(os.path.join(ws, f"mod/file{rng.randrange(FILES):02d}.txt"), rng, token)
        token = token + "'"  # second insert gets a distinct line
    if shared:
        with open(os.path.join(ws, "LEDGER.md"), "a") as f:
            f.write(f"- {token}\n")


def agent_loop(i):
    agent = f"agent-{i:02d}"
    rng = random.Random(SEED * 1000 + i)
    mine = []  # (change id, tokens)
    for n in range(ACTIONS):
        token = f"TOKEN-{i:02d}-{n:04d}"
        r = rng.random()
        if r < 0.62:                                   # plain change
            ws = start(agent, rng, "change")
            if not ws: continue
            before = set(open(os.path.join(ws, "LEDGER.md")).read().split())
            edit(ws, rng, token, shared=rng.random() < 0.3)
            toks = tokens_in(ws, i, n)
            ch = land(agent, ws, toks)
            if ch: mine.append((ch, toks))
        elif r < 0.70:                                 # abandon with a reason
            ws = start(agent, rng, "dead end")
            if not ws: continue
            edit(ws, rng, token)
            stint(agent, ws, "abandon", "-m", "measured slower than the baseline")
            with lock: counts["abandoned"] += 1; absent.add(token)
        elif r < 0.75:                                 # two attempts, keep one
            ws = start(agent, rng, "two ways")
            if not ws: continue
            rc, d = stint(agent, ws, "fork")
            alt = d.get("path")
            edit(ws, rng, token)
            if alt:
                edit(alt, rng, token + "-ALT")
                stint(agent, alt, "abandon", "-m", "the other attempt was simpler")
                with lock: counts["forked"] += 1; absent.add(token + "-ALT")
            toks = tokens_in(ws, i, n)
            ch = land(agent, ws, toks)
            if ch: mine.append((ch, toks))
        elif r < 0.81:                                 # make a mess, rewind
            ws = start(agent, rng, "rewind")
            if not ws: continue
            edit(ws, rng, token)
            rc, d = stint(agent, ws, "save", "-m", "good")
            good = d.get("checkpoint")
            for f in os.listdir(os.path.join(ws, "mod"))[:5]:
                open(os.path.join(ws, "mod", f), "w").write("GARBAGE-%s\n" % token)
            os.remove(os.path.join(ws, "LEDGER.md"))
            stint(agent, ws, "status")
            stint(agent, ws, "rewind", good)
            with lock: counts["rewound"] += 1; absent.add("GARBAGE-" + token)
            toks = tokens_in(ws, i, n)
            ch = land(agent, ws, toks)
            if ch: mine.append((ch, toks))
        elif r < 0.88 and mine:                        # revert one of my landed changes
            ch, toks = mine.pop(rng.randrange(len(mine)))
            rc, d = stint(agent, ROOT, "revert", ch, expect=(0, 2))
            ws = d.get("path")
            if rc in (0, 2) and ws:
                if d.get("conflicts"):
                    stint(agent, ws, "abandon", "-m", "revert conflicted; leaving the change in")
                    mine.append((ch, toks))
                else:
                    rc2, d2 = stint(agent, ws, "land", expect=(0, 1))
                    if rc2 == 0:
                        with lock:
                            counts["reverted"] += 1
                            present.difference_update(toks); absent.update(toks)
                    else:
                        stint(agent, ws, "abandon", "-m", "revert could not land")
                        mine.append((ch, toks))
        elif r < 0.93:                                 # land, then undo it at once
            ws = start(agent, rng, "undo")
            if not ws: continue
            edit(ws, rng, token)
            toks = tokens_in(ws, i, n)
            ch = land(agent, ws, toks)
            if ch:
                rc, d = stint(agent, ROOT, "undo", expect=(0, 1))
                if rc == 0:
                    with lock:
                        counts["undone"] += 1
                        present.difference_update(toks); absent.update(toks)
                    stint(agent, ws, "abandon", "-m", "undone on purpose")
                else:
                    with lock: counts["undo refused (others had picked it up)"] += 1
                    mine.append((ch, toks))
        else:                                          # read-only questions
            stint(agent, ROOT, rng.choice(["log", "tasks", "workspaces", "ops"]))
            stint(agent, ROOT, "why", f"mod/file{rng.randrange(FILES):02d}.txt:{rng.randrange(1, 50)}", expect=(0, 1))
            stint(agent, ROOT, "find", "slower")


def tokens_in(ws, i, n):
    """The exact token lines this action added (read back from the workspace)."""
    prefix = f"TOKEN-{i:02d}-{n:04d}"
    found = set()
    for f in os.listdir(os.path.join(ws, "mod")):
        for line in open(os.path.join(ws, "mod", f)):
            if line.startswith(prefix):
                found.add(line.strip())
    return found


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(len(xs) * p))]


def main():
    shutil.rmtree(ROOT, ignore_errors=True)
    os.makedirs(os.path.join(ROOT, "mod"))
    for f in range(FILES):
        with open(os.path.join(ROOT, f"mod/file{f:02d}.txt"), "w") as fh:
            fh.writelines(f"file {f} line {k}\n" for k in range(200))
    open(os.path.join(ROOT, "LEDGER.md"), "w").write("# Ledger\n\n")
    open(os.path.join(ROOT, "check.py"), "w").write(
        "import os,sys,time\ntime.sleep(%f)\nbad=[f for f in os.listdir('mod') if '<<<<<<<' in open('mod/'+f).read() or 'GARBAGE' in open('mod/'+f).read() or len(open('mod/'+f).readlines())<200]\nsys.exit(1 if bad or not os.path.exists('LEDGER.md') else 0)\n" % (CHECK_MS / 1000))
    stint("setup", ROOT, "init")
    stint("setup", ROOT, "check", "add", "sane", "--run", "python3 check.py")
    stint("setup", ROOT, "land", "-m", "Guard the line")
    global T0
    T0 = time.time()
    threads = [threading.Thread(target=agent_loop, args=(i,)) for i in range(AGENTS)]
    [t.start() for t in threads]
    [t.join() for t in threads]
    wall = time.time() - T0

    # ---- invariants ----
    rc, fsck = stint("verify", ROOT, "fsck", expect=(0, 1))
    rc, st = stint("verify", ROOT, "status")
    body = "".join(open(os.path.join(ROOT, "mod", f)).read() for f in sorted(os.listdir(os.path.join(ROOT, "mod"))))
    lines = collections.Counter(l for l in body.splitlines() if l.startswith(("TOKEN", "GARBAGE")))
    lost = sorted(t for t in present if lines[t] != 1)
    zombies = sorted(t for t in lines if t not in present)
    check_ok = subprocess.run(["python3", "check.py"], cwd=ROOT).returncode == 0
    rc, log = stint("verify", ROOT, "log", "-n", "100000")
    size = sum(os.path.getsize(os.path.join(dp, f)) for dp, _, fs in os.walk(os.path.join(ROOT, ".stint")) for f in fs)
    nfiles = sum(len(fs) for _, _, fs in os.walk(os.path.join(ROOT, ".stint")))

    total = sum(len(v) for v in lat.values())
    print(f"\n=== {AGENTS} agents x {ACTIONS} actions, check takes {CHECK_MS} ms ===")
    print(f"wall time {wall:.1f}s   stint commands {total}   {total / wall:.0f} commands/s   landings {counts['landed']}   {counts['landed'] / wall:.1f} landings/s")
    for k, v in sorted(counts.items()):
        print(f"  {k:<58} {v}")
    print("latency per command (ms):   count    p50    p95    max")
    for cmd, xs in sorted(lat.items(), key=lambda kv: -len(kv[1])):
        print(f"  {cmd:<12} {len(xs):>18} {pct(xs, .5) * 1000:>6.0f} {pct(xs, .95) * 1000:>6.0f} {max(xs) * 1000:>6.0f}")
    # does it slow down as history grows?
    lands = [(t, dt) for (t, c, dt) in timeline if c == "start"]
    if len(lands) >= 40:
        q = len(lands) // 4
        first = statistics.median(dt for _, dt in sorted(lands)[:q]) * 1000
        last = statistics.median(dt for _, dt in sorted(lands)[-q:]) * 1000
        print(f"median 'start' latency: first quarter {first:.0f} ms, last quarter {last:.0f} ms")
    print(f"history on the line: {len(log.get('history', []))} states   stored: {size / 1e6:.1f} MB in {nfiles} files")
    print("INVARIANTS")
    print(f"  stored data intact (fsck):            {'yes' if fsck.get('intact') else 'NO: ' + str(fsck.get('error'))[:300]}")
    print(f"  landed work present exactly once:     {'yes' if not lost else 'NO, ' + str(len(lost)) + ' lost or duplicated: ' + str(lost[:5])}  ({len(present)} token lines)")
    print(f"  nothing abandoned/reverted/undone survived: {'yes' if not zombies else 'NO: ' + str(zombies[:5])}")
    print(f"  line passes its check at the end:     {'yes' if check_ok else 'NO'}")
    print(f"  home directory matches the line:      {'yes' if not st.get('changes') and not st.get('behind') else 'NO: ' + str(st.get('changes'))[:200]}")
    print(f"  unexpected command failures:          {len(unexpected)}")
    for u in unexpected[:8]:
        print("   ", u)
    json.dump({"timeline": timeline, "counts": counts, "wall": wall}, open(ROOT + ".metrics.json", "w"))


main()
