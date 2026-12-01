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
- The made-up texts: not answered yet.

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
