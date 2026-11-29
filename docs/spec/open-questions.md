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
