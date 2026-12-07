import subprocess, os, time, re

# era-fire: watch igbat-log for verifier-stop exit codes; when heat appears, immediately
# run the full feature-discrimination battery interleaved, then keep cycling while hot.
work = r"C:\Users\Administrator\work"
LOG = os.path.join(work, "igbat-log.txt")
OUT = os.path.join(work, "erafire-log.txt")
env = dict(os.environ)
env["FEATHER_NO_FORWARD"] = "1"
env["FEATHER_NO_MULTIPROCESS"] = "1"

STOPRC = ("3221226529", "-1073740767")

def probe(name, extra, url):
    e2 = dict(env)
    e2.update(extra)
    exe = e2.pop("EXE", None)
    outf = os.path.join(work, "ef-%s.txt" % name)
    args = ["python", os.path.join(work, "vdbg.py"), url, outf]
    if exe:
        args.append(exe)
    p = subprocess.Popen(args, env=e2, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    t0 = time.time()
    rc = None
    while time.time() - t0 < 13:
        rc = p.poll()
        if rc is not None:
            break
        time.sleep(0.4)
    if rc is None:
        for img in ("feather-ui.exe", "svtest2.exe"):
            subprocess.run(["taskkill", "/IM", img, "/F"], capture_output=True)
        try:
            p.wait(timeout=3)
        except Exception:
            pass
        rc = "alive"
    time.sleep(0.8)
    stop = 0
    try:
        stop = len(re.findall(r"VERIFIER STOP", open(outf, encoding="utf8", errors="replace").read()))
    except OSError:
        pass
    return "%s rc=%s stop=%d t=%.1f" % (name, rc, stop, time.time() - t0)

def heat():
    try:
        tail = open(LOG, encoding="utf8", errors="replace").read()[-3000:]
    except OSError:
        return False
    return any(c in tail for c in STOPRC)

variants = [
    ("ctl", {}, "https://github.com"),
    ("servo", {"EXE": r"C:\Users\Administrator\work\svtest2.exe"}, "https://github.com"),
    ("shadow", {}, r"file:///C:/Users/Administrator/work/probe-shadow.html"),
    ("script", {}, r"file:///C:/Users/Administrator/work/probe-script.html"),
    ("workers", {}, r"file:///C:/Users/Administrator/work/probe-workers.html"),
    ("regexp", {}, r"file:///C:/Users/Administrator/work/probe-regexp.html"),
    ("noinject", {"FEATHER_NO_INJECT": "1"}, "https://github.com"),
]

res = open(OUT, "a", buffering=1)
res.write("erafire armed %s\n" % time.strftime("%H:%M"))
seen_hot = False
while True:
    if heat():
        if not seen_hot:
            res.write("HOT detected %s — firing discrimination\n" % time.strftime("%H:%M"))
            seen_hot = True
        for name, ex, url in variants:
            r = probe("%s" % name, ex, url)
            res.write(time.strftime("%H:%M ") + r + "\n")
        res.write("cycle-done\n")
        # keep cycling while hot — each cycle ~2min
    else:
        if seen_hot:
            res.write("era cooled %s\n" % time.strftime("%H:%M"))
            seen_hot = False
        time.sleep(20)
