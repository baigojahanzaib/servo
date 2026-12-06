import subprocess, re, sys, os

# Symbolize vdbg capture output: THREAD lines + verifier allocation-stack frames.
# Uses llvm-symbolizer against feather-ui.exe PDB. Module bases come from the
# vdbg LOAD_DLL lines (dll <name> base 0x...). The exe itself is the debuggee.
EXE = r"C:\Users\Administrator\feather\shell-new\target\release\feather-ui.exe"

def bases(txt):
    b = {}
    for m in re.finditer(r"DLL base ([0-9a-fA-F]+) (\S+)", txt):
        b[m.group(2).lower()] = int(m.group(1), 16)
    return b

def main(path):
    txt = open(path, encoding="utf8", errors="replace").read()
    b = bases(txt)
    # exe base: vdbg logs it as first module or we scan 'exe base' lines; fall back to
    # detecting addresses in 0x7ff6xxxx range belonging to feather-ui.exe.
    exeb = None
    for m in re.finditer(r"exebase ([0-9a-fA-F]+)", txt):
        exeb = int(m.group(1), 16)
        break
    addrs = set()
    for m in re.finditer(r"THREAD [0-9a-f]+ rip=([0-9a-f]+): ((?:[0-9a-f]+ ?)+)", txt):
        addrs.add(int(m.group(1), 16))
        for a in m.group(2).split():
            addrs.add(int(a, 16))
    for m in re.finditer(r"\b(7ff[0-9a-f]{9})\b", txt):
        addrs.add(int(m.group(1), 16))
    # attribute addresses to exe vs dlls by range heuristic: exe range assumed
    # 0x7ff6xxxxx-0x7ff7xxxxx when no base known; dlls by their captured bases.
    exe_addrs = sorted(a for a in addrs if 0x7ff000000000 <= a < 0x7ff800000000)
    if not exe_addrs:
        print("no exe-range addresses")
        return
    if exeb is None:
        # guess base: lowest exe-range address rounded down to 0x10000 boundary,
        # conservative — symbols will be wrong but layout still informative
        exeb = min(exe_addrs) & ~0xFFFF
        print("exe base guessed %x — symbols approximate" % exeb)
    offsets = ["0x%x" % (a - exeb) for a in exe_addrs]
    inp = "\n".join(offsets)
    try:
        r = subprocess.run(["llvm-symbolizer", "-e", EXE, "--output-style=GNU"],
                           input=inp, capture_output=True, text=True, timeout=120)
        syms = r.stdout.strip().split("\n\n")
    except (OSError, subprocess.TimeoutExpired) as e:
        print("symbolizer fail:", e)
        return
    print("exe base %x, %d addrs" % (exeb, len(exe_addrs)))
    for a, s in zip(exe_addrs, syms):
        head = s.splitlines()[0] if s else "?"
        print("%x  %s" % (a, head[:110]))
    if b:
        print("dll bases:", {k: hex(v) for k, v in list(b.items())[:6]})

if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else r"C:\Users\Administrator\work\vdbg-out.txt")
