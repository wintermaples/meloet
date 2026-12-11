# meloet for the people who use it

meloet is a DAW for people who have just bought a MIDI keyboard. This document guides you from installing meloet, through using it, to removing it (documents for developers are in `docs/development/`). The Japanese version, [README.ja.md](README.ja.md), is the source; this one follows it.

The current version is 0.10.1. It is a public alpha. It runs on Windows 11 (x64) and on Ubuntu 24.04 and 26.04 (amd64). The screen must be at least 1280 × 720 (1600 × 900 at the 125 % scale).

## Installing

### Windows

1. Download `meloet_0.10.1_x64-setup.exe` from the GitHub Releases page.
2. Open the downloaded file. The installer is not signed yet, so Windows may say "Windows protected your PC". Then press "More info", then "Run anyway".
3. Follow the installer. meloet is installed for the current user only, and needs no administrator rights. On the last page you can choose to put a shortcut on the desktop.
4. "meloet" appears in the Start menu. Opening a `.meloet` file opens it in meloet.

What is installed (Windows):

| Place | What it is |
|---|---|
| `%LOCALAPPDATA%\Programs\meloet\meloet.exe` | meloet itself |
| `%LOCALAPPDATA%\Programs\meloet\meloet-plughost.exe` | Runs plugins (meloet starts it itself) |
| `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe` | The bridge between AI apps and meloet (see "Link to AI") |
| `%LOCALAPPDATA%\Programs\meloet\LICENSE.txt`, `NOTICE.txt` | The license (MPL-2.0) and the credits of the parts it uses |

On Windows, meloet cannot do these yet:

- Send MIDI to outside devices (such as a hardware synth): playing "Outside devices" from the shelf and "Send MIDI clock" work on Ubuntu only for now.
- LV2 plugins. On Windows meloet reads VST3.

### Ubuntu

1. Download `meloet_0.10.1_amd64.deb` from the GitHub Releases page.
2. Open a terminal where the downloaded file is, and type:

   ```bash
   sudo apt install ./meloet_0.10.1_amd64.deb
   ```

   Do not forget the `./`. The parts meloet uses (WebKitGTK, ALSA, PipeWire and so on) are installed with it.

3. "meloet" appears in the list of apps. Typing `meloet` in a terminal starts it too.

What is installed (Ubuntu):

| Place | What it is |
|---|---|
| `/usr/bin/meloet` | meloet itself |
| `/usr/bin/meloet-plughost` | Runs plugins (meloet starts it itself; you do not start it directly) |
| `/usr/bin/meloet-mcp` | The bridge between AI apps and meloet (the AI app starts it; you do not start it directly. See "Link to AI") |
| `/usr/lib/meloet/wine/meloet-plughost.exe` | Runs Windows plugins under Wine (see "Windows plugins") |
| `/usr/share/applications/meloet.desktop` | Puts meloet in the list of apps |
| `/usr/share/doc/meloet/` | The license (`LICENSE`, MPL-2.0) and the credits of the parts it uses (`NOTICE`) |

## Connecting a keyboard

1. Connect the MIDI keyboard by USB. Before or after starting meloet, either is fine.
2. While there is no keyboard, the input meter says "Plug in a USB keyboard and it shows here. You can also write notes with the mouse."
3. When it is connected, its name shows in the input meter. The first time, meloet asks "Where should the sound come out?" with a list of outputs. Choose with ↑ ↓ and press Enter. The test tone on each row lets you check where the sound comes out.
4. meloet remembers the chosen output and does not ask again. You can change it later in "Sound settings" (Ctrl+,).

## The sound pack

Of the 31 sounds that come with meloet, 26 such as the grand piano are not inside meloet (the other 5 are made by calculation). The first time it starts, meloet fetches them from the internet (about 240 MB).

- At the start meloet says "Fetch the sound pack (about 240 MB)". Press "Fetch" to start. Press "Later" and it asks again at the next start.
- You can play the keyboard while it fetches. Sounds not fetched yet play with a sine wave instead. Each sound plays for real as soon as it is here (the grand piano comes first).
- If the internet connection breaks partway, what was fetched is kept. Next time it goes on from there.
- It is kept in `%LOCALAPPDATA%\meloet\sounds\` on Windows, and in `~/.local/share/meloet/sounds/` on Ubuntu (or `meloet/sounds/` under `XDG_DATA_HOME` if you set it).
- meloet looks for a newer pack at most once a day. It reads only one catalog file and sends nothing such as your name.
- meloet connects to the internet only to fetch the sound pack and to see whether a new version is out (see [New version notice](#new-version-notice)).

## Plugins

meloet reads VST3 and LV2 plugins. After the first start it scans these places and lists what it finds on the shelf under "Added later".

| Format | Places |
|---|---|
| VST3 (Windows) | `%LOCALAPPDATA%\Programs\Common\VST3`, `C:\Program Files\Common Files\VST3` |
| VST3 (Ubuntu) | `~/.vst3`, `/usr/lib/vst3`, `/usr/local/lib/vst3` |
| LV2 (Ubuntu only) | `~/.lv2`, `/usr/lib/lv2`, `/usr/local/lib/lv2` (and the places in `LV2_PATH`) |

For plugins in other places, press "Add a place…" in "Plugin places" of "Sound settings…" ▸ "Advanced settings".

Plugins run in a process apart from meloet (`meloet-plughost`). If a plugin stops, meloet and your song are safe.

### Windows plugins (VST3) through Wine

An experimental feature, on Ubuntu only. meloet on Windows reads Windows VST3 plugins directly and does not need this.

meloet can also use 64-bit Windows VST3 plugins, through Wine.

1. Install Wine 11 or later yourself (for example from [WineHQ](https://www.winehq.org/)). meloet does not install Wine; it uses the `wine` on your `PATH`.
2. Run the plugin's Windows installer in meloet's own Wine prefix. The prefix is `~/.local/share/meloet/wine` (or `meloet/wine` under `XDG_DATA_HOME` if you set it).

   ```bash
   WINEPREFIX=~/.local/share/meloet/wine wine <installer.exe>
   ```

3. Start meloet again. It finds the plugin and puts it on the shelf under "Added later". (If meloet's prefix was already there when meloet started, "Scan again" finds it too.)

- To use plugins already installed in a Wine prefix of your own (such as `~/.wine`), start meloet with `MELOET_WINE_PREFIX=$HOME/.wine meloet`. meloet then uses that prefix as it is and writes nothing into it.
- Even with Wine installed, meloet does not start Wine until it finds a Windows plugin. To turn this off, start meloet with `MELOET_WINE_HOST=0 meloet`.
- Only 64-bit VST3 plugins work. A plugin's window opens as a window of its own.
- You can drag notes out of a plugin's window into meloet: they go into the keys track where you let go of the mouse button.
- Some plugins load only while their maker's app is running. For example, UJAM plugins (such as Virtual Pianist VOGUE) load only while UJAM App is running.

## What you can do

What meloet can do is in [the list of what you can do](features.en.md), one line for each thing, grouped the way the screen is.

If you forget a key, use "Help" ▸ "Key list". Type "Loop" or "Ctrl" in the box at the top to filter it. Esc closes it. "Help" ▸ "Open the user guide" opens this guide in your browser.

## New version notice

When a new version is out, the status line tells you while meloet is stopped (at most once a day; only meloet's version is sent). Turn it off with "Check for updates" in "Advanced settings". Installing it is done by hand (download the deb or the installer and install it as in [Installing](#installing)).

## Link to AI

An experimental feature. You can let AI apps (such as Claude Code or Claude Desktop, which speak the MCP protocol) use the running meloet. What the AI can do:

- Read the song and give advice.
- When asked, write in the song (notes, mixer, effects, sounds, automation, tracks and clips, save, open, export). Each thing it writes can be undone one step at a time. Several changes can also be made into one step.
- Read a MIDI file (.mid) into the song. Write the song's notes out to a MIDI file.
- Choose and save plugin presets. Read the whole settings of a plugin and put them back. With Surge XT it can also change what is inside a patch (the modulation routing, such as vibrato by an LFO).
- Find out which key plays which drum on a drum track.
- Name a combination of mutes, keep it in the song, and call it up later.
- Find song files on this PC (recent songs, the songs folder).
- Check exported sound and tell you numbers such as the loudness. It also checks which ranges from low to high are sounding, and whether two tracks clash at the same pitch. To learn a sound, it can also export a single note.

### Turning it on

Turn on "Link to AI" in "Sound settings…" ▸ "Advanced settings". It is off at first.

- Only while it is on, meloet opens a door inside this PC for AI apps to connect to. Only apps running as the same user can connect. Other people and the internet cannot.
- On the right, the state of the door shows: "Closed" (off), "Waiting" (on, no AI connected yet), "Connected".
- Turning it off closes the door, and a connected AI is cut off too.
- meloet remembers on / off (it is not in the song).
- Audio files exported for the AI go into a temporary folder only the same user can read (`/tmp/meloet-ai-<user number>` on Ubuntu, `meloet-ai-<number>` in your user's temporary folder on Windows), and are deleted after an hour, when "Link to AI" is turned off, or when meloet ends. The AI (Claude) does not hear the sound with ears; the AI app reads the file with its own program.
- While there are changes not saved, the AI does not open a song or make a new song.
- AI apps may send what they read of the song (notes, tempo and so on) to the servers of the company that makes the app. For what is sent and how it is used, see the rules of that app.

### Registering meloet in the AI app

The AI app starts `/usr/bin/meloet-mcp`, which connects to meloet's door. You may start the AI app first. When you turn on "Link to AI" in meloet, it connects by itself the next time you ask the AI. While recording or exporting, the AI cannot change the song.

In Claude Code, type this once in a terminal:

```bash
claude mcp add --transport stdio --scope user meloet -- /usr/bin/meloet-mcp
```

In Claude Desktop (the Linux version is a beta), write this in its settings file `~/.config/Claude/claude_desktop_config.json`. If something is written there already, add the `meloet` line inside `mcpServers`. Then start Claude Desktop again.

```json
{"mcpServers": {"meloet": {"command": "/usr/bin/meloet-mcp"}}}
```

Where the settings file is and how to write it may change with the version of the AI app.

On Windows the bridge is `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe` (the installer does not add it to PATH). In Claude Code, type this once in the Command Prompt. For other AI apps, write the place out, as in `C:\Users\<user name>\AppData\Local\Programs\meloet\meloet-mcp.exe`.

```bat
claude mcp add --transport stdio --scope user meloet -- "%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe"
```

### Taking back what the AI wrote

What the AI writes in the song shows in the undo history one step at a time, like your own edits. If you do not like it, go back with "Undo" (Ctrl+Z) or the "Undo history" band (H). Changes the AI made together are one step, so one undo takes them back.

While the AI makes changes together (usually only a moment), your own actions wait a little before they happen. The keyboard sounds as usual.

## When something goes wrong

### No sound

- If the status line says "Out: not yet", no output has been chosen. Choose one in "Sound settings" (Ctrl+,).
- If nothing is plugged into the chosen output, the status line says so. Plug in headphones or speakers, or choose another output.
- On Ubuntu, check that PipeWire is running. Type `systemctl --user status pipewire wireplumber` in a terminal; if both say `active (running)`, it is running. If not, install them with `sudo apt install pipewire wireplumber` and log in again.
- Also check the mutes of the tracks and the master, and where the faders are.

### The keyboard does not show

- Try plugging the USB cable in again.
- On Ubuntu, type `aconnect -l` in a terminal and see whether the keyboard's name shows (`aconnect` is in `alsa-utils`). If it does not show there either, the PC has not found the keyboard. Try another USB port or another cable.
- On Windows, when a keyboard is found but cannot be used, "Sound settings" says why under the keyboards (another app may be using it, a device the PC cannot run, and so on).
- Some keyboards have a power switch, or a switch for the USB MIDI mode. See the keyboard's manual.

### The sound pack cannot be fetched

- If it says it is not connected to the internet, press "Again" once connected. What was fetched is kept.
- If it says the disk is full, make the space it asks for on the disk where the sound pack is kept (`%LOCALAPPDATA%` on Windows, `~/.local/share` on Ubuntu).
- If it says the sound pack came broken, wait a while and try again.

### Long paths (Windows)

On Windows, a path longer than 260 characters (the names of the folders and the file put together) works only when Windows' long-path setting is on. meloet never changes this setting. To turn it on, an administrator types this in the Command Prompt:

```bat
reg add HKLM\SYSTEM\CurrentControlSet\Control\FileSystem /v LongPathsEnabled /t REG_DWORD /d 1 /f
```

### Seeing what happens (the log)

meloet writes out what happens when something goes wrong. When you tell us about a problem, please copy those lines.

- On Ubuntu, start it by typing `meloet` in a terminal, not from the list of apps, and it shows there.
- On Windows, close meloet, then start it by typing this in the Command Prompt. It is written to `meloet.log` on your desktop.

  ```bat
  "%LOCALAPPDATA%\Programs\meloet\meloet.exe" 2> "%USERPROFILE%\Desktop\meloet.log"
  ```

## Removing meloet

### Windows

Remove meloet in Settings ▸ Apps ▸ Installed apps. These stay. If you do not need them, delete them by hand.

| Place | What it is |
|---|---|
| `%APPDATA%\meloet` | Settings, your own presets, templates and so on |
| `%LOCALAPPDATA%\meloet` | The sound pack, copies of the SF2 and SFZ files you added, the recovery file, things that can be made again |

The songs you made (at first `meloet` in your Music folder) stay when meloet is removed.

### Ubuntu

```bash
sudo apt remove meloet
```

meloet itself and `meloet-plughost` are removed. These stay in your home folder. If you do not need them, delete them by hand.

| Place | What it is |
|---|---|
| `~/.config/meloet/` | Settings (output, scale, plugin places you added and so on), your own effect presets, plugin favorites, templates, macros, the day it last looked for a new version |
| `~/.local/share/meloet/sounds/` | The sound pack (about 240 MB) |
| `~/.local/share/meloet/sf2/` | Copies of the SF2 and SFZ files you added |
| `~/.local/share/meloet/wine/` | meloet's Wine prefix and the Windows plugins you installed in it (only if you used Windows plugins) |
| `~/.local/state/meloet/` | The recovery file (changes not saved), the list of recent songs |
| `~/.cache/meloet/` | Plugin scan records, waveforms and other things that can be made again |

The songs you made (at first under `meloet` in your music folder, such as `~/Music/meloet/`) are your files, so they stay when meloet is removed.

```bash
rm -rf ~/.config/meloet ~/.local/share/meloet ~/.local/state/meloet ~/.cache/meloet
```

(If you set `XDG_CONFIG_HOME` and the like, it is `meloet/` under those.)
