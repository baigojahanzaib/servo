# Era watcher: probe feather under validation periodically; when verifier stops
# reproduce (hot era), fire discrimination batteries automatically.
# - content sweep (simple/wiki/github burst) — which content class triggers
# - repeated victim-block captures — object-content consistency
import subprocess, os, time

work = r"C:\Users\Administrator\work"
env = dict(os.environ)
env["FEATHER_NO_FORWARD"] = "1"
env["FEATHER_NO_MULTIPROCESS"] = "1"
LOG = os.path.join(work, "verwatch-log.txt")

def log(msg):
    with open(LOG, "a", encoding="utf8") as fh:
        fh.write(time.strftime("%H:%M") + " " + msg + "\n")

def probe():
    """one vdbg round — returns True if verifier stop fired"""
    outf = os.path.join(work, "vw-probe.txt")
    p = subprocess.Popen(["python", os.path.join(work, "vdbg.py"), "https://github.com", outf],
                         env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        p.wait(timeout=20)
    except subprocess.TimeoutExpired:
        pass
    subprocess.run(["taskkill", "/IM", "feather-ui.exe", "/F"], capture_output=True)
    subprocess.run(["taskkill", "/PID", str(p.pid), "/F"], capture_output=True)
    try:
        txt = open(outf, encoding="utf8", errors="replace").read()
        return "VERIFIER STOP" in txt, txt
    except OSError:
        return False, ""

while True:
    # burst of 3 probes — verifier stops in hot eras reproduce rapidly
    hits = 0
    last_txt = ""
    for _ in range(3):
        hit, txt = probe()
        last_txt = txt
        if hit:
            hits += 1
        time.sleep(1)
    if hits >= 2:
        log("HOT-ERA detected (%d/3) — discrimination batteries would fire here" % hits)
        # capture extra victim blocks: run 3 more vdbg rounds saving output
        for i in range(3):
            hit, txt = probe()
            if hit:
                with open(os.path.join(work, "vw-block-era.txt"), "a", encoding="utf8") as fh:
                    for line in txt.splitlines():
                        if "BLOCKMEM" in line or "VERIFIER STOP" in line or "Heap block" in line:
                            fh.write(line + "\n")
        # lever sweep under validation — levers never tested with the validation probe
        levers = [
            ("ctl2", {}, "https://github.com"),
            ("nojit", {"FEATHER_NO_JIT": "1"}, "https://github.com"),
            ("simple", {}, r"file:///C:/Users/Administrator/work/simple.html"),
            ("ctl3", {}, "https://github.com"),
            ("noglmedia", {"FEATHER_NO_GLMEDIA": "1", "FEATHER_NO_GLVIDEO": "1"}, "https://github.com"),
        ]
        feather = os.path.join(work, "glvtest", "feather-ui.exe")
        for name, extra, url in levers:
            env2 = dict(env)
            env2.update(extra)
            p = subprocess.Popen([feather, url], env=env2, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            t0 = time.time()
            died = None
            while time.time() - t0 < 12:
                rc = p.poll()
                if rc is not None:
                    died = (round(time.time()-t0,1), rc)
                    break
                time.sleep(0.3)
            log("hotsweep %s %s" % (name, ("DIED %ss rc %d" % died) if died else "alive-12s"))
            subprocess.run(["taskkill", "/IM", "feather-ui.exe", "/F"], capture_output=True)
            time.sleep(1)
        time.sleep(120)
    else:
        time.sleep(90)
