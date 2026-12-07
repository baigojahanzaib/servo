# Minimal ctypes debugger: capture OUTPUT_DEBUG_STRING events (verifier stop details)
# plus exception events with thread context. Verifier stops print full diagnostics
# to the debug output before terminating — but only when a debugger is attached.
import ctypes, struct, sys
from ctypes import wintypes

k32 = ctypes.windll.kernel32
DEBUG_ONLY_THIS_PROCESS = 0x2

class PROCESS_INFORMATION(ctypes.Structure):
    _fields_ = [("hProcess", wintypes.HANDLE), ("hThread", wintypes.HANDLE),
                ("dwProcessId", wintypes.DWORD), ("dwThreadId", wintypes.DWORD)]

class STARTUPINFOW(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("lpReserved", ctypes.c_wchar_p),
                ("lpDesktop", ctypes.c_wchar_p), ("lpTitle", ctypes.c_wchar_p),
                ("dwX", wintypes.DWORD), ("dwY", wintypes.DWORD),
                ("dwXSize", wintypes.DWORD), ("dwYSize", wintypes.DWORD),
                ("dwXCountChars", wintypes.DWORD), ("dwYCountChars", wintypes.DWORD),
                ("dwFillAttribute", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
                ("wShowWindow", wintypes.WORD), ("cbReserved2", wintypes.WORD),
                ("lpReserved2", ctypes.c_void_p),
                ("hStdInput", wintypes.HANDLE), ("hStdOutput", wintypes.HANDLE),
                ("hStdError", wintypes.HANDLE)]

# DEBUG_EVENT x64: 3 DWORDs + padding-to-16 + union at offset 16
class DEBUG_EVENT(ctypes.Structure):
    _fields_ = [("dwDebugEventCode", wintypes.DWORD), ("dwProcessId", wintypes.DWORD),
                ("dwThreadId", wintypes.DWORD), ("_pad", wintypes.DWORD),
                ("u", ctypes.c_byte * 176)]

def read_mem(hproc, addr, size):
    buf = ctypes.create_string_buffer(size)
    n = ctypes.c_size_t(0)
    ok = k32.ReadProcessMemory(ctypes.c_void_p(hproc), ctypes.c_void_p(addr), buf, size, ctypes.byref(n))
    return buf.raw[:n.value] if ok else b""

class THREADENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD),
                ("th32ThreadID", wintypes.DWORD), ("th32OwnerProcessID", wintypes.DWORD),
                ("tpBasePri", wintypes.LONG), ("tpDeltaPri", wintypes.LONG),
                ("dwFlags", wintypes.DWORD)]

def capture_all_threads(hproc, pid, out):
    """Snapshot+scan every thread's stack for module addresses — call while the
    verifier-stop detection thread is still inside the heap-call machinery."""
    k32.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
    snap = k32.CreateToolhelp32Snapshot(0x4, pid)  # TH32CS_SNAPTHREAD
    if not snap or snap == ctypes.c_void_p(-1).value:
        out.write("threadsnap-fail\n"); out.flush()
        return
    te = THREADENTRY32()
    te.dwSize = ctypes.sizeof(te)
    krnl = ctypes.windll.kernel32
    ok = krnl.Thread32First(ctypes.c_void_p(snap), ctypes.byref(te))
    nthreads = 0
    while ok:
        tid = te.th32ThreadID
        owner = te.th32OwnerProcessID
        ok = krnl.Thread32Next(ctypes.c_void_p(snap), ctypes.byref(te))
        if owner != pid:
            continue
        ht = k32.OpenThread(0x1FFFFF, False, tid)
        if not ht:
            continue
        k32.SuspendThread(ctypes.c_void_p(ht))
        cbuf = ctypes.create_string_buffer(0x600)
        ctypes.memmove(ctypes.byref(cbuf, 0x30), struct.pack("<I", 0x10001F), 4)
        if k32.GetThreadContext(ctypes.c_void_p(ht), cbuf):
            rip, = struct.unpack_from("<Q", cbuf, 0xF8)
            rsp, = struct.unpack_from("<Q", cbuf, 0x98)
            # only dump threads currently inside verifier/ntdll heap machinery
            stk = read_mem(hproc, rsp, 0x2400)
            nq = len(stk) // 8
            vals = struct.unpack("<%dQ" % nq, stk[:nq*8])
            modaddrs = [v for v in vals if 0x7ff000000000 <= v < 0x7fff00000000]
            if modaddrs:
                out.write("THREAD %x rip=%x: %s\n" % (tid, rip, " ".join("%x" % v for v in modaddrs[:14])))
                nthreads += 1
        k32.ResumeThread(ctypes.c_void_p(ht))
        k32.CloseHandle(ht)
    k32.CloseHandle(ctypes.c_void_p(snap))
    out.write("threadscan-done %d\n" % nthreads)
    out.flush()

def main():
    url = sys.argv[1] if len(sys.argv) > 1 else "https://github.com"
    outpath = sys.argv[2] if len(sys.argv) > 2 else "vdbg-out.txt"
    si = STARTUPINFOW()
    si.cb = ctypes.sizeof(si)
    pi = PROCESS_INFORMATION()
    exe = sys.argv[3] if len(sys.argv) > 3 else r"C:\Users\Administrator\work\glvtest\feather-ui.exe"
    argstr = '"%s" %s' % (exe, url)
    ok = k32.CreateProcessW(None, argstr, None, None, False, DEBUG_ONLY_THIS_PROCESS,
                            None, None, ctypes.byref(si), ctypes.byref(pi))
    if not ok:
        print("create fail", ctypes.GetLastError())
        sys.exit(1)

    out = open(outpath, "w", encoding="utf8", errors="replace")
    hproc = pi.hProcess
    dbg_count = 0

    while True:
        ev = DEBUG_EVENT()
        if not k32.WaitForDebugEvent(ctypes.byref(ev), 20000):
            out.write("timeout\n"); out.flush(); break
        code = ev.dwDebugEventCode
        raw = bytes(ev.u)
        if code == 8:  # OUTPUT_DEBUG_STRING
            # OUTPUT_DEBUG_STRING_INFO: lpDebugStringData(8) fUnicode(2) nDebugStringLength(2) + pad
            str_ptr, = struct.unpack_from("<Q", raw, 0)
            funicode, slen = struct.unpack_from("<HH", raw, 8)
            if str_ptr and 0 < slen < 8192:
                data = read_mem(hproc, str_ptr, slen * (2 if funicode else 1))
                if data:
                    if funicode:
                        txt = data.decode("utf-16-le", errors="replace")
                    else:
                        txt = data.decode("mbcs", errors="replace")
                    out.write("DBG: " + txt.strip()[:12000] + "\n")
                    out.flush()
                    dbg_count += 1
                    if "VERIFIER STOP" in txt and not getattr(main, "_stopcaptured", False):
                        main._stopcaptured = True
                        capture_all_threads(hproc, pi.dwProcessId, out)
                    # victim-block memory capture: parse verifier stop param lines
                    for lowtxt in txt.splitlines():
                        lowtxt = lowtxt.strip()
                        if lowtxt.endswith(": Heap block"):
                            try:
                                blk = int(lowtxt.split()[0], 16)
                                mem = read_mem(hproc, blk, 0x118)
                                if mem:
                                    out.write("BLOCKMEM at %x len %d: %s\n" % (blk, len(mem), mem.hex()))
                                    out.flush()
                                else:
                                    out.write("BLOCKMEM-READFAIL at %x\n" % blk)
                                    out.flush()
                                premem = read_mem(hproc, blk - 0x200, 0x200)
                                if premem:
                                    out.write("PREMEM at %x len %d: %s\n" % (blk - 0x200, len(premem), premem.hex()))
                                    out.flush()
                                else:
                                    out.write("PREMEM-READFAIL at %x\n" % (blk - 0x200))
                                    out.flush()
                            except Exception as ex:
                                out.write("BLOCKMEM-PARSEFAIL %s\n" % ex)
                                out.flush()
                        elif lowtxt.endswith(": corruption address"):
                            try:
                                ca = int(lowtxt.split()[0], 16)
                                mem = read_mem(hproc, ca, 8)
                                if mem:
                                    out.write("CORRUPT-BYTES at %x len %d: %s\n" % (ca, len(mem), mem.hex()))
                                    out.flush()
                                else:
                                    out.write("CORRUPT-READFAIL at %x\n" % ca)
                                    out.flush()
                            except Exception as ex:
                                out.write("CORRUPT-PARSEFAIL %s\n" % ex)
                                out.flush()
        elif code == 3:  # CREATE_PROCESS — capture exe image base for symbolization
            base, = struct.unpack_from("<Q", raw, 24)
            out.write("exebase %x\n" % base)
            out.flush()
        elif code == 6:  # LOAD_DLL — record module base+name for attribution
            base, = struct.unpack_from("<Q", raw, 8)
            nameptr, = struct.unpack_from("<Q", raw, 24)
            funi, = struct.unpack_from("<H", raw, 32)
            nm = "?"
            if nameptr:
                pp = read_mem(hproc, nameptr, 8)
                if len(pp) == 8:
                    real, = struct.unpack("<Q", pp)
                    if real:
                        raw_nm = read_mem(hproc, real, 520)
                        if raw_nm:
                            if funi:
                                nm = raw_nm.decode("utf-16-le", errors="replace").split("\x00")[0]
                            else:
                                nm = raw_nm.split(b"\x00")[0].decode("mbcs", errors="replace")
            out.write("DLL base %x %s\n" % (base, nm))
            out.flush()
        elif code == 1:  # EXCEPTION — record inline in union: code@0 dword, addr@16 qword
            exc_code, = struct.unpack_from("<I", raw, 0)
            exc_addr, = struct.unpack_from("<Q", raw, 16)
            if True:
                if exc_code not in (0x406d1388,):
                    out.write("EXC %x at %x tid %x\n" % (exc_code, exc_addr, ev.dwThreadId))
                    out.flush()
                    if exc_code in (0x80000003, 0xc0000005):
                        ht = k32.OpenThread(0x1FFFFF, False, ev.dwThreadId)
                        cbuf = ctypes.create_string_buffer(0x600)
                        ctypes.memmove(ctypes.byref(cbuf, 0x30), struct.pack("<I", 0x10001F), 4)
                        if k32.GetThreadContext(ctypes.c_void_p(ht), cbuf):
                            rip, = struct.unpack_from("<Q", cbuf, 0xF8)
                            rsp, = struct.unpack_from("<Q", cbuf, 0x98)
                            out.write("BP rip=%x rsp=%x\n" % (rip, rsp))
                            stk = read_mem(hproc, rsp, 0x2400)
                            nq = len(stk) // 8
                            vals = struct.unpack("<%dQ" % nq, stk[:nq*8])
                            for i, v in enumerate(vals):
                                if 0x7ff000000000 <= v < 0x7fff00000000:
                                    out.write("  stk+%x %x\n" % (i*8, v))
                            out.flush()
                        if ht:
                            k32.CloseHandle(ht)
        elif code == 5:
            exitcode, = struct.unpack_from("<I", raw, 0)
            out.write("exit code %x\n" % exitcode)
            out.flush()
            break
        k32.ContinueDebugEvent(ev.dwProcessId, ev.dwThreadId, 0x00010002)

    k32.TerminateProcess(pi.hProcess, 0)
    out.close()
    print("done dbgstrings", dbg_count)

main()
