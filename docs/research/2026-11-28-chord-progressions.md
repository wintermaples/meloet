# Chord progressions and common-tone voicing for 「進行から並べる」 (2026-11-28)

Research by meloet-research (sonnet), read 2026-11-28. The rows meloet uses and the voicing rules are in spec 7, P6.

## Progressions

Degrees in C major. "Triads" means it can be placed with the major key's own triads.

| Progression | Degrees | Chords | Rank, source |
|---|---|---|---|
| Royal road (王道) | IV V iii vi (also IVM7 V7 iii7 vi7) | triads / 7ths | B: en and ja Wikipedia "Royal road progression", ragnet, UtaTen |
| Komuro (小室) | vi IV V I | triads | B: ja Wikipedia |
| Canon (カノン) | I V vi iii IV I IV V | triads | B: Wikipedia "Pachelbel's Canon" |
| Marunouchi / Just the Two of Us (丸サ) | IVM7 III7 vim7 I7 (some write vim7 Vm7 I7 at the end) | 7ths, a secondary dominant | B: nippon.com, ragnet. Sources disagree on 4 or 5 chords |
| Turnaround (循環コード) | I vi ii V | triads or 7ths | B: ragnet; C: sakkyoku.info, masatsumu-dtm. meloet's old 「循環」 was I vi IV V, which is the doo-wop progression |
| Reverse turnaround (逆循環) | ii V I vi | triads | C: masatsumu-dtm, sakkyoku.info |
| I V vi IV | I V vi IV | triads | A: Hooktheory (most common four chords in 1,300 songs) |
| Singer/songwriter, axis | vi IV I V | triads | A: Open Music Theory; Richards 2017 (MTO) |
| Doo-wop (50s) | I vi IV V | triads | A: Open Music Theory |
| Hopscotch | IV V vi I | triads | A: Open Music Theory 2e |
| Three chords | I IV V IV and others | triads | B: Wikipedia "Chord progression" |
| Circle of fifths | I IV vii° iii vi ii V I | triads | A: Open Music Theory |
| ii–V–I | iim7 V7 IM7 | 7ths | B: Wikipedia "ii–V–I progression" |
| 12-bar blues | I I I I / IV IV I I / V IV I I (often all 7ths) | triads or 7ths | A: Open Music Theory; B: Wikipedia "Twelve-bar blues" |
| Mixolydian rock | I bVII IV I | borrowed | B: Wikipedia "Mixolydian mode"; A: Open Music Theory (double plagal) |
| bVI bVII I | I bVI bVII I | borrowed | C: scrapbox |
| Andalusian cadence | i VII VI V in minor (in the relative major: vi V IV III) | the III is major (non-diatonic) | B: Wikipedia; A: Open Music Theory (lament) |
| Minor circle of fifths | i iv VII III (vi ii V I) | triads | A: Open Music Theory |
| i VII VI VII | in the relative major vi V IV V (meloet's 「切ない」) | triads | C (no source found) |

## Common-tone voicing

| Rule | Rank, source |
|---|---|
| Keep the common tones in the same voice at the same pitch; move the other voices by step if possible, no voice more than a third | B: Berklee Online, "Voice leading paradigms" |
| Avoid leaps, keep common tones (Rameau "to the nearest note", "law of the shortest way") | B: Wikipedia "Voice leading" |
| Minimal voice leading = the pairing of voices with the least total semitones; voices do not cross | A/B: Tymoczko (MTO) |
| tonal.js `VoiceLeading`: dynamic programming over all voices; a tie goes to the lower voicing; 3 ↔ 4 notes paired by position with a doubled note | A: tonaljs voice-leading README (main branch) |
| Root alone in the left hand (or bass), the right hand plays the nearest inversion | B: Berklee; C: Dummies |
| Japanese words: 「コモントーン」, 「共通音」, 「共通音の保留」, 「ボイスリーディング」, 「ボイシング」, 「転回形」 | B: Native Instruments (ja); C: dtm-hyper, iboibo |

No source gives a range that keeps a long progression from drifting; meloet's window (the lowest upper note between G3 and G4) is the developers' choice (C).

## Sources

| Rank | Source |
|---|---|
| A | https://openmusictheory.github.io/popRockHarmony.html and its pages (dooWop, sscp, blues, lament, fifths, plagal) |
| A | https://mtosmt.org/ojs/index.php/mto/article/view/308/110 (Richards 2017) |
| A | https://www.hooktheory.com/blog/i-analyzed-the-chords-of-1300-popular-songs-for-patterns-this-is-what-i-found/ |
| A | https://raw.githubusercontent.com/tonaljs/tonal/main/packages/voice-leading/README.md |
| A/B | https://mtosmt.org/issues/mto.10.16.1/mto.10.16.1.tymoczko.html |
| B | https://en.wikipedia.org/wiki/Royal_road_progression, Chord_progression, Pachelbel%27s_Canon, Twelve-bar_blues, Andalusian_cadence, Ii%E2%80%93V%E2%80%93I_progression, Mixolydian_mode, Common_tone_(chord), Voice_leading |
| B | https://ja.wikipedia.org/wiki/王道進行, カノン進行, 小室進行 |
| B | https://online.berklee.edu/takenote/voice-leading-paradigms-for-harmony-in-music-composition/ |
| B | https://www.nippon.com/ja/japan-topics/g01096/, https://music.ragnet.co.jp/standard-chord-songs, https://utaten.com/live/strong-progress/ |
| C | https://dtm-hyper.com/arrange/voiceleading.html, https://masatsumu-dtm.com/word_55-circulation_code/, https://sakkyoku.info/theory/loop-chord/ |
