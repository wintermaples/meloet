# Running UJAM App in meloet's Wine (Ubuntu)

How to install UJAM App (the app that installs UJAM's plugins, such as UJAM VOGUE) into the Wine prefix meloet loads Windows plugins from, so that meloet can use UJAM's plugins. Based on steps checked with UJAM App 1.2.13 and Wine 12.0-rc1 (winehq-devel).

How meloet runs Windows plugins is in "Windows plugins" of [the user guide](README.en.md).

## 0. The Wine and the prefix meloet uses

Every command here runs with the same Wine and the same prefix as meloet.

- Prefix: `~/.local/share/meloet/wine` (`meloet/wine` under `XDG_DATA_HOME` if it is set). Every command below is run with `WINEPREFIX=~/.local/share/meloet/wine`; if `XDG_DATA_HOME` is set, use that path instead.
- Wine: the `wine` on `PATH` (11 or later). If you start meloet with `MELOET_WINE=<path of wine>`, use the `wine` and `wineserver` of that same Wine below (for example `/opt/wine-stable/bin/wine` and `/opt/wine-stable/bin/wineserver`). One prefix runs only one Wine at a time; if UJAM App runs under another version, meloet cannot load the plugins.
- `~/.local/share/meloet/wine/drive_c/` is `C:\` inside the prefix. The `C:\...` paths below are in there.

If UJAM is already installed in your own `~/.wine` and you want to use it from there, you do not need these steps: start meloet with `MELOET_WINE_PREFIX=$HOME/.wine meloet` (meloet writes nothing into that prefix).

## 1. Install Wine

Install winehq-devel from WineHQ's repository (Wine 11.0 works with the same steps), following WineHQ's page for Ubuntu (https://gitlab.winehq.org/wine/wine/-/wikis/Debian-Ubuntu).

```bash
wine --version
```

It should say `wine-11.0` or later.

## 2. Make meloet's prefix

If the prefix is not there yet, make it the way meloet does (Wine then does not ask to install Mono and Gecko, and makes no menu entries).

```bash
WINEPREFIX=~/.local/share/meloet/wine WINEARCH=win64 \
  WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d" wineboot -u
```

Skip this if the prefix is there already (for example when meloet has scanned a Windows plugin before). meloet runs `wineboot -u` once more on a prefix made here, the first time it scans a Windows plugin (tens of seconds, once).

## 3. Run the installer

Download `UJAM Setup <version>.exe` from UJAM's site and run it with PowerShell and Wine's menu builder turned off.

```bash
WINEPREFIX=~/.local/share/meloet/wine \
  WINEDLLOVERRIDES="powershell.exe=d;winemenubuilder.exe=d" \
  wine ~/Downloads/"UJAM Setup 1.2.13.exe"
```

Why PowerShell is turned off: the installer (made with electron-builder) asks PowerShell whether UJAM is running. Wine's powershell.exe runs nothing and returns exit code 0 ("found") for anything, so the installer always stops at "UJAM is running". With it turned off, the answer is "not running" and the installer goes on. If the same message comes when UJAM App updates itself, start it with the same setting.

Why the menu builder is turned off: Wine makes menu entries such as `~/.local/share/applications/wine/Programs/UJAM.desktop` at every install. That entry starts UJAM App without `--disable-gpu`, so it cannot be used, and if UJAM is also installed in `~/.wine`, it overwrites the file of the same name.

Installed at: `~/.local/share/meloet/wine/drive_c/Program Files/UJAM/UJAM/UJAM.exe`

## 4. Start UJAM App

Start it without the GPU.

```bash
WINEPREFIX=~/.local/share/meloet/wine wine "C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu
```

Why: UJAM App is made with Electron 43 (Chromium 150). Drawing with the GPU on Wine's D3D11 prints `fixme:dxgi:d3d11_swapchain_Present1 Ignored present parameters` over and over and stops answering. With `--disable-gpu` it draws on the CPU and does not hang.

UJAM's plugins (VOGUE and others) load only while UJAM App is running. Before using a UJAM plugin in meloet, start UJAM App with this command.

To start it again after it hung, first stop the GPU process left behind:

```bash
WINEPREFIX=~/.local/share/meloet/wine wineserver -k
```

This stops every Wine program running in this prefix, including the Windows plugins meloet has loaded, so close meloet first.

## 5. Let the ujam:// login links in

UJAM App logs in through the browser, which then sends a `ujam://...` link back to the app. UJAM registers the link handler only inside Wine (`HKCU\Software\Classes\ujam` in the registry), and Wine does not pass URL handlers on to Linux, so clicking the link in Firefox does nothing.

Make a handler on the Linux side. First the script `~/.local/bin/ujam-url-handler`, which hands the link to the UJAM.exe in meloet's prefix. If `XDG_DATA_HOME` is set, or you use another Wine with `MELOET_WINE`, change `prefix` and `wine` to match.

```sh
#!/bin/sh
# Hands a ujam:// link to UJAM App under Wine, in meloet's Wine prefix. Output goes to a
# file because Electron fails with "open EISDIR" on the stdio a desktop launch gives it.
prefix="$HOME/.local/share/meloet/wine"
log="${XDG_CACHE_HOME:-$HOME/.cache}/ujam-url.log"
WINEPREFIX="$prefix" exec wine "$prefix/drive_c/Program Files/UJAM/UJAM/UJAM.exe" --disable-gpu "$1" </dev/null >>"$log" 2>&1
```

```bash
chmod 755 ~/.local/bin/ujam-url-handler
```

Why the output goes to a file: started from a link in the browser, UJAM (Electron) stops with the dialog "A JavaScript error occurred in the main process / Error: open EISDIR" when it opens its standard output and error. With them sent to a plain file, this does not happen.

If you already made the same script for `~/.wine`, replace it with the one above. Only one place can take `ujam://` links, so later logins go to the UJAM App in meloet's prefix.

Then make `~/.local/share/applications/ujam-url.desktop` with this content (put your own home in place of `/home/<user>`):

```ini
[Desktop Entry]
Type=Application
Name=UJAM (ujam:// links)
Exec=/home/<user>/.local/bin/ujam-url-handler %u
MimeType=x-scheme-handler/ujam;
NoDisplay=true
Terminal=false
```

Send `ujam://` to this file (this adds one line to `~/.config/mimeapps.list`):

```bash
xdg-mime default ujam-url.desktop x-scheme-handler/ujam
```

```bash
update-desktop-database ~/.local/share/applications
```

Check it (it should say `ujam-url.desktop`):

```bash
xdg-mime query default x-scheme-handler/ujam
```

When you click a link with UJAM App running, a second UJAM.exe hands the link to the running one and ends. Firefox may ask, the first time only, which app opens the link.

## 6. When installing a sound (VOGUE and others) "fails"

When you install VOGUE (a sound of Virtual Pianist) in UJAM App, it downloads and unpacks, then stops with "Failed to install VOGUE. Please make sure to grant permission and have your DAW closed." `%APPDATA%\ujamapp\combined.log` (`~/.local/share/meloet/wine/drive_c/users/<user>/AppData/Roaming/ujamapp/combined.log`) says `Installation state is not "installed" after installation.`

Why: a product shipped as a zip is unpacked into `%TEMP%\<product>` (for example `C:\users\<user>\AppData\Local\Temp\VP-VOGUE`), then its `PluginInstallHelper.exe` is started with `powershell.exe Start-Process ... -Verb runAs` to move it into `C:\ProgramData\UJAM\<product>`. Wine's powershell.exe runs nothing and returns exit code 0, so the helper never runs and the content stays in the temporary folder. UJAM App takes the product as installed when `C:\ProgramData\UJAM\<product>\assets\buildInformation.json` is there, so it says the install failed. (Products shipped with an .exe installer, such as Virtual Pianist itself, do not go this way and install fine.)

The fix: after UJAM App has unpacked and shown the failure (with `<product>_part1.blob` and others in the temporary folder), start the helper yourself. For VOGUE:

```bash
WINEPREFIX=~/.local/share/meloet/wine wine \
  'C:\Program Files\UJAM\UJAM\resources\tools\win\ujam-install-helper\PluginInstallHelper.exe' \
  '--install-products=C:\users\'"$USER"'\AppData\Local\Temp\VP-VOGUE|VP-VOGUE' \
  '--vst-path=C:\Program Files\VSTPlugins\UJAM' \
  '--blobPath=C:\ProgramData\UJAM\VP-VOGUE' \
  '--pluginFormats=vst2_vst3_aax' \
  '--installationPath=C:\ProgramData\UJAM\VP-VOGUE'
```

It is done when it says `Installation of zips finished with code 0` (the warning `Could not find key ContentVersion` does no harm). The content moves from the temporary folder to `C:\ProgramData\UJAM\VP-VOGUE`. Start UJAM App again: it sees the product as installed and activates its licence at start.

For other products, put the name of the folder made in the temporary folder in place of `VP-VOGUE`. Match `--vst-path` and `--pluginFormats` to UJAM App's settings (`vstInstallDir`, and `pluginFormats` joined with `_`, in `%APPDATA%\ujamapp\settings.json`).

Since the install still counts as failed, the downloaded zip (such as `C:\users\<user>\Downloads\UJAM\VP-VOGUE_any_241.zip`) is not removed for you. Remove it by hand once the product is in.

## 7. Use it in meloet

meloet loads 64-bit VST3 plugins, and scans these two places of the prefix:

- `C:\Program Files\Common Files\VST3` (`~/.local/share/meloet/wine/drive_c/Program Files/Common Files/VST3`)
- `C:\users\<user>\AppData\Local\Programs\Common\VST3`

Check that UJAM's plugin is there:

```bash
ls ~/.local/share/meloet/wine/drive_c/Program\ Files/Common\ Files/VST3
```

1. Start UJAM App with the command of step 4.
2. Start meloet again. It finds the plugin and lists it under 「あとから入れたもの」 on the shelf (if the prefix was there already when meloet started, 「もう一度スキャン」 finds it too).
3. Put the UJAM plugin (Virtual Pianist and others) on a track from the shelf. The plugin's window opens apart from meloet's.

## When something goes wrong

- It stops at "UJAM is running": check the `WINEDLLOVERRIDES` of step 3. If a UJAM really is running, `WINEPREFIX=~/.local/share/meloet/wine wineserver -k` (after closing meloet).
- It hangs at start: `WINEPREFIX=~/.local/share/meloet/wine wineserver -k`, then start it again with the command of step 4.
- The login does not come back: check that `xdg-mime query default x-scheme-handler/ujam` says `ujam-url.desktop` and that the prefix and the UJAM.exe path in the script are right. What the handler printed is in `~/.cache/ujam-url.log`.
- Installing a sound says it failed: step 6.
- It is not on meloet's shelf: check that the `.vst3` is in a place of step 7, and that UJAM App was not installed into another prefix such as `~/.wine` (a command without `WINEPREFIX` installs into `~/.wine`).
- meloet cannot load it, or hangs loading it: check that UJAM App is running in the same prefix (step 4), with the same Wine as meloet (step 0).
