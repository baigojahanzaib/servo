import subprocess, time, os
# continuous ignition: infinite igbat rounds until corruption capture growth seen
os.chdir(r"C:\Users\Administrator\work")
CAP = r"C:\Users\Administrator\work\feather-crash-capture.txt"
def capsize():
    try: return os.path.getsize(CAP)
    except OSError: return 0
base = capsize()
for i in range(20):
    r = subprocess.run(["python", "igbat.py"], capture_output=True)
    if capsize() > base:
        open("igcont-hit.txt", "w").write("capture growth at round %d\n" % i)
        break
    time.sleep(2)
open("igcont-done.txt", "w").write("done\n")
