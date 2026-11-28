# Drum patterns for the piano roll's 「パターン ▾」 (2026-11-28)

Research by meloet-research (sonnet), read 2026-11-28. **No primary source (A) was found**: method books show their grooves as images or paid PDFs. The texts below come from B sources (Wikipedia with citations, Native Instruments' blog, MusicRadar, Soundbrenner, Modern Drummer previews) and C sources (blogs, the researcher's own reading). Where a source only describes a groove in words, the steps are the researcher's reading (C).

The 12 patterns meloet already had (`tools/patterns/drums.json`) were checked against the same sources: no change needed.

## How the steps are written

- Pieces (meloet's 12 only): K kick 36, SS side stick 37, SN snare 38, CL clap 39, HH closed hi-hat 42, PH pedal hi-hat 44, LT low tom 45, OH open hi-hat 46, MT mid tom 47, CR crash 49, HT high tom 50, RD ride 51.
- Replaced: cowbell → SS or HH (or RD); tambourine → HH; ride bell → RD (accented); floor tom → LT; cabasa → HH; clave, wood block → SS; surdo → K.
- Grids: S8 = 8 steps a bar (960 ticks), S16 = 16 steps (480), T12 = eighth triplets, 12 steps (640). `|` is a beat line.
- Marks: `X` accent 110–120, `x` normal 85–100, `o` softer 65–75, `g` ghost 30–45, `-` rest.
- All 4/4, one bar unless said.

## Grooves

| id | Name | Grid, tempo | Steps | Basis |
|---|---|---|---|---|
| slowRock | ゆったりロック | S16, 70–95 | HH `x-o-\|x-o-\|x-o-\|x-o-`; K `X---\|----\|Xo--\|----` (step 10 vel 76); SN `----\|X---\|----\|X---` | B (NI) |
| punk | パンク | S8, 160–200 | HH `xxxxxxxx`; K `X---X--x`; SN `--X---X-` | C |
| polka | 裏打ちスネア | S8, 170–210 | K `X-x-X-x-`; SN `-x-x-x-x`; HH `oooooooo` (soft) | B (Wikipedia, skank beat) words; C steps |
| motown | スネアを 4 つ | S16, 100–150 | SN `x---\|X---\|x---\|X---`; K `X---\|----\|x---\|--x-`; HH `x-o-\|x-o-\|x-o-\|x-o-` | B (Soundbrenner) words; C steps |
| cityPop | シティポップ | S16, 95–120 | HH `xoxo\|xoxo\|xoxo\|xoxo`; K `X--x\|----\|--x-\|--x-`; SN `----\|X--g\|----\|X---` | C |
| dBeat | D ビート | S8, 170–220 | K `xx-xxx-x`; SN `--X---X-`; HH `xxxxxxxx` | B (Wikipedia, with an original-research note) words; C steps |
| doubleBass | ツーバス | S16, 110–180 | K all 16 steps (vel 100 and 92 in turn); SN `----\|X---\|----\|X---`; RD `X-x-\|x-x-\|x-x-\|x-x-` | C |
| gallop | ギャロップ | S16, 110–180 | K `x-xx\|x-xx\|x-xx\|x-xx`; SN, RD as doubleBass | B (Wikipedia, Drum beat) |
| disco | ディスコ | S16, 110–130 | K `X---\|X---\|X---\|X---`; SN `----\|X---\|----\|X---`; HH `x---\|x---\|x---\|x---`; OH `--x-\|--x-\|--x-\|--x-` | B (Wikipedia, Disco) |
| house | ハウス | S16, 120–128 | K four on the floor; CL `----\|X---\|----\|X---`; HH `x---\|x---\|x---\|x---`; OH `--x-\|--x-\|--x-\|--x-` | B (NI) |
| techno | テクノ | S16, 125–140 | K four on the floor; CL on 2 and 4; HH every step `o` (vel 50–65); OH `--x-\|--x-\|--x-\|--x-` | C |
| drumAndBass | ドラムンベース | S16, 170–175 | HH `x-x-\|x-x-\|x-x-\|x-x-`; soft HH steps 8, 10 (vel 76); K `X---\|----\|--x-\|----`; SN `----\|X---\|----\|X---` | B (NI) |
| breakbeat | ブレイクビーツ (2 bars) | S16, 130–175 | bar 1: HH 8ths; K `X-x-\|----\|--x-\|----`; SN `----\|X--g\|----\|X---`. bar 2: HH 8ths with OH on the last 16th; K `X-x-\|----\|-x--\|--x-`; SN `----\|X--g\|-g--\|X--g` | C (generic, not the Amen break) |
| funk | ファンク | S16, 95–110 | HH `x-x-\|x-x-\|x-x-\|x-x-` with OH at step 15 instead of HH; K `X-x-\|----\|--x-\|----`; SN `----\|X---\|----\|X---`; ghosts `----\|---g\|-g--\|---g` | B (NI); ghosts C |
| funkSixteen | ファンク 16 ビート | S16, 90–110 | HH `xoxo\|xoxo\|xoxo\|xoxo`; K `X-x-\|----\|--x-\|----`; SN `----\|X---\|----\|X---`; ghosts `---g\|---g\|-g--\|---g` | C |
| halfTimeShuffle | ハーフタイム ・ シャッフル | T12, 70–100 | HH `x-x\|x-x\|x-x\|x-x`; SN `---\|---\|X--\|---`; ghosts `-g-\|-g-\|-g-\|-g-`; K `X--\|---\|--x\|---` | C (generic, not the Purdie shuffle) |
| boomBap | ブーンバップ | S16, 85–95 | HH `x-o-\|x-o-\|x-o-\|x-o-`; K `X--o\|----\|--x-\|----` (step 4 vel 71); SN `----\|X---\|----\|X---` | B (NI) |
| neoSoul | ネオソウル | S16, 65–95 | HH `xoxo\|xoxo\|xoxo\|xoxo`; K `X--x\|----\|--x-\|----`; SN `----\|X--g\|----\|X--g`; every second 16th (e, a) late by about 120 ticks (a full triplet swing would be 160) | B (MusicRadar) words; C steps and amount |
| trap | トラップ (2 bars) | S16, 130–160 | HH 8ths both bars, the 4th HH of each bar (steps 7, 23) a roll of three 32nds (240 ticks); CL step 9 and 25 (beat 3); K steps 1, 13, 21; SN steps 29, 31 | B (NI) |
| oneDrop | ワンドロップ | S16, 65–90 | HH `--x-\|x-x-\|x-x-\|x---`; OH `----\|----\|----\|--x-`; K and SS on beat 3 only (`----\|----\|X---\|----`) | B (Wikipedia, One drop rhythm; MusicRadar) |
| steppers | ステッパーズ | S16, 70–95 | K four on the floor; SS beat 3; HH `x-x-\|x-x-\|x-x-\|x-x-` | B, sources disagree (8ths or quarters for K; quarters taken) |
| ska | スカ | S16, 140–170 | K four on the floor; SS `----\|X---\|----\|X---`; HH `x-X-\|x-X-\|x-X-\|x-X-` | B words; C steps |
| bossaNova | ボサノバ (2 bars) | S8, 110–150 | each bar: HH `xxxxxxxx`, PH `--x---x-`, K `X--xX--x`; SS over 2 bars `x--x--x-\|--x--x--` (16 eighths: 1, 4, 7, 11, 14) | B (Wikipedia, Bossa nova; Clave) |
| samba | サンバ | S16, 90–110 | K `o---\|X---\|o---\|X---`; HH `xoxo\|xoxo\|xoxo\|xoxo`; SS `x--x\|--x-\|x--x\|--x-` (two bars of 2/4 written as one 4/4 bar) | B (2/4); C steps |
| mambo | マンボ (2 bars) | S8, 80–130 | RD (cascara) `X--X--X-\|-XX-X--X`; SS (son clave 3-2) `x--x--x-\|--x-x---`; PH `--x---x-` each bar; K `---x--x-` each bar | B (Soundbrenner, Wikipedia Clave); K C |
| swing | ジャズのスウィング | T12, 120–220 | RD `x--\|x-x\|x--\|x-x` (beats vel 85, skip notes 70); PH `---\|x--\|---\|x--` (vel 80); K `g--\|g--\|g--\|g--` (very soft) | B (NI, Wikipedia Swing) |
| slowTwelveEight | 12/8 のスロー | T12, 50–75 | HH `xoo\|xoo\|xoo\|xoo`; K `X--\|---\|X--\|---`; SN `---\|X--\|---\|X--` | B words; C steps |
| march | マーチ | S16, 100–120 | SN `x-x-\|X-x-\|x-x-\|X-x-`; K `X---\|----\|X---\|----` | C |

Left out: songo (no reliable source for the kick), blast beat (not for beginners), the true 6/8, 12/8, 2/4 and 3/4 forms (meloet places patterns in 4/4 only).

## Fills

The first half of a one-bar fill is the 8-beat, as the existing 「小さなフィル」. All C (Wikipedia, Drum fill gives only the definition).

| id | Name | Steps |
|---|---|---|
| snareHalf | スネアの 16 分（半小節） | S16 steps 9–16 SN, vel 70 rising to 118; K step 9 |
| tomEighths | タムを 8 分で | S8 steps 5–8: HT, HT, MT, LT (vel 100, 92, 105, 112); K step 5 |
| tomSixteenths | タムを 16 分で | S16 steps 9–12 HT, 13–14 MT, 15–16 LT; K step 9 |
| snareToTom | スネアからタムへ | S16 steps 9–12 SN, 13–16 LT; K step 13 |
| flamFill | フラム | S8 steps 5, 6 SN, 7 MT, 8 LT, each a flam: a grace note (vel 50–60) 77 ticks before the main note (vel 100–115; about 20 ms at 120 BPM) |
| tripletFill | 3 連のフィル | T12 steps 7–12: SN, SN, SN, HT, MT, LT (vel 80, 85, 90, 100, 105, 115); K step 7 |
| hiHatTriplets | ハイハットの 3 連 | T12 steps 7–12 HH, the last OH, vel 70 rising to 100 (MusicRadar words, B; steps C) |
| endingStabs | 3 発で終わる | S16: K + SN + CR at steps 1, 7, 9; the last crash long |
| buildUp | 盛り上げ (4 bars) | S16 SN: 4, 8, 16, 16 hits in bars 1–4, vel 40 rising to 127 over the 4 bars |

## Tied to one recording (not copied)

The Amen break (The Winstons, 1969), Funky Drummer (James Brown, 1970), Apache, the Think break, the Purdie shuffle and the Rosanna shuffle. meloet gives generic forms of their style (breakbeat, funkSixteen, halfTimeShuffle). Generic grooves (8-beat, shuffle, one drop, D-beat, clave) are common knowledge of a genre; their legal standing was not checked.

## Sources

| Rank | Source |
|---|---|
| B | https://en.wikipedia.org/wiki/Drum_beat, Bossa_nova, Clave_(rhythm), Four-on-the-floor_(music), Disco, One_drop_rhythm, Amen_break, Funky_Drummer, Breakbeat, D-beat, Blast_beat, Swing_(jazz_performance_style), Samba, Songo_music, Drum_fill |
| B | https://www.native-instruments.com/blogs/blog/drum-patterns |
| B | https://www.musicradar.com/how-to/how-to-program-a-typical-one-drop-reggae-beat-and-add-fills |
| B | https://www.musicradar.com/how-to/how-to-program-6-classic-hip-hop-trap-and-grime-beats |
| B | https://www.soundbrenner.com/blogs/articles/cascara, https://www.soundbrenner.com/blogs/articles/motown-groove |
| B | https://www.moderndrummer.com/article/february-2019-reggae-101-the-steppers-beat/ (preview only) |
| C | https://emastered.com/blog/basic-drum-beats, https://thedrumninja.com/common-drum-beats/, https://8gwifi.org/music/drum-machine.jsp |
