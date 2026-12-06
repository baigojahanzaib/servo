import subprocess, os, time, re
feather = r"C:\Users\Administrator\work\glvtest\feather-ui.exe"
env = dict(os.environ)
env["FEATHER_NO_FORWARD"] = "1"
env.pop("FEATHER_NO_MULTIPROCESS", None)

def procs():
    r = subprocess.run(["powershell", "-Command",
        "Get-CimInstance Win32_Process -Filter \"Name='feather-ui.exe'\" | Select-Object ProcessId,CommandLine"],
        capture_output=True, text=True)
    contents = re.findall(r"--content-process", r.stdout)
    pids = re.findall(r"(\d+)\s+\"?C:\\?Users\\?Administrator\\?work\\?glvtest\\?feather-ui\.exe\"?\s+--content-process", r.stdout)
    return pids, len(contents), r.stdout

subprocess.run(["taskkill", "/IM", "feather-ui.exe", "/F"], capture_output=True)
time.sleep(1)
subprocess.Popen([feather, "https://github.com"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(10)
env2 = dict(os.environ)
env2.pop("FEATHER_NO_FORWARD", None)
subprocess.run([feather, "https://en.wikipedia.org/wiki/Wikipedia"], env=env2, capture_output=True)
time.sleep(4)
subprocess.run([feather, "https://github.com/pulls"], env=env2, capture_output=True)
time.sleep(6)
r = subprocess.run(["powershell", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='feather-ui.exe'\" | ForEach-Object { $_.ProcessId.ToString() + ' ' + $_.CommandLine }"], capture_output=True, text=True)
lines = [l for l in r.stdout.splitlines() if l.strip()]
content_pids = []
main_pids = []
for l in lines:
    pid = int(l.split()[0])
    if "--content-process" in l:
        content_pids.append(pid)
    else:
        main_pids.append(pid)
print("baseline mains:", main_pids, "contents:", content_pids)
if len(content_pids) >= 1:
    victim = content_pids[0]
    subprocess.run(["taskkill", "/PID", str(victim), "/F"], capture_output=True)
    time.sleep(8)
    r = subprocess.run(["powershell", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='feather-ui.exe'\" | ForEach-Object { $_.ProcessId.ToString() + ' ' + $_.CommandLine }"], capture_output=True, text=True)
    lines = [l for l in r.stdout.splitlines() if l.strip()]
    content2, main2 = [], []
    for l in lines:
        pid = int(l.split()[0])
        (content2 if "--content-process" in l else main2).append(pid)
    print("after-kill mains:", main2, "contents:", content2)
    print("MAIN SURVIVED:", bool(set(main_pids) & set(main2)))
    print("VICTIM GONE:", victim not in content2)
    survivors = [c for c in content_pids[1:] if c in content2]
    print("OTHER CONTENTS SURVIVED:", len(survivors), "of", len(content_pids)-1)
    replacements = [c for c in content2 if c not in content_pids]
    print("REPLACEMENTS SPAWNED:", len(replacements), replacements)
subprocess.run(["taskkill", "/IM", "feather-ui.exe", "/F"], capture_output=True)
