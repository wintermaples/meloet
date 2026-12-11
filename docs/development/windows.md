# Developing on Windows

Windows 11 (x64). **meloet runs on Windows as a public alpha, as on Ubuntu**; the person's guide to installing it is in [`README.md`](../../README.md). What is not written yet for Windows is sending to MIDI ports (outside devices and the MIDI clock) and the virtual keyboard and synth of the tests (see [Keyboards](#keyboards)); LV2 and the Wine host are Linux only. `meloet-app` builds, its window shows the page through WebView2 (greeting, state, Channels and the binary telemetry as on Linux), one meloet runs per user (a later start hands its song to the first one), a song given on the command line opens, the recovery file is written before the session ends, a page whose process ends is loaded again, the page follows the person's display language, and the PC's open, save and folder windows, File Explorer and the browser are reached as on Linux. Keyboards are heard (see [Keyboards](#keyboards)). The `windows/` folders of the crates that are not written yet still answer "not supported": sending to MIDI ports and the virtual keyboard and synth (`meloet-midi`), and what the table under [Checks](#checks) lists. The sound goes out through a WASAPI output of meloet's own, with the short periods of IAudioClient3; its tests play digital zero, the owner has used meloet through it by hand, and the checks a person makes by ear are listed under [Sound](#sound). The development setup works in full: every check, the screen's checks and build, the fake scenes in a browser, and the helpers of `CLAUDE.md`. What is the same on every OS (checks, development hooks, documents) is in [`README.md`](README.md).

## Setup

Every command of this repository is bash. On Windows that is Git Bash, which comes with [Git for Windows](https://gitforwindows.org/).

Only the C++ build tools need administrator rights; the rest installs for one user.

```powershell
# As an administrator: the MSVC compiler and linker and the Windows SDK (Rust links with them; meloet-stretch compiles C++).
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

When winget cannot open its source there (`0x8a15000f`), take the installer from Microsoft and give it the same arguments:

```powershell
Invoke-WebRequest https://aka.ms/vs/17/release/vs_BuildTools.exe -OutFile "$env:TEMP\vs_BuildTools.exe"
& "$env:TEMP\vs_BuildTools.exe" --passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended
```

```powershell
# As the developer.
winget install --id Rustlang.Rustup -e --source winget
winget install --id Python.Python.3.13 -e --source winget --scope user
winget install --id Anthropic.ClaudeCode -e --source winget   # only for the helpers of CLAUDE.md, which ask a stronger model through `claude -p`
```

Node.js 26.13.1 (the version of CI): the Windows installer needs administrator rights; the zip of [nodejs.org](https://nodejs.org/dist/v26.13.1/) (`node-v26.13.1-win-x64.zip`, checked against `SHASUMS256.txt`) unpacked as `~/.local/node` does not. `scripts/env.sh` finds either.

Then, in Git Bash at the root of the checkout:

```bash
source scripts/env.sh             # cargo, node, npm, python3 and claude on PATH (also what was installed after this shell started)
rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy
rustup default 1.100.0
cargo install --locked cargo-deny@0.20.2   # used by the license check
git config core.longpaths true    # worktrees and node_modules make long paths
cargo fetch --locked              # the crates of Linux and of Windows: `npm run build` lists them offline
(cd ui && npm ci)
```

The versions are those of `.github/workflows/ci.yml` (Rust 1.100.0, Node.js 26.13.1, cargo-deny 0.20.2).

## What differs from Linux

- **Line endings.** `.gitattributes` keeps text LF in every checkout. Leave it so: a bash script with CRLF does not run, and the files Rust's tests write for the screen would differ from what git holds.
- **`source scripts/env.sh`** in place of `source ~/.cargo/env`. It is the same file on every OS; `scripts/check-all.sh` sources it by itself. It also gives bash the name `python3` (Python for Windows installs `python` and `py`).
- **Links.** `ln -s` in Git Bash copies the folder. `scripts/link-dir.sh <target> <link>` makes a symlink on Linux and a junction on Windows (no administrator rights, no Developer Mode): for `ui/node_modules` in a worktree and for the sound pack beside a build.
- **File names.** The disk does not tell `Tip.svelte` from `tip.svelte`. Two files of one folder whose names differ only in case, or whose import names do (`Tip.svelte` and `tip.svelte.ts`), break the screen's checks on Windows; `node tools/arch/ui_graph.mjs --check` fails on them on every OS.
- **Paths in tests.** `new URL(import.meta.url).pathname` is `/C:/…` on Windows. The screen's tests use `filePath(import.meta.url)` of `ui/tests/support/here.ts`.
- **The license list.** `NOTICE` and the list of 「meloet について」 name the parts of the Linux build and of the Windows build together; `tools/licenses/inventory.mjs` reads both targets on either OS (offline: `cargo fetch --locked` brings the sources of both), so `node licenses/check.mjs` gives the same answer on both. `NOTICE` also names what the installer carries (`licenses/installer.json`).

## Checks

```bash
scripts/check-all.sh
```

On Windows it runs the screen's checks, formatting, the layers, clippy on every crate, the Rust tests of every crate and the licenses as on Linux. A crate whose tests wait for its Windows code would be left out of the Rust tests in the list at the top of `scripts/check-all.sh`; that list is empty and only shrinks. Tests that need what Windows does not have yet skip themselves: the two of `meloet-core`'s `service::outside` that send to a virtual synth (`meloet-midi`'s sending and the virtual synth answer "not supported").

The tests of the sound output that need a real output are run by themselves (under [Sound](#sound)). Linux only, for now: `scripts/check-all.sh --devices` and `--release` (`scripts/check-release.sh`), the measuring tools but those under [Measuring](#measuring) (`tools/measure/`, `tools/design/shoot_app.py`), `scripts/build-deb.sh` and `scripts/make-apt-repo.sh`. Its Windows twin is [`scripts/build-windows-installer.sh`](#build-the-installer).

## Running meloet

The page is built first, as on Linux (the program carries `ui/dist` inside):

```bash
(cd ui && npm run build)
cargo build -p meloet-app -p meloet-plughost --features dev-hooks
target/debug/meloet.exe [song.meloet] 2>meloet.log
```

- **The plugin host.** meloet starts `meloet-plughost.exe` from its own folder, and `-p meloet-app` alone does not build it. One left there from an older build is no plugin host of this meloet: its scan does not begin with the hello of this meloet's wire version, so meloet records nothing of the bundles, gives the scan up and says so on stderr (`meloet: …\meloet-plughost.exe is no plugin host of this meloet (…); the plugin scan is given up`); no plugin is found until it is built again ([`architecture.md`](../architecture.md) 20-10).
- **WebView2.** The page runs in the WebView2 Runtime that Windows 11 brings (Evergreen, kept new by Windows; tried with 158.0.4370.45). Nothing is set for it: no flags, and the GPU is used as WebView2 decides (WebGL 2 through ANGLE on Direct3D 11). What the page costs there, and why nothing is set: [`docs/architecture.md`](../architecture.md) chapter 7, "WebView2 on Windows".
- **No console.** `meloet.exe` is a program of the desktop (`windows_subsystem = "windows"`): started from the Start menu or the file window it opens no console. What it writes to stderr reaches a file or a pipe the caller gives it, as above; the tests stay console programs.
- **The manifest** (`crates/meloet-app/build.rs`) says per-monitor DPI awareness (v2) and `longPathAware`. Paths longer than 260 characters work only where the PC's `LongPathsEnabled` is on (a machine-wide setting under HKLM that meloet never changes).
- **One meloet per user.** The first one holds a lock on `%LOCALAPPDATA%\meloet\app.lock` and listens on the named pipe `\\.\pipe\meloet-app-<SID>-<hash>`; an empty `app.sock` beside the lock says that it listens. A later meloet hands its song over and ends. It lets the first one bring its window to the front, which Windows allows when the person started the later one (a double click, the Start menu; not tried by hand yet). One started by a program in the background cannot: the first one's window then stays behind and asks for attention in the taskbar.
- **The PC's windows.** The open, save and folder windows are Windows' own (the common item dialog), each on a thread of its own and owned by meloet's window, which Windows keeps disabled while one is up; the page goes on moving. They offer the files the Linux ones offer; the save windows of an export and of the settings ask before a file is written over, 「名前をつけて保存」 does not (the song gets a folder of its own). Every open and save window names its one kind of file in 「ファイルの種類」 by its patterns, as Linux names its filters: `*.meloet` (open and 「名前をつけて保存」), `*.json` (the settings), `*.sf2 *.sfz`, `*.sfz`, the audio endings (bringing audio in, the reference), `*.png *.jpg *.jpeg`, `*.mid *.midi`, and for an export the format's ending (`*.wav`, `*.flac`, `*.mp3`, `*.mid`), or `*.*` where the name typed is the folder made (「ほかのソフトへ渡す」, 「箱詰め」). A save window puts that ending on a name typed without one; Linux's GTK window does not, and meloet adds it there itself. Tried: 「名前をつけて保存」 alone through its test (`a_real_save_window`, ignored): `*.meloet` in the box, and a name typed without an ending came back with `.meloet`. By hand: open each of these windows from meloet and see that 「ファイルの種類」 is not empty. A save window goes into a folder whose name is typed instead of answering, so meloet reads what the next Save gives (architecture chapter 18, "Save as", and X4). 「名前をつけて保存」 fills in the name the song will get there (「<name> 2」 beside a saved 「<name>」), so no folder of that name is there to go into. By hand: 「名前をつけて保存…」 of a saved song shows 「<name> 2」; Save once: the new song is 「<name> 2」 beside the first, with nothing made inside the first one's folder; typing the song's own name back and pressing Save twice, or choosing the song's own file in its folder, also gives 「<name> 2」 (「<name> 3」 when 2 is there). 「ほかのソフトへ渡す…」 (and 「箱詰め」) exported once, then 「えらぶ…」 and Save twice with the name as filled in: the dialog shows that folder and asks about the files in it before it writes. A song never saved starts the save window in `Music\meloet`, and so does the export's (「えらぶ…」 of 「書き出し…」; the folder is made then if it is not there). The title of an exported wav is in the PC's code page when that holds it (architecture chapter 10). By hand: export a song titled 「はじめての曲」 (artist 「わたし」) as wav, then in File Explorer show the Title column of its folder and open the file's Properties (the Details tab): both read 「はじめての曲」 and 「わたし」, not mojibake; a title with a character the code page lacks (an emoji) stays UTF-8 and shows wrong there. 「ファイルの場所をひらく」 shows the file picked out in File Explorer (else its folder); a file or an address (`https://` only) opens in the PC's default app.
- **Drops from File Explorer.** wry gives the place of a drag in physical px from the page's top-left; meloet divides it by WebView2's rasterization scale times its zoom, so it is in px of the page at any display scale. Tried: the scale read at 100 % (1). Not tried: a real drop from File Explorer, and 125 % or 150 % (a drag that a program in the background starts does not reach a window, and the display scale is the PC's setting). By hand: at each display scale, drag a `.wav` from File Explorer onto a track's lane in the arrange view; the clip lands under the pointer. A `.mid`, `.sf2` and `.sfz` dropped the same way are read as on Linux.
- **When the session ends** (power off, restart, sign out, an installer's Restart Manager), meloet writes the recovery file while Windows waits for its answer to `WM_QUERYENDSESSION` (at most 3 s of the 5 s Windows gives), then ends on `WM_ENDSESSION`. Without unsaved changes nothing is written.
- **When a WebView2 process ends.** The page's renderer is loaded again at once, and the page takes the whole state again; after a fourth end within 30 s it is loaded again only 30 s later, and until then closing the window writes the recovery file and ends meloet without asking. The GPU process comes back by itself. When the browser process ends, the web view is gone for good: meloet writes the recovery file and ends (exit code 0), once WebView2 says so, which after an end by force can take seconds. Closing the window when the page has not answered for 5 s (it is asked every second) does the same without waiting for WebView2: the recovery file, then the end, the browser process ended first when it does not answer (`meloet: the page does not answer the close; meloet ends`). A page that answers asks about unsaved changes as usual. Each end is a line on stderr (`meloet: the page's process ended (terminated, exit code 1)`), and so is a page that does not answer. The runs and their numbers: [`docs/architecture.md`](../architecture.md) chapter 7, "When a WebView2 process ends".
- **The language.** Until one is chosen in the settings, the page follows the first of the person's Windows display languages (Settings → Time & language → Language & region): Japanese when it starts with `ja`, English otherwise. Only when Windows gives none does the user's regional format decide the same way. Tried on a PC whose display language and regional format are `ja-JP`: the page came up in Japanese.
- **Started as an administrator.** A meloet started with "Run as administrator" makes its private folders (the lock's, the AI link's and its scratch folder) owned by the Administrators group, as Windows does for an administrator. A meloet started later the usual way takes such a folder as its own only while its list lets in no one but this user, SYSTEM and the administrators; any other folder someone else owns is refused, as before (architecture chapter 10, "A private folder of the administrators, on Windows"). Tried with made-up SIDs only: this PC's account is no administrator.

### Keyboards

meloet hears keyboards through WinRT's `Windows.Devices.Midi` ([`architecture.md`](../architecture.md) 5): a keyboard plugged in or pulled out shows on the screen as on Linux, its keys and its button port (MCU transport buttons) are heard, and two of the same model are told apart as on Linux. Nothing needs installing; with Windows MIDI Services (`sc query midisrv`) several programs can open one keyboard.

Tried here (Windows 11 build 26300, Windows MIDI Services running, an M-Audio Keystation 49 MK3): its two ports (「Keystation 49 MK3」 and 「MIDIIN2 (Keystation 49 MK3)」, one container) make one keyboard 「Keystation 49 MK3」, found and opened in about 40 ms; the MIDI thread started and stopped hundreds of times without a hang or a thread or handler left behind; the messages Windows makes (notes, controllers, the bend, a clock, system exclusive) are read as Linux reads them. About one opening in 100 never ended on its own; it is asked for again after 1 s, and the second try opened the port every time.

A keyboard plugged in while meloet runs was seen, now and then, not to show at all (the Keystation, Windows MIDI Services running). An opening that ends with no port, or that Windows refuses to start, does not make a port one that cannot be opened at once, as Windows may tell of a port a little before it can be opened: a port gets 4 tries: one that ends with no port is tried again 250, 500 and 1000 ms later, one that hangs is cancelled after 1 s and asked again, a port waiting for its next try holds no other port back, and the line that the keyboard was found but could not be used (`CannotOpen`) comes only after the last try, about 2 s after the port was told of ([`architecture.md`](../architecture.md) 5). These rules are tested with made-up orders of arrivals, failures and hangs (`cargo test -p meloet-midi --lib openings`). The failure itself was not reproduced here: no keyboard could be plugged in and out while this was written, so whether the first opening really fails, and whether 2 s is enough, is not known.

Not written yet: sending to MIDI ports (outside synths, the clock out; the list of ports to send to is always empty), the virtual keyboard and synth (`meloet-vkeys` answers "not supported": the WinRT MIDI API makes no port, so one would need something installed). So the tests that play through a virtual keyboard stay Linux only, and `MELOET_ACCEPT_VIRTUAL` finds nothing.

By hand, with a keyboard (not tried yet, as nobody could press keys):

1. Start meloet with no keyboard, then plug one in: 「鍵盤をさがしている」 goes, the keyboard's name shows in the input meter, and the output chooser opens when no output is chosen yet.
2. Play: the notes sound and show in the input meter at once; the sustain pedal, the bend and the modulation wheel move the meter's readings; record a few bars and see the notes where they were played; the transport buttons (play, stop, record, the cursor) act as on Linux.
3. Hold a chord (and the pedal) and pull the cable out while holding: the sound stops, nothing stays lit, meloet keeps running and says the keyboard went; nothing hangs, also when meloet is closed right after. A keyboard with two ports (the Keystation's second is 「MIDIIN2 (…)」) goes once: no keyboard named after its second port shows for a moment.
4. Plug it in again: the same name comes back, and the keys sound again without a restart; here too no keyboard named after its second port shows first.
5. With meloet running, open the keyboard in another program too (a DAW, a browser page with Web MIDI): both hear the keys. Then start meloet while the other program has it open: the keyboard shows in meloet too. Where Windows lets one program alone open a port (without Windows MIDI Services), meloet does not show a keyboard another program holds until Windows tells of it again (plugged in again); meanwhile the status line says that another app may be using it, and the sound settings say the same under the keyboards.
6. Two keyboards of the same model: both show (the second with 「（address）」 after its name), and both are heard.
7. Plugging in while meloet runs, many times: with meloet running and the song stopped, pull the keyboard out and plug it in again 20 times, at different speeds (at once, after a second, after 10 s), also through a USB hub and into another port. It shows every time within about 2 s, and its keys sound. If it does not show once, note how it was plugged in, whether the status line and the sound settings said it was found but could not be used, and whether plugging it in again brought it back.

#### Why a keyboard is not heard

When a keyboard is plugged in and does not show, meloet says what it can tell of the reason: the status line says the first while no keyboard is heard (in place of 「鍵盤をさがしています…」), unless it is an old MIDI driver, and the sound settings list them all under the keyboards ([`architecture.md`](../architecture.md) 5, "Why a keyboard is not heard"; spec 7 A-37). It reads what Windows lets any user read, with no administrator rights. It tells apart:

- **A keyboard whose port cannot be opened.** Its port is there, and every try to open it failed. Without Windows MIDI Services (the service `midisrv` not running), only one program at a time can open a port, so meloet adds that another app may be using it.
- **A device the PC cannot run.** A device of the sound and MIDI class (the MEDIA class, as Device Manager's 「サウンド、ビデオ、およびゲーム コントローラー」) is plugged in, Windows gives it a problem code (Device Manager's yellow mark: code 10, 43 …), and no keyboard of it is heard. Its name and its driver's name and maker are said. A device the person disabled in Device Manager (code 22) is not: it is off by their choice.
- **An old MIDI driver.** A MIDI driver of the old kind (WinMM, a `.drv` file such as KORG's or an old M-Audio one) is listed in `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Drivers32` (the values `midi`, `midi1` … `midi9` that are not Windows' own `wdmaud.drv` or `wdmaud2.drv`). Programs of the old kind load it, and it is known to keep keyboards from showing; meloet names it by its file's description and company, in the sound settings only. It never takes the status line: every third-party WinMM driver (a virtual MIDI cable, a soft synth) is one, and a PC with one would never say 「鍵盤をさがしています…」.

What it cannot tell, and why:

- **Which program holds a port.** Windows does not say which process has a MIDI port open without administrator rights; with Windows MIDI Services no program holds one alone anyway (tried here: a port open in another process, through WinRT and through WinMM as a DAW opens it, still opened in meloet).
- **A device with no driver.** A device Windows has no driver for at all has no class yet (code 28), so it cannot be told from any other unknown device.
- **A device that works but gives no port.** A device of the sound class whose maker's driver gives no WinRT port is not told: a working audio interface looks the same.

Tried here (Windows 11 build 26300, Windows MIDI Services running, an M-Audio Keystation 49 MK3): the devices, their problem codes and drivers, the `Drivers32` list (only Windows' own drivers here) and the state of `midisrv` read without administrator rights; a port held by another process opened in meloet too, and nothing was said. Not tried: a device with a problem code, an old driver installed, and Windows without Windows MIDI Services (stopping the service needs administrator rights).

By hand (not tried yet):

1. An old vendor driver: on a PC with an old KORG USB-MIDI driver (or another `.drv` in `Drivers32`), start meloet with no keyboard heard: the status line still says 「鍵盤をさがしています…」, and the sound settings name the driver and its maker under the keyboards.
2. A DAW holding the port without Windows MIDI Services (Windows 10, or `midisrv` stopped): open the keyboard in the DAW, then start meloet: the status line says the keyboard may be in use by another app; close the DAW and plug the keyboard in again: it shows.
3. A device with a problem code: plug in one whose driver fails: the status line and the settings name the device and its driver; unplug it: the line goes within a second. Disable a device of the sound class in Device Manager (code 22), a keyboard's or another USB one's: nothing is said of it.
4. With a keyboard heard and another one in trouble: the status line speaks of the heard one; only the settings list the trouble.

### Plugins

VST3 plugins are looked for in `%LOCALAPPDATA%\Programs\Common\VST3` (this user's) and `%CommonProgramFiles%\VST3` (every user's; `C:\Program Files\Common Files\VST3`), in both forms: a bundle folder (`Name.vst3\Contents\x86_64-win\Name.vst3`) and a single `Name.vst3` file. They are read by the scan process and played in `meloet-plughost.exe` as on Linux, and their windows open on the desktop ([`architecture.md`](../architecture.md) 20-14, "On Windows"). LV2 is Linux only; CLAP is not in meloet.

Tried here, with the test plugin of `crates/meloet-plughost/tests/vst3_plugin/`: the scan of a bundle folder with Japanese in its name, while the plugin writes to the C runtimes' standard output; a single file in a path of over 300 characters (with `LongPathsEnabled` off) loaded and run through the shared memory, no sound; a window at 100 % that follows a size the view asks for and a size given from outside, closed by its ×, and gone with its process; a window that comes to the front when meloet lets its process (a window of the test stands for meloet's and gets an F24 key for the person's press; without the leave the window stays behind, with it a new, a raised and a minimised one come to the front, also when the key went into a window of another process inside the test's, as a click goes into WebView2's). Windows gives the front only to the program in front, so meloet lets the plugin's process just before it asks for a window ([`architecture.md`](../architecture.md) 20-14). The window tests are ignored by default; the one that sends a key wants nobody else using the desktop meanwhile:

```bash
cargo test -p meloet-plughost --features dev-hooks --test vst3 -- --include-ignored
```

Tried here with real plugins, below the app (the scan process and `meloet-plughost.exe` driven by the tests, the sound only in the shared memory): Surge XT 1.3.4 and Surge XT Effects 1.3.4 (Surge Synth Team's installer, for every user) and Virtual Pianist 1.4.1 (UJAM). Each is found by the scan process, loads, sounds from a key (Surge XT Effects: a sine through it), lists its parameters, gives its state and takes it back, and opens its window and closes it when asked. A plugin that is not installed is said and passed over. The tests are ignored by default; those that end in `_window` put the window on the desktop for about a second:

```bash
cargo test -p meloet-plughost --features dev-hooks --test real_vst3_windows -- --ignored --test-threads 1
cargo test -p meloet-plugin --lib surge::presets::tests::real_ -- --ignored   # Surge XT's patches beside its bundle, all listed and read
```

The plugins' first run makes their folders for the person: `Surge XT` in the documents folder, `UJAM\Virtual Pianist` in `%APPDATA%`. Surge XT Effects and Virtual Pianist touch some of their parameters as their window opens, with no person (what meloet makes of that is not looked at yet).

A `meloet-plughost.exe` of an older build beside `meloet.exe` finds no plugin ([Running meloet](#running-meloet)). A meloet whose scan has no hello (wire 11 and older) records every bundle as stopped in that case; such a record stays while its bundle is unchanged: 「もう一度ためす」 on each one in the list of plugins that stopped reads it again.

The scan never waits for ever ([`architecture.md`](../architecture.md) 20-4 and 20-10, "Scanning on Windows"). Tried here with the same test plugin, which `MELOET_TEST_VST3_FAULT` makes crash, abort, hang or show a box while it is read:

- A crash or an abort ends the scan process at once (24–90 ms), with no box of Windows and no crash report held.
- A plugin that hangs leaves the scan process waiting after it said which plugin it reads; meloet ends it 30 s after that (`TerminateProcess`) and records the plugin as stopped. The whole core does so with the fake bundles of `meloet-plughost` in `crates/meloet-core/tests/plugin_scan.rs`, which `scripts/check-all.sh` runs; alone:

  ```bash
  cargo test -p meloet-core --features dev-hooks --test plugin_scan
  ```
- A plugin that shows a box: the box stays on the desktop. Closed, the scan goes on; else the box goes with the process at the time limit. This test puts a box on the desktop and is ignored by default (the command above runs it, and closes the box itself).
- A bundle with a `moduleinfo.json` that names its plugin fully is found without its library being loaded (the library would crash the scan), and a stale file does not keep the plugin's other classes from loading (`tests/vst3.rs`, and `tests/moduleinfo.rs` on every OS).

Presets ([`architecture.md`](../architecture.md) 24-16 I and J): `.vstpreset` files are read from `VST3 Presets` of the documents folder (the person's; saved there), of `%APPDATA%` and of `%ProgramData%`; a file that is online only (OneDrive) is listed by its name and fetched only when it is loaded (tried with the offline mark of `attrib +O`). Surge XT's patches are looked for in the first `SurgeXTData` folder up from the plugin's library (its installer makes `VST3\Surge Synth Team\SurgeXTData`, a link to `%ProgramData%\Surge XT`), else in `%ProgramData%\Surge XT`, and the person's in `Surge XT` of the documents folder; tried with Surge XT 1.3.4: its 3008 patches listed and read (not through the AI link). LV2 presets are Linux only.

By hand, with real VST3 plugins (not tried yet):

1. A plugin installed for this user only (in `%LOCALAPPDATA%\Programs\Common\VST3`) and one for every user: both are found by the scan, show on the shelf and sound on a track. Surge XT, Surge XT Effects and Virtual Pianist in meloet itself: on the shelf after the first scan, Surge XT and Virtual Pianist sound on a track from a keyboard, Surge XT Effects in an insert slot, their windows open from meloet, and a song with them saved and opened again sounds the same.
2. A plugin whose window can be resized (Surge XT, Vital): drag its border and its corner; the plugin's view follows, and its own resize handle makes the window follow.
3. A plugin that opens dialogs or menus of its own (a file dialog to load a preset, a right-click menu): they open over its window, the keys go to them, and meloet still plays meanwhile; closing them leaves the plugin's window as it was. Moving to meloet's window and back is told as leaving and entering the plugin's window once each.
4. At 125 % and 150 % display scale (Settings → System → Display): the window opens at the plugin's size for that scale, its text is sharp, and nothing is cut off.
5. Two monitors of different scales: drag a plugin's window from one to the other; it takes the size of the new scale (a plugin that knows scales) or keeps its size (one that does not), and nothing is cut off.
6. Open a plugin's window from meloet while meloet is in front: the window comes to the front and takes the keys, every time. Also: click meloet (the window goes behind it), then press the plugin's slot or name again, or its row in 「窓」: it comes back to the front; the same for one minimised to the taskbar; 「ぜんぶ前に出す」 with the windows of two different plugins (Surge XT and Surge XT Effects are two processes), both behind meloet, brings both in front of meloet, the one listed last in 「窓」 on top and taking the keys; the same with three windows over two processes (Surge XT on two tracks, which share one process, and Surge XT Effects in an insert), and again after clicking meloet. Open one and click another program before it is up (Surge XT takes about a second): it stays behind that program and its taskbar button asks for attention. When a window stays behind, meloet's stderr may say that the plugin's process may not bring its window to the front.
7. A plugin whose bundle has `Contents\Resources\moduleinfo.json`: after the first scan it is on the shelf, and its window opens once it is loaded. One without a window still says so once it is loaded.
8. A plugin that asks for something in a box of its own while it is scanned (a licence or a first-run box): the box shows on the desktop; answering it lets the scan go on, and leaving it for 30 s ends that plugin's scan (the box goes) and records it as stopped.
9. Presets with the AI link: `.vstpreset` files under `Documents\VST3 Presets\<vendor>\<plugin>\` are listed by `list_presets` and load, and one saved by `save_preset` lands there; with the documents folder in OneDrive and a preset set to "online only", listing does not fetch it and loading does.
10. Surge XT installed: `list_presets` lists its factory patches (from `SurgeXTData` beside its maker's folder) and the person's (from `Documents\Surge XT\Patches`), and they load.

### Places of its own

The development hooks of the core keep a run away from the person's songs and settings: `MELOET_CONFIG_DIR`, `MELOET_STATE_DIR` (the recovery file, the songs opened lately), `MELOET_SONGS_DIR`, `MELOET_SOUNDS_DIR`, `MELOET_MEASURE_DIR`. WebView2's own `WEBVIEW2_USER_DATA_FOLDER` moves the page's data (`EBWebView`). Not moved yet: the lock and the pipe's file (`%LOCALAPPDATA%\meloet\`, the person's own meloet's place), the empty folder Tauri makes for the web view (`%LOCALAPPDATA%\dev.meloet.app`), and what meloet keeps under `%LOCALAPPDATA%\meloet\` when it is used (the plugin scan, SF2 and SFZ files, the waveform cache `cache\peaks`).

### Files only in the cloud

A file of the shelf's 「素材」 folders that OneDrive keeps "online only" is listed without being opened, and its row says 「クラウドにだけあります」 in place of its length; trying or placing it says 「このファイルはまだ PC にありません。使うと、ダウンロードします。」, and Windows downloads it as meloet reads it, off the screen's path ([`docs/architecture.md`](../architecture.md) 27-13). The tests mark a file `OFFLINE` (`attrib +O`); the two `RECALL_*` attributes of a real OneDrive file cannot be set by a test, so a real folder is checked by hand (not tried yet: no OneDrive account was signed in where this was built):

1. In a folder that OneDrive syncs, put a few `.wav` loops, one with a tempo in its name (`loop_120bpm.wav`) and one without. Right-click each in File Explorer → "Free up space": its state shows the cloud icon.
2. Add the folder in the shelf's 「素材」 (「フォルダを足す…」): the rows show at once with 「クラウドにだけあります」 on the right, and File Explorer still shows the cloud icon on every one of them (nothing was downloaded). Also after 「さがしなおす」 and after meloet starts again.
3. Choose one row (a press or ↑ ↓): the status line says the sentence above, the row says 「読みこみ中…」 while OneDrive downloads it, the screen keeps moving (scroll the arrange, play keys), and the loop sounds once it is in. File Explorer now shows it on the PC, and the row shows its length.
4. Drag another row only in the cloud onto the arrange (and Enter on a third): the sentence shows, the clip comes when the download is over, and the row's mark goes.
5. Turn the network off and choose a row only in the cloud: after OneDrive gives up, the row says 「鳴らせません」 and meloet goes on.

### Sound

- **The output** is a WASAPI shared stream of meloet's own ([`docs/architecture.md`](../architecture.md) 4-3), never exclusive. With IAudioClient3 its period is the largest the audio engine offers that is not above the buffer of the sound settings (on this PC at 48 kHz: 128 frames for 64 and 128, 256 for 256, 480 above), and its rate is the one of the endpoint's format in Windows' sound settings, whatever meloet's settings ask. It writes one line on stderr when it starts, for example `meloet: the output runs (IAudioClient3): periods of 128 frames at 48000 Hz, a buffer of 280 frames, the stream's latency as Windows says it 0 us`; the sound settings show the buffer that runs. Windows' settings are only read.
- **The input** is a WASAPI shared capture stream of meloet's own too ([`docs/architecture.md`](../architecture.md) 4-3), never exclusive, at the output's rate: when the endpoint's format runs at another rate, Windows' audio engine converts. (cpal's capture asked for no conversion, so a microphone at 48 kHz beside an output at 44.1 kHz did not open, and 「遅れを測る」 said there was no input.) The loopback of an output (Linux's monitor of a sink) is not opened. It writes one line on stderr when it starts, for example `meloet: the input {0.0.1.00000000}.{…} runs: 2 of its 2 channels at 44100 Hz (its mix format 48000 Hz), a buffer of 8820 frames`. The inputs can be chosen under 「歌の入口」 of the sound settings and on its 「くわしい設定」 page; the choice is kept in the settings.
- **Priority**: the audio threads join MMCSS's task "Pro Audio" themselves, with no administrator rights ([`docs/architecture.md`](../architecture.md) 23-10): the output's and the input's threads before they start, each render worker before its first job, and the plugin host's audio threads. Each leaves the task before it ends. stderr says once what each got, for example `meloet: the audio output thread runs in MMCSS's task Pro Audio (thread priority 15)` and `meloet: 3 render workers run in MMCSS's task Pro Audio (thread priority 15)`. MMCSS takes 32 threads of a process and 128 of the PC; a thread it refuses runs at a normal priority (a worker it refuses is not used), and the log says why (`os error 565`). On this PC, at 256 frames with eight tracks burning 60 % of each block and the PC kept at 100 % (16 processes that never sleep, and a build beside them in most runs): no underrun with the output's thread alone or with 3 MMCSS workers, 6 with 3 workers at a normal priority; at 90 % every way had underruns (MMCSS workers 0 to 183 in 10 s, normal workers 191 to 306, the output's thread alone 222 to 411).
- **Tests with a real output**, digital zero only (no instrument, no click, no test tone):

  ```bash
  cargo test -p meloet-engine --features dev-hooks --test device_windows -- --ignored --test-threads 1 --nocapture
  ```

  The output is `MELOET_TEST_OUTPUT` (an endpoint id) or the default one; `MELOET_TEST_FRAMES` is the buffer asked for (256), `MELOET_TEST_SECONDS` how long the silent run lasts (2), `MELOET_TEST_ROUNDS` how often the output is opened and closed (20). For measurements the silent run can carry work that still gives digital zero: `MELOET_TEST_LOAD` (the share of each block, in thousandths, that eight tracks burn; 0), `MELOET_TEST_WORKERS` (0) and `MELOET_TEST_WORKER_PRIORITY` (`normal`, or else MMCSS); it then prints the workers' counts too. The input test opens every input of the PC at the output's rate, one after another, for 1.5 s each (Windows shows the microphone in use), and keeps nothing; the test of 「遅れを測る」 opens the default input, for a few seconds, and sends its five clicks as digital zero. Without `--ignored`, only the test that needs no output runs (as on CI, whose runners have no audio endpoint).
- **Tried on this PC**, with digital zero (the headphone jack of a High Definition Audio Device: float, 2 channels, 48 kHz; the engine offers 128 to 480 frames in steps of 32; debug build, with another build running beside it):
  - Asked 256: periods of 256 frames, a buffer of 562; the stream's delay 11.1 ms; key to the output 11.4 to 11.7 ms; the process 1.3 % of one core.
  - Asked 64 or 128: periods of 128 frames, a buffer of 280; the stream's delay 5.8 to 5.9 ms. Three minutes at 128: 67,494 blocks of the 67,500 the time holds, no underrun, no late block, nothing lost, no allocation inside a block, the process 1.4 % of one core.
  - 300 openings and closings in 9.5 s: no block after a close, no handle kept (176 after the first, 177 at the end).
  - Both microphone inputs (2 channels, their format at 48 kHz) beside the output at 44.1 kHz: each opened at 44.1 kHz, blocks of 448 or 449 frames, the first frame of a block about 10.4 ms before the wake that reads it, 1.5 s with nothing dropped and the frames at the output's rate.
  - meloet itself, its settings asking 64 frames at 44,100 Hz: the output ran at 128 frames and 48,000 Hz, and the status line and the sound settings showed what runs beside what was asked.
- **Where recorded keys stand** ([`docs/architecture.md`](../architecture.md) 12). There is no virtual keyboard and no private sound server on Windows, so `tools/measure/record-timing.sh` and `latency.sh` do not run; what can be measured without a person is one test below the app:

  ```bash
  MELOET_TEST_SECONDS=30 MELOET_TEST_FRAMES=128 cargo test -p meloet-engine --features dev-hooks --test device_windows recorded_keys -- --ignored --nocapture
  ```

  It records on a real output that plays digital zero, makes up a key every 37 to 44 ms with meloet's clock as its time, and sets each recorded tick beside the place the device's own clock (`IAudioClock::GetPosition`, every reading as it came, the middle of those within 150 ms) gives that moment. It shows that the engine's times and sums are right and steady. It does not show the time from a finger to the port's handler, nor what the device adds after its clock: those need a person (below).

  On this PC (the same headphone jack, debug build, 30 s and 734 keys each, no other build running, the PC not otherwise made quiet):

  | asked | period | the stream's delay | engine's time − the device's (middle, p95, most) | a key's error (middle, p95, most), ticks at 120 | the same in ms |
  | --- | --- | --- | --- | --- | --- |
  | 128 | 128 | 5.95 ms | 1.2, 4.1, 6.7 µs | 0.005, 0.015, 0.025 | 0.001, 0.004, 0.007 |
  | 256 | 256 | 11.1 ms | 2.8, 6.2, 10.0 µs | 0.008, 0.022, 0.028 | 0.002, 0.006, 0.007 |
  | 1024 | 480 | 20.4 ms | 3.3, 10.0, 14.6 µs | 0.009, 0.030, 0.048 | 0.002, 0.008, 0.012 |

  No underrun in any run. A reading of the device's clock by itself lies 5 to 9 µs from the middle of its neighbours (35 µs at most), and the device runs 15.6 to 15.9 ppm slower than the performance counter. `GetStreamLatency` is 0, also for an ordinary shared stream (`what_windows_says_of_an_ordinary_shared_stream` prints it: a period of 10 ms, a buffer of 1056 frames, the position 32.5 ms behind what was written with the buffer kept full).
- **「遅れを測る」** runs the code Linux runs. Tried in silence (`the_latency_measurement_runs_its_way_in_silence_and_hears_nothing`): five clicks of digital zero went out, the default input's blocks (448 or 449 frames, its format at 48 kHz, the stream at the output's 44.1 kHz) came with the time of their first frame on meloet's clock, about 10.4 ms before their wake, and the answer was "too quiet". The choosing, keeping and opening of the input, and 「遅れを測る」 with no input, are tested in the core with a list of inputs shaped as Windows gives them (`the_inputs_windows_lists_are_chosen_kept_opened_and_measured_with`). The sums are tested with made-up streams shaped as Windows' are (`cargo test -p meloet-engine --lib probe`).
- **The port's own time of a key** is printed beside meloet's clock by `MELOET_MIDI_SECONDS=20 cargo test -p meloet-midi --lib the_ports_time -- --ignored --nocapture` while somebody presses keys. Run here with nobody at the keyboard: both ports opened, no message. This PC has no MIDI port that loops back (inputs: 「Keystation 49 MK3」, 「MIDIIN2 (Keystation 49 MK3)」; outputs: those two and 「Microsoft GS Wavetable Synth」), so no key could be sent through Windows by a program. With `MELOET_MIDI_IDENTITY=1` the test also sends the universal identity request to the outputs named as an input is, which a device may answer without a person; not run here.
- **By hand, the timing** (not tried yet: it needs a person, a cable or a microphone):
  1. Keys on the click: record 16 bars at tempo 120 with the metronome on, one key on every beat, through headphones on a wired output at the buffer 128. Open the piano roll and read how far the notes stand from the beat lines. A steady player lands within about ±20 ms (±77 ticks at 120) with the middle near the line, a little early or late by habit. A middle that is late by more than about 10 ms (40 ticks) at every buffer says the output has a delay Windows does not tell (try another output); a middle that moves when the buffer goes from 128 to 256 to 1024 says the block times are wrong, which is a bug. Bluetooth is expected to come out late, by 100 ms or more.
  2. The port's time: run the test of the port's time above and press about 50 keys over 20 s. If "handler − port's time is at least" stays the same from the first half to the second (within 100 µs) and the handlers ran well under 1 ms after it, the port's time is on the performance counter. Tried once by hand (the owner, a Keystation 49 MK3): it is, in steps of 1 ms, with the handlers 0.6 ms after it in the middle; meloet keeps the handler's time (architecture, chapter 10). Worth repeating with another keyboard or driver: write the printed lines into a pull request.
  3. 「遅れを測る」 with a cable from the headphone jack to the line input (or a microphone held at the speaker; turn the volume down first, the click is loud): open the sound settings, choose that input, run the measurement three times. It should say a value each time, the three within one frame (0.02 ms at 48 kHz) of each other with a cable. Expected with a cable on a built-in codec: 1 to 5 ms (the converters only); through a USB box 2 to 10 ms; with a microphone add 3 ms for every metre. With no cable it must say that it heard nothing.
  4. A recorded voice: with the measured value in place, record the metronome's click from the headphones with the microphone (or through the cable) for a minute and look at the waveform against the beat lines, at the start and at the end: it stands on the lines at both. A clip that slides along the song says the input's and the output's clocks run apart (two devices); note the two devices and how far it slid.
- **By hand**, not tried yet (a person has to listen):
  1. Hear it: the built-in piano, a song and the test tone of the sound settings sound clean, with no crackle, at the buffers 64, 128 and 256 of the sound settings.
  2. Pull out the headphones while a song plays: the sound stops as when an output goes away on Linux (8-1), meloet goes on running, and the sound comes back when they are put in again.
  3. Change Windows' default output while a song plays: meloet stays on the output it was given (8-1); only the order of the list changes.
  4. A Bluetooth output: it opens (often at the engine's default period, 10 ms or more), sounds, and comes back after it was turned off and on.
  5. Change the endpoint's format while a song plays (Sound control panel → the device's Properties → Advanced → Default Format, for example 44100 Hz): Windows ends meloet's stream, the song stops where it was heard and the output opens again at the new rate with no text, as when only meloet's stream stops (spec 6); the song stays stopped there, and play goes on from there at the new rate (architecture 4-2).
  6. Start another program that runs the same output at short periods first (a second audio program at 256 frames): meloet runs at its period.
  7. The input: in the sound settings, the microphones show under 「歌の入口」 and on 「くわしい設定」, and either can be chosen there, an input with nothing plugged in too (as an output can); close meloet and start it again: the same one is chosen. Choose 「使わない」 on either page: it stays chosen on both, also after a microphone is plugged in and after meloet starts again, and a vocal track's ● opens no input. With the output's format at 44.1 kHz and the microphone's at 48 kHz (or the other way), 「遅れを測る…」 starts and measures (turn the volume down first; with no cable or microphone near the speaker it says it heard nothing), and with a vocal track's ● on its level bar moves when you speak. Disable every input in Windows' sound settings: 「遅れを測る…」 says there is no input; enable one again: it is found.

### Development hooks

The hooks of [`README.md`](README.md) work as on Linux, with these differences:

- `MELOET_SNAPSHOT` writes the page as WebView2 draws it (`CapturePreview`), without the window around it.
- `MELOET_PAGE_LOG=1` (Windows only) writes what the page says on its console, and what it throws that nobody catches, to stderr: `page <kind>: <text> (<url>:<line>)`.
- `MELOET_PCWINDOW_SHOT` draws the PC's window by `PrintWindow`, with the edges Windows keeps around it for resizing (a few black px).
- `MELOET_PIPE` has not been tried: a pipe there is a `\\.\pipe\…` that its driver (`tools/measure/remote.py`) would have to make.

### Measuring

What the page costs in WebView2 is measured with the release build and its development hooks, in Git Bash. `tools/measure/build-dev.sh` also builds `meloet-midi` and `meloet-plughost`, which was not tried on Windows; the page and `meloet.exe` alone:

```bash
(cd ui && MELOET_DEV_HOOKS=1 npm run build)
cargo build --release -p meloet-app --features dev-hooks
python3 -I tools/measure/make_song.py <dir>/pr10k.meloet --notes 10000 --bars 100
python3 -I tools/measure/make_song.py <dir>/t24.meloet --tracks 24 --notes 400 --bars 64
```

- **Keep the display on.** WebView2 takes its frames from the display's vertical blank. With the display asleep (the PC's power plan, or a remote session that leaves the console's display off) the frames come from a timer at about 57 Hz, and every frame time is wrong. `tools/measure/rss_watch.py` keeps the display from going to sleep while it runs (`SetThreadExecutionState`, for its own process) and writes whether it was on in each sample (`displayOn`); it does not wake one that is asleep: move the mouse first. Check that nothing else draws or builds (`tasklist`), and that no other meloet runs.
- **Frames while scrolling, zooming and dragging**: `tools/measure/ui-script.sh --no-build --script pr-scroll:300,pr-zoom:100,pr-drag:100 --song <dir>/pr10k.meloet --out <out>` and `--script mix-scroll:600 --song <dir>/t24.meloet`, as on Linux (`<out>/summary.md`). On Windows the run has its own songs, sounds and WebView2 data folders, and meloet is ended with `taskkill /F /T`.
- **The page itself**: `python3 -I tools/measure/page_probe.py <out> [--song FILE] --js NAME=tools/measure/probes/<probe>.js@MS [--arg JSON] [--ui-script …] [--commands …] [--env NAME=VALUE] [--kill renderer|gpu-process|browser@MS]` runs pieces of JavaScript in the page (`MELOET_EVAL`) and keeps what each returns in `<out>/raw/`, with the frame profile, the page's console (`MELOET_PAGE_LOG`) and the memory of meloet and of its WebView2 processes (`rss.json`); `<out>/run.json` has the browser's command line, which shows the browser arguments in effect. The probes in `tools/measure/probes/`: `arrange.js` (the arrange scrolled, its clips dragged, zoomed; its `ui-script.json` is read by `python3 -I tools/measure/ui_script_summary.py <out>/raw`), `contexts.js` (how many WebGL contexts live before the oldest is lost; `--arg '{"drop":20,"lose":true,"made":16}'`), `heap.js` (the page's JavaScript heap beside a long `--ui-script`; with `--env WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--enable-precise-memory-info` for Chromium's exact numbers, which WebView2 adds to wry's own arguments), `raf.js` (what an animation frame's timestamp means), `lost.js` (contexts lost and restored when `--kill` ends a process).
- **Memory**: `rss.json` holds the working set and the private bytes of `meloet.exe`, of WebView2's renderer (the page), of its GPU process and of all its processes. They are found as children of `meloet.exe`: other programs run `msedgewebview2.exe` too (Windows's search box, other apps), which do not count.
- **Key → screen**, without a keyboard: give `page_probe.py` `--commands` that turn 「キーで弾く」 on (`{"type":"typedKeys","on":true}`) and play keys (`{"type":"typedKey","note":60,"down":true,"tUs":0}`; a time of 0 is taken as the moment the core gets it); `python3 -X utf8 -I tools/measure/summarize.py <out>/raw` reads `key-to-screen.json` from that moment (`-X utf8`: the Japanese console's code page cannot print its dashes, and `-I` ignores `PYTHONUTF8`). Its "drawn (rAF)" is the timestamp of the frame that drew the key, which in Chromium is the frame's begin time, before its callback runs; so it also prints "Rust -> the start of the rAF callback that drew it" (`callbackMs` of `key-to-screen.json`, `performance.now()` when that frame's callback started); in WebKitGTK a frame's timestamp is about when its callback runs, so this line is the one to set beside WebKitGTK's drawn line. `raf.js` measures how far the two are apart in every frame. Key → screen with a real keyboard has not been measured on Windows yet. A real keyboard's keys cannot be made up on Windows (no virtual keyboard); where recorded keys stand is measured below the app (["Sound"](#sound)).

A Windows twin of `scripts/check-release.sh` needs: building `meloet.exe` (it builds now), `meloet-plughost.exe` and `meloet-mcp.exe` with and without `dev-hooks` the way they are handed out, looking for the hooks' names in the `.exe` files (the Linux script uses `strings`, which Git Bash does not have; `grep -a` or a few lines of Python do), and writing the page out of the program (`MELOET_ASSETS_OUT`, the ignored test `embedded_page`). [The installer's script](#build-the-installer) already builds the three programs as they are handed out and looks for the hooks' names in them with `grep -a`; it does not build them with the hooks (which shows that the names looked for are the right ones) nor look into the page inside `meloet.exe`.

## VS Code

`.vscode/` is the same on both OSes; what only one OS needs is under `"linux"` or `"windows"` in the files.

- "meloet (debug)" starts vite, then builds Rust for debugging (`meloet.exe` and `meloet-plughost.exe`) and runs `meloet.exe` under CodeLLDB. The screen comes from vite, so changes in `ui/` show in the window at once. The task "meloet: run release" builds `meloet-plughost.exe` in release first too.
- "meloet-mcp (debug)" and "UI only (browser, fake scenes)" are as on Linux.
- "Build the installer exe (on Windows)" runs `scripts/build-windows-installer.sh` ([below](#build-the-installer)).
- The tasks that need bash or the tools of `scripts/env.sh` ("UI: vite (dev server)", "UI: build (ui/dist)", "Check: all", "Test: UI (vitest)") go through `scripts\win-bash.cmd "<command>"`: it finds Git Bash from `git` on PATH, sources `scripts/env.sh` and runs the command from the repository's root. The tasks start it from `cmd.exe`, whatever VS Code's default shell is. The tasks that only call `cargo` need `cargo` on PATH (rustup puts it there).
- Extensions: "meloet (debug)" needs both CodeLLDB (`vadimcn.vscode-lldb`) and LLDB DAP (`llvm-vs-code-extensions.lldb-dap`) on Windows (the owner); `.vscode/extensions.json` recommends them.
- Tried by hand (the owner): "meloet (debug)" with the two extensions, and "Build the installer exe (on Windows)" through to the installer and meloet starting. The other configurations and the tasks were not tried in VS Code.

## Build the installer

```bash
scripts/build-windows-installer.sh   # puts meloet_<version>_x64-setup.exe in target/windows-installer/
```

- It builds in this checkout (`ui/node_modules` installed by `npm ci`) into `$CARGO_TARGET_DIR` (default `target/`): the page without `MELOET_DEV_HOOKS` (and `scripts/check-no-scenes.sh ui/dist`), `-p meloet-plughost` and `-p meloet-mcp` in release with `-C target-feature=+crt-static` (in `target/x86_64-pc-windows-msvc/release/`), then `meloet.exe` and the installer by `tauri build --bundles nsis` (`@tauri-apps/cli` of `ui`), with no features beyond the default ones. Then it looks for the names of the development hooks in the three programs (`grep -a`, the names of `scripts/check-release.sh`) and for `VCRUNTIME140.dll`, and fails on either.
- The settings are `packaging/windows/tauri.conf.json` (merged by `--config` only here; `tauri.conf.json` stays the deb's) and `packaging/windows/hooks.nsh`. The first time, the bundler fetches NSIS and its plugin `nsis_tauri_utils.dll` from GitHub (checked by SHA-1) into `%LOCALAPPDATA%\tauri\NSIS`.
- **What it installs**, for the current user, without administrator rights: `meloet.exe`, `meloet-plughost.exe` (found beside `meloet.exe`), `meloet-mcp.exe` (the bridge an AI app starts), `LICENSE.txt`, `NOTICE.txt` and `uninstall.exe` in `%LOCALAPPDATA%\Programs\meloet`; a shortcut in the Start menu (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\meloet.lnk`), and on the desktop when the person ticks it on the last page or the install is silent (`/NS` leaves both out); `.meloet` opening meloet with the song (`HKCU\Software\Classes\.meloet` → `meloet.song`, its icon the program's); the entry in Settings, "Installed apps" (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\meloet`) and the place it installed to (`HKCU\Software\meloet\meloet`). The sound pack, the drum patterns and the catalog are as in the deb: the catalog and the patterns are inside `meloet.exe`, the sounds are fetched at the first start.
- **The pages** are NSIS's and the bundler's, in Japanese or English after the PC's language (English on any other). meloet writes none of their text.
- **WebView2**: when the PC has no WebView2 Runtime (Windows 11 always has it; Windows 10 may not), the installer fetches Microsoft's bootstrapper (`go.microsoft.com/fwlink/p/?LinkId=2124703`) and runs it silently; without a network it stops there. The setting is `bundle.windows.webviewInstallMode` in `packaging/windows/tauri.conf.json`; the other forms are in chapter 10 of [`docs/architecture.md`](../architecture.md).
- **Uninstalling** ("Installed apps" in Settings, or `uninstall.exe`) leaves the person's songs (`meloet` in the Music folder, and wherever else they were saved), settings (`%APPDATA%\meloet`) and data (`%LOCALAPPDATA%\meloet`: the sound pack, the plugin scan, SF2 and SFZ files, caches, the recovery file). The box "Delete the application data" on its first page (off at first) removes only the web view's data (`%LOCALAPPDATA%\dev.meloet.app`, `%APPDATA%\dev.meloet.app`) and the place it installed to in the registry.
- **Not signed.** Until meloet is signed, SmartScreen shows "Windows protected your PC" for the downloaded installer; the person goes on by "More info" and "Run anyway" (a browser may also warn before it keeps the file). Signing goes in `packaging/windows/tauri.conf.json` (`bundle.windows.signCommand`, or `certificateThumbprint` with `digestAlgorithm` and `timestampUrl`); the bundler then signs the programs, the NSIS plugins, the uninstaller and the installer.

To try it without the pages:

```powershell
.\target\windows-installer\meloet_0.10.1_x64-setup.exe /S     # installs for this user, no pages, no UAC
& "$env:LOCALAPPDATA\Programs\meloet\uninstall.exe" /S       # uninstalls (returns at once; the work goes on behind)
```

`/P` shows only the progress, `/NS` makes no shortcut, `/D=<folder>` (last on the line) chooses the folder.

## The screen in a browser

The same as on Linux:

```bash
(cd ui && npm run dev)            # http://localhost:1420/scenes.html?scene=connect2&scale=100
```
