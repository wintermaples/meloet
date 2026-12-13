#!/usr/bin/env python3
"""Shoot the screen (fake scenes) and put each shot next to its mock board in one PNG.

usage: python3 -I tools/design/shoot_ui.py OUT_DIR [--jobs=N] [--theme=ID[,ID...]|all] [--build] [--dom] [--keep-going] [SCENE ...]

Runs `npm run build:scenes` in ui/ (only when the build inputs changed since the last build of this tool, or
with --build; the hash of the inputs is kept in ui/dist-scenes/.shoot-stamp), serves ui/dist-scenes (the page of the
fake scenes, scenes.html; the product page in ui/dist holds none) with `vite preview --mode scenes`,
and shoots each scene with headless google-chrome at 1280x720 and 1920x1080 at scale 100, 1600x900 and 1920x1080 at 125. Next to each shot it puts
the mock board for that scene (rendered by render_mocks.py), cropped or padded to the same size.
Out: OUT_DIR/<scene>-<w>x<h>-<scale>.png (side by side) and OUT_DIR/shots/ (the shots alone).
Names in CLICKS shoot a scene after clicking something (a menu open), through the DevTools protocol.
--jobs=N shoots N at a time (default 8; each shot has its own Chrome, profile and port). The paths
are printed in the same order as with --jobs=1.
--theme= takes one or more ids of THEME_IDS in ui/src/design/themes.ts (comma list), or all; the
files of each theme end in -<id>. All themes share one build and one vite preview.
--lang=en shoots the screen in English (the fake's ?lang=en); the files end in -en and have no mock board
next to them (the mocks are Japanese).
--dom also writes the page's DOM of each shot to OUT_DIR/shots/<name>.html, made comparable between builds and runs
(normalize_dom); tools/design/shots_diff.py compares two such folders.
--keep-going shoots the other scenes when one fails, lists the failures at the end and then exits non-zero
(without it, the first failure stops the run).
Any other argument that starts with - is refused (the tool prints this text).
"""
import concurrent.futures, hashlib, json, os, re, shutil, signal, socket, subprocess, sys, tempfile, threading, time, urllib.request

from PIL import Image, ImageDraw

root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ui = os.path.join(root, "ui")
args = [a for a in sys.argv[1:] if not a.startswith(("--theme=", "--jobs=", "--lang=")) and a not in ("--build", "--dom", "--keep-going")]
unknown = [a for a in args if a.startswith("-")]
if not args or unknown:
    sys.exit(__doc__.strip() + (f"\n\nunknown option: {unknown[0]}" if unknown else ""))
force_build = "--build" in sys.argv[1:]
dom = "--dom" in sys.argv[1:]
keep_going = "--keep-going" in sys.argv[1:]
lang = next((a.split("=", 1)[1] for a in sys.argv[1:] if a.startswith("--lang=")), "ja")
if lang not in ("ja", "en"):
    sys.exit(f"--lang= takes ja or en, not {lang}")
theme_arg = next((a.split("=", 1)[1] for a in sys.argv[1:] if a.startswith("--theme=")), "")
jobs = int(next((a.split("=", 1)[1] for a in sys.argv[1:] if a.startswith("--jobs=")), "8"))
if theme_arg == "all":
    with open(os.path.join(ui, "src", "design", "themes.ts"), encoding="utf-8") as f:
        themes = re.findall(r'"([^"]+)"', re.search(r"THEME_IDS\s*=\s*\[([^\]]*)\]", f.read()).group(1))
else:
    themes = [t for t in theme_arg.split(",") if t] or [""]
out = os.path.abspath(args[0])
shots = os.path.join(out, "shots")
mocks = os.path.join(out, "mock")

# scene -> mock board (None: no board to compare with). A dict gives the board by the page size (the window divided by the
# zoom), for a scene whose boards are only for some sizes.
BOARDS = {
    "connect1": "F-Connect1",
    "connect2": "F-Connect2",
    "connect3": "F-Connect3",
    "empty": "F-Empty",
    "bufferFixed": "F-BufferFixed",
    "settings": "F-Settings",
    "settingsAdvFixed": "F-SettingsAdvFixed",
    "settingsEnd": None,
    "settingsAdvFixedEnd": None,
    "longName": "F-MeterLongName",
    "pianoRoll": {(1280, 720): "LA-NotesFront720"},
    "pianoRoll720": "LA-Compose720",
    "pianoRoll125": "LA-Compose720",
    "pianoRollWide": "F-WidePR",
    "pianoRollPlay": None,
    "pianoRollRec": None,
    "pianoRollEmpty": None,
    "pianoRollNoNotes": None,
    "pianoRollNoNotesScrolled": None,
    "pianoRollGrown": None,
    "notesNotWritten": None,
    "scaleLocked": None,
    "pianoRollGhost": None,
    "pianoRollGhostMenu": None,
    "pianoRollGhostFolded": None,
    # E1: sounding notes lit while playing, and the View menu with its check.
    "pianoRollGlow": None,
    "pianoRollGlowMenu": None,
    # Layout A: the right panel in the place of 「選んだノート」, and the tool row with the take switch.
    "pianoRollShelf": {(1280, 720): "LA-ComposeShelf720"},
    "pianoRollParams": {(1920, 1080): "LA-Compose1080"},
    "pianoRollTakes": {(1280, 720): "LA-Worst720"},
    "pianoRollCcFold": None,
    # The overflow parts opened (spec 3 "Fitting in the smallest window").
    "transportOverflowOpen": {(1280, 720): "LA-Rows1280"},
    "meterOverflowOpen": {(1280, 720): "LA-Rows1280"},
    "prToolOverflowOpen": {(1280, 720): "LA-Worst720"},
    "mixerHeadOverflowOpen": {(1280, 720): "LA-Mix720"},
    "prCcOverflowOpen": {(1280, 720): "LA-Rows1280"},
    "mixer": None,
    "mixerHeadOverflow": {(1280, 720): "LA-Mix720"},
    "mixerPinned16": {(1920, 1080): "LA-Mix1080"},
    "history": "F-History",
    "shelf": "F-ShelfArrange",
    "params": None,
    "recording": "F-ArrangeRec",
    "countIn": "F-Connect4",
    "takesArrange": "F-Takes",
    "loop": "Main",
    "muted": "Main",
    "menuFile": "R5-Menus",
    "menuZoom": "R5-Menus",
    "menuClip": "R5-Menus",
    "menuRecent": None,
    "menuRecentEmpty": None,
    "recover1": "F-Recover1",
    "recover2": "F-Recover2",
    "recover3": "F-Recover3",
    "scanning": "R9-Scan",
    "scanFinished": "R9-Scan",
    "pluginPlaces": "R9-Scan",
    "scanStopped": "F5-ScanStopped",
    "arrangeZoomIn": "R3-Arrange",
    "arrangeZoomBeats": "R3-Arrange",
    "scaleMenu": None,
    "noteListTyping": "R3-Lanes",
    "noteListBroken": "R3-Lanes",
    "ccLanes": "R3-Lanes",
    "ccOtherMenu": None,
    "inspectorBulk": None,
    # W5: 「ノートを加工する」 (the spec has no board for it).
    "r13W5": None,
    # E1: 「型」 of the quantize panel, and its list (the spec has no board for it).
    "r14E1": None,
    "r14E1Menu": None,
    # E11: 「クセを残す」 and 「タイミングのクセ」 of the quantize panel (the spec has no board for it).
    "r14E11": None,
    # O2: 「ペダルのにごり取り」 opened (the spec has no board for it).
    "r14O2": None,
    "r14O2Box": None,
    "ccList": "R5-Lists",
    "ccListFolded": "R5-Lists",
    "arrangeTrimmed": "R3-Arrange",
    "arrangeTrimmedRoll": None,
    "arrangeMoveDrag": "R3-Arrange",
    "arrangeCopyDrag": "R3-Arrange",
    "arrangeTrimDrag": "R3-Arrange",
    # Tracks and the shelf.
    "tracks6": "R7-Arrange6",
    "shelfNewTrack": "F4-ShelfSample",
    "shelfSample": "F4-ShelfSample",
    "shelfAudition": "F4-ShelfAudition",
    "shelfReplace": "F4-ShelfReplace",
    "trackRename": "R6-Tracks",
    "trackDrag": "R6-Tracks",
    "trackColorMenu": "R6-Tracks",
    # A3.
    "trackDuplicated": None,
    "tooManyTracks": None,
    # Many tracks, playing (for measuring the screen).
    "manyTracks64": None,
    "manyTracks128": None,
    "manyTracks1024": None,
    "keepPlayedReady": None,
    "nothingToKeep": None,
    "typedKeys": None,
    # W4: 「1 音ずつ」 on in the piano roll tool row.
    "r13W4": None,
    "typedKeysSettings": None,
    # Why a keyboard is not heard (Windows; no mock board).
    "connectTrouble": None,
    "settingsKeyboardTrouble": None,
    "arpOn": None,
    "arpSettings": None,
    "arpWindow": None,
    "drumRoll": None,
    # About meloet.
    "about": "R7-About",
    "aboutLicenses": "R7-AboutLicense",
    "aboutPart": "R7-AboutLicense",
    # The key list (G1; no mock board).
    "keyList": None,
    "keyListFiltered": None,
    # F2: keys set in the key list (no mock board).
    "r14Keys": None,
    "r14KeysWaiting": None,
    "r14KeysTaken": None,
    "r14KeysOthers": None,
    # F1: the command palette (no mock board).
    "r14Palette": None,
    "r14PaletteTyped": None,
    # The parameters panel and the effects in the shelf.
    "paramsDelay": "R6-Delay",
    "shelfEffects": None,
    # The 31 built-in sounds (84).
    "shelf84": "R8-Shelf84",
    # The scan screens, and moving dialogs.
    "scanStoppedRetrying": "F5-ScanStopped",
    "scanStoppedMany": "F5-ScanStopped",
    "scanRetryAdded": "R9-Scan",
    "scanRetryStopped": "R9-Scan",
    "scanFinishedNone": "R9-Scan",
    "pluginsFound": "R9-Scan",
    "pluginPlacesFolded": "R9-Scan",
    "pluginStopped": None,
    "mixer16": None,
    "settingsAdv": "F-SettingsAdv",
    "settingsMoved": "R8-Clip",
    "scanStoppedMoved": "R8-Clip",
    # The shelf's 「あとから入れたもの」 (SF2 and plugins), missing things, drums while playing.
    "sf2Shelf": "F5-SF2Shelf",
    "sf2Added": "F5-SF2Shelf",
    "sf2Unreadable": None,
    "sf2DropAddable": "F5-SF2Drop",
    "sf2DropNotAddable": "F5-SF2Drop",
    "shelfFx": None,
    "shelfSearch": None,
    "shelfPlugins": "Opt5-Plugins",
    "pluginLoading": "F5-PluginLoading",
    "pluginAudition": "F5-PluginAudition",
    "pluginUnreadable": "F5-PluginLoading",
    "pluginTrack": "F5-PluginTrack",
    "missingPack": "R8-Missing",
    "missingSf2": "R8-Missing",
    "missingPlugin": None,
    "drumPlay": None,
    "drumRollSf2": None,
    "drumRollPlugin": None,
    "drumRollPluginUnnamed": None,
    # Plugin windows, plugins in the parameters panel, the rest of 86 in the mixer.
    "windowOpen": None,
    "paramFew": None,
    "paramMany": "F-ParamMany",
    "paramSearch": "F-ParamSearch",
    "paramNoWindow": None,
    "mixerBypass": None,
    "insertReplace": "R9-Inserts",
    "mixerFx": "R8-MixerFx",
    "paramsNone": "R9-Params",
    "noOutput": "R9-Params",
    "paramClamped": "R9-Params",
    "windowUndo": "Opt5-Undo",
    # 88 to 91 of the design's 9th edition.
    "paramMany6": "F6-ParamMany",
    "paramKnobsSearch": None,
    "sf2DropMany": "F5-SF2Drop",
    "sf2AddedMany": None,
    "shelfBuiltinOpen": "F5-PluginLoading",
    # Tempo and meter changes, markers.
    "tempo": "F6-Tempo",
    "tempoFolded": "F6-AutoRec",
    "markerAdded": "R10-Markers",
    "markerRenaming": "R10-Markers",
    "markerMoving": "R10-Markers",
    "tempoDrag": "F6-Tempo",
    "pianoRollMarkers": "R10-Markers",
    # Automation, the history band. paramMany6 (F6-ParamMany) is above.
    "autoRec": "F6-AutoRec",
    "autoRest": "F6-AutoRest",
    "mixerAuto": None,
    "mixerRest": None,
    "autoAdd": "R10-AutoEdit",
    "autoMove": "R10-AutoEdit",
    "autoBox": "R10-AutoEdit",
    "autoPress": "R10-AutoEdit",
    "autoBoxDrag": "R10-AutoEdit",
    "historyList": "F-History",
    "historyUndone3": "R10-History",
    # The history band: the row under the pointer, the picked row, the row picked with keys (all step 11), and 5000 steps.
    "historyPointer": "R10-History",
    "historyPicked": "R10-History",
    "historyKeys": "R10-History",
    "history5000": None,
    # The answers to 92 (F7-Answers92, R11-Answers92).
    "laneScale": "F7-Answers92",
    # V4: 「パンチ」 and the red range on the ruler (no board).
    "r13V4": None,
    "answers92": "F7-Answers92",
    "historyLatest": "R11-Answers92",
    "historyAllUndone": "R11-Answers92",
    "historyEmpty": "R11-Answers92",
    "headTempo": "R11-Answers92",
    "pianoRollMarker": "R11-Answers92",
    "meterFlagMenu": "R11-Answers92",
    # Vocal tracks, the two sides of the input meter, recording, the advanced sound settings, measuring the latency, 19-A.
    "vocalTrack": "F7-VocalTrack",
    "vocalInputMenu": "F7-VocalTrack",
    "vocalNoInput": None,
    "vocalMonitorOn": None,
    "r13V2": None,
    "r13V2Window": None,
    "vocalTooLoud": None,
    "vocalRec": "F7-VocalRec",
    "twoRec": "F7-TwoRec",
    # V9: the tuner in the input meter (no mock).
    "r13V9": None,
    "settingsAdv7": "F7-SettingsAdv",
    "latency": "F7-Latency",
    "latencyDone": None,
    "latencyFailed": None,
    "paramsSound": "F7-Answers92",
    # Audio clips, bringing in audio files, missing audio.
    "audioEdit": "F7-AudioEdit",
    "audioTall": "F7-AudioEdit",
    "audioDropOne": "F7-AudioDrop",
    "audioDrop": "F7-AudioDrop",
    "audioDropRight": "F7-AudioDrop",
    "audioDropMixed": "F7-AudioDrop",
    "audioMissing": "F7-AudioMissing",
    "audioLoading": None,
    "audioKinds": "R11-Audio",
    # 「ノーマライズ」 and 「逆にする」 (A9).
    "audioNormalized": None,
    "menuAudioClip": None,
    # 「いいとこ取り」 (A8): the clip alone, its band open, and a drag over a take's row.
    "compTakes": None,
    "r13V5": None,
    "r13V5Smooth": None,
    # R4: the timing of a sung line (a blob moved in time, 「主旋律」 chosen, a blob pressed).
    "r14R4": None,
    # R2: the list of 「ハモリを作る…」 open in the piano roll's panel of a vocal clip.
    "r14R2": None,
    # R8: keys takes compared note by note (take 2 against take 4), the row alone, and the list of 「真ん中をとる…」.
    "r14R8": None,
    "r14R8Off": None,
    "r14R8Median": None,
    "r14R8Pick": None,
    "r14R8Taken": None,
    # R9: 「歌い直しリスト」 open over the piano roll of a vocal clip with the guide's notes behind it; the guide line
    # while the song plays.
    "r14R9": None,
    "r14R9Line": None,
    # N1: the take table of 「歌 1」 (no mock), and while the voices are looked for.
    "r14N1": None,
    "r14N1Listening": None,
    "compBand": None,
    "compDrag": None,
    # 「音のクリップにする」 (A7).
    "bouncing": None,
    "bounced": None,
    "menuTrackBounce": None,
    # Repeating clips (A1; the spec's mock is not a board).
    "arrangeRepeatHover": None,
    "arrangeRepeatDrag": None,
    "arrangeRepeatBox": None,
    "arrangeRepeated": None,
    # Whole sections (A2; the spec's mock is not a board).
    "sections": None,
    "songTooLong": None,
    "menuMarker": None,
    "menuMarkerOffBars": None,
    "menuMarkerEmpty": None,
    "sectionSpaceBox": None,
    # The master's lane and the fade-out (M5; the spec's mock is not a board).
    "masterFade": None,
    "masterFadeFolded": None,
    "masterFadeWriting": None,
    "fadeOutNoClips": None,
    "mixerMasterAuto": None,
    "mixerMasterRest": None,
    "menuEditFade": None,
    "fadeOutBox": None,
    "fadeOutAdded": None,
    "fadeOutLonger": None,
    "sectionSpaceIn": None,
    "sectionDuplicated": None,
    "sectionDeleted": None,
    # Stretch and pitch.
    "stretch": "F7-Stretch",
    "stretchRendering": "F7-Stretch",
    "stretchPitch": None,
    # 「音程を寄せる」 (M7; the spec has no board for it).
    "stretchTune": None,
    "stretchTuneUnusable": None,
    "stretchNoTempo": None,
    # E3 warp (the spec has no board for it).
    "warp": None,
    "warpListening": None,
    "warpSnapped": None,
    "stretchRamp": None,
    "recoverVocal": None,
    # Export.
    "exportDialog": "F7-Export",
    "exportWaiting": None,
    "exportCounting": None,
    "exportClips": None,
    "exportStopped": "F-Export",
    "exportAdvanced": None,
    "exportCheckFailed": None,
    # 「音の大きさ」 of the export (F1; the spec's mock is not a board).
    "exportLoudness": None,
    "exportLoudnessLimited": None,
    "exportLoudnessQuieter": None,
    "exportLoudnessCounting": None,
    "exportLoudnessSilent": None,
    # 「曲の情報」 and mp3 of the export (F2; the spec has no mock).
    "exportSongInfo": None,
    "exportSongInfoWav": None,
    "exportPictureUnreadable": None,
    "exportMp3": None,
    "exportDoneMp3": None,
    # MIDI export (protocol 36; the spec has no mock).
    "exportMidi": None,
    "exportMidiNumbers": None,
    "exportMidiProblem": None,
    "exportDoneMidi": None,
    "exportDoneMidiTracks": None,
    # The question before writing over files there already (protocol 39; the spec has no mock).
    "exportReplace": None,
    "exportReplaceTracks": None,
    "exportReplaceClips": None,
    "exportReplaceMidi": None,
    # 「マスター」 of 「トラックごと」 (P4; the spec has no mock).
    "r13P4": None,
    # Two or more clips, the check before export.
    "multiClip": "F8-MultiClip",
    "exportCheck": "F8-ExportCheck",
    "exportClip": "F8-ExportClip",
    # The sound pack.
    "packAsk": "F8-PackAsk",
    "packGet": "F8-PackGet",
    "packFailOffline": "F8-PackFail",
    "packSettings": "F8-PackSettings",
    "exporting": "F7-Exporting",
    "exportingRealtime": "F7-Exporting",
    "exportDone": "F7-Exporting",
    "exportCancelled": None,
    "exportFailed": None,
    # R3: the metronome ▾ window (no mock board).
    "metronomeWindow": None,
    # M1: 「プリセット ▾」, its list, the name box; a gate whose values are not a preset's (the mock is in the spec).
    "presets": None,
    "presetsMenu": None,
    "presetsSaving": None,
    "presetsNone": None,
    # P11: the plugins kept with their settings in the shelf's 「お気に入り」, and the small window of 「設定ごとお気に入りに…」.
    "r13P11": None,
    # The menu of a category heading and its name box over the heading (no mock).
    "r13P11CategoryMenu": None,
    "r13P11CategoryName": None,
    # M2: 「音が大きすぎます」 with the limiter and without (the mock is in the same file).
    "tooLoudLimiter": None,
    "tooLoudOver": None,
    # E7: the bars of the master's sound left of 「マスター」, and with them off (the mock is in the same file).
    "spectrum": None,
    "spectrumOff": None,
    # The bars at bars 10 and 100 (the position readout grows by one and two characters).
    "spectrumBar10": None,
    "spectrumBar100": None,
    # P3: 「参考曲」 on while the song plays, and its ▾ (the proposal page is not a board).
    "r13P3": None,
    "r13P3Menu": None,
    # M3: 「仕上げのメーター」 right of the master strip; with 「モノで聞く」 on; stopped with nothing heard (the mock is in the same file).
    "finishMeters": None,
    "finishMetersMono": None,
    "finishMetersSilent": None,
    # M6: the parameters of the gate, the de-esser and the saturation (no mock).
    "paramsGate": None,
    "paramsDeEsser": None,
    "paramsSaturation": None,
    # M3: the parameters of the multiband compressor and the dynamic EQ (no mock).
    "paramsMultiband": None,
    "paramsDynamicEq": None,
    # P2: 「何の音で下げるか」 at the head of a compressor's parameters, and its list (no mock).
    "r13P2": None,
    "r13P2Menu": None,
    # P1: folders in the arrange (one open, one folded with its clips thin) and their bus strips in the mixer (no mock).
    "r13P1": None,
    "r13P1Mixer": None,
    # M1: returns C and D, sends before the fader, 「出し先」 of tracks and folders, and its list open (no mock).
    "r14M1Mixer": None,
    "r14M1OutMenu": None,
    # E3: the knobs of a built-in sound, and of a drum kit with two rows disabled (no mock).
    "paramsSoundKnobs": None,
    "paramsSoundDrums": None,
    # The owner's answers (no mock): three mute sets, as many as a song holds, and the history rows of mute
    # sets and of a batch of the AI link.
    "mixerMuteSets": None,
    "mixerMuteSetsFull": None,
    # P5 (no mock): three keyboard knobs, 「つまみ：3 つ ▾」 and its list, the right-click of a fader, waiting for a knob, a knob tied.
    "r13P5": None,
    "r13P5List": None,
    "r13P5Menu": None,
    "r13P5Learning": None,
    "r13P5Tied": None,
    "mixerMuteSetsMenu": None,
    "mixerMuteSetsRename": None,
    "mixerMuteSetsSaving": None,
    "mixerMuteSetsOverwrite": None,
    "mixerMuteSetsTaken": None,
    "mixerMuteSetsFullMenu": None,
    "menuTrackMuteSets": None,
    "menuTrackMuteSetsSaving": None,
    "historyMuteSets": None,
    # V1: the lyrics lane and the strip under the input meter while playing; a line's text box; 「歌詞を貼る…」.
    "r13V1": None,
    "r13V1Edit": None,
    "r13V1Paste": None,
    # V3: 「声の音 ▾」 and 「強さ」 on the vocal tracks of the mixer, and the list opened.
    "r13V3": None,
    "r13V3Menu": None,
    # E7: the 「コード」 lane with the piano roll lighting the chord's rows; the chord box of a chord; the scale list of a key change.
    "r14E7": None,
    "r14E7Roll": None,
    "r14E7Picker": None,
    "r14E7Key": None,
    # K1: the section lane; 「並べかえの試し聞き」 opened and while it plays; a box that waits for the end of the bar.
    "r14K1": None,
    "r14K1Order": None,
    "r14K1Heard": None,
    "r14K1Jump": None,
    # M12: the clash map of 「2 ベース」, while measured, after the song changed, and a cell's menu.
    "r14M12": None,
    "r14M12Measuring": None,
    "r14M12Stale": None,
    "r14M12Menu": None,
    # N7: 「AI の手伝いの記録」 open, and the marks of the piano roll once its switch is on and the box closed (no mock).
    "r14N7": None,
    "r14N7Marks": None,
    # E4: a sound of the song's audio on every key and in slices (its panel, the drum rows), the shelf's 「この曲の音色」,
    # and 「音色にする ▸」 of a vocal clip's right-click menu.
    "r14E4Keys": None,
    "r14E4Slices": None,
    "r14E4Shelf": None,
    "r14E4Menu": None,
    # F3: 「雛形から新しい曲 ▸」 of 「ファイル」, 「残した並びを入れる ▸」 of an insert slot, the name box of 「エフェクトの並びを残す…」.
    "r14F3Menu": None,
    "r14F3Chain": None,
    "r14F3Name": None,
    # F5: the history band while 「型にする」 is on (two rows picked, the rows that cannot be), and 「型を行う ▸」 of 「編集」.
    "r14F5Pick": None,
    "r14F5Menu": None,
    # AI4: the status line after 「AI に見せる」, 「編集」 with its two rows, and the note box.
    "r14AI4": None,
    "r14AI4Menu": None,
    "r14AI4Box": None,
    # X2: an outside device's settings in the parameters panel (and pulled out), the shelf's 「外の機械」, and
    # 「MIDI クロックを送る」 of the advanced settings.
    "r14X2": None,
    "r14X2Missing": None,
    "r14X2Shelf": None,
    "r14X2Clock": None,
}
# Double-clicks the Vel cell of a row of the note list and types into the field (R3-Lanes: "96|" and "200").
# F1: Ctrl Shift P opens the command palette; then %s is typed in its box.
PALETTE = """
document.dispatchEvent(new KeyboardEvent("keydown", { key: "P", code: "KeyP", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 300));
const input = document.querySelector('[data-test="palette-search"]');
input.value = "%s";
input.dispatchEvent(new Event("input", { bubbles: true }));
await new Promise((r) => setTimeout(r, 300));
"""

TYPE_KEY_FILTER = """
const input = document.querySelector('[data-test="keylist-search"]');
input.value = "%s";
input.dispatchEvent(new Event("input", { bubbles: true }));
"""

# F2: presses the key button of the operation %s in the key list, then the key %s (code %s) on it.
PRESS_KEY_ON = """
await new Promise((r) => setTimeout(r, 100));
const key = document.querySelector('[data-test="keylist-key"][data-id="%s"]');
key.click();
await new Promise((r) => setTimeout(r, 100));
key.dispatchEvent(new KeyboardEvent("keydown", { key: "%s", code: "%s", bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 100));
"""

TYPE_IN_LIST = """
const cell = document.querySelectorAll('[data-testid="pr-note-list"] .row')[%d].querySelector('[data-field="velocity"]');
cell.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
await new Promise((r) => setTimeout(r, 100));
const input = document.querySelector('[data-test="note-list-field"]');
input.value = "%s";
input.dispatchEvent(new Event("input", { bubbles: true }));
"""

# Folds headings of the shelf. The shelf makes only the rows it shows, so it scrolls down to a heading that is not there yet.
FOLD_SHELF = """
const list = document.querySelector('[data-test="shelf-list"]');
for (const g of %s) {
  for (let i = 0; i < 40 && !document.querySelector(`[data-group="${g}"]`); i++) {
    list.scrollTop += 100;
    await new Promise((r) => setTimeout(r, 50));
  }
  document.querySelector(`[data-group="${g}"]`).click();
  await new Promise((r) => setTimeout(r, 50));
}
list.scrollTop = 0;
"""

# Types into the search field of the parameters panel (F-ParamSearch).
TYPE_PARAM_SEARCH = """
const input = document.querySelector('[data-test="params-search"]');
if (input) {
  input.value = "%s";
  input.dispatchEvent(new Event("input", { bubbles: true }));
}
"""

# Types into the shelf's search field.
TYPE_SEARCH = """
const input = document.querySelector('[data-test="shelf-search"]');
input.value = "%s";
input.dispatchEvent(new Event("input", { bubbles: true }));
"""

# Presses "ベース A" (track 2, bars 5–8) of the scene arrangeTrimmed and drags it without letting go (R3-Arrange).
# Arguments: x pressed, x moved to (CSS px from the left of the lanes, 1 bar = 64 at 100 %), and the PointerEvent options.
DRAG_CLIP = """
const lanes = document.querySelector(".lanes");
const r = lanes.getBoundingClientRect();
const ev = (type, x, o) => lanes.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + x, clientY: r.top + 94, ...o }));
ev("pointerdown", %d, %s);
ev("pointermove", (%d + %d) / 2, %s);
ev("pointermove", %d, %s);
"""


# Presses the bar of a parameter row (by its name) and holds it a little to the right ("… を動かしています").
DRAG_PARAM = """
const row = [...document.querySelectorAll('[data-test="param-row"]')].find((r) => r.querySelector(".name")?.textContent === "%s");
const bar = row.querySelector('[data-test="param-slider"]');
const r = bar.getBoundingClientRect();
const ev = (type, f) => bar.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + r.width * f, clientY: r.top + 6 }));
ev("pointerdown", %f);
ev("pointermove", %f);
"""


# Drags the head row of a dialog by (dx, dy) and lets go (spec 3, 82).
DRAG_DIALOG = """
const head = document.querySelector('%s [data-dialog-head]');
const r = head.getBoundingClientRect();
const ev = (type, x, y) => head.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: y }));
ev("pointerdown", r.left + 40, r.top + 10);
ev("pointermove", r.left + 40 + %d, r.top + 10 + %d);
ev("pointerup", r.left + 40 + %d, r.top + 10 + %d);
"""


def drag_dialog(dialog, dx, dy):
    return "js:" + DRAG_DIALOG % (dialog, dx, dy, dx, dy)


# Puts the pointer on an element and waits for its tip.
HOVER = """
document.querySelector('%s').dispatchEvent(new PointerEvent("pointerenter"));
await new Promise((r) => setTimeout(r, 800));
"""


# P11: right-clicks the first insert slot of 「5 Surge XT」 and presses 「設定ごとお気に入りに…」 (the small window opens there).
KEEP_FAVORITE = """
const slot = document.querySelectorAll('[data-test="mixer-strip"]')[4].querySelector('[data-test="mixer-insert"][data-slot="0"]');
const r = slot.getBoundingClientRect();
slot.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 8, clientY: r.top + 8 }));
await new Promise((r) => setTimeout(r, 100));
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("設定ごと")).click();
await new Promise((r) => setTimeout(r, 300));
"""


# F3: right-clicks the first insert slot of the first track strip.
CONTEXT_FIRST_INSERT = """
const slot = document.querySelectorAll('[data-test="mixer-strip"]')[0].querySelector('[data-test="mixer-insert"][data-slot="0"]');
const r = slot.getBoundingClientRect();
slot.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 8, clientY: r.top + 8 }));
await new Promise((r) => setTimeout(r, 100));
"""
# F3: presses 「エフェクトの並びを残す…」 of the first insert slot of the second track strip (its compressor).
KEEP_CHAIN = """
const slot = document.querySelectorAll('[data-test="mixer-strip"]')[1].querySelector('[data-test="mixer-insert"][data-slot="0"]');
const r = slot.getBoundingClientRect();
slot.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 8, clientY: r.top + 8 }));
await new Promise((r) => setTimeout(r, 100));
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("エフェクトの並びを残す")).click();
await new Promise((r) => setTimeout(r, 300));
"""


# Right-clicks the 「パッド」 heading of the shelf's 「お気に入り」 (the shelf on 「お気に入り」 first).
CATEGORY_MENU = """
const h = [...document.querySelectorAll('[data-test="shelf-heading"]')].find((b) => b.textContent.includes("パッド"));
const r = h.getBoundingClientRect();
h.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 60, clientY: r.top + 8 }));
await new Promise((r) => setTimeout(r, 100));
"""
CATEGORY_NAME = CATEGORY_MENU + """
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("カテゴリの名前")).click();
await new Promise((r) => setTimeout(r, 300));
"""

# Right-clicks "Aメロ" of the piano (bars 5–8) to open the clip's list (R5-Menus).
CONTEXT_CLIP = """
const lanes = document.querySelector(".lanes");
const r = lanes.getBoundingClientRect();
lanes.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 300, clientY: r.top + 30 }));
"""

# Right-clicks the name strip of the first audio clip of the scene (its menu ends with 「逆にする」「ノーマライズ」).
CONTEXT_AUDIO_CLIP = """
const label = [...document.querySelectorAll(".labels > .clip-label")].find((l) => l.textContent.includes("歌 テイク 1"));
const r = label.getBoundingClientRect();
document.querySelector(".lanes").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 4, clientY: r.top + 4 }));
"""

# V5: presses 「歌 テイク 1」 in the arrange (the clip and its track are chosen), then E (the piano roll opens on its voice).
PRESS_VOCAL_CLIP = """
const label = [...document.querySelectorAll(".labels > .clip-label")].find((l) => l.textContent.includes("歌 テイク 1"));
const r = label.getBoundingClientRect();
const lanes = document.querySelector(".lanes");
for (const type of ["pointerdown", "pointerup"]) {
  lanes.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + 8, clientY: r.top + r.height / 2 }));
}
"""
PRESS_E = """
document.dispatchEvent(new KeyboardEvent("keydown", { key: "e", code: "KeyE", bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 500));
"""

# R4: presses the blob of the scene r14R4 whose head was moved (the fourth of the voice), so it is chosen.
PRESS_BLOB = """
const area = document.querySelector(".notes > .area");
const r = area.getBoundingClientRect();
for (const type of ["pointerdown", "pointerup"]) {
  area.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + 182, clientY: r.top + 115 }));
}
await new Promise((r) => setTimeout(r, 300));
"""

# R8: presses the white frame of the scene r14R8 at C5 (a note only take 4 has), so it is picked; then the given lines.
PRESS_COMING = """
const area = document.querySelector(".notes > .area");
const r = area.getBoundingClientRect();
for (const type of ["pointerdown", "pointerup"]) {
  area.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + 249, clientY: r.top + 17 }));
}
await new Promise((r) => setTimeout(r, 300));
%s
"""
PRESS_TAKE_FROM = """
document.querySelector('[data-test="pr-take-from"]').click();
await new Promise((r) => setTimeout(r, 300));
"""

# Right-clicks 「歌 1」 of the scene compTakes and presses 「いいとこ取り」 (the band opens under the track); then the given lines.
COMP_BAND = """
const label = [...document.querySelectorAll(".labels > .clip-label")].find((l) => l.textContent.includes("歌 1"));
const r = label.getBoundingClientRect();
document.querySelector(".lanes").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 4, clientY: r.top + 4 }));
await new Promise((r) => setTimeout(r, 100));
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => !b.disabled && b.textContent.includes("いいとこ取り")).click();
await new Promise((r) => setTimeout(r, 300));
%s
"""
# Holds the row of take 1 (the third row) and moves two bars to the right, without letting go.
COMP_DRAG = """
const band = document.querySelector('[data-test="comp-band"]');
const b = band.getBoundingClientRect();
const ev = (type, x) => band.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: b.left + x, clientY: b.bottom - 20 }));
ev("pointerdown", 64 * 6 + 4);
ev("pointermove", 64 * 7);
ev("pointermove", 64 * 8 - 4);
await new Promise((r) => setTimeout(r, 200));
"""


# The repeat handle of 「Aメロ」 (bars 6–8, its right end at x 512) in the scene arrangeTrimmed: the pointer on it (⟳),
# and pressed and moved right by dx without letting go (the frames of the copies, 「2 回くり返します」).
REPEAT_HANDLE = """
const lanes = document.querySelector(".lanes");
const r = lanes.getBoundingClientRect();
const ev = (type, x) => lanes.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + x, clientY: r.top + 10 }));
ev("pointermove", 506);
if (%d !== 0) {
  ev("pointerdown", 506);
  ev("pointermove", 506 + %d / 2);
  ev("pointermove", 506 + %d);
}
"""


def repeat_handle(dx):
    return "js:" + REPEAT_HANDLE % (dx, dx, dx)


# Right-clicks 「Aメロ」 and presses 「くり返す…」 (the box opens at its end with 3); then the given lines (Enter, for the answer).
REPEAT_BOX = """
const lanes = document.querySelector(".lanes");
const r = lanes.getBoundingClientRect();
lanes.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 400, clientY: r.top + 30 }));
await new Promise((r) => setTimeout(r, 100));
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("くり返す")).click();
await new Promise((r) => setTimeout(r, 200));
%s
"""
PRESS_ENTER_IN_REPEAT_BOX = """
document.querySelector('[data-test="repeat-count-field"]').dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 300));
"""


# P5: right-clicks the fader of the third strip.
# Presses the clash map's low band under the start of the clip 「ベース サビ」 (M12).
PRESS_CLASH_CELL = """
const label = [...document.querySelectorAll(".labels > .clip-label")].find((l) => l.textContent.includes("ベース サビ"));
const strip = document.querySelector('[data-test="clash-strip"]').getBoundingClientRect();
const x = label.getBoundingClientRect().left + 8;
document.querySelector('[data-test="clash-strip"]').dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0, clientX: x, clientY: strip.bottom - 4 }));
await new Promise((r) => setTimeout(r, 100));
"""
CONTEXT_FADER = """
const fader = document.querySelectorAll('[data-test="mixer-fader"]')[2];
const r = fader.getBoundingClientRect();
fader.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 4, clientY: r.top + 40 }));
await new Promise((r) => setTimeout(r, 100));
"""


# Right-clicks the marker of that name in the scene sections (A2), then runs what follows: nothing (the menu
# stays open) or a press on a row. MARKER_ROW is the row with that text, for a "mouse:" step (a disabled row shows
# its reason under the pointer).
CONTEXT_MARKER = """
const tag = [...document.querySelectorAll('[data-test="marker-tag"]')].find((el) => el.textContent.trim() === "%s");
const r = tag.getBoundingClientRect();
tag.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 4, clientY: r.bottom }));
await new Promise((r) => setTimeout(r, 100));
const row = (text) => [...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes(text));
%s
"""
MARKER_ROW = """mouse:[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("%s"))"""
PRESS_MARKER_ROW = """
row("%s").click();
await new Promise((r) => setTimeout(r, 300));
"""
PRESS_ENTER_IN_SPACE_BOX = """
document.querySelector('[data-test="insert-space-field"]').dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 300));
"""


# Opens 「編集」 and presses 「曲の終わりにフェードアウトをつける…」 (M5), then runs what follows: nothing (the box
# stays open), or what is typed into it and Enter.
FADE_BOX = """
document.querySelector('[data-menu="1"]').click();
await new Promise((r) => setTimeout(r, 150));
[...document.querySelectorAll('[data-test="menubar-list"] button')].find((b) => b.textContent.includes("フェードアウト")).click();
await new Promise((r) => setTimeout(r, 300));
%s
"""
ENTER_IN_FADE_BOX = """
const field = document.querySelector('[data-test="fade-out-field"]');
const typed = "%s";
if (typed) {
  field.value = typed;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  await new Promise((r) => setTimeout(r, 50));
}
field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
await new Promise((r) => setTimeout(r, 400));
"""


# V1: double-clicks the line 「ほら いま」 and types into its box; right-clicks the lane right of the last line, presses
# 「歌詞を貼る…」 and types three lines into the box.
# E7: double-clicks the second chord (or key change) of the 「コード」 lane.
OPEN_LANE_ITEM = """
const item = document.querySelectorAll('[data-test="%s"]')[1];
item.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
await new Promise((r) => setTimeout(r, 300));
"""
EDIT_LYRIC = """
const line = [...document.querySelectorAll('[data-test="lyric-line"]')].find((el) => el.textContent.trim() === "ほら いま");
line.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
await new Promise((r) => setTimeout(r, 200));
const field = document.querySelector('[data-test="lyric-field"]');
field.value = "ほら いま きこえる";
field.dispatchEvent(new Event("input", { bubbles: true }));
await new Promise((r) => setTimeout(r, 200));
"""
PASTE_LYRICS = """
const lines = [...document.querySelectorAll('[data-test="lyric-line"]')];
const last = lines[lines.length - 1].getBoundingClientRect();
const lane = document.querySelector('[data-test="lyrics-row"]');
lane.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: last.right + 60, clientY: last.top + 4 }));
await new Promise((r) => setTimeout(r, 100));
[...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("歌詞を貼る")).click();
await new Promise((r) => setTimeout(r, 300));
const field = document.querySelector('[data-test="lyrics-paste-field"]');
field.value = "かぜのなかで\\n\\nうたをうたう\\nどこまでも";
field.dispatchEvent(new Event("input", { bubbles: true }));
await new Promise((r) => setTimeout(r, 200));
"""


def marker_menu(name, then=""):
    return "js:" + CONTEXT_MARKER % (name, then)


# Turns the wheel sideways over the notes area of the piano roll by dx CSS px.
WHEEL_ROLL = """
document.querySelector(".roll .middle").dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaX: %d }));
"""


# Double-clicks the name of track 2 and types into the field (R6-Tracks: "ベース 2").
RENAME_TRACK = """
document.querySelectorAll(".track-name")[1].dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
await new Promise((r) => setTimeout(r, 100));
const input = document.querySelector('[data-test="track-name-field"]');
input.value = "ベース 2";
input.dispatchEvent(new Event("input", { bubbles: true }));
"""

# Presses the header of track 4 and drags it up between tracks 1 and 2 without letting go (R6-Tracks).
DRAG_TRACK = """
const head = document.querySelectorAll('[data-test="track-head"]')[3];
const r = head.getBoundingClientRect();
const ev = (type, y) => head.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + 100, clientY: y }));
ev("pointerdown", r.top + 20);
ev("pointermove", r.top + 10);
ev("pointermove", r.top + 20 - r.height * 2.4);
"""

# Right-clicks the header of track 1 (its menu has 「このトラックを音にする」, A7).
CONTEXT_TRACK_HEAD = """
const head = document.querySelectorAll('[data-test="track-head"]')[0];
const r = head.getBoundingClientRect();
head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 120, clientY: r.top + 30 }));
"""

# Right-clicks the header of track 2 and opens 色 ▸ (R6-Tracks).
TRACK_COLORS = """
const head = document.querySelectorAll('[data-test="track-head"]')[1];
const r = head.getBoundingClientRect();
head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2, clientX: r.left + 120, clientY: r.top + 30 }));
await new Promise((r) => setTimeout(r, 100));
const row = [...document.querySelectorAll('[data-test="context-menu"] button')].find((b) => b.textContent.includes("色"));
row.dispatchEvent(new PointerEvent("pointerenter"));
"""


def drag_clip(x0, x1, opts="{}"):
    return "js:" + DRAG_CLIP % (x0, opts, x0, x1, opts, x1, opts)


# Types into the open name field of a marker (R10-Markers: "Aメロ ・ 1 回目").
TYPE_MARKER = """
// The arrange canvas of a scene with many clips is not done when the page first settles; wait for it.
await new Promise((r) => setTimeout(r, 2000));
const input = document.querySelector('[data-test="marker-name-field"]');
input.value = "%s";
input.dispatchEvent(new Event("input", { bubbles: true }));
"""

# Presses the marker tag with the given name and drags it dx CSS px without letting go (R10-Markers: "6. 1. 000").
DRAG_MARKER = """
await new Promise((r) => setTimeout(r, 2000));
const tag = [...document.querySelectorAll('[data-test="marker-tag"]')].find((t) => t.textContent === "%s");
const row = document.querySelector('[data-test="marker-row"]');
const r = tag.getBoundingClientRect();
const ev = (el, type, x) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: r.top + 6 }));
ev(tag, "pointerdown", r.left + 6);
ev(row, "pointermove", r.left + 6 + %d / 2);
ev(row, "pointermove", r.left + 6 + %d);
"""

# Presses the tempo point at a bar line (x CSS px from the left of the lanes) and drags it by (dx, dy) without letting go.
DRAG_TEMPO = """
const lane = document.querySelector('[data-test="tempo-row"]');
const r = lane.getBoundingClientRect();
const y0 = %f;
const ev = (type, x, y) => lane.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + x, clientY: r.top + y }));
ev("pointerdown", %d, y0);
ev("pointermove", %d + %d / 2, y0 + %d / 2);
ev("pointermove", %d + %d, y0 + %d);
"""


# Presses the first automation lane at a song place (bar, beat) and moves by (beats, dy) without letting go: on a point
# that drags it (R10-AutoEdit 「動かしている」), on an empty place that shows the reading of the point it would add
# (「書いている」), and with box=True from an empty place it draws the selection box (「囲んでえらんだ」).
DRAG_LANE = """
// The takes and the lane's points come a moment after the page settles; wait for them (as TYPE_MARKER).
await new Promise((r) => setTimeout(r, 5000));
const lane = document.querySelector('[data-test="auto-lane"]');
const r = lane.getBoundingClientRect();
const bars = [...document.querySelectorAll(".bar-number")];
const xOf = (n) => parseFloat(bars.find((b) => b.textContent === String(n)).style.left);
const barPx = xOf(2) - xOf(1);
const x0 = xOf(1) + barPx * (%d - 1 + (%d - 1) / 4);
const y0 = %s;
const ev = (type, x, y) => lane.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: r.left + x, clientY: r.top + y }));
ev("pointerdown", x0, y0);
if (%f !== 0 || %d !== 0) {
  ev("pointermove", x0 + (barPx / 4) * %f / 2, y0 + %d / 2);
  ev("pointermove", x0 + (barPx / 4) * %f, y0 + %d);
}
"""


def drag_lane(bar, beat, y, beats=0.0, dy=0):
    return "js:" + DRAG_LANE % (bar, beat, y, beats, dy, beats, dy, beats, dy)


def drag_tempo(x, y, dx, dy):
    return "js:" + DRAG_TEMPO % (y, x, x, dx, dy, x, dx, dy)


# Opens the second row under the first licence heading of the about dialog and scrolls it to the top.
OPEN_PART = """
const row = document.querySelectorAll('[data-test="about-group"] ~ [data-test="about-part"]')[1];
row.click();
await new Promise((r) => setTimeout(r, 300));
row.previousElementSibling.previousElementSibling.scrollIntoView({ block: "start" });
"""

# Right-clicks the second meter flag (bar 9 of the scene "tempo").
CONTEXT_FLAG = """
const flag = document.querySelectorAll('[data-test="meter-flag"]')[1];
const r = flag.getBoundingClientRect();
flag.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 4, clientY: r.bottom }));
"""

# Sends a pointer event (pointerenter: on it, pointerdown: pressed) to a row of the history band, by its number.
HISTORY_ROW = """
const row = document.querySelector('[data-test="history-list"] .row[data-index="%d"]');
row.dispatchEvent(new PointerEvent("%s", { bubbles: true, button: 0 }));
"""

# Types a name into the name box of the mute sets.
TYPE_MUTE_SET = """
const field = document.querySelector('[data-test="mute-set-name"]');
field.value = "%s";
field.dispatchEvent(new Event("input", { bubbles: true }));
"""

# Scrolls a list row into view (a list taller than the window scrolls).
SCROLL_TO_ROW = """
document.querySelector('%s').scrollIntoView({ block: "nearest" });
"""

# Puts the keys on the history band and presses these keys.
HISTORY_KEYS = """
const list = document.querySelector('[data-test="history-list"]');
list.focus();
for (const key of %s) list.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
"""

# Puts the pointer over the note area of the piano roll, x px from its left edge, on the row of a label of the key column
# (the row under the pointer is highlighted from the key column to the right edge).
HOVER_ROW = """
const label = document.querySelector('%s').getBoundingClientRect();
const area = document.querySelector(".roll .area");
const a = area.getBoundingClientRect();
area.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerId: 1, clientX: a.left + %d, clientY: label.top + label.height / 2 }));
"""


def hover_row(label, x):
    return "js:" + HOVER_ROW % (label, x)


# Shots that need a click first (a menu is screen-only state): name -> (scene, CSS selector to click).
# A selector that starts with "js:" is run as a script instead (it may await).
# One that starts with "mouse:" is an expression for an element: the real pointer goes to its middle (CSS :hover).
# Several selectors (a tuple) are clicked one after another.
CLICKS = {
    # M1: 「出し先」 of the folder 「リズム」 opened (「うわもの」 marked, itself disabled).
    "r14M1OutMenu": ("r14M1Mixer", '[data-strip="folder-901"] [data-test="mixer-out"]'),
    "songMenu": ("saved", '[data-test="transport-song"]'),
    "countInMenu": ("empty", '[data-test="transport-count-in"]'),
    "arrangeZoomIn": ("loop", '[aria-label="横に拡大"]'),
    # Two steps in: 1 beat is as wide as the gap between bar numbers, so beat lines show.
    "arrangeZoomBeats": ("loop", ('[aria-label="横に拡大"]', '[aria-label="横に拡大"]')),
    "scaleMenu": ("pianoRoll", '[data-test="inspector-scale"]'),
    "noteListTyping": ("pianoRoll", "js:" + TYPE_IN_LIST % (2, "96")),
    "noteListBroken": ("pianoRoll", "js:" + TYPE_IN_LIST % (4, "200")),
    "ccLanes": ("pianoRollCc", ('[data-test="pr-cc-sustain"]', '[data-test="pr-cc-pitchBend"]', '[data-test="pr-cc-other"]',
                                '[data-test="pr-cc-other-menu"] [data-row="0"]')),
    "ccOtherMenu": ("pianoRollCc", '[data-test="pr-cc-other"]'),
    # Opens 「長さをそろえる」 and 「ベロシティをまとめて変える」 (the rows that change many notes at once).
    "inspectorBulk": ("pianoRoll", ('[data-test="inspector-same-length"]', '[data-test="inspector-velocity-all"]')),
    # W5: 「ノートを加工する」 opened.
    "r13W5": ("r13W5", '[data-test="inspector-shape-notes"]'),
    # E1: the list of 「型」 opened.
    "r14E1Menu": ("r14E1", '[data-test="quantize-groove"]'),
    # O2: the box and the frames on the sustain lane.
    "r14O2Box": ("r14O2", '[data-test="pr-pedal-open"]'),
    # P6: the list of 「進行から並べる ▾」.
    "progressionMenu": ("pianoRoll", '[data-test="pr-progression-open"]'),
    # 「CC の一覧」 opened (R5-Lists).
    "ccList": ("pianoRollCc", '[data-test="pr-cc-list"]'),
    # Folds the sustain heading with a click.
    "ccListFolded": ("pianoRollCc", ('[data-test="pr-cc-list"]', '[data-group="cc64"]')),
    "arrangeMoveDrag": ("arrangeTrimmed", drag_clip(300, 364)),
    "arrangeCopyDrag": ("arrangeTrimmed", drag_clip(300, 556, "{ altKey: true }")),
    "arrangeTrimDrag": ("arrangeTrimmed", drag_clip(509, 413, "{ shiftKey: true }")),
    "menuFile": ("saved", '[data-menu="0"]'),
    # The lists of the overflow parts (spec 3 "Fitting in the smallest window").
    "transportOverflowOpen": ("spectrum", '[data-test="transport-overflow"]'),
    "meterOverflowOpen": ("typedKeys", '[data-test="meter-overflow"]'),
    "prToolOverflowOpen": ("pianoRollTakes", '[data-test="pr-tool-overflow"]'),
    "mixerHeadOverflowOpen": ("mixerHeadOverflow", '[data-test="mixer-overflow"]'),
    "prCcOverflowOpen": ("pianoRollCcFold", '[data-test="pr-cc-overflow"]'),
    "menuZoom": ("muted", ('[data-menu="2"]', '[data-test="menubar-list"] [data-row="10"]')),
    "menuClip": ("muted", "js:" + CONTEXT_CLIP),
    # A5: 「ファイル ▸ 最近ひらいた曲 ▸」 with songs, and with none.
    "menuRecent": ("recentSongs", ('[data-menu="0"]', '[data-test="menubar-list"] [data-row="2"]')),
    "menuRecentEmpty": ("saved", ('[data-menu="0"]', '[data-test="menubar-list"] [data-row="2"]')),
    "menuAudioClip": ("audioEdit", "js:" + CONTEXT_AUDIO_CLIP),
    "compBand": ("compTakes", "js:" + COMP_BAND % ""),
    "compDrag": ("compTakes", "js:" + COMP_BAND % COMP_DRAG),
    "menuTrackBounce": ("muted", "js:" + CONTEXT_TRACK_HEAD),
    # A1: the pointer on the repeat handle, the handle dragged by 2 copies of 3 bars, the box, and its answer.
    "arrangeRepeatHover": ("arrangeTrimmed", repeat_handle(0)),
    "arrangeRepeatDrag": ("arrangeTrimmed", repeat_handle(384)),
    "arrangeRepeatBox": ("arrangeTrimmed", "js:" + REPEAT_BOX % ""),
    "arrangeRepeated": ("arrangeTrimmed", "js:" + REPEAT_BOX % PRESS_ENTER_IN_REPEAT_BOX),
    # A2: the menu of a marker whose section can be used, of one off the bars and of the last one (the
    # pointer on a disabled row), the box of 「この前に空きを入れる…」, and what the fake answers to the three rows.
    # M5: 「編集」 with the row of the fade-out, its box on the ruler at the song's end, the fade the fake puts
    # on the master (4 bars), and a longer one typed over it (99 goes to 16, and the status line says so).
    "menuEditFade": ("muted", '[data-menu="1"]'),
    "fadeOutBox": ("muted", "js:" + FADE_BOX % ""),
    "fadeOutAdded": ("muted", "js:" + FADE_BOX % (ENTER_IN_FADE_BOX % "")),
    # The owner's answers: 「ミュートのセット ▾」 at the head of the mixer band opened, its 「名前を変える ▸」,
    # the name box of 「いまのミュートを残す…」 with a new name and with a name taken (written over), the rename box with
    # the name of another set (refused), the list of a song with 64 sets with the pointer on the disabled save row, and
    # 「トラック ▸ ミュートのセット ▸」 of the menu bar.
    "mixerMuteSetsMenu": ("mixerMuteSets", '[data-test="mute-sets-button"]'),
    "mixerMuteSetsRename": ("mixerMuteSets", ('[data-test="mute-sets-button"]', '[data-test="context-menu"] [data-row="5"]')),
    "mixerMuteSetsSaving": ("mixerMuteSets", ('[data-test="mute-sets-button"]', '[data-test="context-menu"] [data-row="4"]',
                                              "js:" + TYPE_MUTE_SET % "ドラムだけ")),
    "mixerMuteSetsOverwrite": ("mixerMuteSets", ('[data-test="mute-sets-button"]', '[data-test="context-menu"] [data-row="4"]',
                                                 "js:" + TYPE_MUTE_SET % "シンセなし")),
    "mixerMuteSetsTaken": ("mixerMuteSets", ('[data-test="mute-sets-button"]', '[data-test="context-menu"] [data-row="5"]',
                                             '[data-test="context-menu-sub"] [data-row="0"]', "js:" + TYPE_MUTE_SET % "シンセなし")),
    "mixerMuteSetsFullMenu": ("mixerMuteSetsFull", ('[data-test="mute-sets-button"]',
                                                    "js:" + SCROLL_TO_ROW % '[data-test="context-menu"] [data-row="65"]',
                                                    "mouse:document.querySelector('[data-test=\"context-menu\"] [data-row=\"65\"]')")),
    "menuTrackMuteSets": ("mixerMuteSets", ('[data-menu="5"]', '[data-test="menubar-list"] [data-row="3"]')),
    "menuTrackMuteSetsSaving": ("mixerMuteSets", ('[data-menu="5"]', '[data-test="menubar-list"] [data-row="3"]',
                                                  '[data-test="menubar-list-sub"] [data-row="4"]', "js:" + TYPE_MUTE_SET % "ドラムだけ")),
    "fadeOutLonger": ("masterFade", "js:" + FADE_BOX % (ENTER_IN_FADE_BOX % "99")),
    "menuMarker": ("sections", marker_menu("イントロ")),
    "menuMarkerOffBars": ("sections", (marker_menu("Aメロ"), MARKER_ROW % "消して詰める")),
    "menuMarkerEmpty": ("sections", (marker_menu("おわり"), MARKER_ROW % "複製")),
    "sectionSpaceBox": ("sections", marker_menu("サビ", PRESS_MARKER_ROW % "空きを入れる")),
    "sectionSpaceIn": ("sections", marker_menu("サビ", PRESS_MARKER_ROW % "空きを入れる" + PRESS_ENTER_IN_SPACE_BOX)),
    "sectionDuplicated": ("sections", marker_menu("イントロ", PRESS_MARKER_ROW % "複製")),
    "sectionDeleted": ("sections", marker_menu("イントロ", PRESS_MARKER_ROW % "消して詰める")),
    # A clip with every note deleted, scrolled 1 bar sideways (the ruler and the grid show there too).
    "pianoRollNoNotesScrolled": ("pianoRollNoNotes", "js:" + WHEEL_ROLL % 160),
    # F4-ShelfSample: the ▶ of the grand piano pressed.
    "shelfSample": ("shelfNewTrack", '[data-row="grandPiano"] [data-test="shelf-sample"]'),
    # P4: 「パターン ▾」 of the piano roll opened on a drum track; on 「1 ピアノ」 it is 「使えない」 (the pointer on it
    # shows the tip).
    "patternMenu": ("patternMenu", '[data-test="pr-pattern-open"]'),
    "r13P5List": ("r13P5", '[data-test="knob-ties"]'),
    "r13P5Menu": ("r13P5", "js:" + CONTEXT_FADER),
    "patternKeysMissing": ("patternKeysMissing", '[data-test="pr-pattern-open"]'),
    "r13V1Edit": ("r13V1", "js:" + EDIT_LYRIC),
    "r14E7Picker": ("r14E7", "js:" + OPEN_LANE_ITEM % "lane-chord"),
    "r14E7Key": ("r14E7", "js:" + OPEN_LANE_ITEM % "key-change"),
    "r14K1Order": ("r14K1", '[data-test="sections-order"]'),
    "r14R8Median": ("r14R8", '[data-test="pr-take-median"]'),
    "r14R8Pick": ("r14R8", "js:" + PRESS_COMING % ""),
    "r14R8Taken": ("r14R8", "js:" + PRESS_COMING % PRESS_TAKE_FROM),
    "r14M12Menu": ("r14M12", "js:" + PRESS_CLASH_CELL),
    "r14N7Marks": ("r14N7Roll", ('[data-test="ai-record-marks"]', '[data-test="ai-record-close"]')),
    "r13V1Paste": ("r13V1", "js:" + PASTE_LYRICS),
    "r13V5": ("r13V5", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E)),
    "r13V5Smooth": ("r13V5Smooth", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E, '[data-test="voice-method"]')),
    "r14R4": ("r14R4", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E, "js:" + PRESS_BLOB)),
    "r14R2": ("r13V5", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E, '[data-test="voice-harmony"]')),
    "r14R9": ("r14R9", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E)),
    "r14R9Line": ("r14R9Line", ("js:" + PRESS_VOCAL_CLIP, "js:" + PRESS_E, "js:await new Promise((r) => setTimeout(r, 1200));")),
    "patternMenuOff": ("pianoRoll", ('mouse:document.querySelector(\'[data-test="pr-pattern-open"]\')',
                                     "js:await new Promise((r) => setTimeout(r, 900));")),
    # R8-Shelf84: folds every heading but 「ピアノ ・ 鍵盤」 and 「ギター」.
    "shelf84": ("shelf84", "js:" + FOLD_SHELF % '["bass", "drums", "padStrings", "wind", "synth"]'),
    "trackRename": ("tracks6", "js:" + RENAME_TRACK),
    "trackDrag": ("tracks6", "js:" + DRAG_TRACK),
    "trackColorMenu": ("tracks6", "js:" + TRACK_COLORS),
    # Help ▸ About meloet, the open source licenses ▸, the heading of the most common license and its second row.
    "about": ("tracks6", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="3"]')),
    "aboutLicenses": ("tracks6", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="3"]', '[data-test="about-licenses"]')),
    "aboutPart": ("tracks6", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="3"]', '[data-test="about-licenses"]',
                               '[data-test="about-group"]', "js:" + OPEN_PART)),
    # Help ▸ the key list, and the same with 「ループ」 typed in its filter box.
    "keyList": ("tracks6", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]')),
    "keyListFiltered": ("tracks6", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]', "js:" + TYPE_KEY_FILTER % "ループ")),
    # F2: the key list with keys set; a row waiting for its key; a key in use refused; 「そのほかの操作」.
    "r14Keys": ("r14Shortcuts", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]')),
    "r14KeysWaiting": ("r14Shortcuts", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]',
                                         "js:" + TYPE_KEY_FILTER % "帯", '[data-test="keylist-key"][data-id="menu.history"]')),
    "r14KeysTaken": ("r14Shortcuts", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]',
                                       "js:" + TYPE_KEY_FILTER % "MIDI" + PRESS_KEY_ON % ("menu.importMidi", "e", "KeyE"))),
    "r14KeysOthers": ("r14Shortcuts", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="0"]', "js:" + TYPE_KEY_FILTER % "そのほか")),
    "r14Palette": ("tracks6", "js:" + PALETTE % ""),
    "r14PaletteTyped": ("tracks6", "js:" + PALETTE % "べー"),
    # 「meloet について」 with the line of a newer version (D1).
    "aboutNewVersion": ("newVersion", ('[data-menu="6"]', '[data-test="menubar-list"] [data-row="3"]')),
    "settingsAdv": ("settings", '[data-test="settings-advanced"]'),
    "settingsMoved": ("settings", drag_dialog('[data-test="settings-dialog"]', -200, -40)),
    "scanStoppedMoved": ("scanStopped", drag_dialog('[data-test="scan-stopped-dialog"]', 260, 120)),
    # Opens the shelf's headings as in the mock (all are folded at first; spec 3 Y12).
    "sf2Shelf": ("sf2Shelf", '[data-group="ff:guitar:FluidR3_GM.sf2"]'),
    "shelfFx": ("shelfFx", '[data-group="c:effect:reverb"]'),
    "shelfSearch": ("shelfSearch", "js:" + TYPE_SEARCH % "Dragonfly"),
    "shelfPlugins": ("shelfPlugins", ('[data-test="shelf-effects"]', '[data-group="c:effect:reverb"]')),
    "pluginLoading": ("pluginLoading", '[data-group="c:instrument:synth"]'),
    "pluginAudition": ("pluginAudition", '[data-group="c:instrument:synth"]'),
    # Startup commands (no mock): the list of 「読みこみ中」 on the status line, and their box in the advanced sound settings.
    # 「プラグイン ・ 165 ［もう一度スキャン］」 over the plugin kinds of the instrument list (the effect list has it on 「あとから入れたもの」).
    "shelfPluginsInstruments": ("shelfPlugins", '[data-test="shelf-instruments"]'),
    "startupCommandsList": ("startupCommands", '[data-test="status-loading"]'),
    "startupWaitList": ("startupWait", '[data-test="status-loading"]'),
    "startupSettingsOpen": ("startupSettings", ('[data-test="settings-startup-open"]', "js:" + SCROLL_TO_ROW % '[data-test="startup-add-line"]')),
    "pluginUnreadable": ("pluginUnreadable", '[data-group="c:instrument:synth"]'),
    "paramSearch": ("paramSearch", "js:" + TYPE_PARAM_SEARCH % "cutoff"),
    "paramKnobsSearch": ("paramMany6", "js:" + TYPE_PARAM_SEARCH % "cc 1|"),
    "shelfBuiltinOpen": ("shelfPlugins", ('[data-group="builtin:sounds"]', '[data-group="guitar"]')),
    "windowOpen": ("windowOpen", '[data-test="status-windows"]'),
    "paramFew": ("paramFew", "js:" + DRAG_PARAM % ("Decay", 0.1, 0.12)),
    # Typing a marker's name, and a marker being moved by 1 bar (R10-Markers).
    "markerRenaming": ("markerRenaming", "js:" + TYPE_MARKER % "Aメロ ・ 1 回目"),
    "markerMoving": ("markerMoving", "js:" + DRAG_MARKER % ("Aメロ", 64, 64)),
    # The point of bar 9 (120.00) being moved 1 beat right and a little up (an accent frame where it was; the readout is the position).
    "tempoDrag": ("tempo", drag_tempo(512, 12, 16, -6)),
    # The three of R10-AutoEdit: the point of bar 3 (−2.1 dB) moved 1 beat right and up (−0.6 dB); the empty place at
    # 5. 3. 000 held down; a box from the end of bar 2 to bar 6. A point's height is its position in the lane. The lane's
    # height is the points' 0.45 to 0.73 with a tenth more above and below (0.422 to 0.758, spec 3 21-B), so
    # 4 + (1 − (position − 0.422) / 0.336) × 39.
    "autoMove": ("autoMove", drag_lane(3, 1, "4 + (1 - (0.73 - 0.422) / 0.336) * 39", 1, -4)),
    "autoPress": ("autoMove", drag_lane(5, 3, "4 + (1 - (0.52 - 0.422) / 0.336) * 39")),
    "autoBoxDrag": ("autoMove", drag_lane(2, 3, "4", 14, 40)),
    # R10-History: the pointer over step 11, a click on it, and ↓ ↓ with the focus in the band (from step 13, the current one, to 11).
    "historyPointer": ("historyUndone3", "js:" + HISTORY_ROW % (11, "pointerenter")),
    "historyPicked": ("historyUndone3", "js:" + HISTORY_ROW % (11, "pointerdown")),
    "historyKeys": ("historyUndone3", "js:" + HISTORY_KEYS % '["ArrowDown", "ArrowDown"]'),
    # Opens the list of 「＋ 帯を足す ▾」. Right-clicks the meter flag of bar 9.
    "answers92": ("laneScale", '[data-test="lane-add"]'),
    "meterFlagMenu": ("tempo", "js:" + CONTEXT_FLAG),
    "vocalInputMenu": ("vocalTrack", '[data-test="track-input"]'),
    "metronomeWindow": ("metronome", '[data-test="transport-metronome-stub"]'),
    "r13P3Menu": ("r13P3", '[data-test="transport-reference-stub"]'),
    "arpWindow": ("arpSettings", '[data-test="arp-open"]'),
    "r13V2Window": ("r13V2", '[data-test="monitor-fx-open"]'),
    "presetsMenu": ("presets", '[data-test="preset-button"]'),
    "r13P2Menu": ("r13P2", '[data-test="param-key-button"]'),
    "presetsSaving": ("presets", ('[data-test="preset-button"]', '[data-test="preset-save"]')),
    "r13P11": ("r13P11", ('[data-test="shelf-favorites"]', "js:" + KEEP_FAVORITE)),
    "r13P11CategoryMenu": ("r13P11", ('[data-test="shelf-favorites"]', "js:" + CATEGORY_MENU)),
    "r13P11CategoryName": ("r13P11", ('[data-test="shelf-favorites"]', "js:" + CATEGORY_NAME)),
    # P2: 「ほかのトラックも見る」 on, then its list of tracks (the label shows at 1920x1080 100 %). Folded: where the label does not fit
    # (1280x720), only the ▾ is left and the switch is the first row of its list.
    "pianoRollGhost": ("pianoRollGhost", '[data-test="pr-ghost"]'),
    "pianoRollGhostMenu": ("pianoRollGhost", ('[data-test="pr-ghost"]', '[data-test="pr-ghost-menu"]')),
    "pianoRollGhostFolded": ("pianoRollGhost", ('[data-test="pr-ghost-menu"]', '[data-test="pr-ghost-tracks"] [data-row="0"]')),
    # E1: 表示 opened, with 「鳴っている音を光らせる」 checked at its end.
    "pianoRollGlowMenu": ("pianoRollGlow", '[data-menu="2"]'),
    # The row under the pointer highlighted (user): over the note area on E4, on the clap row of the drums, and the
    # real pointer on 「D」 of the key column. Every row has its letter at the row height of 12; at 8 only the C rows do.
    "pianoRollRowHover": ("pianoRoll", hover_row('.key-name[data-key="64"]', 240)),
    "drumRollRowHover": ("drumRoll", hover_row('.drum-name[data-key="39"]', 240)),
    "pianoRollKeyHover": ("pianoRoll", 'mouse:document.querySelector(\'.key-name[data-key="62"]\')'),
    "pianoRollRows8": ("pianoRoll", '[data-test="pr-row-zoom-out"]'),
    "r13V3Menu": ("r13V3", '[data-test="mixer-voice-button"]'),
    # X3: the shelf's 「素材」 with no folder yet.
    "shelfMaterialsEmpty": ("shelfMaterialsEmpty", '[data-test="shelf-materials"]'),
    "r14E4Menu": ("r14E4Clip", ("js:" + CONTEXT_AUDIO_CLIP, MARKER_ROW % "音色にする")),
    "r14E4Shelf": ("r14E4Shelf", "js:" + FOLD_SHELF % '["pianoKeys", "guitar", "bass", "drums", "padStrings", "wind", "synth"]'),
    "r14F3Menu": ("r14F3", ('[data-menu="0"]', '[data-test="menubar-list"] [data-row="5"]')),
    "r14F3Chain": ("r14F3", ("js:" + CONTEXT_FIRST_INSERT, MARKER_ROW % "残した並びを入れる")),
    "r14F3Name": ("r14F3", "js:" + KEEP_CHAIN),
    "r14F5Pick": ("r14F5", ('[data-test="history-make-macro"]', "js:" + HISTORY_ROW % (13, "pointerdown"), "js:" + HISTORY_ROW % (14, "pointerdown"))),
    "r14F5Menu": ("r14F5", ('[data-menu="1"]', '[data-test="menubar-list"] [data-row="14"]')),
    "r14AI4Menu": ("r14AI4", '[data-menu="1"]'),
    "r14AI4Box": ("r14AI4", ('[data-menu="1"]', '[data-test="menubar-list"] [data-row="18"]')),
    "r14X2Shelf": ("r14X2Shelf", "js:" + FOLD_SHELF % '["pianoKeys", "guitar", "bass", "drums", "padStrings", "wind", "synth"]'),
}
# The window sizes of each scale: the smallest window (spec 1, 1280x720 times the scale) and 1920x1080.
SIZES = {100: [(1280, 720), (1920, 1080)], 125: [(1600, 900), (1920, 1080)]}
# Scenes shot only at some window sizes and zooms (one size is enough for what they show): name -> [(w, h, scale)].
ONLY = {
    "sf2Shelf": [(1280, 720, 100), (1600, 900, 125)],
    "sf2Added": [(1280, 720, 100)],
    "sf2Unreadable": [(1280, 720, 100)],
    "sf2DropAddable": [(1280, 720, 100), (1600, 900, 125)],
    "sf2DropNotAddable": [(1280, 720, 100)],
    "shelfFx": [(1280, 720, 100)],
    "patternKeysMissing": [(1280, 720, 100)],
    "r13V1": [(1280, 720, 100), (1600, 900, 125)],
    "r13V1Edit": [(1280, 720, 100)],
    "r13V1Paste": [(1280, 720, 100)],
    "r14E7": [(1280, 720, 100), (1600, 900, 125)],
    "r14E7Roll": [(1920, 1080, 100)],
    "r14E7Picker": [(1280, 720, 100)],
    "r14E7Key": [(1280, 720, 100)],
    "r14K1": [(1280, 720, 100), (1600, 900, 125)],
    "r14K1Order": [(1280, 720, 100)],
    "r14K1Heard": [(1280, 720, 100)],
    "r14K1Jump": [(1280, 720, 100)],
    "r14E4Keys": [(1280, 720, 100), (1600, 900, 125)],
    "r14E4Slices": [(1920, 1080, 100)],
    "r14E4Shelf": [(1280, 720, 100)],
    "r14E4Menu": [(1280, 720, 100)],
    "r14F3Menu": [(1280, 720, 100)],
    "r14F3Chain": [(1280, 720, 100), (1600, 900, 125)],
    "r14F3Name": [(1280, 720, 100)],
    "r14F5Pick": [(1280, 720, 100), (1600, 900, 125)],
    "r14F5Menu": [(1280, 720, 100)],
    "r14AI4": [(1280, 720, 100)],
    "r14AI4Menu": [(1280, 720, 100)],
    "r14AI4Box": [(1280, 720, 100), (1600, 900, 125)],
    "r14X2": [(1280, 720, 100), (1600, 900, 125)],
    "r14X2Missing": [(1280, 720, 100)],
    "r14X2Shelf": [(1280, 720, 100)],
    "r14X2Clock": [(1280, 720, 100)],
    "r13P5": [(1280, 720, 100)],
    "r13P5List": [(1280, 720, 100)],
    "r13P5Menu": [(1280, 720, 100)],
    "r13P5Learning": [(1280, 720, 100)],
    "r13P5Tied": [(1280, 720, 100)],
    "shelfSearch": [(1280, 720, 100)],
    "shelfPlugins": [(1280, 720, 100)],
    "pluginLoading": [(1280, 720, 100)],
    "pluginAudition": [(1280, 720, 100), (1920, 1080, 125)],
    "pluginUnreadable": [(1280, 720, 100)],
    "pluginTrack": [(1280, 720, 100)],
    "missingPack": [(1280, 720, 100)],
    "missingSf2": [(1280, 720, 100)],
    "missingPlugin": [(1280, 720, 100)],
    # 1024 tracks take long to open in a headless Chrome; one size is enough.
    "tooManyTracks": [(1280, 720, 100)],
    "manyTracks64": [(1280, 720, 100)],
    "manyTracks128": [(1280, 720, 100)],
    "manyTracks1024": [(1280, 720, 100)],
    "drumPlay": [(1280, 720, 100)],
    "drumRollSf2": [(1280, 720, 100)],
    "windowOpen": [(1280, 720, 100)],
    "paramFew": [(1280, 720, 100)],
    "paramMany": [(1280, 720, 100)],
    "paramSearch": [(1280, 720, 100)],
    "paramNoWindow": [(1280, 720, 100)],
    "mixerBypass": [(1280, 720, 100)],
    "insertReplace": [(1280, 720, 100)],
    "mixerFx": [(1280, 720, 100)],
    "paramsNone": [(1280, 720, 100)],
    "noOutput": [(1280, 720, 100)],
    "paramClamped": [(1280, 720, 100)],
    "windowUndo": [(1280, 720, 100)],
    "paramMany6": [(1280, 720, 100)],
    "paramKnobsSearch": [(1280, 720, 100)],
    "sf2DropMany": [(1280, 720, 100)],
    "sf2AddedMany": [(1280, 720, 100)],
    "shelfBuiltinOpen": [(1280, 720, 100)],
    "pianoRoll720": [(1280, 720, 100)],
    "pianoRoll125": [(1600, 900, 125)],
    "pianoRollWide": [(1920, 1080, 100)],
    "pianoRollPlay": [(1280, 720, 100)],
    "pianoRollRec": [(1280, 720, 100)],
    "pianoRollEmpty": [(1280, 720, 100)],
    "pianoRollNoNotes": [(1280, 720, 100)],
    "pianoRollNoNotesScrolled": [(1280, 720, 100)],
    "pianoRollGrown": [(1280, 720, 100)],
    "notesNotWritten": [(1280, 720, 100)],
    "scaleLocked": [(1280, 720, 100), (1600, 900, 125)],
    "pianoRollGhost": [(1920, 1080, 100)],
    "pianoRollGhostMenu": [(1920, 1080, 100)],
    "pianoRollGhostFolded": [(1280, 720, 100), (1600, 900, 125)],
    "pianoRollGlow": [(1280, 720, 100), (1920, 1080, 100)],
    "pianoRollGlowMenu": [(1280, 720, 100)],
    "pianoRollRowHover": [(1280, 720, 100), (1920, 1080, 125)],
    "drumRollRowHover": [(1280, 720, 100), (1920, 1080, 125)],
    "pianoRollKeyHover": [(1280, 720, 100)],
    "pianoRollRows8": [(1280, 720, 100), (1600, 900, 125)],
    "noteListTyping": [(1280, 720, 100)],
    "noteListBroken": [(1280, 720, 100)],
    "ccLanes": [(1280, 720, 100), (1920, 1080, 100), (1920, 1080, 125)],
    "ccOtherMenu": [(1920, 1080, 100)],
    "inspectorBulk": [(1280, 720, 100), (1920, 1080, 125)],
    "r13W5": [(1280, 720, 100), (1920, 1080, 125)],
    "r14E1": [(1280, 720, 100)],
    "r14E1Menu": [(1280, 720, 100)],
    "r14E11": [(1280, 720, 100)],
    "r14O2": [(1280, 720, 100)],
    "r14O2Box": [(1280, 720, 100)],
    "ccList": [(1280, 720, 100)],
    "ccListFolded": [(1280, 720, 100)],
    "arrangeTrimmed": [(1280, 720, 100), (1600, 900, 125)],
    "arrangeZoomBeats": [(1280, 720, 100), (1600, 900, 125)],
    # At 1600x900 125 % the right panel is folded, so there is no scale button to press.
    "scaleMenu": [(1280, 720, 100), (1920, 1080, 125)],
    "arrangeTrimmedRoll": [(1280, 720, 100)],
    "arrangeMoveDrag": [(1280, 720, 100)],
    "arrangeCopyDrag": [(1280, 720, 100)],
    "arrangeTrimDrag": [(1280, 720, 100)],
    "menuFile": [(1280, 720, 100), (1600, 900, 125)],
    "menuZoom": [(1280, 720, 100)],
    "menuClip": [(1280, 720, 100)],
    "menuRecent": [(1280, 720, 100), (1600, 900, 125)],
    "menuRecentEmpty": [(1280, 720, 100)],
    "menuAudioClip": [(1280, 720, 100)],
    "compTakes": [(1280, 720, 100)],
    "r13V5": [(1280, 720, 100)],
    "r13V5Smooth": [(1280, 720, 100)],
    "r14R4": [(1280, 720, 100)],
    "r14R2": [(1280, 720, 100)],
    "r14R8": [(1280, 720, 100), (1600, 900, 125)],
    "r14R8Off": [(1280, 720, 100)],
    "r14R8Median": [(1280, 720, 100)],
    "r14R8Pick": [(1280, 720, 100)],
    "r14R8Taken": [(1280, 720, 100)],
    "r14R9": [(1280, 720, 100), (1920, 1080, 125)],
    "r14R9Line": [(1280, 720, 100)],
    "r14N1": [(1280, 720, 100), (1920, 1080, 125)],
    "r14N1Listening": [(1280, 720, 100)],
    "compBand": [(1280, 720, 100), (1600, 900, 125)],
    "compDrag": [(1280, 720, 100)],
    "audioNormalized": [(1280, 720, 100), (1600, 900, 125)],
    "bouncing": [(1280, 720, 100), (1600, 900, 125)],
    "bounced": [(1280, 720, 100)],
    "menuTrackBounce": [(1280, 720, 100)],
    "arrangeRepeatHover": [(1280, 720, 100)],
    "arrangeRepeatDrag": [(1280, 720, 100)],
    "arrangeRepeatBox": [(1280, 720, 100)],
    "arrangeRepeated": [(1280, 720, 100)],
    "sections": [(1280, 720, 100)],
    "menuMarker": [(1280, 720, 100), (1600, 900, 125)],
    "menuMarkerOffBars": [(1280, 720, 100)],
    "menuMarkerEmpty": [(1280, 720, 100)],
    "sectionSpaceBox": [(1280, 720, 100), (1600, 900, 125)],
    "masterFade": [(1280, 720, 100), (1600, 900, 125)],
    "masterFadeFolded": [(1280, 720, 100)],
    "masterFadeWriting": [(1280, 720, 100)],
    "fadeOutNoClips": [(1280, 720, 100)],
    "mixerMasterAuto": [(1280, 720, 100), (1600, 900, 125)],
    "mixerMasterRest": [(1280, 720, 100)],
    "menuEditFade": [(1280, 720, 100)],
    "fadeOutBox": [(1280, 720, 100), (1600, 900, 125)],
    "fadeOutAdded": [(1280, 720, 100)],
    "fadeOutLonger": [(1280, 720, 100)],
    "sectionSpaceIn": [(1280, 720, 100)],
    "sectionDuplicated": [(1280, 720, 100)],
    "sectionDeleted": [(1280, 720, 100)],
    "tracks6": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    "shelfNewTrack": [(1280, 720, 100), (1600, 900, 125)],
    "shelfSample": [(1280, 720, 100)],
    "shelfAudition": [(1280, 720, 100), (1920, 1080, 125)],
    "shelfReplace": [(1280, 720, 100)],
    "trackRename": [(1280, 720, 100)],
    "trackDrag": [(1280, 720, 100)],
    "trackColorMenu": [(1280, 720, 100)],
    "about": [(1280, 720, 100), (1600, 900, 125)],
    "aboutLicenses": [(1280, 720, 100), (1600, 900, 125)],
    "aboutPart": [(1280, 720, 100), (1920, 1080, 125)],
    "keyList": [(1280, 720, 100), (1600, 900, 125)],
    "keyListFiltered": [(1280, 720, 100)],
    "r14Keys": [(1280, 720, 100), (1600, 900, 125)],
    "r14KeysWaiting": [(1280, 720, 100)],
    "r14KeysTaken": [(1280, 720, 100), (1600, 900, 125)],
    "r14KeysOthers": [(1280, 720, 100)],
    "r14Palette": [(1280, 720, 100), (1600, 900, 125)],
    "r14PaletteTyped": [(1280, 720, 100)],
    "aboutNewVersion": [(1280, 720, 100), (1600, 900, 125)],
    "paramsDelay": [(1280, 720, 100), (1600, 900, 125)],
    "shelfEffects": [(1280, 720, 100), (1920, 1080, 125)],
    "shelf84": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    # The scan (R9-Scan, F5-ScanStopped). 125 % (1600x900) is to see that it fits.
    "scanning": [(1280, 720, 100), (1600, 900, 125)],
    "scanFinished": [(1280, 720, 100)],
    "scanFinishedNone": [(1280, 720, 100)],
    "pluginsFound": [(1280, 720, 100)],
    "pluginPlaces": [(1280, 720, 100), (1600, 900, 125)],
    "pluginPlacesFolded": [(1280, 720, 100)],
    "scanStopped": [(1280, 720, 100), (1600, 900, 125)],
    "scanStoppedRetrying": [(1280, 720, 100)],
    "scanStoppedMany": [(1280, 720, 100), (1600, 900, 125)],
    "scanRetryAdded": [(1280, 720, 100)],
    "scanRetryStopped": [(1280, 720, 100)],
    "pluginStopped": [(1280, 720, 100)],
    "mixer16": [(1920, 1080, 100)],
    "spectrumBar10": [(1280, 720, 100)],
    "spectrumBar100": [(1280, 720, 100)],
    "r13P3": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    "r13P3Menu": [(1280, 720, 100)],
    "finishMeters": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    "finishMetersMono": [(1280, 720, 100)],
    "finishMetersSilent": [(1280, 720, 100)],
    "settingsAdv": [(1280, 720, 100)],
    "settingsMoved": [(1280, 720, 100)],
    "scanStoppedMoved": [(1280, 720, 100)],
    "tempo": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    "tempoFolded": [(1280, 720, 100)],
    "tempoDrag": [(1280, 720, 100)],
    "markerAdded": [(1280, 720, 100), (1600, 900, 125)],
    "markerRenaming": [(1280, 720, 100)],
    "markerMoving": [(1280, 720, 100)],
    "pianoRollMarkers": [(1280, 720, 100)],
    "autoRec": [(1280, 720, 100), (1600, 900, 125)],
    "autoRest": [(1280, 720, 100)],
    "mixerAuto": [(1280, 720, 100)],
    "mixerRest": [(1280, 720, 100)],
    "autoAdd": [(1280, 720, 100)],
    "autoMove": [(1280, 720, 100)],
    "autoBox": [(1280, 720, 100)],
    "autoPress": [(1280, 720, 100)],
    "autoBoxDrag": [(1280, 720, 100)],
    "historyList": [(1280, 720, 100), (1600, 900, 125)],
    "historyUndone3": [(1280, 720, 100)],
    "historyPointer": [(1280, 720, 100)],
    "historyPicked": [(1280, 720, 100)],
    "historyKeys": [(1280, 720, 100), (1600, 900, 125)],
    "history5000": [(1280, 720, 100)],
    "laneScale": [(1280, 720, 100), (1600, 900, 125)],
    "r13V4": [(1280, 720, 100)],
    "answers92": [(1280, 720, 100), (1600, 900, 125)],
    "historyLatest": [(1280, 720, 100)],
    "historyAllUndone": [(1280, 720, 100)],
    "historyEmpty": [(1280, 720, 100)],
    "headTempo": [(1280, 720, 100)],
    "pianoRollMarker": [(1280, 720, 100), (1600, 900, 125)],
    "meterFlagMenu": [(1280, 720, 100)],
    "vocalTrack": [(1280, 720, 100), (1600, 900, 125)],
    "vocalInputMenu": [(1280, 720, 100)],
    "vocalNoInput": [(1280, 720, 100)],
    "vocalMonitorOn": [(1280, 720, 100)],
    "vocalTooLoud": [(1280, 720, 100)],
    "vocalRec": [(1280, 720, 100), (1600, 900, 125)],
    "twoRec": [(1280, 720, 100), (1600, 900, 125)],
    # The right half is 640 in the smallest window.
    "r13V9": [(1280, 720, 100), (1600, 900, 125)],
    "settingsAdv7": [(1280, 720, 100), (1600, 900, 125)],
    "latency": [(1280, 720, 100), (1600, 900, 125)],
    "latencyDone": [(1280, 720, 100)],
    "latencyFailed": [(1280, 720, 100)],
    "paramsSound": [(1280, 720, 100), (1600, 900, 125)],
    "exportDialog": [(1280, 720, 100), (1600, 900, 125)],
    # MIDI export (spec 3 "MIDI export"): in the smallest window the dialog scrolls inside.
    "exportMidi": [(1280, 720, 100)],
    "exportMidiNumbers": [(1280, 720, 100), (1600, 900, 125)],
    "exportMidiProblem": [(1280, 720, 100)],
    "r13P4": [(1280, 720, 100)],
    "packAsk": [(1280, 720, 100), (1600, 900, 125)],
    "packGet": [(1280, 720, 100), (1600, 900, 125)],
    "packFailOffline": [(1280, 720, 100), (1600, 900, 125)],
    "packSettings": [(1280, 720, 100), (1600, 900, 125)],
    "exporting": [(1280, 720, 100), (1600, 900, 125)],
    # At 125 % the count-in button is hidden, so the window has the count-in row too.
    "metronomeWindow": [(1280, 720, 100), (1600, 900, 125)],
    "arpWindow": [(1280, 720, 100), (1920, 1080, 100)],
    "r13V2": [(1280, 720, 100), (1600, 900, 125)],
    "r13V2Window": [(1280, 720, 100), (1600, 900, 125)],
    "presets": [(1280, 720, 100)],
    "presetsMenu": [(1280, 720, 100), (1600, 900, 125)],
    "presetsSaving": [(1280, 720, 100)],
    "presetsNone": [(1280, 720, 100)],
    "r13P11": [(1280, 720, 100)],
    "paramsGate": [(1280, 720, 100)],
    "paramsDeEsser": [(1280, 720, 100)],
    "paramsSaturation": [(1280, 720, 100)],
    "paramsMultiband": [(1280, 720, 100)],
    "paramsDynamicEq": [(1280, 720, 100)],
    "r13P2": [(1280, 720, 100)],
    "r13P2Menu": [(1280, 720, 100)],
    "r13P1": [(1280, 720, 100)],
    "r13P1Mixer": [(1280, 720, 100)],
    "r14M1Mixer": [(1280, 720, 100), (1920, 1080, 100)],
    "r14M1OutMenu": [(1920, 1080, 100)],
    "paramsSoundKnobs": [(1280, 720, 100), (1600, 900, 125)],
    "paramsSoundDrums": [(1280, 720, 100)],
    "mixerMuteSets": [(1280, 720, 100), (1600, 900, 125), (1920, 1080, 100)],
    "mixerMuteSetsFull": [(1280, 720, 100)],
    "mixerMuteSetsMenu": [(1280, 720, 100), (1920, 1080, 100)],
    "mixerMuteSetsRename": [(1280, 720, 100)],
    "mixerMuteSetsSaving": [(1280, 720, 100)],
    "mixerMuteSetsOverwrite": [(1280, 720, 100)],
    "mixerMuteSetsTaken": [(1280, 720, 100)],
    "mixerMuteSetsFullMenu": [(1280, 720, 100)],
    "menuTrackMuteSets": [(1280, 720, 100), (1600, 900, 125)],
    "menuTrackMuteSetsSaving": [(1600, 900, 125)],
    "historyMuteSets": [(1280, 720, 100)],
    "r13V3": [(1280, 720, 100)],
    "r13V3Menu": [(1280, 720, 100)],
    "transportOverflowOpen": [(1280, 720, 100), (1600, 900, 125)],
    "meterOverflowOpen": [(1280, 720, 100), (1600, 900, 125)],
    "prToolOverflowOpen": [(1280, 720, 100), (1600, 900, 125)],
    "mixerHeadOverflowOpen": [(1280, 720, 100), (1600, 900, 125)],
    "pianoRollCcFold": [(1280, 720, 100), (1600, 900, 125)],
    "prCcOverflowOpen": [(1280, 720, 100), (1600, 900, 125)],
}
scenes = args[1:] or list(BOARDS)

# Drives headless Chrome over the DevTools protocol (Node's own WebSocket): open, click, shoot.
# Every Chrome here gets --password-store=basic: without it, Chrome waits 11 to 25 s for the desktop keyring
# (over D-Bus) before its first request.
CLICK_SHOT = r"""
const [port, url, selectors, out, w, h, profile, domOut] = process.argv.slice(1);
const { spawn } = await import("node:child_process");
const { writeFileSync } = await import("node:fs");
const chrome = spawn("google-chrome", ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1", "--password-store=basic",
  `--window-size=${w},${h}`, `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, url],
  { stdio: "ignore" });
const exited = new Promise((r) => { chrome.once("exit", r); chrome.once("error", r); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
try {
  let page;
  for (let i = 0; i < 100 && !page; i++) {
    await sleep(100);
    try { page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); } catch {}
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const waiting = new Map();
  ws.onmessage = (m) => { const d = JSON.parse(m.data); waiting.get(d.id)?.(d.result); };
  const call = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  await call("Emulation.setDeviceMetricsOverride", { width: Number(w), height: Number(h), deviceScaleFactor: 1, mobile: false });
  // The first tab can still be about:blank; load the scene in the tab we hold.
  await call("Page.enable");
  await call("Page.navigate", { url });
  const evaluate = async (expression) => (await call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }))?.result?.value;
  // Waits (in the page, up to 60 s) until `test` is true, then until the page stops changing: fonts loaded, no change
  // to the DOM for 300 ms (at most 5 s more: a playing scene never stops), and two frames for WebGL to paint.
  const settle = async (test) => {
    const ok = await evaluate(`(async () => {
      const end = Date.now() + 60000;
      while (!(${test}) && Date.now() < end) await new Promise((r) => setTimeout(r, 50));
      if (!(${test})) return false;
      await document.fonts.ready;
      await new Promise((done) => {
        let t = setTimeout(stop, 300);
        const cap = setTimeout(stop, 5000);
        const mo = new MutationObserver(() => { clearTimeout(t); t = setTimeout(stop, 300); });
        mo.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
        function stop() { mo.disconnect(); clearTimeout(t); clearTimeout(cap); done(); }
      });
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      return true;
    })()`);
    if (!ok) throw new Error(`the page did not get ready: ${test}`);
  };
  await settle(`location.href === ${JSON.stringify(url)} && document.readyState === "complete" && document.querySelector(".app .status") !== null`);
  for (const selector of JSON.parse(selectors)) {
    if (selector.startsWith("js:")) {
      await evaluate(`(async () => {${selector.slice(3)}})()`);
      await settle("true");
    } else if (selector.startsWith("mouse:")) {
      const [x, y] = await evaluate(`(() => { const r = (${selector.slice(6)}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      await call("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
      await settle("true");
    } else {
      await settle(`document.querySelector(${JSON.stringify(selector)}) !== null`);
      await evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
      await settle("true");
    }
  }
  const shot = await call("Page.captureScreenshot", { format: "png" });
  writeFileSync(out, Buffer.from(shot.data, "base64"));
  if (domOut) writeFileSync(domOut, await evaluate("document.documentElement.outerHTML"));
  ws.close();
} finally {
  chrome.kill();
  // The caller deletes the profile, so Chrome must be gone first.
  await exited;
}
"""


ports_given = set()
ports_lock = threading.Lock()


def free_port():
    # Two threads must never get the same port, even if the system hands it out twice.
    with ports_lock:
        while True:
            with socket.socket() as s:
                s.bind(("127.0.0.1", 0))
                port = s.getsockname()[1]
            if port not in ports_given:
                ports_given.add(port)
                return port


def run(cmd, **kw):
    subprocess.run(cmd, check=True, **kw)


# What `npm run build:scenes` reads: the screen's sources and config, the fake scenes, and what
# tools/licenses/inventory.mjs reads for dist-scenes/licenses/texts.json (the Rust and npm parts of the product page,
# licenses/). The stamp in ui/dist-scenes holds their hash.
BUILD_INPUTS = ["ui/src", "ui/scenes", "ui/public", "ui/index.html", "ui/scenes.html", "ui/package.json",
                "ui/package-lock.json", "ui/vite.config.ts", "ui/svelte.config.js", "ui/tsconfig.json", "tools/licenses",
                "licenses", "Cargo.toml", "Cargo.lock", "tools/sounds/build.py", "tools/sounds/sources.json"]
STAMP = os.path.join(ui, "dist-scenes", ".shoot-stamp")


def build_hash():
    files = []
    for rel in BUILD_INPUTS + [os.path.join("crates", c, "Cargo.toml") for c in sorted(os.listdir(os.path.join(root, "crates")))]:
        path = os.path.join(root, rel)
        if os.path.isdir(path):
            for d, dirs, names in os.walk(path):
                dirs.sort()
                files += [os.path.join(d, n) for n in sorted(names)]
        elif os.path.isfile(path):
            files.append(path)
    h = hashlib.sha256(f"MELOET_DEV_HOOKS={os.environ.get('MELOET_DEV_HOOKS', '')}\n".encode())
    for f in files:
        h.update(os.path.relpath(f, root).encode() + b"\0")
        with open(f, "rb") as fh:
            h.update(hashlib.sha256(fh.read()).digest())
    return h.hexdigest()


# Every child runs in its own process group, so a stop also ends the Chrome that a node script started.
running = set()
running_lock = threading.Lock()
stopping = threading.Event()


class Stopped(Exception):
    pass


def kill_group(p):
    if p.returncode is None:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def call(cmd, timeout, out=False, **kw):
    with running_lock:
        if stopping.is_set():
            raise Stopped()
        p = subprocess.Popen(cmd, start_new_session=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, **kw)
        running.add(p)
    try:
        text, err = p.communicate(timeout=timeout)
    except BaseException:
        kill_group(p)
        p.communicate()
        raise
    finally:
        with running_lock:
            running.discard(p)
    if stopping.is_set():
        raise Stopped()
    return (p.returncode, err, text) if out else (p.returncode, err)


def shoot(port, theme, scene, w, h, scale):
    """Shoots one scene into shots/ and puts it next to its mock board. Returns the path of the sheet."""
    try:
        return shoot_one(port, theme, scene, w, h, scale)
    except (Stopped, RuntimeError):
        raise
    except Exception as e:
        raise RuntimeError(f"{scene}-{w}x{h}-{scale}{f'-{theme}' if theme else ''}: {e!r}") from e


# The words of the screen the clicks look for, as ui/src/text/en.ts writes them (the names in the fake songs stay).
EN_WORDS = {
    "横に拡大": "Zoom in",
    "いいとこ取り": "Comping",
    "くり返す": "Repeat",
    "フェードアウト": "Fade out",
    'includes("色")': 'includes("Color")',
    "消して詰める": "close the gap",
    "複製": "Duplicate",
    "空きを入れる": "Insert space",
    'includes("設定ごと")': 'includes("with its settings")',
    'input.value = "ループ"': 'input.value = "Loop"',
}


def in_lang(selector):
    if lang == "ja":
        return selector
    for ja, en in EN_WORDS.items():
        selector = selector.replace(ja, en)
    return selector


# What changes between two runs of the same build, or between builds, without a change to the page:
# Svelte's class names (a hash of the component's file), its comment anchors (<!---->, <!--[-->, <!--]-->),
# the port of vite preview in the page's links, the hashes vite puts in the names of the files it writes,
# and what moves with time in a playing scene: the play position and time as text, the WebGL canvases'
# place and size (gl/engine.ts fits each to the slots drawn now), `transform: translate…()` (play lines,
# scroll thumbs) and the class `lit` inside LIT_WITH_TIME (what sounds now). The shots' pixels still show those.
DOM_NOISE = [
    (re.compile(r"<!--.*?-->", re.S), ""),
    (re.compile(r"\bsvelte-[a-z0-9]+\b"), "svelte-_"),
    (re.compile(r"http://127\.0\.0\.1:[0-9]+/"), "/"),
    (re.compile(r"(/assets/[^\"'\s()]+)-[A-Za-z0-9_-]{8}\.([a-z0-9]+)\b"), r"\1-_.\2"),
    # The built files the head names (the entry, the chunks and their CSS) say how the build split the code, not
    # what the page is: the scenes page and the product page are built apart.
    (re.compile(r'\s*<script type="module" crossorigin="" src="/assets/[^"]*">\s*</script>'), ""),
    (re.compile(r'\s*<link rel="(?:modulepreload|stylesheet)"[^>]*href="/assets/[^"]*">'), ""),
    (re.compile(r">-?[0-9]+\. [0-9]+\. [0-9]{4}<"), ">_<"),
    (re.compile(r">-?[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3}<"), ">_<"),
    (re.compile(r'<canvas aria-hidden="true"[^>]*>'), '<canvas aria-hidden="true">'),
    (re.compile(r"transform: translate([XY]?)\([^)]*\)"), r"transform: translate\1(_)"),
]
# The elements whose insides light up with time: the characters of the lyrics line being sung, the drum names sounding.
LIT_WITH_TIME = ['data-test="lyrics-line"', 'data-test="pr-drum-names"']
CLASS_ATTR = re.compile(r'class="([^"]*)"')


def element_end(html, start, tag):
    """Where the element whose start tag begins at `start` ends (after its end tag), counting nested `tag`s."""
    depth = 0
    for m in re.compile(rf"<(/?){tag}[\s>]").finditer(html, start):
        depth += -1 if m.group(1) else 1
        if depth == 0:
            close = html.find(">", m.start())
            return close + 1 if close >= 0 else len(html)
    return len(html)


def without_lit(m):
    return 'class="' + " ".join(c for c in m.group(1).split() if c != "lit") + '"'


def drop_lit_with_time(html):
    for mark in LIT_WITH_TIME:
        at = html.find(mark)
        while at >= 0:
            start = html.rfind("<", 0, at)
            tag = re.match(r"<([A-Za-z0-9-]+)", html[start:]).group(1)
            end = element_end(html, start, tag)
            inside = CLASS_ATTR.sub(without_lit, html[start:end])
            html = html[:start] + inside + html[end:]
            at = html.find(mark, start + len(inside))
    return html


def normalize_dom(html):
    """The DOM as text that two runs of the same page write the same: one tag per line."""
    for pattern, to in DOM_NOISE:
        html = pattern.sub(to, html)
    html = drop_lit_with_time(html)
    return html.replace("><", ">\n<").strip() + "\n"


def write_dom(path, html):
    with open(path, "w", encoding="utf-8") as f:
        f.write(normalize_dom(html))


def board_of(scene, w, h, scale):
    board = BOARDS.get(scene) if lang == "ja" else None
    if isinstance(board, dict):
        board = board.get((round(w * 100 / scale), round(h * 100 / scale)))
    return board


def shoot_one(port, theme, scene, w, h, scale):
    theme_query = (f"&theme={theme}" if theme else "") + (f"&lang={lang}" if lang != "ja" else "")
    stem = f"{scene}-{w}x{h}-{scale}{f'-{theme}' if theme else ''}{f'-{lang}' if lang != 'ja' else ''}"
    shot = os.path.join(shots, stem + ".png")
    dom_path = os.path.join(shots, stem + ".html") if dom else ""
    profile = tempfile.mkdtemp(prefix="shoot-")
    try:
        if scene in CLICKS:
            base, selector = CLICKS[scene]
            selectors = json.dumps([in_lang(s) for s in ([selector] if isinstance(selector, str) else list(selector))])
            code, err = call(["node", "--input-type=module", "-e", CLICK_SHOT, str(free_port()),
                              f"http://127.0.0.1:{port}/scenes.html?scene={base}&scale={scale}{theme_query}", selectors, shot, str(w), str(h), profile,
                              dom_path], timeout=180, env=env)
            if code != 0:
                raise RuntimeError(f"{stem}: {err.strip() or code}")
            if dom:
                with open(dom_path, encoding="utf-8") as f:
                    write_dom(dom_path, f.read())
        else:
            code, err = call(["google-chrome", "--headless=new", "--disable-gpu", "--hide-scrollbars",
                              "--force-device-scale-factor=1", "--virtual-time-budget=3000", "--password-store=basic",
                              f"--window-size={w},{h}", f"--screenshot={shot}", f"--user-data-dir={profile}",
                              f"http://127.0.0.1:{port}/scenes.html?scene={scene}&scale={scale}{theme_query}"],
                             timeout=60)
            if code != 0:
                raise RuntimeError(f"{stem}: google-chrome exited with {code}: {err.strip()[-2000:]}")
            if dom:
                # A second Chrome with the same flags and virtual time writes the DOM (--dump-dom takes no screenshot).
                shutil.rmtree(profile, ignore_errors=True)
                code, err, html = call(["google-chrome", "--headless=new", "--disable-gpu", "--hide-scrollbars",
                                        "--force-device-scale-factor=1", "--virtual-time-budget=3000", "--password-store=basic",
                                        f"--window-size={w},{h}", "--dump-dom", f"--user-data-dir={profile}",
                                        f"http://127.0.0.1:{port}/scenes.html?scene={scene}&scale={scale}{theme_query}"],
                                       timeout=60, out=True)
                if code != 0:
                    raise RuntimeError(f"{stem}: google-chrome --dump-dom exited with {code}: {err.strip()[-2000:]}")
                write_dom(dom_path, html)
    finally:
        shutil.rmtree(profile, ignore_errors=True)
    left = Image.open(shot).convert("RGB")
    board = board_of(scene, w, h, scale)
    right = Image.new("RGB", (w, h), (40, 0, 40))
    if board and os.path.exists(os.path.join(mocks, board + ".png")):
        m = Image.open(os.path.join(mocks, board + ".png")).convert("RGB")
        right.paste(m.crop((0, 0, min(w, m.width), min(h, m.height))), (0, 0))
    sheet = Image.new("RGB", (w * 2 + 8, h + 24), (255, 0, 255))
    sheet.paste(left, (0, 24))
    sheet.paste(right, (w + 8, 24))
    d = ImageDraw.Draw(sheet)
    d.text((4, 6), f"screen  {stem}", fill=(0, 0, 0))
    d.text((w + 12, 6), f"mock  {board or '-'} (100 %)", fill=(0, 0, 0))
    sheet.save(os.path.join(out, stem + ".png"))
    return os.path.join(out, stem + ".png")


started = time.time()
os.makedirs(shots, exist_ok=True)
env = dict(os.environ)
env["PATH"] = os.path.expanduser("~/.local/node/bin") + os.pathsep + env.get("PATH", "")
want = build_hash()
have = None
if os.path.isfile(STAMP):
    with open(STAMP, encoding="utf-8") as f:
        have = f.read().strip()
if have == want and not force_build:
    print("ui/dist-scenes is up to date: build skipped (--build to build anyway)")
else:
    if os.path.exists(STAMP):
        os.remove(STAMP)
    run(["npm", "run", "build:scenes"], cwd=ui, env=env, stdout=subprocess.DEVNULL)
    with open(STAMP, "w", encoding="utf-8") as f:
        f.write(want + "\n")

boards = sorted({b for s in scenes for b in (BOARDS.get(s).values() if isinstance(BOARDS.get(s), dict) else [BOARDS.get(s)]) if b}) if lang == "ja" else []
with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, jobs)) as mock_pool:
    list(mock_pool.map(lambda b: run([sys.executable, "-I", os.path.join(root, "tools", "design", "render_mocks.py"), mocks, b],
                                     stdout=subprocess.DEVNULL), boards))

tasks = [(theme, scene, w, h, scale) for theme in themes for scene in scenes
         for w, h, scale in ONLY.get(scene) or [(w, h, s) for s, sizes in SIZES.items() for w, h in sizes]]
port = free_port()
preview = subprocess.Popen(
    [os.path.join(ui, "node_modules", ".bin", "vite"), "preview", "--mode", "scenes", "--port", str(port), "--strictPort",
     "--host", "127.0.0.1"],
    cwd=ui, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
pool = concurrent.futures.ThreadPoolExecutor(max_workers=max(1, jobs))
try:
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{port}/scenes.html", timeout=1)
            break
        except OSError:
            time.sleep(0.1)
    else:
        sys.exit("vite preview did not start")

    futures = [pool.submit(shoot, port, *t) for t in tasks]
    index = {f: i for i, f in enumerate(futures)}
    sheets = [None] * len(tasks)
    failures = []
    printed = 0
    for f in concurrent.futures.as_completed(futures):
        try:
            sheets[index[f]] = f.result()
        except RuntimeError as e:
            if not keep_going:
                raise
            failures.append(str(e))
            sheets[index[f]] = ""
        # The paths come out in the order of a serial run.
        while printed < len(sheets) and sheets[printed] is not None:
            if sheets[printed]:
                print(sheets[printed], flush=True)
            printed += 1
    print(f"{len(tasks)} shots in {time.time() - started:.0f} s (jobs={jobs})")
    if failures:
        sys.exit(f"{len(failures)} of {len(tasks)} shots failed:\n" + "\n".join(sorted(failures)))
except RuntimeError as e:
    sys.exit(str(e))
finally:
    stopping.set()
    pool.shutdown(wait=False, cancel_futures=True)
    with running_lock:
        for p in running:
            kill_group(p)
    pool.shutdown(wait=True)
    preview.terminate()
    preview.wait()
