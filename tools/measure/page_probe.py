#!/usr/bin/env python3
"""Runs pieces of JavaScript in the page of the real app (release, with the development hooks) at
set times, and keeps what each one returns, with the memory of meloet and of its web processes.

usage: python3 -I tools/measure/page_probe.py OUT [--song FILE] [--window 1920x1080]
                                              [--js NAME=FILE@MS ...] [--arg JSON] [--commands JSON]
                                              [--ui-script TEXT] [--env NAME=VALUE ...]
                                              [--kill KIND@MS ...] [--seconds 120]

--js: FILE is the body of an async function that gets `invoke` (Tauri's), `report(name, value)`
  (writes name.json into the measure folder at once; for a probe that reports as it goes) and
  `arg` (--arg, the same for every probe). It starts MS after the page has loaded (MELOET_EVAL).
  What it returns is written as NAME.json. A probe that throws writes {"__error": …}. The probes
  used so far are in tools/measure/probes/.
--commands: entries for MELOET_COMMANDS, without the brackets.
--ui-script: MELOET_UI_SCRIPT (ui/src/dev/script.ts); the run then also waits for ui-script.json
  to say it is done.
--env: more variables for meloet, e.g. WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-gpu-vsync".
--kill (Windows only): end the WebView2 process of that kind (renderer, gpu-process, browser) MS
  after the launch, as a crash would. run.json keeps, for each, [MS, kind, the process ended,
  the WebView2 processes then], and the WebView2 processes left at the end.
--seconds: the longest the run may take; it ends sooner once every probe (and the ui script) has
  reported.

Every run has its own settings, state, songs, sounds and measure folders (and WebView2 data folder
on Windows) in a temporary folder. Writes OUT/raw/: what each probe returned, the frame profile,
meloet's stderr (each line with the ms since the launch in front; on Windows with the page's
console, MELOET_PAGE_LOG), rss.json (rss_watch.py) and OUT/run.json (the arguments, when meloet
ended, how and its exit code; on Windows the command line of WebView2's browser process, which shows
the browser arguments in effect, and the WebView2 processes of the run still there 5 s after meloet
ended, which are then ended). meloet is ended with SIGTERM on Linux and `taskkill /F /T` on Windows (it
has no signal there, and closing the window may ask about changes). Changes nothing on the PC.
"""
import argparse, json, os, shutil, signal, subprocess, sys, tempfile, threading, time

here = os.path.dirname(os.path.abspath(__file__))
root = os.path.dirname(os.path.dirname(here))
target = os.environ.get("CARGO_TARGET_DIR") or os.path.join(root, "target")
target = target if os.path.isabs(target) else os.path.join(root, target)
WINDOWS = os.name == "nt"
app_bin = os.path.join(target, "release", "meloet.exe" if WINDOWS else "meloet")

WRAP = ("(async()=>{const invoke=window.__TAURI_INTERNALS__.invoke;"
        "const report=(n,v)=>invoke('measure_report',{name:n+'.json',json:JSON.stringify(v===undefined?null:v)});"
        "let r;try{r=await (async(invoke,report,arg)=>{%s\n})(invoke,report,%s)}"
        "catch(e){r={__error:String(e&&e.stack||e)}}"
        "await report(%s,r)})()")


def agent_env():
    """Linux, this PC only: the agent user reaches the screen and the sound through env.sh."""
    env = dict(os.environ)
    path = os.path.expanduser("~/.config/meloet-agent/env.sh")
    if not WINDOWS and os.path.exists(path):
        out = subprocess.run(["bash", "-c", f"source {path}; env -0"], capture_output=True).stdout
        for item in out.split(b"\0"):
            if b"=" in item:
                k, v = item.decode(errors="replace").split("=", 1)
                env[k] = v
        env.setdefault("PIPEWIRE_RUNTIME_DIR", "/run/user/1000")
        env.setdefault("DISPLAY", ":0")
    return env


def meloet_pid(launcher):
    """meloet itself: the launched process on Windows, the child of dbus-run-session on Linux."""
    if WINDOWS:
        return launcher.pid
    until = time.time() + 20
    while time.time() < until:
        for p in os.listdir("/proc"):
            if not p.isdigit():
                continue
            try:
                stat = open(f"/proc/{p}/stat").read()
            except OSError:
                continue
            if stat[stat.index("(") + 1:stat.rindex(")")] == "meloet" and \
                    int(stat[stat.rindex(")") + 2:].split()[1]) in (launcher.pid, os.getpid()):
                return int(p)
        time.sleep(0.05)
    return launcher.pid


def stamp(stream, path, t0):
    with open(path, "w", encoding="utf-8") as f:
        for line in iter(stream.readline, b""):
            f.write(f"{int(time.time() * 1000 - t0)} {line.decode('utf-8', errors='replace')}")
            f.flush()


windows = None


def win():
    """rss_watch.py's look at the processes, made once."""
    global windows
    if windows is None:
        sys.path.insert(0, here)
        sys.dont_write_bytecode = True
        from rss_watch import Windows
        windows = Windows(display=False)
    return windows


def web_processes(pid):
    """[(pid, kind, command line)] of the WebView2 processes under meloet."""
    w = win()
    procs = w.processes()
    out, seen = [], {pid}
    todo = [p for p, (parent, _) in procs.items() if parent == pid and p != pid]
    while todo:
        p = todo.pop()
        seen.add(p)
        if procs[p][1] == "msedgewebview2.exe":
            out.append((p, w.kind(p), w.command_line(p)))
        todo += [c for c, (parent, _) in procs.items() if parent == p and c not in seen]
    return out


def web_process(pid, kind):
    """(pid, command line) of the WebView2 process of that kind under meloet, or None."""
    return next(((p, line) for p, k, line in web_processes(pid) if k == kind), None)


def end_app(launcher, pid):
    """Ends meloet (SIGTERM to it on Linux, or to the launcher's group when meloet was not found; the whole tree on
    Windows) and waits for the launcher; after 30 s ends what is left by force."""
    if launcher.poll() is None:
        if WINDOWS:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)
        else:
            try:
                if pid == launcher.pid:
                    os.killpg(launcher.pid, signal.SIGTERM)
                else:
                    os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    try:
        launcher.wait(timeout=30)
    except subprocess.TimeoutExpired:
        if WINDOWS:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(launcher.pid)], capture_output=True)
        else:
            try:
                os.killpg(launcher.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        launcher.wait()


def kill_web(pid, kind):
    """Ends the WebView2 process of that kind under meloet. Returns its pid, or None."""
    found = web_process(pid, kind)
    if found:
        subprocess.run(["taskkill", "/F", "/PID", str(found[0])], capture_output=True)
    return found and found[0]


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--song")
    ap.add_argument("--window", default="1920x1080")
    ap.add_argument("--js", action="append", default=[])
    ap.add_argument("--arg", default="null")
    ap.add_argument("--commands", default="")
    ap.add_argument("--ui-script")
    ap.add_argument("--env", action="append", default=[])
    ap.add_argument("--kill", action="append", default=[])
    ap.add_argument("--seconds", type=float, default=120)
    a = ap.parse_args(argv)

    raw = os.path.join(a.out, "raw")
    os.makedirs(raw, exist_ok=True)
    for name in os.listdir(raw):
        os.remove(os.path.join(raw, name))
    work = tempfile.mkdtemp(prefix="meloet-probe-")
    folders = {name: os.path.join(work, name) for name in ("config", "state", "songs", "sounds", "measure", "webview")}
    for d in folders.values():
        os.makedirs(d)

    evals, wanted = [], []
    for item in a.js:
        name, rest = item.split("=", 1)
        path, at = rest.rsplit("@", 1)
        with open(path, encoding="utf-8") as f:
            evals.append({"afterMs": int(at), "js": WRAP % (f.read(), a.arg, json.dumps(name))})
        wanted.append(name + ".json")
    env = agent_env()
    env.update(MELOET_CONFIG_DIR=folders["config"], MELOET_STATE_DIR=folders["state"],
               MELOET_SONGS_DIR=folders["songs"], MELOET_SOUNDS_DIR=folders["sounds"],
               MELOET_MEASURE_DIR=folders["measure"], MELOET_WINDOW=a.window,
               MELOET_EVAL=json.dumps(evals), MELOET_EXIT_AFTER_MS=str(int(a.seconds * 1000) + 60000))
    if a.commands:
        env["MELOET_COMMANDS"] = f"[{a.commands}]"
    if a.song:
        env["MELOET_OPEN_SONG"] = os.path.abspath(a.song)
    if a.ui_script:
        env["MELOET_UI_SCRIPT"] = a.ui_script
        wanted.append("ui-script.json")
    if WINDOWS:
        env.update(WEBVIEW2_USER_DATA_FOLDER=folders["webview"], MELOET_PAGE_LOG="1")
    for item in a.env:
        k, v = item.split("=", 1)
        env[k] = v

    kills = []
    for item in a.kill:
        kind, at = item.rsplit("@", 1)
        kills.append([int(at), kind, None])

    cmd = [app_bin] if WINDOWS or not shutil.which("dbus-run-session") else ["dbus-run-session", "--", app_bin]
    t0 = time.time() * 1000
    # On Linux in a group of its own, so that what dbus-run-session started can be ended with it.
    launcher = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                start_new_session=not WINDOWS)
    reader = threading.Thread(target=stamp, args=(launcher.stderr, os.path.join(raw, "meloet.stderr"), t0), daemon=True)
    reader.start()
    pid = meloet_pid(launcher)
    watch = subprocess.Popen([sys.executable, "-I", os.path.join(here, "rss_watch.py"), os.path.join(raw, "rss.json"), str(pid)])

    def done():
        for name in wanted:
            path = os.path.join(folders["measure"], name)
            if not os.path.exists(path):
                return False
            if name == "ui-script.json":
                try:
                    with open(path, encoding="utf-8") as f:
                        r = json.load(f)
                except (OSError, ValueError):
                    return False
                if not (r.get("done") or r.get("error")):
                    return False
        return True

    how = "stopped"
    ended_ms = 0.0
    browser = left = stayed = None
    try:
        try:
            while time.time() * 1000 - t0 < a.seconds * 1000:
                if launcher.poll() is not None:
                    how = f"ended by itself ({launcher.returncode})"
                    break
                if WINDOWS and browser is None and time.time() * 1000 - t0 > 3000:
                    browser = (web_process(pid, "browser") or (None, None))[1] or None
                for k in kills:
                    if k[2] is None and time.time() * 1000 - t0 >= k[0]:
                        k.append([[p, kind] for p, kind, _ in web_processes(pid)])
                        k[2] = kill_web(pid, k[1]) or 0
                if wanted and done():
                    how = "every probe reported"
                    break
                time.sleep(0.2)
            else:
                how = "timeout"
            ended_ms = time.time() * 1000 - t0
            # The frame profile is sent every 2 s.
            if launcher.poll() is None:
                time.sleep(4)
            if WINDOWS and launcher.poll() is None:
                left = [[p, k] for p, k, _ in web_processes(pid)]
        finally:
            end_app(launcher, pid)
            try:
                watch.wait(timeout=30)
            except subprocess.TimeoutExpired:
                watch.kill()
        reader.join(timeout=5)
        if WINDOWS:
            # WebView2 processes of this run still there 5 s after meloet ended (they are ended now).
            time.sleep(5)
            w = win()
            mark = os.path.basename(work).lower()
            stayed = [p for p, (_, exe) in w.processes().items()
                      if exe == "msedgewebview2.exe" and mark in w.command_line(p).lower()]
            for p in stayed:
                subprocess.run(["taskkill", "/F", "/PID", str(p)], capture_output=True)
        for name in os.listdir(folders["measure"]):
            shutil.copy(os.path.join(folders["measure"], name), raw)
        with open(os.path.join(a.out, "run.json"), "w", encoding="utf-8") as f:
            json.dump({"args": argv, "endedMs": round(ended_ms), "how": how, "exitCode": launcher.returncode,
                       "kills": kills, "pid": pid, "browserCommandLine": browser, "webProcessesAtEnd": left,
                       "webProcessesStayed": stayed}, f, indent=1)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"page_probe: {how} after {ended_ms / 1000:.1f} s; {a.out}")


if __name__ == "__main__":
    main(sys.argv[1:])
