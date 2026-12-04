#!/usr/bin/env python3
"""Samples the RSS of meloet and its WebKitWebProcess every second until meloet ends.

usage: python3 -I tools/measure/rss_watch.py OUT.json MELOET_PID

Writes OUT.json as {"samples": [{"wallMs", "meloetMb", "webMb"}, ...]} every 10 samples and at
the end. Reads /proc only.

On Windows MELOET_PID is the Windows process id of meloet.exe, and the page runs in WebView2's
processes under it (msedgewebview2.exe, found by parent and child: Windows runs others of its
own). Each sample then has the working set (meloetMb, webMb: the renderer that runs the page,
gpuMb: the GPU process, webAllMb: every WebView2 process of this meloet) and the private bytes
of each (the same names with Priv), webProcs, how many WebView2 processes there were, and
displayOn, whether the PC's display was on. While it watches it asks Windows to keep the display
on (SetThreadExecutionState, for this process only): WebView2 takes its frames from the display's
vertical blank, and with the display asleep they come from a timer at about 57 Hz. A display that
is already asleep is not woken; displayOn says so.
"""
import json, os, sys, time


def children(pid):
    out = []
    for p in os.listdir("/proc"):
        if not p.isdigit():
            continue
        try:
            stat = open(f"/proc/{p}/stat").read()
        except OSError:
            continue
        if int(stat[stat.rindex(")") + 2:].split()[1]) == pid:
            out.append(int(p))
    return out


def comm(pid):
    try:
        return open(f"/proc/{pid}/comm").read().strip()
    except OSError:
        return None


def web_process(pid):
    """The WebKitWebProcess under meloet (it may sit under a helper)."""
    todo = [pid]
    while todo:
        p = todo.pop()
        for c in children(p):
            if comm(c) == "WebKitWebProces":
                return c
            todo.append(c)
    return None


def rss_mb(pid):
    if pid is None:
        return None
    try:
        for line in open(f"/proc/{pid}/status"):
            if line.startswith("VmRSS:"):
                return round(int(line.split()[1]) / 1024, 1)
    except OSError:
        pass
    return None


class Windows:
    """The process tree and the memory of processes, through kernel32, psapi and ntdll. With `display`, it also keeps
    the display on and follows its state, for as long as this process runs (the callback must outlive the object)."""

    def __init__(self, display=True):
        import ctypes
        from ctypes import wintypes

        self.ctypes = ctypes
        self.k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        self.psapi = ctypes.WinDLL("psapi", use_last_error=True)
        self.ntdll = ctypes.WinDLL("ntdll")
        self.k32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
        self.k32.OpenProcess.restype = wintypes.HANDLE
        self.k32.CloseHandle.argtypes = [wintypes.HANDLE]

        class Entry(ctypes.Structure):
            _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
                        ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD),
                        ("cntThreads", wintypes.DWORD), ("th32ParentProcessID", wintypes.DWORD),
                        ("pcPriClassBase", wintypes.LONG), ("dwFlags", wintypes.DWORD), ("szExeFile", wintypes.WCHAR * 260)]

        class Counters(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [
                (name, ctypes.c_size_t) for name in (
                    "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage", "QuotaPagedPoolUsage",
                    "QuotaPeakNonPagedPoolUsage", "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage",
                    "PrivateUsage")]

        self.Entry, self.Counters = Entry, Counters
        self.kinds = {}
        self.display = None
        if display:
            self.k32.SetThreadExecutionState(0x80000002)  # ES_CONTINUOUS | ES_DISPLAY_REQUIRED
            self.follow_display()

    def follow_display(self):
        """Keeps self.display at the console display's state (0 off, 1 on, 2 dimmed)."""
        ct = self.ctypes

        class Guid(ct.Structure):
            _fields_ = [("a", ct.c_uint32), ("b", ct.c_uint16), ("c", ct.c_uint16), ("d", ct.c_ubyte * 8)]

        class Setting(ct.Structure):
            _fields_ = [("guid", Guid), ("length", ct.c_uint32), ("data", ct.c_ubyte * 4)]

        callback = ct.WINFUNCTYPE(ct.c_ulong, ct.c_void_p, ct.c_ulong, ct.c_void_p)

        class Params(ct.Structure):
            _fields_ = [("callback", callback), ("context", ct.c_void_p)]

        def heard(_, kind, setting):
            if kind == 0x8013:  # PBT_POWERSETTINGCHANGE
                self.display = ct.cast(setting, ct.POINTER(Setting)).contents.data[0]
            return 0

        # GUID_CONSOLE_DISPLAY_STATE; the state now comes at once, then each change.
        self.display_guid = Guid(0x6FE69556, 0x704A, 0x47A0, (ct.c_ubyte * 8)(0x8F, 0x24, 0xC2, 0x8D, 0x93, 0x6F, 0xDA, 0x47))
        self.display_params = Params(callback(heard), None)
        self.display_handle = ct.c_void_p()
        ct.windll.powrprof.PowerSettingRegisterNotification(
            ct.byref(self.display_guid), 2, ct.byref(self.display_params), ct.byref(self.display_handle))

    def processes(self):
        """{pid: (parent pid, exe name)} of every process now."""
        ct = self.ctypes
        snap = self.k32.CreateToolhelp32Snapshot(2, 0)  # TH32CS_SNAPPROCESS
        out = {}
        e = self.Entry()
        e.dwSize = ct.sizeof(e)
        ok = self.k32.Process32FirstW(ct.c_void_p(snap), ct.byref(e))
        while ok:
            out[e.th32ProcessID] = (e.th32ParentProcessID, e.szExeFile.lower())
            ok = self.k32.Process32NextW(ct.c_void_p(snap), ct.byref(e))
        self.k32.CloseHandle(snap)
        return out

    def command_line(self, pid):
        ct = self.ctypes
        h = self.k32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return ""
        try:
            size = ct.c_ulong(0)
            buf = ct.create_string_buffer(65536)
            # ProcessCommandLineInformation: a UNICODE_STRING, its text after it.
            if self.ntdll.NtQueryInformationProcess(ct.c_void_p(h), 60, buf, len(buf), ct.byref(size)) != 0:
                return ""
            length = ct.c_ushort.from_buffer(buf).value
            text = ct.c_void_p.from_buffer(buf, 8 if ct.sizeof(ct.c_void_p) == 8 else 4).value
            return ct.wstring_at(text, length // 2) if text else ""
        finally:
            self.k32.CloseHandle(h)

    def kind(self, pid):
        """browser, renderer, gpu-process, utility, crashpad-handler … of a WebView2 process; None when its command line
        cannot be read (it is ending)."""
        if pid not in self.kinds:
            line = self.command_line(pid)
            if not line:
                return None
            kind = "browser"
            for word in line.split():
                if word.startswith("--type="):
                    kind = word[len("--type="):].strip('"')
            self.kinds[pid] = kind
        return self.kinds[pid]

    def memory_mb(self, pid):
        """(working set, private bytes) in MB, or (None, None)."""
        ct = self.ctypes
        h = self.k32.OpenProcess(0x1000 | 0x10, False, pid)  # QUERY_LIMITED_INFORMATION | VM_READ
        if not h:
            return None, None
        try:
            c = self.Counters()
            c.cb = ct.sizeof(c)
            if not self.psapi.GetProcessMemoryInfo(ct.c_void_p(h), ct.byref(c), c.cb):
                return None, None
            return round(c.WorkingSetSize / 2**20, 1), round(c.PrivateUsage / 2**20, 1)
        finally:
            self.k32.CloseHandle(h)

    def sample(self, pid):
        procs = self.processes()
        if pid not in procs:
            return None
        under = {}
        for p, (parent, _) in procs.items():
            under.setdefault(parent, []).append(p)
        web, todo, seen = [], list(under.get(pid, [])), {pid}
        while todo:
            p = todo.pop()
            if p in seen:
                continue
            seen.add(p)
            if procs[p][1] == "msedgewebview2.exe":
                web.append(p)
            todo += under.get(p, [])
        s = {}
        s["meloetMb"], s["meloetPrivMb"] = self.memory_mb(pid)
        total = [0.0, 0.0]
        for name in ("web", "gpu"):
            s[name + "Mb"] = s[name + "PrivMb"] = None
        for p in web:
            ws, priv = self.memory_mb(p)
            if ws is None:
                continue
            total[0] += ws
            total[1] += priv
            name = {"renderer": "web", "gpu-process": "gpu"}.get(self.kind(p))
            if name:
                s[name + "Mb"] = round((s[name + "Mb"] or 0) + ws, 1)
                s[name + "PrivMb"] = round((s[name + "PrivMb"] or 0) + priv, 1)
        s["webAllMb"], s["webAllPrivMb"] = round(total[0], 1), round(total[1], 1)
        s["webProcs"] = len(web)
        s["displayOn"] = None if self.display is None else self.display == 1
        return s


def main(out, pid):
    samples = []
    web = None
    win = Windows() if os.name == "nt" else None

    def write():
        tmp = out + ".tmp"
        with open(tmp, "w") as f:
            json.dump({"samples": samples}, f)
        os.replace(tmp, out)

    while True:
        if win:
            s = win.sample(pid)
            if s is None:
                break
            samples.append({"wallMs": int(time.time() * 1000), **s})
        else:
            if not os.path.exists(f"/proc/{pid}"):
                break
            if web is None or not os.path.exists(f"/proc/{web}"):
                web = web_process(pid)
            samples.append({"wallMs": int(time.time() * 1000), "meloetMb": rss_mb(pid), "webMb": rss_mb(web)})
        if len(samples) % 10 == 0:
            write()
        time.sleep(1)
    write()


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], int(sys.argv[2]))
