<p align="center"><img src="crates/meloet-app/icons/128x128.png" width="128" alt="meloet logo"></p>

<h1 align="center">meloet</h1>

<p align="center">A DAW for people who have just bought a MIDI keyboard.</p>

<p align="center">
  <a href="https://github.com/wintermaples/meloet/actions/workflows/ci.yml"><img src="https://github.com/wintermaples/meloet/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="License: MPL-2.0"></a>
</p>

<p align="center">English | <a href="README.ja.md">日本語</a></p>

<p align="center"><img src="docs/images/readme-app.png" width="800" alt="meloet: the arrange and the piano roll of a song"></p>

> [!NOTE]
> meloet is a public alpha. It runs on Windows 11 (x64) and Ubuntu 24.04 and 26.04 (amd64). Things will still change, and there are bugs left. Please keep copies of songs that matter to you.

## Install

### Supported environment

- Windows 11 (x64), or Ubuntu 24.04 or 26.04 (amd64). On Ubuntu the sound goes through PipeWire.
- A screen of at least 1280 × 720 (1600 × 900 at the 125 % scale).
- A USB MIDI keyboard. Without one, you can play with the letter keys of the PC, or write notes with the mouse.
- An internet connection the first time, to download the sound pack (about 240 MB).

### Windows: install with the installer

1. Download `meloet_0.10.1_x64-setup.exe` from the [Releases page](https://github.com/wintermaples/meloet/releases).
2. Open the downloaded file. The installer is not signed yet, so Windows may say "Windows protected your PC". Then press "More info", then "Run anyway". Your browser may also ask before it keeps the file.
3. Follow the installer. meloet is installed for the current user only (`%LOCALAPPDATA%\Programs\meloet`), and needs no administrator rights.
4. Start "meloet" from the Start menu. On the first start, meloet asks to download the sound pack, as on Ubuntu.

To remove meloet, remove it in Settings ▸ Apps ▸ Installed apps. Your songs, settings (`%APPDATA%\meloet`) and the sound pack (`%LOCALAPPDATA%\meloet`) stay.

### What does not work on Windows yet

- Sending MIDI to outside devices (such as a hardware synth): playing "Outside devices" from the shelf and "Send MIDI clock" work on Ubuntu only for now.
- LV2 plugins. On Windows meloet reads VST3.
- "Windows plugins (VST3) through Wine" below is for using Windows plugins on Ubuntu. On Windows, meloet reads VST3 plugins directly.

### Ubuntu: install the deb

1. Download `meloet_0.10.1_amd64.deb` from the [Releases page](https://github.com/wintermaples/meloet/releases). If there is no deb there yet, you can build one yourself ([Build the deb](docs/development/ubuntu.md#build-the-deb)).
2. Open a terminal where the file is, and type:

   ```bash
   sudo apt install ./meloet_0.10.1_amd64.deb
   ```

   Do not forget `./`. The parts meloet needs (WebKitGTK, ALSA, PipeWire, …) are installed with it.

3. Open "meloet" from the list of apps, or type `meloet` in a terminal.
4. On the first start, meloet asks to download the sound pack ("Fetch" starts it). You can play while it downloads; sounds that have not arrived yet play as a sine wave.

To remove meloet, type `sudo apt remove meloet`. Settings and the sound pack stay in your home folder; where they are and how to delete them is in "Removing meloet" of the [user guide](docs/user/README.en.md#removing-meloet).

## Main features

- **Recording**: record from a USB MIDI keyboard with a count-in, in loops that make takes, adding to a take (overdub), replacing only what you play again (replay), or only inside a range (punch). Keep what you just played without pressing record (Shift R). Play with the letter keys of the PC (Ctrl K), turn chords into an arpeggio, write notes one at a time, and record several keys tracks at once.
- **Piano roll**: write, move and quantize notes (with grooves, and keeping the player's timing), velocity and CC lanes, scale lock (9 scales), the chords of the key, 21 common chord progressions, chord shapes, 49 drum patterns, shaping notes (strum, transpose, …), comparing takes, and hearing a song slowly to copy it by ear.
- **Arrange**: clips and takes, repeat, split and join, folders, markers, whole sections moved or tried in another order, tempo and time signature changes, a chord lane and a lyrics lane, freezing plugin tracks, and turning keys into audio.
- **Singing and audio clips**: record a voice or bring in audio files (wav, mp3, flac, ogg, aiff); stretch them to the song's tempo, change their pitch, pull a voice toward the scale, fix it note by note, make a harmony, and build one take from the best parts of several (comping). A tuner and effects heard only while you sing.
- **Mixer**: 11 built-in effects (4-band EQ, compressor, reverb, delay, chorus, limiter, gate, de-esser, saturation, multiband compressor, dynamic EQ) with presets and sidechain, up to 8 returns, voice presets, finishing meters (LUFS, true peak), a reference track, kept mixes, mute sets and automation.
- **Sounds**: 31 built-in sounds, SF2 and SFZ files, sounds made from your audio files, and VST3 and LV2 plugins. Plugins run outside meloet, so a plugin that stops does not take meloet or your song with it.
- **Export and import**: wav, flac, mp3 (128 to 320 kbps) and MIDI files, the whole song, the loop or each track, as it is or brought to −14 LUFS; files for another music app; the song packed into one folder. MIDI files can be imported.
- **Undo**: every change is one step that can be undone; the undo history, macros made from it, templates, and a recovery file after a crash.
- **Keys**: find and run anything by name (Ctrl Shift P), set your own keys in the key list, move controls with the knobs of your keyboard, and use the buttons and fader of keyboards that send Mackie Control.
- **Screen**: Japanese or English, six color themes, and 100 % or 125 % scale.
- **AI link**: AI apps such as Claude can read the song, give advice and edit it when you ask (see [AI link](#ai-link)).

The full list, with where each thing is on the screen and its key: [What you can do with meloet](docs/user/features.en.md).

## The idea of meloet

- meloet is for the first days with a MIDI keyboard. Plug the keyboard in, choose where the sound comes out, and play.
- What you play is put where you heard it: at the place that was reaching your ear when you pressed the key.
- Every change can be undone, one step at a time, back to any step.
- The screen uses the names that are common in music, and a word that may be new explains itself when the mouse rests on it.
- Plugins run apart from meloet, and changes not saved are kept in a recovery file, so your song is safe when something stops.
- The AI is a tool for your own music, not a maker of music for you.

## Quick start

1. **Connect the keyboard.** Plug it in by USB, before or after starting meloet. The first time, meloet asks "Where should the sound come out?": choose with <kbd>↑</kbd> <kbd>↓</kbd> and press <kbd>Enter</kbd>. You can change it later in the sound settings (<kbd>Ctrl</kbd> <kbd>,</kbd>).
2. **Choose a sound for a new track.** Press <kbd>P</kbd>: the shelf opens as "Choose an instrument for the new track". If it shows only headings, click a heading to open it ("Built in", then a group such as "Piano · keys"). Choose a row with <kbd>↑</kbd> <kbd>↓</kbd> or a click, and play the keyboard to try that sound (<kbd>Space</kbd> or the ▶ of the row plays its sample). <kbd>Enter</kbd> adds a new track with that sound, and the keyboard now plays it. The shelf stays open, but the keys go back to the song: <kbd>Space</kbd> plays and stops the song again (click in the shelf to give it the keys again).
3. **Record.** Press <kbd>R</kbd> (or the ● button) to record to the selected track, and <kbd>Space</kbd> to stop. <kbd>L</kbd> turns the loop on; each pass of the loop becomes a take, or, with "Overdub" on, is added to the same take. <kbd>C</kbd> turns the metronome on and off.
4. **Edit notes.** <kbd>E</kbd> opens the piano roll. Tools: "Select" (<kbd>1</kbd>), "Draw" (<kbd>2</kbd>), "Erase" (<kbd>3</kbd>). <kbd>Q</kbd> quantizes the chosen notes.
5. **Mix.** <kbd>M</kbd> opens the mixer.
6. **Undo.** <kbd>Ctrl</kbd> <kbd>Z</kbd> undoes and <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Z</kbd> redoes. <kbd>H</kbd> shows the undo history.
7. **Save and export.** <kbd>Ctrl</kbd> <kbd>S</kbd> saves the song, and <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>E</kbd> opens the export (wav, flac, mp3 or MIDI).

- All keys: "Help" ▸ "Key list" in meloet, or [`docs/spec/4-keys.md`](docs/spec/4-keys.md).
- Keyboards, the sound pack, plugins and what to do when there is no sound: the [user guide](docs/user/README.en.md).

## Windows plugins (VST3) through Wine

An experimental feature, on Ubuntu only. meloet on Ubuntu can also use 64-bit Windows VST3 plugins, through Wine.

1. Install Wine 11 or later yourself (for example from [WineHQ](https://www.winehq.org/)). meloet does not install Wine; it uses the `wine` on your `PATH`.
2. Run the plugin's Windows installer in meloet's own Wine prefix:

   ```bash
   WINEPREFIX=~/.local/share/meloet/wine wine <installer.exe>
   ```

3. Start meloet again. It finds the plugin and puts it on the shelf under "Added later". (If meloet's prefix was already there when meloet started, "Scan again" finds it too.)

- To use plugins already installed in a Wine prefix of your own (such as `~/.wine`), start meloet with `MELOET_WINE_PREFIX=$HOME/.wine meloet`. meloet then uses that prefix as it is and writes nothing into it.
- Even with Wine installed, meloet does not start Wine until it finds a Windows plugin. To turn this off, start meloet with `MELOET_WINE_HOST=0 meloet`.
- Only 64-bit VST3 plugins work. A plugin's window opens as a window of its own.
- You can drag notes out of a plugin's window into meloet: they go into the keys track where you let go of the mouse button.
- Some plugins load only while their maker's app is running. For example, UJAM plugins (such as Virtual Pianist VOGUE) load only while UJAM App is running.

## AI link

An experimental feature. AI apps that speak MCP (such as Claude Code and Claude Desktop) can use the running meloet. The AI can:

- read the song and give advice;
- write to the song when you ask (notes, clips, tracks, mixer, effects, plugin settings and presets, automation, tempo, markers, chords, lyrics, save, open, export). Each change is one step in the undo history, so you can undo it;
- import and export MIDI files;
- check exported audio and tell you numbers such as loudness, which ranges from low to high sound, and where two tracks clash. It can also export a single note to learn what a sound is like.

You can show the AI the part you chose ("Edit" ▸ "Show to the AI…"), and hear what it proposes before you take it. The link has 145 tools; the list is in [`docs/development/ai-tools.md`](docs/development/ai-tools.md).

### Turn it on and register

1. In meloet, turn on "Link to AI" in "Sound settings…" ▸ "Advanced settings" (off at first). Only apps run by the same user on this PC can connect; nobody else, and nothing on the internet.
2. Register meloet in the AI app. For Claude Code, type this once:

   ```bash
   claude mcp add --transport stdio --scope user meloet -- /usr/bin/meloet-mcp
   ```

   For Claude Desktop, add this to `~/.config/Claude/claude_desktop_config.json` and restart Claude Desktop (if something is already there, add the `meloet` line inside `mcpServers`):

   ```json
   {"mcpServers": {"meloet": {"command": "/usr/bin/meloet-mcp"}}}
   ```

   On Windows the bridge is `%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe`. For Claude Code, type this once in the Command Prompt:

   ```bat
   claude mcp add --transport stdio --scope user meloet -- "%LOCALAPPDATA%\Programs\meloet\meloet-mcp.exe"
   ```

### Please read before using it

- **Use the AI as a tool for your own music.** We do not recommend music made by the AI alone. meloet is a tool for you to make music; use the AI for advice and for edits that take a lot of work.
- **Your music data is sent.** What the AI reads from your song (notes, tempo, mixer settings, numbers from exported audio, …) is sent through the AI app to the servers of the company that runs the AI. What is sent and how it is used depends on the terms of that AI app. Turn the AI link on only if that is fine with you.
- Audio files exported for the AI are put in a temporary folder that only your user can read (`/tmp/meloet-ai-<user number>` on Ubuntu, `meloet-ai-<number>` in your user's temporary folder on Windows). They are deleted after one hour, when you turn the AI link off, or when meloet ends.
- The AI cannot change the song while you are recording or exporting, and it does not open another song while there are unsaved changes.

Details: "Link to AI" in the [user guide](docs/user/README.en.md#link-to-ai).

## Bug reports and contact

Please write bugs and questions in [GitHub Issues](https://github.com/wintermaples/meloet/issues). It helps if you include:

- the version of meloet ("Help" ▸ "About meloet") and of Windows or Ubuntu;
- what you did, what you expected, and what happened;
- the log. On Ubuntu, start meloet from a terminal by typing `meloet`, and copy the text it prints there. On Windows, close meloet, then start it by typing this in the Command Prompt; the log is written to `meloet.log` on your desktop:

  ```bat
  "%LOCALAPPDATA%\Programs\meloet\meloet.exe" 2> "%USERPROFILE%\Desktop\meloet.log"
  ```

## Contributing

How to work on meloet (branches, pull requests, the checks, what belongs in `main`) is in [`CONTRIBUTING.md`](CONTRIBUTING.md). Development is supported on Ubuntu 24.04 or later and on Windows 11. Below is Ubuntu; for Windows see [`docs/development/windows.md`](docs/development/windows.md):

```bash
cargo fetch --locked                       # the crates of every OS; the page's build lists them offline
(cd ui && npm ci && npm run build)
cargo build --release -p meloet-plughost   # the plugin host; `-p meloet-app` alone does not build it
cargo run --release -p meloet-app
scripts/check-all.sh
```

The setup, the checks, building the deb and the development tools are in [`docs/development/`](docs/development/README.md) ([Ubuntu](docs/development/ubuntu.md), [Windows](docs/development/windows.md)).

## License

The code is under the Mozilla Public License 2.0 ([`LICENSE`](LICENSE)):

> This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

Versions up to 0.8.0 were under MIT or Apache-2.0.

The font IBM Plex is under OFL-1.1. The sound material is CC0, CC BY or MIT. The credits for the sound pack and the parts are in [`NOTICE`](NOTICE) and in "About meloet" in the app.

## Disclaimer

- meloet is provided "as is", without warranty of any kind, as written in the licenses above. The authors are not responsible for any damage from using it, including lost songs or recordings. Please keep copies of songs that matter to you.
- Plugins, SF2 and SFZ files and AI apps that you use with meloet are made by others, under their own terms. Their behavior and how they handle your data are the responsibility of the people who provide them.
- Advice and edits from an AI can be wrong. Check them yourself.
- Company and product names in this document are trademarks or registered trademarks of their owners.
