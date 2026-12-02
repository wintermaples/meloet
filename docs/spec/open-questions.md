# Open questions

This is the list of things for the owner to decide. Each item says what is asked, what the screen does now (the developers' provisional form), and where it comes from. When an item is decided, put the answer into the body of the spec (chapters 1–7) and remove the item from here.

The numbers are the B numbers of [`docs/history/design-notes.ja.md`](../history/design-notes.ja.md) (B-95 = round 8, B-94 = round 7). Code comments point to them, so keep them. Questions that already have an answer are not listed; their record is in that file (part C).

## B-98: round 12 (the owner's request of 2026-11-23)

The readings behind these are in [chapter 7](7-readings.md), A-29; how each is built is architecture chapter 25. The owner answered every item on 2026-11-24 (the listening questions after hearing the files); what was decided is in the spec body. Below are only the parts not decided yet or not yet built.

## B-99: round 14, wave 1 (2026-11-29)

The readings are in [chapter 7](7-readings.md), A-33; how each is built is architecture 27. Every text below is `builder:2026-11-29` "(to ask)" unless said.

- **F1 the command palette**: the texts of the A-33 F1 table. Asked: a row for it in 「ヘルプ」 or 「表示」 (now only in the key list)? Hiragana finding kanji names (「とりけす」 → 「取り消す」) needs a reading table; not built. Rows that need a clicked place (「ここで切る」) are left out. 「フォルダにまとめる」 from the palette groups only the one selected track.
- **X1 MIDI files**: the texts of the A-33 X1 table (step, the 「テンポと拍子」 dialog, the drop box, the status lines). Asked: several MIDI files dropped → only the first is read; MIDI and audio dropped together → the box and line speak only of the audio.
- **E2 automation curves**: the texts of the A-33 E2 table. Asked: 「のび縮み」 scales values only (no stretching in time) — is time wanted too? The card's 「形 ▾」 and 「速さ」 are in the right-click list, not the lane head (the head's two rows are full). The bend handle is a square (the card shows a white circle). The shape's depth and direction come from the corners of the box drawn.
- **E7 the chord lane**: the texts of the A-33 E7 table. Asked: the lane is under the lyrics lane (spec 3 keeps lyrics just under the ruler; scores put chords above lyrics). A newly written chord does not move the following tracks' notes; changing, moving and deleting do. The chord-tone rows are always lit (`gray.4`) when the lane has chords, with no switch. 「並べる」 of 「進行から並べる ▾」 is now the step 「進行を並べる」.
- **Tracks**: 「トラックは 1024 本までなので、これ以上足せません。」. Meloet 0.x before round 14 calls a song of 65 tracks or more broken; the song file stays version 7.

Answers (user:2026-11-29):
- F1: a menu row for the palette — yes (put in 「表示」). Hiragana finding kanji names — not built.
- X1: several MIDI files dropped — nothing is imported (the owner: a warning or nothing, whichever is simpler).
- E2: stretching points in time — not now (may come later; not ruled out). The right-click list for 「形」 and 「速さ」, and the square handle — OK.
- E7: the chord lane goes above the lyrics lane. A newly written chord does not move notes — OK. The lit chord-tone rows need no switch.
- Tracks: song file stays version 7 — OK.
- The made-up texts: kept as they are (user:2026-12-02), and so are those of B-100 and B-101.

## B-100: round 14, wave 2 (2026-11-29)

Readings in [chapter 7](7-readings.md), A-33; how each is built is architecture 27-6 to 27-10. Every made-up text there is `builder:2026-11-29` "(to ask)".

- **E3 warp**: no lane of its own — a 「ワープ」 group in the clip panel and markers on the clip. The 「ワープ」 switch is a view switch, off at start; onsets are searched only while it is on. An imported file's tempo is not put in by itself: it shows as 「テンポの見立て」 and 「さがす」 uses it. Stretch at most 2× or half between markers. Warp does not turn on 「曲のテンポについていく」.
- **M1 sends and buses**: a thin 「＋」 column between return B and the master on every song (not in mock F4-Mixer); it could be right-click only. Spec 3 Y9's last two sentences were rewritten (A and B stay; C to H can be added and deleted).
- **R1 several tracks at once**: a second ● by Shift + ● or the right-click row 「ほかのトラックといっしょに録る」 (not in the key list or a tip). While hand-set ● exist, the selected track records only when armed. At most 8 armed keys tracks. Unplugging a keyboard lets go of every sounding key (also ones held on another keyboard); the recording stays right.
- **M11 level-matched A/B**: the louder side is lowered, never raised, at most 24 dB; level matching is on from the start; the slot shows the state text in place of its name while it is compared.
- **F2 keys the person sets**: a key another action uses is refused (not moved). The key list rows 「次 / 前のテイク」 and 「横に拡大 / 縮小」 are split in two rows each.

Answer (user:2026-11-29): every B-100 item stays as it is.

## B-101: round 14, wave 3 first half and M7 (2026-11-29)

Readings in [chapter 7](7-readings.md), A-33; how each is built is architecture 27-11 to 27-16. Every made-up text there is `builder:2026-11-29` "(to ask)".

- **M7 freeze**: edits that change a frozen track's sound are refused with a message (not unfrozen by themselves). ❄ with a plugin window open and its state not yet in the song makes two steps. The stand-in: 3 xruns in 10 s switch to baked sound; tracks untouched for 20 s while stopped are baked in the background. Only keys tracks have ❄. Plugins missing on this PC get no stand-in unless frozen.
- **M3 multiband / dynamic EQ**: the dynamic EQ only cuts (the card) — is boosting wanted? Multiband starts at −18 dB, 2 : 1; attack and release are shared by its bands; the dynamic EQ has 3 bells with fixed 3 / 80 ms. The shelf counts 11 effects (mock 9).
- **R4 vocal timing**: the frame of the place before a drag is `accent.ink` (as the V5 pitch drag); the gray.7 frame always shows the sung place. CLAUDE.md says the original place is gray.7 — change? PSOLA-made takes are now made with PSOLA first and then warped (E3 had "a warped take is made by Stretch"). The step 「頭を拍に寄せる」 has the same text as E3's.
- **X3 material shelf**: the folders and stars are in the settings file (like plugin places). Placing a material is the step 「音のファイルを入れる」. The row says 「2 小節 ・ 120 → 96」 (the card's 「に合わせる」 left out for width).
- **R5 vocal level**: words are cut by the pauses in the sound, not by lyrics or blobs. Target (middle or a typed value) and the most change are not on the card. Alt + click adds a point; a double click deletes it.
- **E4 sampler**: 「この曲の音色」 lists only sounds some track plays (it goes when no track uses it) — keep unused ones? Slicing does not also make a notes clip that plays the slices in the original rhythm (it would sound twice with the audio) — wanted? No waveform editor for start, end, loop and slices yet (number rows only).

Answers (user:2026-11-29):
- M7: refusing edits on a frozen track — OK.
- M3: the dynamic EQ also boosts, up to +6 dB.
- R4: the frame of the place before a drag is gray.7.
- R4 PSOLA then warp, X3 folders and stars in the settings file, R5 words by pauses — OK.
- E4: 「この曲の音色」 as it is; no notes clip on slicing.

## B-102: round 14, wave 3 second half (2026-12-01)

Readings in [chapter 7](7-readings.md), A-33; how each is built is architecture 27-17 to 27-20. Every made-up text there is `builder:2026-12-01` "(to ask)".

- **M5 drawn EQ**: the built-in EQ grows to 8 bands but keeps the spec name 「EQ 4 バンド」 — rename (e.g. 「EQ」)? The wheel widens upward. 「スペクトル」 on or off is a PC setting. Dragging a node does not pause or write automation lanes of that band.
- **M10 mix snapshots**: a mix holds faders, pans, sends (and before/after), bypass and built-in effect values; not mutes, outputs, plugin state or automation — mutes stay with mute sets? Automated knobs sound as now while hearing an old mix. Touching the mixer while hearing ends it at release. At most 32 snapshots. The whole-mix loudness match is not built: two mixes cannot be measured at the same place at once — how should it measure (one after the other over a chosen stretch)?
- **K1 section lane**: sections are the spans between markers (no new data; a marker gets a color). The lane is above the chord lane (the owner put chords directly under the ruler) — OK? 「セクション」 (K1) and 「区間」 (A2 whole-section rows) name the same thing — one word? A click on a box while stopped moves there. Sections left out of the order are removed by 「この順にする」. No 「表示」 switch for the lane.
- **R2 harmony**: octave above and below both offered (the card says "octave"). The harmony lands on the key exactly (not copying the lead's offset). With no chord and no key it uses the piano roll's scale. The chord of a blob is the one sounding longest under it (E7's follow rule looks 1/32 after the head). The new track is plain (no effects or voice sound copied from the lead). Comp clips and single selected blobs are not supported.

Answers (user:2026-12-01, "all as recommended"):
- M5: the name stays 「EQ 4 バンド」 (spec wording); wheel, the 「スペクトル」 PC setting and nodes not touching lanes — as built.
- M10: mutes stay with mute sets; automated knobs, ending at release, 32 snapshots — as built. The whole-mix level match is built by measuring each mix in turn over a chosen stretch.
- K1: the lane above the chord lane; 「セクション」 and 「区間」 both stay (spec wording is not changed); left-out sections removed; no 「表示」 switch — as built.
- R2: octave above and below; a plain new track; the rest — as built.

## B-103: round 14, wave 4 and removing added sounds (2026-12-02)

Readings in [chapter 7](7-readings.md), A-33; how each is built is architecture 27-21 to 27-35 and 27-26. Every made-up text there is `builder:2026-12-01` "(to ask)". The default answer in each line is what was built.

- **O2 — patents**: the card asks to have two Yamaha patents (US 12437737 B2, US 12249305 B2) looked at by a professional before building. Built as the card says; the look has not been done. Needed before a release.
- **N2**: the look is the reverse of the card's sample (notes that go are faded, notes that come get a white frame — R8's piece); follow the card instead? At 1280 width 「さっきのを残す」 hides behind 「重ねる」+「弾き直し」. The numbers (phrase gap a half note, window a 32nd, hands 12 semitones apart, a wrong note within 2 semitones) need real playing.
- **X4**: muted tracks give silent files in the hand-off (as per-track export) — leave them out, or play them? Every export now keeps 256 MB free (a PC with 200 MB free refuses even a 5 MB export) — a smaller margin for exports?
- **R9**: thresholds 35 cents, late 60 ms, clipped 0.999 three samples running; 「自動」 guide (pick a melody track by itself) needed? The list opens after every vocal recording. A row press plays, the button records.
- **N1**: playback starts one bar before the line's bar (slow songs wait long) — shorter, e.g. 2 beats? Opened only from the clip's right-click (no button in the comp band).
- **E11**: the habit is read per place in the bar first (the card says "within the beat"; its own 2-and-4 example is a bar period); median, not mean; the chart only while 「クセを残す」 is on.
- **E1**: with a groove the grid row stays usable; 「もとの位置へ戻す」 brings back positions only, not velocities; the built-in grooves' numbers are not checked by ear.
- **F5**: steps that change nothing are skipped, a step that makes the next one's target failing stops the whole macro; the same name is refused (no overwrite); mute and bypass replay as toggles.
- **F3**: an effect chain goes into free slots (it does not replace); a track template is added only from the menu; a song template keeps markers.
- **R8**: the take row (24 px) under the chord row of the piano roll when a clip has 2+ takes; picking a note only in the current take and 「こちらをもらう」 removes it.
- **M12**: the card's spectra of several tracks over each other in the mixer is not built — build it? EQ cut −4 dB, duck −6 dB.
- **X2**: 「早めに出す」 is per track (the card says the output's latency — per port?); recording the outside sound is two steps.
- **X6**: 「SFZ を足す…」 next to the SFZ heading, and the SF2 window also takes .sfz; kit detection rule; limits 2048 MB in memory, 4 GB copied.
- **O2**: 「にごり n」 after the sustain in the CC tab row; not in menus or the palette.
- **E12**: the toggle between 「三連符」 and the scale lock; the range is the loop range (30 s at most); speeds 100–50 %; focus 300 Hz / 200 Hz–3 kHz.
- **Removing added sounds**: a single plugin cannot be hidden from the shelf (only its whole place) — wanted? 「外す」 is right-click only; names shown as file names (「Upright.sfz を外す」).

Answers (user:2026-12-02, through the answer form): every point as built. O2 patents: the owner had a professional look at them (US 12437737 B2 = JP 特許第7327497号, US 12249305 B2 = JP 特許第7103106号, numbers from Google Patents, not checked in J-PlatPat): no problem, it may be released as it is (「専門家の判断で問題なしとのことなので、そのままリリースしてよい」).

## B-104: round 14, X7 and wave 5 (2026-12-02)

Readings in [chapter 7](7-readings.md), A-33; architecture 27-36 to 27-40. Made-up texts are `builder:2026-12-02` "(to ask)". The default answer is what was built.

- **X7 pack**: a folder, not one file. SF2 and SFZ files that this PC lacks are added to the library by themselves when a pack opens — or ask first? ❄ on a packed track plays the packed sound and stops the plugin without asking it. Returns, the master and vocal tracks get no insurance.
- **AI3 proposals**: when the song changes, waiting proposals are kept with a "stale" mark and come back with undo (or drop them at once?). Taking parts closes all proposals. 「えらんだ {count} つ」 (the card's words) reads 「10 つ」 at ten and more — use 「個」? No per-part description from the AI (counts instead) — add an argument for the AI to describe parts? Not heard while comparing: new tracks, instrument swaps, effects not in the song, mutes, outputs — new tracks are the most wanted next.
- **N7 AI help record**: a fourth mark 「自分が作って AI が直した」 besides the card's three. A single value belongs to whoever set it last (AI then person = both). Notes the AI copies count as the AI's. The disclosure is a text file beside the export, not audio tags. The box is in the File menu after 「箱に詰める…」.
- **AI4 point for the AI**: a snapshot of the selection (not live), only the latest one; no mark on screen of what is shown.
- **AI1 tools**: 44 tools (144 in all). Not made: warp, vocal timing (R4), clip level (R5), choosing the reference file.

Answers (user:2026-12-02, through the answer form): every point as built.

## B-105: rendering tracks on several CPU cores (2026-12-02)

Plan: `target/r14-shared/multicore-plan.md` (to be built after the round 14 fixes). The lead's recommendation is in brackets.

1. On by default ("auto": only when the tracks' work is over 25 % of a block; back to one thread under 15 % for 1 s)? [yes]
2. At most "physical cores − 2" threads, up to 8 (6 on this PC)? [yes]
3. A settings-file value (auto / off / number) from the start; also a setting on screen? [file only for now]
4. Laptops: anything more for battery (e.g. off on battery)? [no, the threshold is enough]
5. No new screen display; the engine load stays as now? [yes]
6. Splitting stretches per track changes the sound once, very slightly (automation step edges; event times do not move). OK? [yes]
7. Goal: dense 128 tracks under 25 %, about 500 playable. Dense 1024 at 256 frames cannot be reached with cores alone on this PC. OK? [yes]
8. Export on several cores too (same sound, faster)? [later]
9. About 20 MB more memory: OK? [yes]
10. When rtkit refuses a worker: only log and use fewer, or tell the person? [log only]

Answers (user:2026-12-02): export on several cores too (asked as "9", read as question 8, export); all others as recommended (1 yes, 2 yes, 3 file only, 4 no, 5 yes, 6 yes, 7 yes, 9 yes, 10 log only).

## B-106: meloet's own title bar (2026-12-02)

Found by measuring (`docs/measurements/2026-12-03-multicore.md` section 4): when the window loses or gets focus, GTK3 redraws its title bar's icons through glycin, which forks the whole meloet process; with about 1 GB of sounds loaded the sound stops for about 20 ms (5 to 7 xruns). Ways: (1) keep sample memory out of the fork (`MADV_DONTFORK`; about 5 ms left), (2) draw the title bar ourselves so GTK has no icons to redraw, (3) both, (4) not now.

1. Which way? [1]
2. If 2: the window buttons and the song name in the menu bar's row (one row less), or a thin row of their own above the menu bar? [in the menu bar's row]

Answers (user:2026-12-02): 1: way 2, "it looks better" (2のほうが見た目がかっこいいから2で); 2: in the menu bar's row (as recommended). Colours and sizes from the menu bar's own tokens.

Asked after the title bar was built (2026-12-02):
3. The title in the bar: "song name — meloet" with ● before it while there are unsaved changes, song name without the mark, or "meloet" only? [with ●]
4. The screen shown when the engine cannot be reached has no window buttons: add the same row there? [yes]
5. Measure R1's record timing only with the owner's screen locked (on this PC an unlocked screen makes it fail now and then by about 1.4 ms)? [yes]
6. The `meloet-midi` input thread is not real-time and stamps the time it reads an event, so its late wake-ups go into a key's place: look into it and fix? [yes]

Answers (user:2026-12-02): 3 with ●; 4 yes; 5 no (do not lock; R1 may fail now and then on this PC, write it down); 6 yes, look into it and fix.
7. Fix the key time with the ALSA sequencer's own real-time stamps (a queue on the input port; fall back to the read time when no queue can be had)? Queue tick: the default 1000 Hz or 6250 Hz? [yes, 1000 Hz]

Answer (user:2026-12-02): 7 as recommended (sequencer stamps, 1000 Hz).
