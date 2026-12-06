import subprocess, time, os

# Ignition-under-shard test: rapid create/destroy cycles, 3 variants interleaved.
os.chdir(r"C:\Users\Administrator\work")
FEATHER = r"C:\Users\Administrator\work\glvtest\feather-ui.exe"
SERVO = r"C:\Users\Administrator\work\svtest2.exe"
CAPFILE = r"C:\Users\Administrator\work\feather-crash-capture.txt"
LOG = r"C:\Users\Administrator\work\igbat-log.txt"
CORRUPT_RCS = (3221226356, -1073740940, 3221225477, -1073741819, 3221226529, -1073740767)

def killall():
    for img in ("feather-ui.exe", "svtest2.exe"):
        subprocess.run(["taskkill", "/IM", img, "/F"], capture_output=True)
    time.sleep(1.5)

def capsize():
    try:
        return os.path.getsize(CAPFILE)
    except OSError:
        return 0

env = dict(os.environ)
env["FEATHER_NO_FORWARD"] = "1"
out = open(LOG, "a", buffering=1)
env2 = dict(env); env2["FEATHER_NO_MULTIPROCESS"] = "1"
for cyc in range(1, 9):
    for name, exe, e2 in (
        ("ctl", FEATHER, env2),
        ("mp", FEATHER, env),
        ("servo", SERVO, env),
    ):
        c0 = capsize()
        p = subprocess.Popen([exe, "https://github.com"], env=e2,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            rc = p.wait(timeout=6)
        except subprocess.TimeoutExpired:
            rc = "alive"
        killall()
        dg = capsize() - c0
        out.write("cyc%d %s rc=%s cap+%d\n" % (cyc, name, rc, dg))
out.write("done\n")
