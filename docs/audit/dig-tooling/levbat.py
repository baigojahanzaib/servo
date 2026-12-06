import subprocess, os, time, re

# interleaved lever discrimination under hot era: probe each variant with vdbg capture
work = r"C:\Users\Administrator\work"
env = dict(os.environ)
env["FEATHER_NO_FORWARD"] = "1"
env["FEATHER_NO_MULTIPROCESS"] = "1"

def probe(name, extra, url, out):
    e2 = dict(env)
    e2.update(extra)
    outf = os.path.join(work, "lev-%s.txt" % name)
    p = subprocess.Popen(["python", os.path.join(work, "vdbg.py"), url, outf], env=e2,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    t0 = time.time()
    rc = None
    while time.time() - t0 < 13:
        rc = p.poll()
        if rc is not None:
            break
        time.sleep(0.4)
    if rc is None:
        subprocess.run(["taskkill", "/IM", "feather-ui.exe", "/F"], capture_output=True)
        try: p.wait(timeout=3)
        except Exception: pass
        rc = "alive"
    time.sleep(1)
    stop = 0
    try:
        stop = len(re.findall(r"VERIFIER STOP", open(outf, encoding="utf8", errors="replace").read()))
    except OSError:
        pass
    return "%s rc=%s stop=%d t=%.1f" % (name, rc, stop, time.time() - t0)

res = open(os.path.join(work, "levbat-log.txt"), "a", buffering=1)
variants = [
    ("ctl", {}, "https://github.com"),
    ("nojit", {"FEATHER_NO_JIT": "1"}, "https://github.com"),
    ("simple", {}, r"file:///C:/Users/Administrator/work/simple.html"),
]
for rnd in range(3):
    for name, ex, url in variants:
        r = probe("%s-r%d" % (name, rnd), ex, url, res)
        res.write(r + "\n")
res.write("done\n")
