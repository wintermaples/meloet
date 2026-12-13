# 7 Readings and decisions

This chapter is about the places where chapters 1–6 say nothing, and the places where their text can be read in more than one way. In each place the developers decided, and the screen works that way now. This chapter is part of the spec, the same as chapters 1–6. When it does not agree with chapters 1–6, chapters 1–6 are right (when you find such a place, fix this chapter).

The headings keep their numbers (A-1, A-2, …), because comments in the code point to them by number. Rows that do not apply are left out.

In the "Basis" column: "spec 3" is chapter 3 of this spec; "mock Main" is a mock picture; "the owner's decision" was decided by the owner; "the developers' decision" and "the developers' reading" were decided by the developers where the spec and the mocks say nothing or can be read in two ways.

## A-1 Mock fixes

| Where | Decision | Basis |
|---|---|---|
| F-Settings: device names of outputs that cannot be chosen | The real names that the PC gives (for example 「GB206 High Definition Audio Controller」), not the mock's 「内蔵オーディオ」「グラフィック 1」「グラフィック 2」. A name that does not fit is cut with 「…」, and hovering shows all of it | the owner's decision |
| F-Settings: columns of an output row that cannot be chosen | 168 and 150 (the mock has 160 and 96), the same as the output and input row | spec 2 |

## A-2 Reading the spec text

| Where | Reading | Basis |
|---|---|---|
| Example values inside the texts of spec 6 (「鍵盤 49」「ヘッドホン」「1024」「256」「53」「13.5」「1」「7」, and so on) | They are holes for the real values. The text around them is not changed by even one character. A test puts the example values of the spec into the holes and checks that the result is the spec text | the developers' reading |
| 「rec の 2px」 (the clipping mark of a meter) | A small size inside a part: multiplied by the scale and rounded (2 / 3) | spec 1 |
| 「最後に弾いた鍵盤」 (the keyboard played last) | Counted only when a key is pressed (NoteOn). Pedals and wheels do not change it. Before anything is played, it is the keyboard plugged in last | the developers' reading |
| 「同じ装置の中で PC が切りかえる穴」 and 「PC の設定で止まっている出口」 | If the output has a node and the PC is using another jack of the same device, it is the first kind. If it has no node, it is the second kind (even when another jack of the same device has a node) | the developers' reading |
| The right of the heading of outputs that cannot be chosen (「PC が切りかえる物 1 ・ PC の設定で止まっている物 7」) | The counts are the real numbers. A kind with none is shown as 0 | the developers' reading |
| How keys are written on the screen (「Mod Alt 1」 and so on) | The screen never shows 「Mod」. On Linux and Windows it shows 「Ctrl」 (「Ctrl Alt 1」「Ctrl +」「Ctrl −」「Ctrl Shift S」「Shift M」); on Mac it shows 「Cmd」 and 「Option」 (「Cmd Option 1」) | spec 4 (Mod, and the Mac column of the table) |

## A-3 Small details that the spec and the mocks do not have

| Where | Decision | Basis |
|---|---|---|
| Scroll bar | The shortest handle is as long as the bar is wide (8). The width 8 includes the 1px line on the left. Pressing outside the handle moves by one screen | the developers' decision |
| Output chooser that does not fit in the window | The space below it is also 24, the same as for dialogs. In a low window it moves up | the developers' decision |
| Folding of 「いまは使えない出口」 | Remembered only by the screen. Each time the place opens, it starts folded | the developers' decision |
| Place of the 「いまは使えない入口」 heading | In the sound settings, in 「歌の入口」, under the 「いまの大きさ」 row (the same order as the heading of the outputs). No text on its right | the developers' decision |
| Outputs with the same name | Compared only among the outputs that can be chosen. The device name goes in the friendly-name column. When the device name is not known, the friendly name stays | the developers' decision |
| Two or more keyboards | The rule that widens the name field for a name over 8 characters counts the whole 「名前 +N」. Hovering shows all the names joined with 「 ・ 」. 「入口:」 on the status line shows the name of one keyboard only | the developers' decision |
| Black keys with an even width (the thin keys at 125 %) | They cannot sit on the middle of a line, so the extra 1 dot goes on the right | the developers' decision |
| A lower band that does not fit even alone | Its lowest height is its toolbar, 32 | the developers' decision |
| A field of `settings.json` that does not read (another type) | That field takes its default; the other fields are kept, and so is the rest at the next save. A file that is not JSON, or of another version, still gives the defaults | decided by the lead |

## A-4 Recording, transport, arrange

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Status line during the count-in (F-Connect4) | Spec 6: 「カウントイン中 ・ あと 2 拍で録音が始まります。止めるには Space」. The mock puts the left tag 「● カウントイン中」 before 「あと 2 拍で…」 | The left tag 「● カウントイン中」, then the spec text after 「カウントイン中 ・ 」. The two together make the spec text | the developers' reading |
| Record button with no armed track | Spec 2: disabled (no armed track). Spec 6: 「録るトラックが決まっていません。トラックの ● を押すと、そこに録ります。」 when the record button is pressed | It has the disabled look, but pressing it shows the spec 6 text | the developers' reading (keeps both) |
| Status line of F-Connect3 and F-Empty | 「… {track} が録音待機…」 | When there is no armed track, only the part before it: 「出口を{output}にしました。」, 「新しい曲 ・ テンポ … ・ …」 | the owner's decision |
| 「マーカー ・ ループ 5–9」 in the heading (Main) | — | Only while the loop is on. When it is off, 「マーカー」 | the developers' decision |
| Line of the loop range | Main: 3px at the top of the ruler | `mock.arrange.loop` (3). The line.mark table of spec 1 has no loop | mock Main |
| Notes drawn inside a clip | Main: 2px high, 3px space above and below inside the clip | `mock.arrange.note`, `mock.arrange.clip-inset`, rounded at each scale | mock Main |
| Play position line | Spec 1: accent 「再生ヘッド」. F-Connect4 and F-ArrangeRec: rec | accent when stopped and playing; rec during the count-in and recording. The line is line.hair | spec and mocks |
| Count-in squares | Only a picture of one 4-beat bar | As many squares as the metronome clicks in one bar (4 in 4/4, 2 in 6/8, 5 in 5/8), counted again from the first square in each bar. 「あと N 拍」 on the status line is the whole number of clicks left | the developers' decision |
| Digit font | Spec 1: numbers, positions and values are IBM Plex Mono | The digits of 「テイク 2 / 3」「2/3」「ループ 5–9」 are Mono; 「テイク」 and 「/」 are the Japanese font | spec 1 |
| Count-in bars, recorded clip names, first save | — | When the count-in is 「なし」, the button value is 「なし」. A recorded clip gets the track name (「ピアノ」). The first save asks for its place as 「名前をつけて保存」 does (A-39): the PC's save window starts in the folder 「meloet」 of the PC's Music folder with 「はじめての曲」 filled in (「はじめての曲 2」 if that name is already used), and one press of Save puts 「はじめての曲/はじめての曲.meloet」 there | the owner's decision |
| Loop 「5–9」 | The accent band on the ruler of Main | From the start of bar 5 to the start of bar 9 (the numbers of the bar lines) | the developers' reading of the mock |
| Behaviour around recording (where play and record start, the last half beat of the count-in, not playing the earlier takes of the track being recorded, a recording with no notes, take switching that goes round, actions not taken during the count-in and recording, and so on) | — | Chapters 10, 12 and 13 of [`docs/architecture.md`](../architecture.md) | the developers' decision |
| A pedal, bend or other controller move that comes late for an ended loop pass | — | It is the value the pass going on starts with (the head of its take) and makes no point at the tick it came with; with no pass going on yet, the next pass starts from it. A pedal let go late does not leave the next pass with the pedal down | decided by the lead |
| 「自動で残してある 1 つ前の状態」 after a save with nothing changed | Spec 6 (the song file is broken): 「自動で残してある 1 つ前の状態からなら開けます」 | A save whose file would be the same bytes as the song file there leaves `.prev` as it is, so it stays the state before the last change. The song is still saved and shows as saved. | the owner's decision (user) |
| A long song name and its folder | — | A name over 200 bytes (66 Japanese characters) is cut to 200 bytes between two characters for the song's folder and file, and the song's name follows, as it does for 「 2」. A song file whose name is already longer still saves: the names of its temporary files and of `.prev` are cut to fit. | decided by the lead |
| A name a file name cannot hold | — | Where a file or a folder is named after a song's or a track's name (the song's folder and file, the files of 「書き出す」, a recording), a character a file name cannot hold becomes 「_」, the same for a track as for a song: `/`, `\` and control characters on every OS, and on Windows also `<` `>` `:` `"` `\|` `?` `*` (in the song's folder name these too on every OS, as before: the folder is carried from one PC to another). Spaces at both ends and dots at the start and the end are taken off, on every OS. On Windows a name Windows keeps for a device gets 「_」 after the device's name (「CON」 → 「CON_」, 「nul.txt」 → 「nul_.txt」). | the owner's decision |

## A-5 Piano roll and clips

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Bar of quantize strength and swing | A-PianoRoll fills it with accent | Fill gray.9 (a value that moves smoothly in the parameter row of spec 2) | spec 2 |
| Horizontal zoom of the piano roll | A-PianoRoll and F-PR150: 40 px a beat. F-WidePR: 80 px | When it opens, the largest step at which the clip fits | the developers' decision (all 3 mocks fit) |
| Border of 「そろえる前の位置」 | Spec 2: gray.7 border only | Drawn only for notes whose position or length differs from the original note | so that the borders do not cover each other |
| Notes inside a trimmed clip | Spec 3: the trimmed part is kept inside a gray.7 border | Only the notes that start inside the range are shown and sound. Only while dragging, the kept part is shown in the gray.7 border | so that what sounds and what is seen are the same |
| Moving a clip before the start of the song | Spec 3: 「できない」 on a track where it cannot be placed | Not 「できない」 before the start; it stops at 0 | the same as moving notes in the piano roll |
| − ＋ on the toolbar of the piano roll | Spec 3: − ＋ on the toolbar, no picture | Before the grid (the same order as the heading row of the arrange in R3-Arrange) | mock R3-Arrange |
| A list that goes outside the window | — | Moved inside the window | the developers' decision |

## A-6 States of parts

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Hover and pressed of list rows and note list rows | Spec 2: hover = border gray.8, text gray.10; pressed = bg gray.2, border gray.8. A selected list row has a 2px accent on the left and background gray.4 | The border is drawn 1px inside the row on all 4 sides (the row height does not change). A selected row has only background gray.4 and the left line.mark, so the border and the background tell them apart. Hovering a selected row shows both | the developers' reading |
| Pressed and hover of band tabs, vertical headings, open band headings, CC tabs and list rows | The button rules of spec 2 | These parts have no border, so the border is drawn 1px inside. Hover of band tabs and vertical headings is text gray.10 only | the developers' reading |
| Keyboard focus where the box around cuts the edge | Spec 2: a 1px gray.10 line, 1px outside | For band tabs, vertical headings, panel headings, CC tabs, list rows and − ＋ of the arrange, the outside would be cut, so the line is drawn 1px inside | the developers' reading |
| Hover of the tempo and time signature numbers | Spec 2: hover = border gray.8 | A 1px border is laid around the digits, so the size and place of the reading do not change (the text is already gray.10) | the developers' reading |
| Hover of numbers and names that open an input box (`NumberField`, and every number that a double click types: mixer, params panel, track heads, tempo and time signature, note and CC lists, percent sliders, metronome, latency in settings; and the track and marker names) | Spec 2: hover = border gray.8 | Also lays gray.0 at 30 % over the part's own background (`m-typable`), so the place to type stands out. Not while the number cannot be typed | the owner |
| Keys of the strength and swing bars | Spec 4: 「パラメータの中: 値を動かす ・ 細かく動かす ← → ・ Shift ← →」, no amounts | Reached with Tab. ← → move by 10 %, Shift ← → by 1 %. Each press sends once | the parameter form of spec 4 |
| Hover and moving of the strength and swing bars | Spec 2 parameter row: hover, moving (row background gray.4, left 2px accent) | Hover: a gray.8 border inside the row and the label gray.10. Moving: row background gray.4 and an accent line.mark on the left | spec 2 |
| Place of the mark of the band that keys go to, in the arrange | Spec 2: for the arrange, its heading row | Only the top edge of the 「アレンジ − ＋ グリッド」 row in the left column. With the shrunk overview, the top edge of the 「アレンジ 全体」 panel. When the piano roll is not open, the mark is always on the arrange | the developers' reading |
| Color of the keys written on buttons | Spec 4: shown small at the right end; no color | Mono text.s, gray.8, the same as band tabs. It stays gray.8 when the button is on and when it is disabled (mock F-Zoom) | the developers' reading |
| Where term tips go | Spec 5: a term that appears for the first time | On a term inside a text, only on that word: 「ノート」 in 「ノートの一覧」 and 「選んだノート」, 「ノート」 in the band tab 「ノート 23」, 「テイク」 on the switch tag, 「CC」 in 「そのほかの CC」, 「アレンジ」 in 「アレンジ 全体」. 「トラック」 on the track name in the track head, 「dB」 on the master and track values, 「MIDI」 on the 「MIDI の入口」 label of the sound settings | the developers' reading |
| Place of the scale ▾ list | Spec 2: opens just below or above the thing pressed | Just below or above, on the side with more room, as high as fits (the content scrolls), the same as the scale list in the panel on the right | the panel on the right |

## A-7 Piano roll

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Note height at each vertical zoom step | 「行 − 1」 | The row height − (size.note − part.note.height). At every step and every scale, that is the row height − 1 | the table of spec 1 and spec 2 |
| 「10 行」 for folding the CC bands | Spec 3 | Counted in rows of the current step (with row height 24, the bands fold more easily) | the developers' decision |
| Mark while the left end of a note is moved | 「右はしと同じ」 | At the original start, a short gray.7 line, the same as at the end | the right end |
| Pressing a note to sound it | 「ノートを押したとき」 | Only presses that select or move. Not the 6px ends, not Mod + press, not the erase tool | the developers' reading |
| Strength when a chord sounds while dragging or with ↑ ↓ | — | Dragging: the velocity of the note held. ↑ ↓: the largest velocity of the notes moved | the developers' reading |
| Loop mark on the piano roll ruler | Only the arrange ruler has one | The same accent band as the arrange, while the loop is on and while dragging | the arrange |
| Paste position from the right-click on an empty place | 「押した所」 | The nearest grid line (the same snapping as pressing the ruler) | the developers' reading |
| Right-click during recording and count-in | Spec 4 | Rows that change the song (cut, paste, duplicate, delete, quantize, back to the original position) are disabled. Copy and select all can be used | architecture 13 |
| Input box of the change-all row | Spec 2 「入力の枠」 | Border gray.6 normally, gray.8 on hover, gray.10 while typing, gray.5 with text gray.7 when disabled, rec when broken. The heading can be opened with nothing selected (the rows inside are disabled) | spec 2 |
| Wording of a rounded value | — | In the note fields, the form of the field (「3.4.0000」). When 2 or more parts were rounded, only one is reported, in the order clip range → bar → beat → tick | the developers' reading |
| What is read out of range | — | Velocity: negative numbers and decimals (rounded half up). Position: bar 0 and negative numbers, beat 0 and beats above the top number, ticks of one beat or more. Note names: C10, C-2 and so on. None of these is made 「こわれた」 | the developers' reading |
| 「かけなおす」 with 「始まりだけ」 after a length was changed by hand | Spec 3 | 「始まりだけ」 moves only the start (from the recorded position); the length is the one the note has now, so a length changed by hand is kept. 「始まりと終わり」 still takes both ends from the recorded note, and 「もとの位置へ戻す」 still puts back the recorded start and length | user |

## A-8 Arrange, transport, input meter

| Where | Decision | Basis |
|---|---|---|
| 「見えている線」 of the arrange ruler | When bar numbers are thinned out, every numbered bar; usually every bar. When one beat is at least the smallest space between numbers, beats. Snaps to the nearest line | the developers' reading |
| Selecting with a box | It becomes a box after moving space.1 or more from the press. Clips touched even a little by the box are selected. Shift is read at the press | the box of the piano roll |
| Pressing one of many selected clips | At the press, all stay selected; when released without moving, only that one is selected | the developers' reading |
| Moving together | Only the clip held snaps to the grid; the others follow at the same distance. Rows move only by the row distance of the mouse. If any clip would go outside the tracks, 「できない」 | the developers' decision |
| 「貼りつけ」 from the right-click on an empty place | At the nearer bar start on the track pressed (with Shift, the tick pressed). Disabled below the tracks, when there is nothing copied, and while recording | the developers' decision |
| 「貼りつけ」 from the right-click on a clip | The same as Mod V (at the start of the bar of the play position, on the selected track) | the developers' reading |
| 「ピアノロールでひらく」 | Selects the clip and opens the piano roll if it is folded. If it is open, nothing more (E would fold it) | the developers' reading |
| Rows disabled while recording | Cut, paste, duplicate, delete, next take, previous take. Rows that can be used: open in the piano roll, copy, solo, record arm, mute | architecture 10 |
| Both the top and the bottom of the time signature rounded | Only the top is reported | the same as 「only the largest unit」 for positions |
| Look and place of 「固定」 | Background gray.1, border gray.6, text gray.8 (the same as ● in the arrange); smallest width the same as its height. On: border and text accent. When the input meter is full, to the right of the 96-wide reading and the bar; when slim, just to the right of the reading | spec 2 |
| Input meter with no keyboard | 「ベロシティ」 and 「固定」 are shown. The reading only while fixed is on (the fixed value). No bar. This differs from mock F-Connect1 | the developers' reading (velocity lock can be used with no keyboard) |
| ↑ ↓ in the field of the fixed value | By 1; with Shift, by 10. It does not go outside 1–127 | the tempo field |
| Position input box | 10 characters wide. Readable forms: bar[.beat[.tick]]. Spaces around the dots and full-width characters are fine | the developers' decision |
| 「貼りつけ」 over a track of the other kind | Disabled when the first clip kept (the earliest, the one that goes on the track pasted onto) is of the other kind than that track: keys clips go on keyboard tracks, audio clips on vocal tracks. The same for the right-click on an empty place (the track pressed), on a clip (the track selected once the right-click arrives), Mod V and 「編集 ▸ 貼りつけ」 (the selected track). The core tells the kind (`ArrangeView::clipboard_kind`, protocol 39). The other clips of a group kept from several tracks stay Rust's call. | decided by the lead |

## A-9 Menu bar and context menus

| Where | Decision | Basis |
|---|---|---|
| Names in the menu bar | Text-only buttons (text.s, gray.9). space.1 inside at the left and right ends of the bar. Hover: text gray.10 | other text-only buttons, such as band tabs |
| Place of the list | Its left edge lines up with the name, just below the menu bar | spec 2 |
| Width of the list | 220. Only when a row does not fit its name and key (「名前をつけて保存… Ctrl Shift S」), wide enough to fit | the developers' reading |
| A row with ▸ | ▸ (gray.8) in the place of the key. While its children are open, it looks the same as hover | the hover of list rows |
| Place of the child list | To the right of the parent row (see A-10 for the gap and the top). If it does not fit in the window, to the left of the parent. If it goes out at the bottom, moved up | the developers' reading |
| An on mark in a disabled row | Mark border gray.5, dot inside gray.7 | spec 2 (disabled) |
| Stacking order | Lists (menu bar, context menu) are above dialogs and below term tips | the lists before |
| Space | When text is not being typed, both the press and the release of Space are stopped (a button with focus is not pressed) | the table of spec 4 |
| Esc and Enter on 「くわしい設定」 (the sound settings' second page) | Esc goes back to the first page (as 「◂ 音の設定」); Enter is the bright button 「閉じる」. The first page: Esc closes it, Enter is 「これで決まり」. | decided by the owner |
| Keys while a dialog is in front | The keys that act on the chosen parts behind the dialog do nothing: one letter (with Shift too), digits, arrows (Alt ← → too), Delete, F2, and Mod A, X, C, V, D, J, R. Still working: Esc and the dialog's Enter, Space (play / stop), Home, F10, and the other Mod keys (new, open, save, save as, export, sound settings, quit, undo, redo, zoom, the screen scale, 「キーで弾く」), which are rows of the menu bar that stays usable. Keys a part inside the dialog takes are its own. | spec 4 says nothing of dialogs; the developers' reading of the lead's rule |
| Enter in a dialog and the focus | Plain Enter is the dialog's bright button, unless the focus is on a button, check box, switch, link or ▾ inside that dialog: then Enter presses that one. A focus left behind the dialog, or in a text box of it, does not count. In 「AI の手伝いの記録」 Enter is 「閉じる」. | user |
| Two dialogs at once | The dialog that takes the keys (Enter and Esc) is the one painted on top. Rows that open a dialog of the screen (「キーの一覧」, 「meloet について」, 「AI の手伝いの記録…」, 「名前でさがして実行…」) do not open while another dialog is in front. | the developers' reading |
| Keys while a mouse button is held | Only Esc (it cancels the drag first), Space (play / stop), Home and the keys of 「キーで弾く」 work; every other key does nothing. Held: pressed in the main window outside a text box, or holding something that is being dragged anywhere; a press in a text box, a dialog or a list on top leaves typing as it is. The keys work again when the button is let go, the pointer moves with no button down, the window loses the focus, or the next press comes. | user |

## A-10 The song line, piano roll lists and menus

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Under the song name | Spec 3: 「未保存の変更 ・ 取り消し 1 / 1」, the same as in other scenes | 「保存済み ・ 取り消し N / M」 and 「未保存の変更 ・ 取り消し N / M」 (N is the steps that can be undone, M all steps, the same as the band tab). A new song with nothing done: 「新しい曲 ・ 取り消し 0 / 0」. Also during recording | spec 3; the new song is the owner's decision |
| 「ほかの CC はありません」 | Only in R5-Lists | Not shown. With no other CCs, the 「そのほかの CC」 button is disabled, so the list does not open | spec 3 |
| 「この画面には入りません」 in the scale child list of the menu | R5-Menus: shown on hover. The status line list (F-Zoom) always shows it | In the menu child list, shown inside the row only while hovered. The status line list always shows it | each mock |
| Space between the vertical − ＋ | A-PianoRoll and others: 2px (not a value of the space table) | The mock value 2 under the name `mock.pianoroll.row-zoom-gap` | mock |
| When the mute text is shown | Main is stopped with no notice | Only when stopped, and only when there is no notice or there is a summary such as 「選択なし」. Not shown during other notices or while moving | the developers' reading |
| Kind headings of the CC list | Spec 3: grouped by kind, each group folds by its heading | The order is the same as the CC tabs (sustain, pitch bend, modulation, then the others by number). All open at first. The folded state is kept when the band folds. Moving with keys skips folded rows | the developers' reading |
| Place of the CC list | In A-PianoRoll, a heading under the note list | When it opens, it shares the height half and half with the note list | the developers' reading |
| Value field of the CC list | Spec 3: on/off CCs are 0 or 127 | On/off CCs snap to 0 or 127 when the value is decided (snapping a value inside the range is not reported). ↑ ↓ go between 0 and 127 | the developers' reading |
| Mark of rows that do something | R5-Menus: an empty 12px place with no border | No border; only the place is kept. The band rows of 「表示」 show whether the band is open | R5-Menus, spec 3 |
| Inside the list, place of the child | R5-Menus | space.1 above and below inside the list. The child is right next to the parent, with no space.1, and its first row lines up with the parent row | R5-Menus |
| Width of the scale child list with 「この画面には入りません」 | R5-Menus: width 220, shown on hover | The width of the text is kept from the start, so when some scale does not fit, it is wider than 220 (about 311 at 100 %). The width does not change on hover | the developers' reading |

## A-11 Shelf and record-arm texts

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| 「トラック（次の番号）を作る」 | The button row of spec 6. Mock F4-ShelfAudition: 「トラック 5 を作る」 | The form with a hole for the number, 「トラック {n} を作る」. The source is the mock | the developers' reading |
| Status line when ● of another track is pressed | R7-Arrange6: 「R を押すと 2 ベース に録ります」 (only in the mock) | The mock text as it is. Only when chosen from ● (not when the heading is pressed) | mock |
| Changing the selected track during recording and count-in | — | It does not change (so that where it records and where it sounds do not split). Pressing a clip does not move the track either | the developers' decision (the same idea as 「not taken during recording」) |
| After the selected track is deleted | — | The track just below; if it was the bottom one, the one above; if none, nothing | the developers' decision |
| M, S, ● on returns and the master | The mocks draw them on every strip. The spec gives no meaning | Only M of the returns can be used (it silences that return; saved in the song; one step). S and ● of the returns, and M, S, ● of the master are disabled | the owner's decision |
| Parameters of EQ, compressor, chorus, limiter | Spec 3 has only reverb and delay | The table in 19-3 of [`docs/architecture.md`](../architecture.md) | the owner's decision |
| Key of the mid tom in the built-in kits | Spec 3 gives only the piece names. GM has 2 keys for a mid tom, 47 and 48 | 47 (high 50, low 45) | the developers' decision |
| Name of key 47 in the built-in kits | Spec 3 called it 「ミッドタム」; the GM table of spec 3 calls 47 「ミッドタム 2」 | 「ミッドタム 2」; the spec's list of the 12 rows says the same. The AI link's key names follow (`play/keynames.rs`); English "Mid tom 2" | user |

## A-12 Tracks and the shelf

| Where | Decision | Basis |
|---|---|---|
| Track name input box | Decided with Enter and when pressing outside the box (when the focus leaves). Esc stops. Spaces at both ends are removed. An empty name or the same name is not sent. It does not open during recording and count-in | pressing outside is the owner's decision |
| Selecting by pressing a heading | Selected on release (moving more than space.1 is reordering, and does not select) | to keep it apart from the reorder drag |
| Reorder line | At the border nearest to the middle of the head being moved. Not shown at the borders around itself (where nothing moves). The line is only inside the head column. The lifted head moves only up and down (mock R6-Tracks is a little to the right) | the developers' reading |
| Mark of 「録音待機」 in the right-click menu | The right-click selects that track before opening, so it is on, in the form after selecting | spec 3 (right-clicking something not selected selects only it first) |
| Dividers of the 「トラック」 menu | 「ミュート」「ソロ」「録音待機」 / 「次のテイク」「前のテイク」「テイクを消す」「このテイク以外を消す」 / 「鍵盤のトラックを足す…」 to 「下へ動かす」 / 「トラックを消す」 | the order of spec 3, with dividers added |
| Place of 「ヘルプ」 | Just to the right of 「トラック」 (not pushed to the right end of the window) | mock R7-Arrange6 |
| Keys going to the shelf | They go there when the shelf opens, when its mode changes (not when an effect mode ends after its effect went in; "Keys after Enter in the shelf" below), and when the shelf is pressed. They leave when another place is pressed. Not while a dialog is open. No mark (accent line) is drawn (「キーが向く帯の印」 of spec 2 is only for the arrange and the piano roll) | the developers' reading |
| Keys after Enter in the shelf | An Enter that does what the shelf is open for (makes the new track, changes the track's instrument, puts the effect in the slot, places the material), or a button that decides the same (「トラック 5 を作る」, 「入れかえる」, 「入れる」), gives the keys back to the song, and the shelf stays as it is (the button's press gives them to the shelf first, its decision takes them back): Space plays and stops the song again (also a recording), and the search box lets the focus go. An Enter that does nothing (no row chosen) leaves them in the shelf. The shelf going back to 「新しいトラック」 after its effect went in does not take them again. A press in the shelf gives them back to it, as does opening it again (P twice, or bringing it in front of the params panel) | the owner's decision (user) |
| P | If the shelf is folded, it opens as `newTrack` (the shelf for a new track). If it is open, the usual band rule (to the front if it is behind; folds if it is in front). The mode does not change | spec 3 |
| Esc | During audition, it stops the audition. The next Esc folds the shelf. If there is a dialog, the dialog comes first | spec 3 (Esc stops and goes back to the sound of the original track) and the Esc order |
| Space and F in the shelf | They act on the chosen row. If no row is chosen, nothing (Space does not start play either). Space on that row while its sample plays stops it | spec 4 |
| Search (built-in sounds) | Rows whose name or group name contains the text (「弦」 gives the 2 of 「パッド ・ 弦」). Upper and lower case letters are not told apart | the developers' reading |
| While loading | Under 「ためし弾き中」, only 「（名前）を読みこんでいます…」 and 「やめる」 | spec 6 |
| Left tag of the status line | Only when stopped and auditioning: 「♪ ためし弾き中」 in accent (mock F4-ShelfAudition). While playing, 「▶ 再生中」 stays | mock |
| Record button during audition | The mock keeps the red ring. Recording cannot be done during audition, so it is disabled | spec 3 (recording cannot be done) |
| 「ためし弾き ・ （名前）」 in the input meter | Mock F4-ShelfReplace breaks it into 2 lines. It stays 1 line; if it does not fit, 「…」 | spec 1 (it is never removed) |
| Instrument name in the heading during the audition of a replace | The name of the instrument being tried, in accent (「…」 if it does not fit) | mock F4-ShelfReplace |
| The selected track when a step takes it away | The track now at its place (the one that was below it), or the last track when there is none, as 「トラックを消す」 does: the undo of 「トラックを足す」 or 「トラックを複製」, a history jump. | decided by the lead |

## A-13 Drum piano roll, 「meloet について」

| Where | Decision | Basis |
|---|---|---|
| Brightness of the names in the drum key column | Rows with hits are gray.10; rows not in use are gray.9 (not darker) | spec 3 (normal brightness) |
| Row names and note names | Hovering a row name shows the note name. On a term inside the name (「タム」 in 「ハイタム」), the term tip comes first | spec 3, spec 5 |
| First row height of the drums | Until the vertical − ＋ is pressed, it follows the height of the note area. After it is pressed, it is fixed | the developers' reading |
| Moving drum boxes up and down | Only when all the notes moved can move by the same number of rows and stay on keys of the kit. If a note on a key not in the kit is among them, they do not move vertically. ↑ ↓ move by one row; Shift ↑ ↓ do nothing | the developers' reading |
| Draw tool for drums | One grid cell. Moving right while held does not change the length | spec 3 |
| Where there is no clip | If the instrument of the selected track is a drum kit, the drum rows are shown | the developers' reading (drawing makes a clip on that track) |
| Typing 「音」 for drums | Both piece names and note names are read. The piece name is shown | the developers' reading |
| Third sentence of the F-Empty hint | 「トラックを増やすには左下の「＋ 鍵盤のトラック」か「＋ 歌のトラック」」 is shown (the button names of spec 3, 93-1). It is not shown during recording and count-in | the hint rules of spec 3; the sentence user |
| Who holds 「meloet について」 | Only the screen (a read-only dialog that touches neither the song nor the sound). Esc comes after menus and before the core's back. While another dialog is open, the menu bar is disabled | the developers' reading |
| Version | The version in `crates/meloet-app/Cargo.toml`. The mock's 「（例）」 is not shown | spec 3 (counted and put in at build time) |
| Version on a component row | The full version (1.0.228), because a crate with the same name can be in with 2 versions | the developers' reading |
| License headings | A plain OR is put in name order and joined with 「 または 」. AND, WITH and brackets stay in English. Headings with more components first. The mock's 「そのほか」 is not used; every expression gets its own heading | spec 3 (fold by license headings, with a count) |
| License names of the sound materials | CC-BY-x.y → 「CC BY x.y」, CC0-1.0 → 「CC0 1.0」, MIT as it is | mock |
| Font rows | Like component rows, pressing one opens the box with the full text (OFL) | OFL asks for the text to be shipped |
| Search box | Upper and lower case are not told apart. No text is shown when nothing matches (the spec has none) | the developers' reading |
| Each time the second page is entered | The search text, headings and rows go back to the first form (all folded) | the developers' reading, spec 3 |
| Counting components | Only what goes into the program (`cargo tree -p meloet-app -e normal,no-proc-macro`; for the screen, the npm packages in the vite bundle). The full license texts are made by `npm run build` into `ui/dist/licenses/texts.json` and read when the second page opens (not in the repository). The list and `NOTICE` are in the repository, and `licenses/check.mjs` checks that they are not old | `cargo metadata` alone also brings in about 60 components that are not in the program |

## A-14 Mixer

| Where | Decision | Basis |
|---|---|---|
| Where sends are taken | After the fader and after the pan (the sound heard is sent as it is; the effect of an instrument panned left also leans left) | spec 3 Y9 (after the fader); the pan is the developers' decision |
| Inserts of the master | Only the master has them after the fader (raising the fader does not go over the limiter's ceiling). Tracks and returns have them before the fader | spec 3 Y9 (the limiter stops clipping), the developers' decision |
| Pan of the master | Shown, and it works like the other strips | only in mock LA-Mix720 and LA-Mix1080 (as in the mock) |
| Bottom of the fader | −∞. −60.0 dB can be kept by typing it | spec 1 (below −60 dB is 0 %, −∞) |
| 「間隔」 of the delay | One row. When 「テンポに合わせる」 is on, steps (1/8 and so on); when off, ms | the delay parameters of spec 3 |
| Status line 「…をえらんでいます」 | Also shown while playing. Not during recording and count-in | mock LA-Mix720 (playing) |
| The mixer during recording | Fader, pan, send, parameters, mute (tracks and returns), adding and removing effects are taken during recording and count-in too. Undo and redo are not | the developers' decision (they do not touch the recorded position or passes; so that the monitor can be set while recording) |
| A track whose instrument is loading, when played | The same text as for audition, 「（名前）を読みこんでいます… 少しだけ待つと、鍵盤で鳴らせます。」. It goes away when loading ends | spec 6 text as it is; the owner's decision |
| The shelf during recording | Only the shelf for putting in an effect (from 「空き ＋」) opens during recording. The instrument shelf does not (audition does not go with recording) | the developers' decision |
| Pan law | Balance: in the middle, left and right are both 1.0; panning lowers only the other side (the middle keeps its level, and the left and right of a stereo sound are not mixed) | the developers' decision (`docs/architecture.md` 19-11) |
| Test sound of the sound settings | Added after the master strip (so that 「does sound come out」 can be checked even when the master is low) | the developers' decision |
| Strip sizes found only in the mock (inside 6, space between slots 2, scale label column 28, and so on) | Built from near names in the value tables, or with calc of names (no value is added) | the rule of `ui/src/design/` |
| Output slot of the master | The real output name, the same as the status line (the mock has 「ヘッドホン」) | spec 3 (outputs and inputs are shown with the real names) |
| Digits of parameter values | s: 2 decimals; dB, oct and 「: 1」: 1; ms, Hz and %: 0 (the ms of 「おさえるまで」 has 1, the Hz of 「ゆれの速さ」 has 2). Minus is 「−」; only ranges that also have minus values put 「+」 on plus values | the examples of spec 3, the table in architecture 19-3 |
| Scale of parameter bars | Hz is always logarithmic. Times are logarithmic only when the range is 50 times or more; other values are straight | the developers' reading (the knob positions in the mock are example pictures) |

## A-15 Built-in sounds from FluidR3

| Where | Decision | Basis |
|---|---|---|
| Sources of 「エレキギター」, 「ひずんだギター」 and 「ブラシキット」 | 「エレキギター」 is GM 28 of FluidR3 (Electric Guitar (clean)), 「ひずんだギター」 is GM 31 (Distortion Guitar). The other sounds are the GM sounds of their names. 「ブラシキット」 is preset 40 (Brush) in bank 128 of the drums | the developers' decision (checked by the owner's ears) |
| Rows of 「ブラシキット」 | The same 12 sounds as 「スタジオキット」 and 「エレクトロキット」 (the pack has only those 12 keys). The piano roll rows are the same | the developers' decision (the built-in kits match) |

## A-16 Sounds, plugins, SF2

| Where | Spec or mock | Decision | Basis |
|---|---|---|---|
| Text for bypassing and bringing back an effect | Spec 6 example: 「2 ベース の コンプレッサー をとばしました。」 (when brought back: 「…をもどしました。」) | `{target}をとばしました。` and `{target}をもどしました。` (target is 「2 ベース の コンプレッサー 」) | the developers' reading |
| Key 39 of 「ブラシキット」 | The row name is 「クラップ」 | It keeps the sound of the FluidR3 Brush kit (another brush snare sound) | the owner's ears |
| End of a scan with no stopped plugins | The spec 6 text is the form with stopped plugins (「…667 個を棚に入れました。4 個は…」) | Only the first half: 「スキャンが終わりました ・ 667 個を棚に入れました。」 | the developers' decision |
| Title of the PC window of 「場所を足す…」 | — | 「場所をえらぶ」, which already exists | the developers' decision |
| Name of a stopped plugin | F5-ScanStopped: 「Old Chorus」 | In this order: the name read during the scan, the name read in the last scan, the file name of the bundle | the developers' decision |
| Kind of a plugin put together in 1 row | Spec 3 14-A | The first kind that is not 「そのほか」 among the formats put together (Surge XT is 「そのほか」 in LV2 and 「シンセ」 in VST3, so 「シンセ」) | the developers' decision |
| One plugin in a bundle stops during the scan | Spec 3 Y13: things that stopped are skipped from the next scan on | Only the plugin that stopped is skipped. The rest of the same bundle goes in (the child process is started again to check the rest) | the developers' decision |
| Enter in 「スキャンで止まったプラグイン」 | — | 「閉じる」 (the bright button at the right end, the same as the rule of the save dialogs) | the developers' decision |
| Shelf when the sound pack is not found | Spec 3 85: 「サイン波」 only. R8-Missing | Only 「サイン波」 (the 4 computed sounds are not shown either) | spec 3 |
| Nearest group of an SF2 sound | Spec 3 83: 「ギター」 and 「民族楽器」 → 「ピアノ ・ 鍵盤」 and so on | For the families with no rule: 「ピアノ」, 「マレット」, 「オルガン」 → 「ピアノ ・ 鍵盤」; 「ベース」 → 「ベース」; 「弦」, 「アンサンブル」, 「シンセパッド」 → 「パッド ・ 弦」; 「シンセリード」, 「シンセの効果」 → 「シンセ」. The sends of a new track use the same group | the developers' reading |
| Group of a plugin instrument | — | Treated as 「シンセ」 (send A −15 dB; ▶ uses the phrase of the plugin's kind). It gets the drum piano roll only when it names at least one key (LV2 midnam; rows are the named keys, with the plugin's own names, from the time the names arrive); its kind alone (「ドラム」) does not give it | the developers' reading; the drum roll for named keys user |
| The right of the 「あとから入れたもの」 row | Spec 3 puts both 「SF2 を足す…」 and 「もう一度スキャン」 there | The instrument list has 「SF2 を足す…」, the effect list has 「もう一度スキャン」 (2 do not fit in width 320; the form of F5-SF2Shelf and F5-ShelfFx) | mock |
| When nothing has been added later | — | At the bottom of the list, 「あとから入れたもの ・ 0 ［SF2 を足す…］」 | mock F5-SF2Drop |
| 「ミックスは、はじめ 30 %。」 | F5-ShelfFx (a plugin reverb) | Shown when a reverb or a delay (for plugins, those whose kind is 「リバーブ」 or 「ディレイ」) is put on a track or the master | the developers' reading |
| Buttons when a plugin stops | Spec 6: 「もう一度読みこむ / 外す」 below the shelf, in the insert slot and on the status line | A box with a red border below the shelf (the form of A-Mixer), and the right-click menu of the insert. The status line has only the text (it can hold only one button) | the developers' reading |
| The same VST3 (the same class id) installed for Linux and for Windows (run under Wine, architecture 20-17) | — | The shelf has one row, and it is the Linux one. The song stores only `vst3:<class id>`, so a song plays with whichever of the two this PC has | the developers' decision |
| The VST3 folders of meloet's Wine prefix in 「プラグインの場所」 (architecture 20-17) | Spec 3 Y13 lists the usual places of Linux | They are usual places too (「ふつうの場所」), listed only when a `wine` and the Windows plugin host are found and the prefix is there when meloet starts; a PC that merely has Wine lists none | the developers' decision |
| What 「もう一度スキャン」 checks | Spec 3 Y13: things that stopped are skipped from the next scan on | 「もう一度スキャン」 checks everything again, things that stopped included (a plugin that needs a license app may stop only because the app was not up yet). The scan at start and adding a place still skip them, so 「次のスキャンからは、とばします。」 stays true of the scans meloet starts by itself | user |
| 「もう一度スキャン」 on the instrument list | The row above (only 「SF2 を足す…」 fits there) | The instrument list has 「もう一度スキャン」 too, placed where width 320 allows | user |
| Commands started with meloet | — | In 「音の設定 ▸ くわしい設定」, after 「プラグインの場所」: commands meloet starts as its children when it starts and stops when it ends, each a Linux command or a Windows program in meloet's Wine prefix, with a wait; the scan at start and loading the song's plugins wait for the longest wait | user |
| What is still loading | — | An item in the status line while plugins of the song load, a scan runs, the scan waits for the commands started with meloet, or such commands are registered; pressing it lists them | user |

## A-17 Plugin windows, parameters and inserts

| Where | Rule | Basis |
|---|---|---|
| 「（名前）」 in the spec 6 texts 「（名前）の窓をひらいています…」 and 「（名前）の窓がひらいています（1597×995 ・ この画面より大きい窓です）。…」 | 「（居場所）・（プラグインの名前）」, with a space after it (「1 ピアノ ・ Surge XT 」). For a plugin being auditioned on the shelf, only the name. The one-window text 「Surge XT の窓がひらいています」 uses only the name (spec 6). | mock F-ParamMany |
| The window count text while the 「窓」 list is open | While the 「窓」 list on the status line is open, the screen shows 「プラグインの窓が 2 つひらいています」 (or the one-window text) in place of the usual summary on the left, in the same form as 「ループ 5–9 ・ …」. | user |
| A window larger than the screen opens | Only 「…（1597×995 ・ この画面より大きい窓です）…」 is said, in place of the window count text of spec 3 (90). | the owner's decision, the developers' reading |
| The 0.2 seconds of 「（名前）の窓をひらいています…」 | Counted from when the intent to open the window is received. The text goes away when the window opens or when it cannot be opened. | the developers' reading |
| 「（名前）の窓はまだひらけません。パラメータは右で動かせます」 | Said on the status line when a plugin whose window cannot be opened yet is chosen (`PluginWindowNotYet`). A plugin that has no window gets no status line text. | user |
| 「（名前）の（パラメータ）を動かしています」 | Shown by the screen while a row of the params panel is being dragged (the value during a drag does not come back from the core). | user |
| 「パラメータをさがしています ・「cutoff」・ 24 個」 | Shown by the screen while the search box has text (the screen does the search). | mock F-ParamSearch |
| Parameters in no group (「そのほか 1200」 in F-ParamMany) | A 「そのほか」 heading only when the plugin also gives named groups. A plugin that gives no groups gets one list with no heading. | spec 3, mock F-ParamMany |
| Nested groups (the unit tree of VST3) | Put together by the name at the top level. | mock F-ParamMany (one level only) |
| What the parameter list shows | Parameters that the plugin hides, and read-only ones, are not shown. | spec 3 |
| Reordering inserts (spec 3, 86-2) | The slots between the moved slot and the place it goes to each move by one (empty slots too), the same as reordering tracks. | the developers' reading |
| The brackets of 「インサートを並べかえました（EQ 4 バンド → コンプレッサー）」 | The filled slots of that strip after the reorder, from the top (empty slots are skipped). | the developers' reading |
| When the master shows 「出口なし ▸」 (spec 3, 86-8) | When no output is chosen, when the chosen output is gone, or when the name of the chosen output is not known. An output that only has nothing plugged in shows its name. | the developers' reading |
| 「窓にいた間」 of 15-C (spec 3, Y15) | While a plugin window has the keyboard input (also while a menu or dialog that the plugin opens itself is in front). A plugin being auditioned on the shelf is not in the song yet, so no step is made for it. | spec 3, the developers' reading |
| The plugin process stops while its window has the input | No step while it is stopped. When 「もう一度読みこむ」 brings it back with the values changed in the window, that becomes 1 step. | the developers' reading |
| 「（範囲）」 and 「（値）」 when a value typed for a plugin goes over the range | The texts that the plugin gives for the two ends, joined with 「〜」 (「0 %〜100 %」). The value is also the plugin's text. For a plugin that gives no text, a number from 0 to 1 with 2 decimals. | spec 6 (the form), the developers' reading |
| Another row is moved during a drag in the plugin panel | The earlier drag ends and its value goes back (the same as the preview of a built-in effect, which ends when the song changes). | the developers' reading |
| A parameter whose value is not known (「—」 in spec 3) | The bar is not filled and has no handle. Once it is moved, its value is shown from there. | the owner's decision |
| Closing a plugin window | meloet's screen has no part for it. A window is closed with its own × button. | the developers' decision (the comment on `ClosePluginWindow` in the protocol says the owner confirmed it, user) |
| A band is folded when the mixer opens | The 「…たたみました」 text is shown, not `MixerPassesBy` (that a band went away is said first). | the developers' decision |
| The bypass of a new effect that replaced another (spec 3, 86-3) | It comes in not bypassed (the mark of the earlier slot is not kept; undo brings back the earlier effect with its mark). | the developers' decision |
| A plugin that is bypassed and also stopped | In the summary when the mixer opens, it is only in the 「止まっています」 part. | the developers' decision |
| The mixer summary and the window texts while a stopped notice stays | The summary when the mixer opens, and the window texts (「…この画面より大きい窓です」 too), are shown once above the stopped notice; the next action brings back the stopped notice. Reason: the summary names the stopped slots itself, and if it were under the notice, half of 「止まっています」 would never be seen; a window text answers what was just pressed. Other notices stay under the stopped notice. | the developers' decision |
| Text that is not a number, typed in the plugin panel (spec 3, 86-6) | For VST3, it is read only when it is the same as a text that the plugin shows itself (step names, On, Off). Note names for Surge XT (「c4」) are treated as not readable (JUCE plugins answer even to text they cannot read, so meloet cannot tell). | the developers' decision |
| 「決める」 of a plugin tried on the shelf (spec 3, Y14, Y15) | The one step of 「決める」 holds the plugin as it sounds then: what was changed in its window while it was tried goes into the song with the new track (or the replaced instrument), so the sound, the song, undo and the recovery file agree; redo brings the track back with it. Nothing changed: the song has it "as it starts". If the plugin does not answer (it stopped), the track is made without it, with no text. If another step comes before the plugin answers (a few ms), what was changed becomes a step of its own, 「（プラグイン）の窓で変えた所」, after it. | user; the step after another one is the developers' decision |

## A-18 The params panel and the mixer on the screen

| Where | Rule | Basis |
|---|---|---|
| The first folding for more than 40 parameters | All named groups start folded; 「オートメーションに書いている」 is open. Read the open 「Macros」 in F-ParamMany as opened by hand. | spec 3 |
| Texts under the list | 「40 個をこえる子は、グループをたたんで始めます」 and 「さがす枠を空にすると、グループの一覧に戻ります Esc」 are shown as screen texts (the mock wording). Esc in the search box empties it when it has text (if not, the usual Esc order). | mock F-ParamMany, F-ParamSearch |
| 「とばす B」 in the panel heading | Shown for every insert, built-in effects too. Not shown for an instrument plugin (it cannot be bypassed). | spec 3 (86-1) |
| The button that brings the window to the front | It has the window mark only while the window is open. 「窓をひらく」 is text only. | mock F-ParamMany, F5-PluginAudition |
| The text of a plugin whose window cannot be opened yet | The spec 6 text is split at 「。」 into the first 2 sentences (gray.10) and the rest (gray.8), with a gray.7 line.mark on the left. The rest also wraps at the panel width. The text of a plugin with no window (2 sentences) uses the same box. | user |
| The first text in the input box | For a plugin, the text of the current value (「35 %」). For a built-in effect, the number only (「20.0」), with the unit after the box (「: 1」 in R9-Params). | mock R9-Params |
| Enter on a stepped value | The list of steps opens at the lower right of the row, in the same form as a context menu (with choice marks). | the developers' reading |
| What can be typed | Only smooth values get the input box. Stepped values get the list; on/off values switch. Pressing a value twice works only for smooth values. | spec 3 (86-6) |
| The range in 「レシオは 1〜20 なので、20 : 1 にしました。」 | The range is numbers without units (「1〜20」). The value is written as in the row (「20.0 : 1」; digits as in A-14). The name is the name in the panel (for the ratio, 「おさえる強さ」). | A-14 |
| 「もとの（値）」 when typed text cannot be read | For a built-in effect, the number from the core (`"-24"`) written with the unit and digits of the row (「−24.0 dB」). For a plugin, the text as it came. | the developers' decision |
| A space after plugin names | On the status line, a name given by a plugin (a plugin name or a parameter name) is followed by a space: 「Surge XT の「Macro 1」」, 「Mix は 0 %〜100 % なので」, 「Surge XT が止まりました」. | mock F-ParamMany |
| 「とばす」 in the context menu of an insert | Under 「下へ動かす」, with a choice mark (marked while bypassed) and the key B. Under it, a divider and 「外す Delete」. | mock R9-Inserts |
| Pressing the chosen slot again | For a plugin, the slot is chosen again and its window comes to the front. For a built-in effect, nothing happens. | spec 3 |
| Hover over an insert name | A bypassed slot always shows 「名前（とばしている）」. Other slots show the name only when it is cut with 「…」. | spec 2, spec 3 (86-1) |
| Dragging to reorder inserts | The slot itself follows the pointer (the same as track heads). The drag starts after the pointer moves `space.1`. No gray.7 border at the original place (the same as reordering tracks). | the developers' reading |
| The key B | Works only when an insert is chosen and the mixer or the params panel can be seen. | the developers' reading |
| Enter on a fader, pan or send (spec 3, 86-7) | The value text becomes an input box. For dB it reads 「−3」, 「+2 dB」, 「−∞」; for pan, 「C」, 「L 20」, 「R20」, 「-20」. Text that cannot be read keeps the box open (no status line text, because the spec has none for it). | the developers' reading |
| A minus typed in a number box | In every number box, 「ー」 (the long vowel mark, what a Japanese input gives for the minus key) is read as a minus. | user |
| ← → on a chosen on/off or stepped row (spec 4 "In the parameters: move the value") | → turns an on/off row on and ← turns it off; on a stepped row → is one step up and ← one step down, stopping at the ends. | user |
| Where the 「窓」 list opens | Its right end lines up with the right end of the 「窓」 button. | the developers' reading |
| The order on the right side of the status line | Output, input, windows, buffer, scale. | mock F-ParamMany, spec 3 |
| The 30 Hz of the mixer meters | The left half and the right half of the meters are drawn on alternate frames (so every meter is 30 Hz). A frame in which the scroll or the size changed draws both at once. | spec 3, architecture 7 |
| Right-click on an insert slot | It does not choose the slot (no `SelectInsert`, because that would open a plugin window). The menu rows act on that slot by its `InsertRef`. No choice mark. Right-click on the instrument slot does not choose it either. | the developers' decision |
| The panel after undo | While the panel shows the same item in the same slot (the slot and `PluginView.key`), the search text, the open groups and the scroll stay, even if the row numbers change. Until the new table comes, the earlier table is shown. If a table with different groups (names and counts) comes, only the folding goes back to the start. | the developers' decision |
| The font of names in status line texts | The name holes (`{name}`, `{strip}`, `{track}`, `{effect}`, `{plugin}`, `{param}`, `{target}`, `{order}`) use the same font as the text around them. Number, value and key holes stay in the digit font. Older texts (「1 ピアノ へ録音」) follow the same rule. | mock LA-Mix720, F-ParamMany |

## A-19 Automation texts, typing the tempo, returns and the master

| Where | Rule | Basis |
|---|---|---|
| 「1 ピアノ と 4 パッド の音量は、オートメーションで動いています」 | The wording the owner keeps (`user`). Said once when the mixer opens, only when a volume band is moving some track (not resting). If the summary of bypassed and stopped slots (spec 3, 90) is shown, that comes first and this text is not shown. | the developers' decision |
| Typing the tempo or time signature in the transport, in a song with changes | It changes the value of the point in effect at the play line (the start of the song if there is none). Inside a ramp, the point at the start of that ramp. The status line says which point was changed. | the developers' decision (spec 3: 92-11 to 92-16 stay) |
| Automation of returns A and B and the master | No bands (bands are only under tracks). The 「オートメーションに書く」 mark of return and master inserts has the disabled look. The master has one lane, of its volume (M5, A-29); the returns, the master's pan and the master's inserts have none. | the developers' decision; the master's lane: the owner's request (user) |
| Removing or replacing an effect that has bands, replacing an instrument that has bands | The parameter bands of that slot (or instrument) go away in the same step (undo brings them back). A replaced effect gets a new `InsertId`, so its bands are not kept even for the same kind. Volume, pan, send and mute bands belong to the track and stay (architecture 21-5). | the developers' decision (spec 3, 92-19) |
| "The end of the song" for the last marker (spec 3, Y18) | The end of the last clip, rounded up to the start of a bar. If no clip is after the marker, 4 bars from the marker (the same length as turning on the loop when there is no range). | the developers' decision |
| Choosing a tempo point that is not a ramp, or a time signature flag | 「5 小節目の変更をえらんでいます ・ 120.00」, 「9 小節目の変更をえらんでいます ・ 3/4」 (after the first half of the spec 6 ramp text; `builder`). | the developers' decision |

### The shelf, SF2 and missing things

| Where | Rule | Basis |
|---|---|---|
| When the shelf heading text is shown (spec 6) | Said at the times in spec 6, and kept until the notice from the core changes. Also said when switching between the instrument list and the effect list. | the developers' reading |
| 4 open headings | 「A、B、C と D」. | the developers' reading |
| Many files dragged in, no SF2 | The name area is 「3 つのファイル」, the text is 「SF2 のファイルではないので、足せません。」, and the box is gray.8. | the developers' reading |
| Many files dragged in, 1 SF2 added | 「FluidR3_GM.sf2 を足しました。音色 128 ・ ドラムのキット 9 ・ 1 つは SF2 ではないので、足していません。」 | the developers' reading |
| Many files dragged in, an SF2 cannot be read | It is counted in 「足していません」. If none could be added, the first file that cannot be read is told with 「…読めませんでした」. | the developers' reading |
| The count in 「1 本のトラック」 | When the plugin is not found, the number of tracks that use it as their instrument. When it cannot be loaded, the number of seats that could not be loaded. | the developers' reading |
| An effect that could not be loaded | 「止」 (red border), as for a stopped plugin. Not told on the status line. | the developers' reading |
| The order of telling missing things when a song opens | Sound pack, then SF2, then plugins. Plugins are not told during a scan. | the developers' reading |
| A window could not be opened (spec 3, 91-1) | The params panel is not brought to the front by itself. | the developers' reading |
| Groups inside 「最初から入っているもの」 | They start folded. The groups inside are indented one step, the same as the SF2 families. | mock F5-PluginLoading, the developers' reading |
| After 「〜」 in the keyboard knob text (「MIDI CC 0\|0 〜 15\|129」) | The last name loses its front part, up to the last space of the first name. | spec 3 (the form) |

## A-20 Tempo and time signature changes, markers

| Where | Rule | Basis |
|---|---|---|
| The height 72 of the open band | `size.row` + `size.lane` (24 + 48; the way the mock splits the rows). | mock F6-Tempo |
| A tempo point, 6×6 | The same shape as an automation point (normal gray.10, chosen accent, an accent 1px around a hovered point). | spec 2 |
| The vertical scale of the tempo | The highest tempo is `space.3` from the top, the lowest is `space.3` from the bottom. If all tempos are the same, the middle of the row, at 1.00 per 1px. | mock (96 to 120 is 24px) |
| The line color and the value text | The line is a gray.9 line.hair. The value is at the lower right of the point; the value of the chosen point is accent. | mock |
| The original place of a dragged tempo point | An accent border (the same as automation points). | spec 2 |
| The reading while a point or flag is dragged | Only the position 「9. 2. 0000」 (for tempo, the value text of the point moves with it). | the same as the marker reading |
| A chosen flag | Line accent, background gray.4. | after the marker tag |
| Pressing outside the name box | The box closes and the name does not change. | the developers' reading (the comment in the protocol) |
| 「96.00 ・ 4/4」 on the folded row | The values at the play line. | spec 3 |
| Horizontal zoom of the arrange | The px of one bar is counted with a bar of the time signature at the start of the song (a 3/4 bar is 3/4 of the width of a 4/4 bar). | positions are straight in ticks |
| Deleting the last tempo point when the point before it ramps | The ramp of the point before it (of the head when no point is left) is cleared in the same step; undo brings the point and the ramp back. A point added after it later is then not ramped into without the person asking. | decided by the lead |
| A press on a marker while counting in or recording | Nothing: the marker is not selected and the play line stays, as a click on the ruler then. | decided by the lead |

## A-21 Automation

| Where | Rule | Basis |
|---|---|---|
| The top and bottom of a band | `space.1` is left empty above and below; the larger value is at the top. The range itself follows spec 3 (21-B). | the developers' reading |
| Snapping of added and moved points | The start of a beat. With Shift, ticks. | mock R10-AutoEdit (「+0. 1. 0000」) |
| The lower line of the band heading | Usually 「● 書く」 and 「いま 値 ・ 点 N」; while writing, 「書いています」; for a plugin band whose value cannot be shown, only 「点 N」. | mock |
| The 「オートメーション」 and 「休み もどす」 rows in the mixer | When any track has a volume band, every strip gets the row, so that the heights line up. The text is only for volume bands. Pan and send only get the accent border. | spec 2 (Handle moved by automation), the developers' reading |
| The resting value of a band of a built-in effect (「休み ・ （いまの値）」) | The value is shown only while the params panel shows that slot; otherwise only 「休み」. | the developers' reading |
| Delete | Works on the thing pressed and chosen last (clips, tempo points and flags, markers, automation points). | the developers' decision |
| 「→」 in the reading | No unit before 「→」, the unit after it. A plus dB value has no 「+」. | mock R10-AutoEdit, the fader numbers |
| The step when moving by hand puts a band to rest | The value and the rest go into one step such as 「音量を変える」 (the rest goes only into the song of that step). If the value does not change, it is 1 step 「オートメーションを休ませる」. | architecture 21-11 |
| Moving by hand a band with no points | It does not rest (the band moves nothing). It can be written with 「● 書く」. | the developers' reading |
| Values when a band is deleted | Volume, pan, send, mute and built-in effects stop at the value at the play line. A plugin keeps the value that the band sent last. | the developers' reading |
| The M of a track head under a mute lane | Shows what the mixer's M shows: while the lane moves, its value at the play line; while it rests or a hand holds it, the mute set by hand. | decided by the lead |

## A-22 The undo history band

| Where | Rule | Basis |
|---|---|---|
| Hover over the row of the current step | No 「ここまで戻す」; it stays 「いまここ」. | the developers' reading |
| Hover over or choose the row of an undone step | 「ここまで戻す Enter」 in place of 「やりなおせます」. | mock R10-History |
| The chosen row | Dropped each time the band opens. When the band opens, it scrolls until the current step can be seen (after that, it does not scroll when steps are added). | the developers' reading |
| Esc while the band has focus | Folds the history band, even when the shelf is open. | spec 4 (read before the Esc order of spec 3) |
| When all steps are undone | ↑ chooses step 1. Home has no row to choose. From the band, you cannot go to 「0 手目」. | the developers' reading |

## A-23 Band rows, count-in squares and mp3

| Where | Rule | Basis |
|---|---|---|
| 「▸ パン」「▸ プラグインのパラメータ」 in the band table of spec 3 and in the Y16 rule | Read as the 20-A row 「＋ 帯を足す ▾」, which is newer. | spec 3 (20-A) |
| The squares during the count-in | As many as the metronome clicks in one bar (6/8 has 2, 9/8 has 3, 12/8 has 4, 5/8 has 5, 4/4 has 4). The squares light with the clicks; with 2 clicks and 6 squares, some squares would never light. | the developers' decision (spec 3: 94-2 stays) |
| mp3 in export | Shown (F2), made with `rusty_mp3` 1.2.2 (Apache-2.0, pure Rust). The owner takes it as it sounds (user) and drops the pink-noise part of the F2 acceptance conditions: at 192 kbps pink noise comes back 14.4 dB (44100 Hz) and 13.4 dB (48000 Hz) below the source, not 20 dB (LAME 3.101 gives 13.7 and 12.8 dB on the same signal); a 1 kHz tone comes back more than 60 dB below. The other conditions (the length, odd signals and cancel) hold. The format lists of F8-ExportCheck, F8-ExportClip and R12-Fit show mp3 as drawn. | the owner's decision (C-11), user and user |

## A-24 The owner's choices 35–45 and the sound pack

| Where | Rule | Basis |
|---|---|---|
| The heading of the version 12 rules in spec 3 says that choices 35–45 are not decided yet | The next line, "What the owner chose", is newer: 35 is 35-A, and the others follow the recommendation (36-B, 37-A, 38-B, 39-B, 40-A, 41-A, 42-C, 43-B, 44-A, 45-A). | spec 3 |
| The 44-B form named in 44-A | Read from the 44-B picture of Opt8-PackShow: on the left of the status line, 「音の素材を取りにいっています」, 「38 %」 and a bar, then 「やめる」. | mock Opt8-PackShow |
| Where the spec 6 scene "Fetching the sound pack" is shown (spec 6 still says "the place decided in choice 44") | The 44-A hint band. The one-line spec 6 text is the 2 lines of the band joined: 「音の素材を取りにいっています」 and 「38 % ・ 92 / 240 MB ・ のこり 約 2 分」. The button is 「やめる」. When it moves to the status line, the 44-B form above. | spec 3 (44-A) |
| Texts that are only in the mocks (used as written, with the source `mock:…`) | F8-PackAsk, status line: 「音の素材がまだありません ・ いまはサイン波で鳴ります」. F8-FirstLane, status line while the 「帯」 list of a track head is open: 「2 ベース にオートメーションの帯を足します ・ えらぶと、帯がひらきます」. F8-MultiClip, status line: 「選択 3 クリップ ・ 欄の「音量」に打つと、3 つともその音量になります」. F8-ExportCheck: 「 ・ たしかめています 38 %」 after the status line text 「「書き出し」のダイアログをひらいています」. F8-ExportClip: 「 ・ 0 dB をこえる所があります」 after the same text. F8-PackFail: the 2 lines of the hint band, 「音の素材を取りにいけませんでした」 and 「インターネットにつながっていません ・ 92 / 240 MB まで取ってあります」, with the buttons 「もう一度」「あとで」. R12-Fit: when the small text of the asking band does not fit, only 「取っている間も弾けます」. | the mocks |
| Examples in the F8 pictures | 「音源 31」, 「音源 202」, which rows are 「まだ」 or 「取ってきています」, and the place 「~/.local/share/meloet/音の素材」 in F8-PackSettings are examples. The real numbers and the real place are shown. The 31 names and the group counts on the shelf are the real ones. The folder's real name is `sounds` (spec 3). | the developers' reading; the folder name decided by the owner (user) |
| Sounds made by calculation | 「シンセベース」, 「エレクトロキット」, 「あたたかいパッド」, 「シンセリード」 and 「サイン波」 are made by calculation and always sound. They are not fetched and are never 「まだ」 or 「取ってきています」. The order in which the other sounds are fetched is in spec 3 (45-A). | the developers' reading; the fetch order decided by the owner as it is (user) |
| Two texts for clipping in export | The check row of the dialog uses the 41-A texts of spec 3 (rec 「0 dB をこえる所が 3 か所あります（いちばん大きい所 +1.2 dB）。音が割れます。」 and gray.8 「マスターのフェーダーを下げるか、リミッターの上限を見てください。」). The check row is the only place that tells of clipping (user). How 「3 か所」 is counted is in spec 3 (41-A). | the developers' decision; decided by the owner (user) |
| 「まだの音色」 on the shelf and Y2 | While the pack has not been fetched, or is being fetched, sounds that are not there yet are shown as 45-A rows. "Not shown on the shelf" in Y2 applies only when the fetched pack does not have that sound (for example, an old pack). | the developers' decision |
| 「（何を）」 of history rows whose right column shows the track name (spec 3, 94-6) | 「音源を入れかえる」 also loses the track name: 「グランドピアノ → オルガン」 (not 「1 ピアノ ・ グランドピアノ → オルガン」 of 92-3). Steps whose right column is 「アレンジ」 or 「ミキサー」 (color, volume, pan, send, mute, vocal input) keep the track name. The window row keeps 「プラグインの窓」 twice, as spec 3 (94-6) and spec 6 say. | the developers' decision; the window row decided by the owner as it is (user) |
| The bottom end of the clip gain line (spec 3, 39-B) | The range stays −60 to +12 dB (93-4). The line does not go below the −60 place of the fader scale; 「−∞」 is only the name of the bottom of the scale. | the developers' decision |
| Numbers in "the developers' provisional decisions stay" (spec 3) that also got a text in spec 6 or 41-A (94-27, 36, 44, 46, 51, 53, 75) | The behavior stays; the text is the one in spec 6 or 41-A. | the developers' reading |
| The slim input meter split into left and right (the spec 3 example, and R12-Meters, have no track name and no monitor) | The current form, with the track name, stays (spec 3 says that the developers' form stays). | the developers' reading |
| Texts made by the developers (`builder`) | 「測った数 ・ 12.4 ms」 (spec 3, 94-19), the export status line without 「残り 約 …」 while the time left is not known, and 「実時間で書き出しています（3:02）。」 (spec 6, "Exporting", "Exporting in real time") are in the body. The owner approved them; their tags in `ui/src/text/ja.ts` stay `builder`. | the owner's decision (user) |
| Texts when a recording or a file cannot be written (`msg.vocalsNotRecorded`, `msg.vocalsNotRecordedKeys`, `msg.recordingStoppedDisk`, `msg.recordingStoppedFileFull`, `msg.audioNotCopied`, `builder`) | Spec 6 has no text for these. The files of the vocal tracks cannot be made as a recording starts: 「歌を録れません。作業の場所に書けません。」 (English "Cannot record the vocal. Cannot write to the work place."), said at once, over the recording; a recording with keys goes on with them and says 「歌を録れません。作業の場所に書けません。鍵盤はこのまま録ります。」 ("… The keyboard is still being recorded."), one of vocal tracks alone is stopped. A recording stopped because the disk refused a write: 「ディスクに書けなくなったので、録音を止めました。録れた所までは残しています。」 ("The disk could not be written to, so recording stopped. What was recorded so far is kept."); because a file reached the size a wav file can have: 「音のファイルがいちばん大きい所まで来たので、録音を止めました。録れた所までは残しています。」 ("The audio file reached its largest size, so recording stopped. …"); both said once the take is in. A file that reads and could not be copied into the work place (brought in, or found with 「さがす…」): 「「{file}」を入れられませんでした。作業の場所に書けません。」 ("Could not bring in “{file}”. Cannot write to the work place."). Where the words come from: 「作業の場所に書けません」 `msg.bounceFailedWrite`; 「録音を止めました。録れた所までは残しています。」 `msg.inputLost` (spec 6); 「…ので、録音を止めました」 `msg.recordingStoppedAudioSystem` (spec 6); 「歌」 for what a vocal track records, as `recovery.vocalKept` and `msg.diskTooSlow` (spec 6); 「鍵盤」 as `msg.recordingKeysAndVocal` (spec 6); 「録れ…」 as 「録れた所」; 「ディスク」 as `msg.diskTooSlow`; 「音のファイル」 as `msg.diskTooSlow` and `msg.audioFilesMissing` (spec 6); 「入れる」 as `msg.audioImported` (spec 6). | decided by the lead |
| The question after 「戻さない」 (`SongDialogKind::DeleteRecovery`; `msg.deleteRecoveryFile`, `button.keepRecoveryFile`, `button.deleteRecoveryFile`, `songDialog.deleteRecovery`, `builder`) | Right after 「戻さない」 (which makes its step and its status line text), a song dialog asks 「なおすためのファイルも消しますか？ 消すと、meloet が急に止まったあとに、すてた変更は戻りません。」 ("Delete the recovery file too? If you delete it, the changes you dropped will not come back after meloet stops suddenly."), with 「残す」 ("Keep", Esc) and the bright 「消す」 ("Delete", Enter) at the right end. The heading is the song name, as the other song dialogs; the status line names it 「なおすためのファイル」 ("Recovery file", the term of spec 5) and says 「戻さない」's text again once it is answered. 「消す」 removes the file; undo still brings the changes back, and they are written to a new file as any other change. The question is not a step. An undo back to the saved song asks nothing and leaves the file. | decided by the owner (the question); the words and the dialog name by the lead |
| A song file of a newer meloet (`SongDialogKind::TooNew`; `msg.songTooNew`, `user`) | When a song file to open was saved by a newer meloet (its version is newer than this meloet reads), the song dialog says 「このファイルは、新しい meloet で保存されています。この meloet ではひらけません。」 ("This file was saved by a newer meloet. This meloet cannot open it.") with the bright 「やめる」 alone (Enter and Esc). 「1 つ前を開く」 is not offered. The heading is the file's name, as 「ひらけない曲」; the status line names it 「ひらけない曲」. | decided by the lead with the owner's leave (user) |
| What 「残す」 keeps, and a start that finds two recovery files | The changes dropped with 「戻さない」 are kept in a file of their own until the next save: changes made after are written beside it, not over it, and 「消す」 removes only the kept ones. When meloet stops suddenly after such changes, the next start brings back the newer song with the usual hint; 「戻さない」 on it brings back the kept changes with the same hint (their own date and take count) in place of the question, and a 「戻さない」 after that asks the question as usual. No new wording and no new dialog. | decided by the owner (`user`) |
| Files left out when audio files are brought in (`msg.audioSkipped`, `builder`) | Spec 6 has no text for it. When some of the files chosen or let go of over the window do not read and the others are brought in (`StatusMessage::AudioImported` with `skipped` above 0), the text of 「入れました」 is followed by 「{skipped} 個は読めませんでした。」 (English "{skipped} file could not be read." / "{skipped} files could not be read."): 「ドラム.wav を入れました（6 歌 ・ 5. 1. 0000）。2 個は読めませんでした。」. With none left out, nothing is added. | decided by the owner (the person is told how many were left out) and by the lead (the text) |

## A-25 Pasting notes

| Where | Rule | Basis |
|---|---|---|
| Pasted notes that go outside the clip | Now in the body (spec 3, 82; the owner's decision, user): the clip grows in whole bars. | the owner's decision |
| Mod V and 「編集 ▸ 貼りつけ」 | Paste what was copied or cut last. If that was notes and the piano roll is open with a clip shown, the notes go into that clip even when the keys point at the arrange. If it was clips, clips are pasted. The 「貼りつけ」 of a context menu pastes the kind of the place that was pressed. | the developers' reading |
| Where Mod V puts notes | At the play line (snapped to the grid) when the play line is inside the shown clip; otherwise at the start of that clip. | the developers' reading |

## A-26 Keyboard buttons and the fader

| Where | Rule | Basis |
|---|---|---|
| CC 123 and CC 121 while recording | The messages themselves are not recorded, but the key-ups, pitch bend centre, modulation 0 and sustain up that they cause go the same way as played keys, so a take never keeps a note or the pedal held down. | the developers' reading |
| The fader after the volume changed somewhere else | When the selected track's volume is changed on the screen or by undo, the fader waits again until it passes the new volume. | the developers' reading |
| The fader when it moves on another track before resting | The step of the earlier track is made first. | the developers' reading |
| Two keyboards with faders | Their fader values are not kept apart; picking up is shared. | the developers' provisional form |
| Picking up on a track with automation | The fader is compared with the volume set by hand, not with the value the automation plays. | the developers' provisional form |
| The second and later ports of a device | Every port after the lowest one is a button port, also on a sound card with two MIDI inputs: notes 86–100 there work as buttons, other notes are not used. | the developers' reading |
| A keyboard pulled out while the song plays | Only what the keyboards held is let go: their keys and their pedal on the track the keys sound on, with the bend and the modulation back to rest. The song's own notes keep sounding, on that track and on every other. | the owner's decision |

## A-27 Details of the P10 mocks

| Where | Rule | Basis |
|---|---|---|
| 「重ねる」 while recording | Stays accent (the ● is rec), as in P10-Overdub. No key and no row in the menu bar for now. When the transport is narrow, the other folding parts fold first and 「重ねる」 leaves last, into the overflow part (`TRANSPORT_ORDER` in `ui/src/features/transport/transportFit.ts`). | the developers' decision |
| Overdub where no clip is | Recording starts a new clip, as without 「重ねる」. The take tag of the piano roll does not change. | the developers' decision |
| The chord stamp | The shadow before pressing is a 1px accent border. The list shows the notes of each shape with C as the root. Shape names are the usual symbols (7, M7, m7, sus4, dim, aug). Changing to another tool keeps the shape. No key for now. | the developers' decision |
| The chord table | Pressing a chord and then a row with the draw tool puts the chord with its root on the nearest row of that note name. Degrees (Ⅰ, Ⅱm …) are not shown. In a minor key the list starts from the tonic (Am, Bdim, C, Dm, Em, F, G). The table chord and the stamp shape share one choice: the last one chosen. A chord sounds while it is pressed. | the developers' decision |
| The clip name box | It fills the name strip and grows to the right with a long name (spec 1 has no name for the 120 of the mock). Pressing outside decides, the same as the track name box. In the params panel, the 「選んだクリップ」 label is hidden while typing. | the developers' decision (P10-ClipName) |
| Joining with another clip between | When a clip that is not chosen lies between the chosen ones, nothing is joined, and the rows 「つなげる」 and 「クリップをつなげる」 are disabled. | the developers' decision |
| Notes hidden by a shortened clip, when joining | Only the notes inside each clip's range are joined; a note that goes past a clip's end is cut there. | the developers' decision |
| 「AI とつなぐ」 | No status line text and no 「切る」 button: turning it off closes the port and cuts the AI. How to set up the AI app (starting `meloet-mcp`) is told in the user guide, not on this screen. Remembered as a meloet setting, not in the song. | the developers' decision |
| Chord help on a drum track | The ▾ of the draw tool and the chord table are disabled in the drum piano roll. | the developers' decision |
| Overdub in loop recording | Every pass that has notes is one undoable step 「録音」, so its notes sound from the next pass on, and undo takes away the last pass. | the developers' decision |
| Lines of the CC lanes (themes) | The CC lanes use the same line names as the piano roll (bar `color.line.bar`, beat `color.line.beat`, fine `color.line.grid`), one step stronger than the mock R3-Lanes, so lines read the same in every lane and theme. | the developers' decision (the owner chose line-only names) |
| Off borders of M / S / ● (themes) | Spec 2 says "normal border gray.6", spec 1's Contrast table puts the M, S, ● toggles on gray.5. The toggles keep gray.5, so accent and rec stay 3:1 against the off border after gray.6 got stronger in the dark themes. | the developers' reading |
| Lines under track rows (themes) | `color.line.thin`, not `color.line.row`: they were gray.5, and line.row would make them weaker than before. | the developers' decision |

## A-28 The AI link

| Where | Rule | Basis |
|---|---|---|
| Key names of an LV2 plugin (midnam) | Read when the plugin is loaded, when its state is restored, and when the plugin says they changed (the midnam update feature is offered; DrumGizmo names its keys only once its kit is read, after the load). The plugin host tells them to the core unasked; the AI link's `get_key_names` and the drum piano roll read the same kept names. A plugin instrument that names at least one key gets the drum piano roll, its named keys as rows in the order of an SF2 kit's rows. | the owner's decision (architecture 24-16 E) |
| Measuring a muted track with `ignore_mute` | Only the mute button is ignored, for the track measured alone; a moving mute lane is still followed, and the mix keeps the song's mutes. The song does not change. | the developers' decision (architecture 24-16 D) |
| A recalled mute set and a moving mute lane | When a recall changes the mute of a track that has a moving mute lane, the lane is rested in the same step, as pressing M does; tracks whose mute does not change keep their lane as it is. | the developers' decision (architecture 24-16 F) |
| Solo in a mute set | A set remembers solo and a recall sets it, but solo is not part of the step (as solo is never a step): undo does not bring the old solo back. | the developers' decision (architecture 24-16 F) |
| The history row of a whole plugin state put by the AI link (`set_plugin_state`, `set_plugin_state_text`, `load_preset`, the Surge XT tools) | One step with the row 「プラグインの窓」 (`StepKind::PluginWindow`), as a change made in the plugin's window; no new wording. | the developers' decision (architecture 24-16 G); decided by the owner as it is (user) |
| The history row of several parameters of one plugin set at once by the AI link (`set_params`) | One step with the row of the first parameter (`SetPluginParam`); the model has no step name for "several parameters". | the developers' decision (architecture 24-16 H); decided by the owner as it is (user) |
| `set_mute` by the AI link while the song plays with 「● 書く」 on and the mute lane armed | Does what the person's mute button does then (a point in the lane, the track's own mute unchanged); the answer says so (`wrote_mute_lane: true`, `muted`) instead of a plain "Done". | the lead's decision |

## A-29 Playing, editing, mixing and export tools (the owner's request)

The rules are in spec 3, "Playing, editing, mixing and export tools"; how each is built is architecture chapter 25 (25-4 to 25-36). Below: what the developers decided where the request said nothing, what they changed from it and why, and every text they made up. Wording with the source `builder` was approved by the owner (the tags in `ui/src/text/ja.ts` stay `builder`); everything else is `user` from the request. In "Basis", "the lead" is the developers' lead.

### Rules shared by the features

| Where | Rule | Basis |
|---|---|---|
| Measurements | Three results at the edge are accepted by the owner as measured: P2's scrolling (+2.3 ms at p95 over a pass mark of 2 ms; zoom +2.0), M3's whole-window paints with the mixer open and every strip sounding (8 of 91), and the export 0.7 to 1.0 s longer from F1's loudness check. | the developers' decision (the lead); the three results accepted by the owner (user) |
| A new control in a full row (P2, R1; also R2, E2, E7) | A control added for these features never pushes out a part the spec and the mocks already show: it takes only room that is left, and it is the first thing to hide. So at 1280 px wide the button 「さっきのを残す」 is in the top band's overflow part, and the label of 「ほかのトラックも見る」 shows only when the tool row has room (the feature stays reachable: the ▾ list, Shift R and the menu). In pictures at 1280×720, 「さっきのを残す」, 「アルペジオ ▾」 and 「キーで弾く」 are in the overflow parts (board LA-Rows1280) and the bars of E7 are not shown. | the developers' decision (the lead); for P2 and R1 decided by the owner as it is (user) |
| `ebur128` and FTZ (F1, M3) | Accepted: the crate sets FTZ only inside its own call, on threads that are not the audio thread (the export job, the analysis thread), and restores it; architecture 19-2 has the exception. | the developers' decision (the lead) |
| Order of the new rows of 「表示」 | The menu ends 「テーマ ▸」, 「鳴っている音を光らせる」, 「音の動きを見せる」, with no separator. | the developers' decision |

### G1 The key list and the user guide

| Where | Rule | Basis |
|---|---|---|
| Edit keys in the key list | The groups have no 「編集」. Cut, copy, paste, duplicate, select all and Delete work on the arrange or the piano roll, whichever was pressed last, so they are listed under both 「アレンジ」 and 「ピアノロール」; undo and redo under 「曲とファイル」. | the developers' reading |
| Where the other keys went | Esc, the shelf and the history band keys: 「帯」. Markers, the tempo box, drags: 「アレンジ」. Note list Enter / Tab: 「ピアノロール」. Fader / pan / send keys and the parameters panel: 「ミキサー」. Zoom, screen scale, vertical zoom, F10, Tab: 「表示」. The output chooser's ↑ ↓ Enter are not listed (its own hint says them). | the developers' decision |
| Rows that join two menu rows | Joined with 「 ／ 」 (from the request's picture 「再生 ／ 止める」): 「次のテイク ／ 前のテイク」, 「横に拡大 ／ 横に縮小」, 「縦に拡大 ／ 縦に縮小」; keys the same way (「T ／ Shift T」). | the developers' reading |
| Q | Listed as 「クオンタイズをかけなおす」 as in the request's picture; the menu row stays 「クオンタイズ」. | the request's picture |
| The link and the filter box | The link is accent text in the foot, not a button; the filter box is a row of its own under the heading (as About's second page), not in the heading. | the developers' decision |
| Wording made up (`keyList.*`, `builder`), rows of the key list | 「ひとつ戻る ／ 閉じる」, 「メニューバーへ」, 「次のボタンや欄へ ／ 前へ」, 「トラック ／ クリップの名前を変える」, 「道具：選ぶ ／ 書く ／ 消す」, 「ノートを半音 ／ 1 オクターブ動かす」, 「ノートをグリッド 1 つ動かす」, 「ノートの一覧：欄に打ちこむ ／ 右の欄へ」, 「複製しながら動かす」, 「グリッドに合わせずに動かす」, 「ドラッグをやめて元に戻す」, 「マーカーを足す」, 「次のマーカーへ ／ 前のマーカーへ」, 「マーカーの名前を変える」, 「選んだ点 ／ マーカーを消す」, 「テンポ ／ 拍子の箱で 1 ／ 10 ずつ変える」, 「棚：上 ／ 下の行を選ぶ」, 「棚：選んだ音を入れる」, 「棚：サンプルを鳴らす ／ 止める」, 「棚：お気に入りの印」, 「履歴：上 ／ 下の行を選ぶ」, 「履歴：いまのステップへ」, 「履歴：ここまで戻す」, 「選んだインサートをとばす ／ 戻す」, 「選んだインサートを外す」, 「フェーダー ／ センドを動かす（細かく）」, 「パンを動かす（大きく）」, 「フェーダー ／ パン ／ センドを最初の値に戻す」, 「フェーダー ／ パン ／ センドに値を打ちこむ」, 「パラメータ：上 ／ 下の行を選ぶ」, 「パラメータ：値を動かす（細かく）」, 「パラメータ：値を打ちこむ」, 「パラメータ：さがす箱へ」 (33 rows). Other rows reuse the menu wording. | builder; approved by the owner (user) |
| Two more rows (`keyList.metronome`, `keyList.closeExported`, `builder`) | Spec 4 lists two key rows the table lacked. 「再生と録音」: 「メトロノーム：音量を動かす ／ テンポを手拍子で」 (English "Metronome: move the volume / tap the tempo"), keys 「← → ／ Space Enter」. 「曲とファイル」: 「「書き出しました」を閉じる」 (English "Close “Exported”"), keys 「Esc ／ Enter」. Where the words come from: 「メトロノーム」 `menu.metronome`; 「音量」 `metronome.volume`; 「…を動かす」 the verb of `keyList.fader`; 「テンポを手拍子で」 `metronome.tapRow` (the owner's wording of that row); the 「名前：…」 form of `keyList.shelfSample`; 「書き出しました」 `exported.title`; 「閉じる」 `button.close` (spec 6) and `keyList.back`; spec 4 itself ("Close 「書き出しました」"). | decided by the lead |

### A3 Duplicating a track

| Where | Rule | Basis |
|---|---|---|
| The copy's name | The base is the name without a trailing " N" when N is a number the naming rule makes (2 or more, no leading 0); then the smallest free number from 2. The copy always has a number: 「リード 1」 → 「リード 1 2」, 「リード 02」 → 「リード 02 2」. | the developers' decision |
| ● of a vocal copy | "Not copied" is read as "the source's ● does not carry over"; the copy gets its ● because it is selected (24-C). A source that was armed stays armed, so R records the same input to both. | the developers' reading |
| Monitor, mute sets | The monitor is not copied (session only). The copy is in no mute set, as any track added later. | the developers' decision |
| Plugin state | The plugins are asked for their state first and the copy gets it in the same step (the request said to copy the state object); reason: architecture 25-6. A plugin that is loading, failed, stopped or missing: the copy has the song's state. | the developers' decision (changed from the request) |
| The menu row at 1024 tracks | Usable; core answers on the status line. Every way of adding a track says `TooManyTracks` (user): 「トラックを複製」, 「音のクリップにする」, 「パターンを置く」, the shelf's new track (the row stays auditioned, so a track can be deleted and the row confirmed), 「＋ 歌のトラック」, audio files brought in onto a new track (nothing goes in; over a vocal track they still go in), and the AI link's tracks (the AI gets its refusal and the status line says it too). | user; the details the developers' decision |
| Wording | 「トラックは 1024 本までなので、これ以上足せません。」 (`msg.tooManyTracks`, status line). | builder |

### A5 Recently opened songs

| Where | Rule | Basis |
|---|---|---|
| 「曲の名前」 | The song file's name without `.meloet` (the name inside the file would need every file read; normally the same). | the developers' reading; decided by the owner as it is (user) |
| 「場所」 | The folder that holds the file, `~` for home, with a final `/`. | the developers' reading |
| The song open now, files that do not read | Choosing the song open now does nothing (no reload). A gone file is found when the read fails, after the unsaved-changes question. A file that is there but broken stays in the list. 「一覧を消す」 can be used while recording. | the developers' decision |

### R3 Metronome settings and tap tempo

| Where | Rule | Basis |
|---|---|---|
| The window's look | Rows `size.toolbar` high, `space.3` left and right, a `line.row` line below; the label left (gray.8; the first row in the name look), buttons right; at least `part.list.width` wide; gray.3 on a gray.8 border; a chosen choice has the transport buttons' on look. | the developers' decision (the mock gives only the rows) |
| The volume bar | The bar of a parameter row (spec 2), not the meter-like bar of the mock (it is a value the person moves). Whole dB; typed values rounded and put into range; no plus sign (「3 dB」). | the developers' decision |
| Texts | The first row says 「オン」 when on and 「オフ」 when off. Before two taps the tempo is 「—」. 「この速さにする」 sits on the tap row right of the tempo found; after it the taps start again and the tempo goes back to 「—」. | the developers' decision |
| Taps | "The last 8" is the last 8 taps (7 gaps); "2 seconds apart" is a gap of 2000 ms or more (a tap earlier than the one before also starts again). | the developers' reading |
| The count-in row | Shown in the window while the count-in button is hidden (spec 3: the count-in then lives in the ▾). The ▾'s name for screen readers is 「メトロノーム」, or 「メトロノームとカウントイン」 then. | the developers' reading |
| The sounds | Choosing a sound does not play it; it is heard on the next click. 「カチ」 and 「カウベル」 were designed by the developers (numbers in architecture 25-8); heard by the owner and good as it is, and a chosen sound is still not played at once. | the developers' decision; decided by the owner as it is (user) |
| Wording | `metronome.tapNone` 「—」 (as `inspector.scaleNone`). | builder |

### P1 Scale highlight and nine scales

The scale colors are in "Piano roll and top band" at the end.

### P3 Velocity and length tools

| Where | Rule | Basis |
|---|---|---|
| First values of 「だんだん」 | 40 and 110 (the request's picture; the text gives none). | the request's picture |
| Out of range | Put at the nearest end, and the status line says so for every box (`ValueField::Percent`, `Amount`, `Velocity`), as the other number boxes do. A text that does not read (empty too) keeps the box red and the status line says 「…は数字で打ちます。もとの … のままです。」 with the value last used. | user |
| Box values | Kept while the panel is shown (tool settings, not of the selection); not saved. The notices are said also when no note changed, with no step (as 「そろえる」). | the developers' decision |
| Wording (status line) | 「{count} ノートのベロシティに {percent} % をかけました。」, 「{count} ノートのベロシティを {from} から {to} へだんだん変えました。」, 「{count} ノートのベロシティを ± {amount} でばらつかせました。」, 「{count} ノートを次の音までのばしました。」 | builder |

### P6 Chord progressions

| Where | Rule | Basis |
|---|---|---|
| Which major the degrees are read in | Minor, harmonic minor and melodic minor in their relative major (+3). **Dorian and Mixolydian in the major scale with the same notes** (Dorian +10, Mixolydian +5): reading them by "minor-like +3 / major-like +0" gave D Dorian a B♭ chord and G Mixolydian chords of D major, outside the scale. Pentatonics and blues through their parent. | the developers' decision (the lead, reading 「平行調」) |
| The clip's first bar | When the clip does not start on a bar line: the first bar whose head is inside the clip (no growth to the front). | the developers' reading |
| No clip shown | The chords go from the play line's bar onto the play-target track (as the write tool does). | the developers' decision |
| Chords left out | Not said on the status line (「書けませんでした」 would be wrong when some were written). | the developers' decision |
| Sounds and names | ▶ plays at C4..B4 (as the chord row), placing is at C3..B3 (the request). Chord names as the chord row's. The chosen row starts at 「王道」 each time. The play line is the position of the last state (not the moving line while playing). | the developers' decision |
| The rows (builder) | Degrees in the major key (`b` a lowered degree; `M7` major seventh, `7` seventh, `m7` minor seventh, `°` diminished). 「定番」: 「王道」 IV V iii vi, 「カノン」 I V vi iii IV I IV V, 「小室」 vi IV V I, 「循環」 I vi ii V (the Japanese 循環コード is 1-6-2-5), 「ポップ」 I V vi IV, 「切ない」 vi V IV V. 「ほかにも」: 「50 年代」 I vi IV V, 「マイナーから」 vi IV I V, 「のぼって着地」 IV V vi I, 「逆循環」 ii V I vi, 「スリーコード」 I IV V IV, 「5 度めぐり」 I IV vii° iii vi ii V I. 「セブンス」: 「王道（セブンス）」 IVM7 V7 iiim7 vim7, 「丸サ」 IVM7 III7 vim7 I7, 「ツー ・ ファイブ ・ ワン」 iim7 V7 IM7 IM7, 「循環（セブンス）」 IM7 vim7 iim7 V7, 「12 小節ブルース」 I7 I7 I7 I7 IV7 IV7 I7 I7 V7 IV7 I7 I7. 「ロック ・ マイナー」: 「ロックの ♭VII」 I bVII IV I, 「♭VI ・ ♭VII ・ I」 I bVI bVII I, 「アンダルシア」 vi V IV III, 「マイナーの 5 度」 vi ii V I. Chord names: 「FM7」, 「E7」, 「Am7」 as the chord shapes of the draw tool. | the developers' decision (user: the developers choose, the owner checks after) |
| 「コモン・トーン」 (user) | The root: one note from C3 to B3. Above it, all the chord's notes (3 or 4) in close position (less than an octave from lowest to highest), the lowest between G3 and G4 and above the root note. The first chord: the voicing whose lowest note is nearest to C4 (a tie: the lower). Each next chord: the voicing with the least movement, the sum of semitones over the voices paired in order from the bottom (between 3 and 4 notes, the pairing that costs least, each voice used); a tie: the lowest note nearer to C4, then the lower. Notes shared with the chord before stay when the window allows (they cost nothing). The window keeps a long progression from drifting. | the research (Berklee, Tymoczko, tonal.js); the numbers the developers' decision |
| ▶ with 「コモン・トーン」 | Plays the placed notes, root included. | the developers' decision |

### A9 Reverse and normalize

| Where | Rule | Basis |
|---|---|---|
| "The range the shown take uses" | The frames the clip plays from its start to its end (not the whole take); a cut or trimmed clip is measured and reversed only where it sounds. Normalize measures the file's samples, not what pitch, stretch or fades make of them. | the developers' reading |
| Silent and limited together | When one normalize has both, the status line says the silent one. | the developers' decision |
| A take whose tempo changes, on a clip that does not follow | Its backwards take has no tempo (「—」). | the developers' decision |
| Files that cannot be read or written | The rows are not disabled for a clip whose file is missing (Rust passes it over). A file that cannot be read, or a reverse that cannot be written, leaves that clip as it is and the status line says so (`clipWorkFailed`), before the silent / limited / tempo lines; the other clips of the same press are done. A clip that changed meanwhile is not counted. A reverse also fails (and is counted) for a clip that plays only silence past the file's end, or a decoded file whose rate is not the song's. | user; the details the developers' decision |
| mp3, ogg, flac | Reversed into a 32-bit float wav; a wav keeps its own kind of samples. | the developers' decision |
| aiff | As mp3, ogg and flac: decoded, so reversed into a 32-bit float wav. | the developers' decision |
| With a comp | Both rows are disabled with a reason, and Rust passes such a clip by (see A8). | the developers' decision (A8) |
| Wording (status line) | 「{count} つのクリップは、いちばん大きい音を −1.0 dB にできませんでした（クリップの音量は −60 〜 +12 dB まで）。」, 「{count} つのクリップは音がないので、そのままにしました。」, 「{count} つのクリップは、もとの音のテンポが途中で変わるので、「曲のテンポについていく」をオフにしました。」 | builder |
| Wording (status line) | 「{count} つのクリップは、音のファイルを読めないか書けないので、そのままにしました。」 (`msg.clipWorkFailed`; one sentence for both, as the shape is one; English "The audio file of {count} clip could not be read or written, so it was left as it is." / "The audio files of {count} clips …"). | builder (the owner left the wording to the developers) |

### F1 Loudness of the export

| Where | Rule | Basis |
|---|---|---|
| The mock's texts | The mock's 「いちばん大きい所 −3.2 dBTP」 is the request's 「トゥルーピーク」; the mock's 「。音割れはありません」 after the result is not used. The mock's numbers would pass −1 dBTP; the fake scenes use numbers that keep the rule. | the request's text |
| Place of the lines | The loudness line after the peak line and its clipping lines, the result line right under it; the row 「音の大きさ」 after 「形」, before 「保存する所」. | the mock |
| Numbers | One decimal with 「−」; a loudness not measured is 「−∞」 when the check is done and 「—」 while it counts; a true peak above 0 has 「+」. A gain that rounds to 0 reads 「合わせると 0.0 dB 大きくなります」. | the developers' decision |
| Before the check ends | 「公開先に合わせる」 can be chosen (whether it can be matched is not known yet). The dialog shows what will happen, not the kept choice. | the developers' decision |
| Clipping lines with matching | With 「公開先に合わせる」 in force there are no clipping lines (the file is at −1 dBTP or lower); the peak line still shows the peak as it plays. | the developers' decision |
| `Done`'s numbers | The measured numbers plus the gain, not measured again after a rate conversion (a few tenths of a dB off at another rate). | the developers' decision |
| Wording | 「ここまでの大きさ {lufs} LUFS ・ トゥルーピーク {peak} dBTP」 (the check while counting), 「合わせると {db} dB 小さくなります」 (the request gives only the louder sentence). | builder |
| Writing over files that are there already | 「書き出す」 asks first, whatever the way the name came: the usual place and the song's name, a format changed after the place was picked, a file that came after picking, each file of 「トラックごと」, MIDI too. The dialog stays; the question is a `color.rec` line at the end of 「書き出す前のたしかめ」 (under MIDI, alone where that part would be), and the button becomes 「このまま書き出す」, not bright, as for clipping. 「このまま書き出す」 and Enter write over; 「やめる」, Esc and also 「閉じる」 take only the question away; any choice or 「えらぶ…」 takes it away too. One file is named, two or more are counted. The file the PC's save window asked about when it was picked is not asked about again, for the next 「書き出す」 only. When it clips too, the check is seen first (it is there before the press), then the question. | the owner's decision; the form decided by the lead; 「閉じる」 and "the next only" the developers' reading |
| Wording | 「「{file}」はもうあります。上書きします。」 "“{file}” is already there. It will be replaced."; 「同じ名前のファイルが {count} 個もうあります。上書きします。」 "{count} files with the same names are already there. They will be replaced." Made from 「「{name}」はもうあります」 and 「上書き」. | builder |

### E9 「書き出しました」

| Where | Rule | Basis |
|---|---|---|
| How it closes | Core holds it: 「閉じる」, Esc and Enter close it, and so does any other command (as the status line's 「書き出しました」 goes). Keeping it open while the person plays would need a new shape. | the developers' decision |
| Sizes | The waveform is `size.overview` high (40 at 100 %; the mock's 36 is not a named value), bars centred; the dialog is `part.dialog.width` (the mock's 420 is a picture width); padding space.3 / space.4; space.2 above the waveform and the loudness line. 「閉じる」 is the bright button with 「Enter」. | the developers' decision |
| Numbers | One decimal with 「−」, 「+」 above 0; 「−∞ LUFS」 when there is a true peak but no loudness; no loudness line for silence; seconds cut off. | the developers' decision |
| Wording | 「{seconds} 秒」 (`exported.lengthSeconds`, a file under a minute, instead of 「0 分 45 秒」). | builder |

### D1 The notice of a new version

| Where | Rule | Basis |
|---|---|---|
| 「止まっているとき」 | The song is not moving: playing also waits, not only the count-in and recording. | the developers' reading; decided by the owner as it is (user) |
| "At most once a run" | It stays while stopped until 「あとで」 or 「ページをひらく」, or until the song is started after it was shown; it does not come back in that run. | the developers' reading |
| Once a day | 24 hours since the last look (as the sound pack's catalog look), not the calendar day. | the developers' decision |
| Turning it off | Hides what was found; an answer that comes while off is kept; on again later in the run shows it again (in 「meloet について」, and in the status line unless it was put away), or looks once if it has not looked yet. With the development hooks nothing is remembered. | the developers' decision; what was found is kept for the run, decided by the lead |
| Order in the status line | After every notice, before 「鍵盤をさがしています」 and the keyboard / chooser lines (else a person without a keyboard would never see it). | the developers' decision |
| 「meloet について」 | The line sits under 「バージョン」 in the value column with an empty label, gray.10, no button. | the developers' decision |
| Wording | 「オン」, 「オフ」 of the settings row (the words of 「AI とつなぐ」). | the developers' decision (user tag, the neighbours' words) |

### R1 Keeping what was just played

| Where | Rule | Basis |
|---|---|---|
| Runs that end without play / stop | A jump while playing, 「再生」 while playing and a change of the loop while playing also close the phrase (one line of positions and one loop per phrase). | the developers' decision |
| A key near a start | Belongs to the run the engine read it in; a key pressed in the few ms between the play command and its first heard frame lands just before the start, like a pickup. Keys read in the same block as a stop belong to the stopped run and start a new phrase. | the developers' decision |
| "Nothing held" | Keys and CC 64 (≥ 64 is down); two bars at the tempo and meter of the play line when the key arrives. | the developers' reading |
| The head of a phrase | A phrase starts at a key press; controller values before it are written at the head of the take (a pedal pressed before the first chord holds it). Overflow drops whole notes from the old side. | the developers' decision |
| The clip's end, overdub, unplugging | The bar line at or after the end. 「重ねる」 is read when the button is pressed. Keys held when the keyboard is pulled out end at that moment. | the developers' decision |
| The button | Lit while something can be kept, `aria-disabled` otherwise, no key shown on it. A click while disabled sends nothing; Shift R always sends (so 「残せる演奏がありません」 can be said). It hides first (see "Rules shared by the features"). | the developers' decision |
| Not built | The request picture's status line 「さっき弾いた 2 小節ぶん（ノート 14）を残せます」: the text does not ask for it and there is no shape for it. | the request's text |
| Shift R | No clash with another key. | the developers' check |
| Keys while the shelf auditions | Not in the phrase (they sound another instrument): a key pressed then closes the phrase and starts none; letting go of a key held from before still goes in. | decided by the lead |

### R2 Playing with the PC keyboard

| Where | Rule | Basis |
|---|---|---|
| Shift + a letter | Shift is a modifier, so Shift R, Shift M, Shift S, Shift T work while it is on, and Shift + A plays nothing; Ctrl, Alt and Meta the same. Digits are the row's and the number pad's. | the developers' reading |
| Octave | Z at C0 and X at C7 do nothing (still not a shortcut). The octave is kept while meloet runs (also off and on), C3 at first. | the developers' decision |
| The 「音が出ました」 hint | Not put away by the PC keyboard's keys (they are a keyboard). | the developers' reading |
| Input method | `isComposing` keys and keys whose `key` is `Process` are neither notes nor shortcuts, and their default is left to the input method. | the developers' decision |
| Notices, time limit, names | A typed key does not put a notice away (a MIDI key does not either); the switch does. Times older than 250 ms are taken as now. Rust sends the PC keyboard with an empty name; the screen names it 「パソコンのキーボード」. | the developers' decision |
| Where the switch is | Right of the keyboard's name (the request's picture), only in room left over (see "Rules shared by the features"). | the developers' decision; decided by the owner as it is (user) |
| The menu row | The last row of 「再生」, with Mod K and a check while on. | the developers' decision |
| Not built from the request's picture | 「Z ／ X で上下 ・ Esc でやめる」 next to the octave, the line under the keys and the picture of the 13 keys (the status line says the same; the text asks only for the switch and the octave). | the request's text |
| Turned on with no output chosen | The output chooser comes up (it counts as a keyboard); keys do not sound until an output is open. | the developers' reading |
| Wording | 「日本語入力がオンだと鳴りません」 (`msg.typedKeysIme`), joined to the request's status text with 「 ・ 」 so that text stays as written. | builder |

### P2 Other tracks' notes, faintly

| Where | Rule | Basis |
|---|---|---|
| Toggle and ▾ | 「ほかのトラックも見る ▾」 is read as the existing toggle + ▾ form: the label is the toggle, the ▾ a button of its own. Placed right after the spacer, before the tools. The chosen track names in the request's picture are not shown. | the developers' reading |
| Folded form | Made up: only the ▾, whose list starts with the switch row. The list is a check list (stays open after a pick). | the developers' decision |
| What is kept | `hidden` (tracks taken off), so a track added later is shown; forgotten with another song; on / off kept. A disabled ▾ when there is nothing to offer; the toggle stays usable. | the developers' decision |
| The 20 000 limit | Counted from the play line when the picture is made. Audio clips on a keys track are skipped. | the developers' decision |
| Wording | 「見せるトラック」 (the ▾'s name and the list heading), 「ドラムのトラックでは、ほかのトラックは見られません。」 (the tip on drum rows). | builder |

### E1 Sounding notes light up

| Where | Rule | Basis |
|---|---|---|
| Look | The note's face in the track color with the 2 px gray.10 edge kept, as a selected note keeps it (the request's picture fills the whole note). A lit note covers the selection's accent while it sounds. | the developers' reading |
| Drum rows | The square lights while its note sounds (the note's own length). | the developers' decision |
| Mute, count-in, recording, drags | Only the mute button and solo count (a mute lane is not read). Not lit in the count-in. Nothing lights while the clip being recorded is shown; recording on another track lights the shown clip. Not lit while notes are dragged. | the developers' reading |
| The box and the cap | The lit box is the note area's full height (chapter 7 rule), and the cap is a width (15 % of the window's area over the note area's height) with a two-frame change, in place of the request's "32 notes at most": the cost is set by the width, not by the count. Reasoned, not measured; the cap stays. | the developers' decision; accepted by the owner (user) |
| The box stays put (after measuring) | The canvas box is not as wide as the lit notes: a new one leaves one to two steps of 32 px to their right and stays while they stay inside it, so most changes only draw the canvas again (no layout, no new size, fewer changed rectangles). Not visible. The lit notes and the cap are as above; the count is not narrowed, and the setting stays on at first (measurements, "E1 after the fix"). | the developers' decision |
| The menu row's place | In 「表示」, right before E7's row (the last). | the developers' decision |
| The measuring tool | `tools/measure/webkit-damage.sh` stops gdb only at paints; `--per-rect` stops at every rectangle. Without the changed rectangles a whole-window paint is read as one painted rectangle of 500 000 px or more (`--whole-px`; about half of 1280 × 800, a quarter of 1920 × 1080). | user; the size the developers' decision |

### P4 Drum patterns

The patterns are in the piano roll, not on the shelf (user).

| Where | Rule | Basis |
|---|---|---|
| Drum track | The roll shows drum rows: a kit of meloet, an SF2 drum kit, or a plugin instrument that names its keys (LV2 midnam). The notes are written on the General MIDI keys (`DrumPiece::note`). On an SF2 kit or a plugin, notes on keys the kit does not have (its rows) are left out and counted on the status line; with every note left out nothing is written and no step is made. ▶ on a plugin plays the studio kit (the sample player cannot play a plugin). | user (plugins, keys it does not have); the SF2 part and ▶ the developers' decision |
| Where it goes | As 「進行から並べる」: the first bar is the play line's bar inside the shown clip, else the clip's first bar whose head is inside it; with no clip, the play line's bar on the play-target track. Every bar the pattern covers must be 4/4. A note on the same key and start as one there is written once. | user (into the shown clip); the details the developers' reading |
| After placing | The play line goes to the head of the bar after the pattern; the list stays open and the chosen row stays. | the developers' decision |
| What the list shows | No search box, stars or time. The headings start open; the list scrolls past its height. The tempo of ▶ is the one at the bar where it would be placed. ▶ does not choose the row. | the developers' decision (the shelf's list, kept) |
| The patterns | Written by the developers from the research (which drum where, velocities), checked by rules in a data test. Grooves tied to one recording (the Amen break, Funky Drummer, the Purdie shuffle) are not copied; generic forms of their style are given. | the developers' decision (user: the developers choose, the owner checks after) |
| Wording | 「パターン ▾」, 「パターンはドラムのトラックで使えます。」, 「▶ で聞く ・ Enter で置く」, 「置く」, 「{count} つの音は、この音源にないキーなので書きませんでした。」, the headings and names below. | builder (the owner checks after) |

The rows (ids in `tools/patterns/drums.json`; 1 bar unless said):

| Heading | Rows |
|---|---|
| 「基本」 (`basic`) | 「8 ビート」, 「8 ビート（ハイハット開き）」, 「16 ビート」, 「4 つ打ち」, 「シャッフル」, 「ハーフタイム」, 「ライドで 8 ビート」, 「バラード」 |
| 「ロック ・ ポップ」 (`rockPop`) | 「ゆったりロック」 `slowRock`, 「パンク」 `punk`, 「スネアを 4 つ」 `motown`, 「シティポップ」 `cityPop`, 「裏打ちスネア」 `polka`, 「D ビート」 `dBeat`, 「ツーバス」 `doubleBass`, 「ギャロップ」 `gallop` |
| 「ダンス」 (`dance`) | 「ディスコ」 `disco`, 「ハウス」 `house`, 「テクノ」 `techno`, 「ドラムンベース」 `drumAndBass`, 「ブレイクビーツ」 `breakbeat` (2 bars) |
| 「ファンク ・ ヒップホップ」 (`funkHipHop`) | 「ファンク」 `funk`, 「ファンク 16 ビート」 `funkSixteen`, 「ハーフタイム ・ シャッフル」 `halfTimeShuffle`, 「ブーンバップ」 `boomBap`, 「ネオソウル」 `neoSoul`, 「トラップ」 `trap` (2 bars) |
| 「レゲエ ・ ラテン ・ ジャズ」 (`world`) | 「ワンドロップ」 `oneDrop`, 「ステッパーズ」 `steppers`, 「スカ」 `ska`, 「ボサノバ」 `bossaNova` (2 bars), 「サンバ」 `samba`, 「マンボ」 `mambo` (2 bars), 「ジャズのスウィング」 `swing`, 「12/8 のスロー」 `slowTwelveEight`, 「マーチ」 `march` |
| 「フィルイン」 (`fill`) | 「スネアの連打」, 「タムまわし」, 「クラッシュで止める」, 「小さなフィル」, 「スネアの 16 分（半小節）」 `snareHalf`, 「タムを 8 分で」 `tomEighths`, 「タムを 16 分で」 `tomSixteenths`, 「スネアからタムへ」 `snareToTom`, 「フラム」 `flamFill`, 「3 連のフィル」 `tripletFill`, 「ハイハットの 3 連」 `hiHatTriplets`, 「3 発で終わる」 `endingStabs`, 「盛り上げ」 `buildUp` (4 bars) |

### A1 Repeating clips

| Where | Rule | Basis |
|---|---|---|
| ⟳ | Shown only while the pointer is on the handle (or it is held), not on the whole clip: the request's sentence is in the handle's item. | the developers' reading; decided by the owner as it is (user) |
| "The name strip does not show" | The clip is narrower than `part.take.tag-min-width` (28). The handle's width is `space.3` (the named value equal to 12 px). | the developers' reading |
| Cursor, count | The copy cursor (`not-allowed` when no copy fits); a drag's count is rounded to the nearest whole copy. | the developers' decision |
| The frames | `gray.2` face, `gray.7` border, a `line.mark` accent bar at the end of the last copy; the mock's dashed top in the track color is not drawn. | the developers' reading |
| The notice | The existing 「ほかのクリップと重なるので、複製できませんでした。」, also past the song's end. | the developers' decision |
| The box | At the end of the block on the right-clicked clip's name strip (else the upper clip that ends last), in the look of the clip name box; out-of-range counts put at the nearest end without words (no field for it); full-width digits read. Disabled in the overview. A double click on the handle opens the name box. | the developers' decision |
| Mod R | Also works while typing (as Mod D, Mod J). | the developers' decision |
| Wording | 「くり返す回数」 (the box's name for screen readers). | builder |

### M1 Presets

| Where | Rule | Basis |
|---|---|---|
| Reverb and delay | A factory preset leaves their mix as it is (it depends on the strip). A user preset sets every kept value, the mix too. | the developers' decision; decided by the owner as it is (user) |
| The button row and the list | The row holds only the button, on the right (the panel already shows the effect's name). The list is drawn in the panel and scrolls with the parameter list. The order is the request's text order. User presets in the order first kept; writing over keeps the place. | the developers' decision |
| Factory ids | `eq4` vocalClear, unmuddy, cleanLows, fatBass; `compressor` vocalEven, drumPunch, bassSolid, gentleGlue; `reverb` smallRoom, hall, behindVocal; `delay` echo, slapback, pingPong; `chorus` subtleWide, deepSwirl; `limiter` finish, gentle. | the developers' decision |
| Names and states | A name over 40 characters is cut to 40. The button is accent whenever the values are a preset. Applying is refused while counting in or recording (the song-change rule), though the mixer's own parameter moves work then. | the developers' decision |
| Factory values | Chosen by the developers (architecture 25-22, `crates/meloet-model/src/presets.rs`); heard by the owner, also switching presets while playing, good as it is. | the developers' decision; heard by the owner (user) |
| Wording | 「{name} ▾」, 「「{name}」を上書きしました」, 「レーンが動かしている {count} つのパラメータは、そのままにしました」, 「{effect}のプリセットは {max} 個までなので、これ以上残せません。」 | builder |

### M6 Gate, de-esser, saturation

| Where | Rule | Basis |
|---|---|---|
| Gate 「戻る速さ」 | The time to fall 60 dB, at a steady rate in dB (a smaller 「下げる量」 is reached sooner). The 30 ms count from the last frame above the closing level, not only from the opening. Opening is a straight line of the gain in 1 ms. | the developers' reading |
| De-esser | Built as a moving high shelf, not two bands added back (no bump below; untouched when idle). 「周波数」 is the shelf's middle: a sound at the frequency gets half the cut in dB; the full cut is about an octave and a half above (heard by the owner, good as it is, user). Attack 1 ms and release 50 ms fixed; left and right linked. | the developers' decision |
| Saturation 「ひずみ」 | The lift of quiet sound in dB, the curve bending around −18 dBFS (heard by the owner, good as it is, user). 「ひずみ」 0 dB is exactly clean. 「明るさ」 20000 Hz is off (fading in between 18 and 20 kHz). 「出る大きさ」 is the last step, after the mix. | the developers' decision |
| Value texts | dB with one place, Hz and ms with none (the existing rule). The scene `presetsNone` is a gate whose values are not a preset. | the developers' decision |
| The AI link | The text of the insert tool's `effect` argument names the eleven effects; no new tool. | the developers' decision |
| Wording (preset names) | 「雑音を消す」, 「余韻を短く切る」, 「サ行をやわらかく」, 「サ行をしっかりおさえる」, 「あたたかく」, 「荒くひずませる」. | builder; approved by the owner (user) |

### M2 「音が大きすぎます」

| Where | Rule | Basis |
|---|---|---|
| The sentence's number and the button's | The sentence has the measured amount to a tenth (「5.6 dB」), the button the whole dB it lowers by (「6 dB」, rounded up from the shown amount). | the developers' reading (the lead) |
| A's amount | The mean over the time the limiter held 3 dB or more, not over the whole 4 s (the protocol comment says the 4 s). The thresholds are 4 s, 3 dB for 2 s, 3 readings. | the developers' decision; decided by the owner as it is (user) |
| B's 「3 回」 | Three telemetry readings (about 60 a second) with the master's peak over 1.0. "Half of the 4 s" is the time the readings stand for. | the developers' reading |
| A lasting line | Not a notice (Space would put a notice away, and the buttons must stay usable after stopping); it stays until 「閉じる」, 「下げる」, the next play or another song. | the developers' decision |
| Lowering | With every fader at −∞: no step, the line goes. 0, negative or not a number: nothing. Lane points are each lowered N dB on the fader scale (not with `move_points`, which is not in dB); −60 dB stops just above −∞. `count` is the tracks that changed. The master's reduction is not shown on the screen. | the developers' decision |

### F2 The song's information and mp3

| Where | Rule | Basis |
|---|---|---|
| mp3 | Offered as it sounds; the pink-noise part of acceptance condition 2 is dropped (A-23, C-11). The test keeps the tone at 20 dB, prints the pink-noise numbers and fails only when pink noise at 192 kbps comes back less than 13 dB below. | the owner's decision (user) |
| mp3 at another sample rate | The rate (the song's, or the one chosen for wav or flac) when it is 44100 or 48000; else 44100 when the rate is a multiple of 11025 (22050, 88200, 176400), else 48000 (32000, 96000, 192000). A rate chosen for wav or flac comes back when the format goes back. | the developers' decision |
| mp3 and bits | mp3 has no bits; the bits chosen for wav and flac stay while mp3 is chosen. Samples are kept within ±1 (a sample that is not a number is silence), with no dither. The first frame (the Info tag: length and the encoder's delay) is written again at the head of the file when the encoder finishes, so a player plays exactly the samples given. | the request ("±1 に収めます", "ディザはかけません") and the developers' decision |
| The encoder's environment | `rusty_mp3` 1.2.2 reads 11 environment variables outside its tests (`MP3_RESERVOIR`, `MP3_RESV_GAIN`, `MP3_RESV_LOOKAHEAD`, `MP3_STEREO`, `MP3_PICK`, `MP3_SHAPE`, `MP3_PSY_DOMAIN`, `MP3_SHORT_SHAPE`, `MP3_THR_CAP`, `MP3_SMR_DB`, `RFF_MP3_XRPOW`), so a person's environment could change the files. The crate is used as it is (user); meloet's shell removes the 11 from its own environment first thing in `main`, before any thread exists (the same place that sets the WebKit variables), so every mp3 is the encoder's usual one. Child processes get the environment without them (nothing else reads these names). Tests of `meloet-core` do not go through `main`. | the developers' decision |
| mp3 from the AI link | `export_song` refuses mp3 ("the AI link writes wav or flac; MP3 is only written from meloet's own export dialog"): F2 asks only for the dialog, and no AI tool is widened. | the developers' decision |
| Place and look | The three rows in 「くわしく」 after 「実時間で書き出す」 under the small heading 「曲の情報」 (gray.8), each a row of the usual form (name 120 wide); the boxes are the key list's input box. 「はずす」 before 「えらぶ…」. There is no mock. | the developers' decision |
| What belongs to what | The title and picture belong to the song (kept while it is open, also after closing the dialog); an empty title writes no title. 5 MB is 5 MiB. The picture window starts in the last picture's folder, else the song's, else home. png or jpg is decided by the bytes. The artist is saved as soon as it changes. The AI link's exports write none. | the developers' decision |
| wav | RIFF INFO after the audio data, only `INAM` and `IART` (ffmpeg and lofty read it there; symphonia does not). | the request ("題名と作者だけ") |
| Wording | 「はずす」, 「なし」, 「「{file}」は大きすぎるので使えません（絵は {mb} MB まで）。」, 「「{file}」は絵として読めません（使えるのは png ・ jpg）。」. For mp3: 「{rate} Hz ・ {kbps} kbps ・ しっぽは音が消えるまで（最大 {seconds} 秒）」, 「{rate} Hz ・ {kbps} kbps ・ しっぽなし」, 「{length} ・ {rate} Hz ・ {kbps} kbps」, 「{file} を書き出しました（{length} ・ {rate} Hz ・ {kbps} kbps）。」 | builder |

### E2 Arpeggio

| Where | Rule | Basis |
|---|---|---|
| Stop and hold | Stop does not end a held chord (the request's list does not name it); it goes on at the tempo. | the developers' reading; decided by the owner as it is (user) |
| Count-in, punch-in | The arpeggio sounds through the count-in on the grid that leads to the start; nothing of it is recorded before the start. Starting a recording while playing: the note sounding then is not in the take. | the developers' decision |
| Order, shapes | Notes sorted by pitch over all octaves, each once. 「上下」 does not say the top and bottom twice; 「ばらばら」 never says one note twice in a row (a fixed seed that runs on; it is recorded as notes). | the developers' decision |
| Keys that come and go | The step count runs on; a change is heard from the next step. A short step before a bar line ends at the bar line. A rate change is taken at the next step of the new grid. A 17th key is left out. With hold, a key after all were let go replaces the chord. Octaves out of range are brought into 1..3. | the developers' decision |
| The mixer strip | A row of its own under the heading on every strip (tracks, returns, master), `size.row` with the gap (32); 「アルペジオ」 fills it only while on and can only turn it off; the name keeps the heading's whole width. At the smallest mixer height (516) the strips scroll by those 32 px; they start at the bottom, and scrolling up shows the headings and 「モノで聞く」. | user (the owner accepted the scroll) |
| The input meter | Takes left-over room before 「キーで弾く」 (it is offered the room first; when it does not fit, 「キーで弾く」, which is narrower, may still fit). What has no room goes into the input meter's overflow part: in Japanese at 1280×720 at 100 % and 1600×900 at 125 %, with the slim and with the thick meter, both are there. While counting in or recording the button is shown disabled. | the developers' decision; the sizes the developers' check |
| 「再生 ▸ アルペジオ」 | A way in that always works, also where the button is in the input meter's overflow part (1280×720 at 100 %, 1600×900 at 125 %): an on / off row after 「キーで弾く」, the same on / off of the same track with the same intent, disabled in the same cases (shared code: `ui/src/features/input/arpTarget.ts`); no key, so not in the key list. Drum tracks are keys tracks and can have the arpeggio (as the button). English "Arpeggio". | user (the lead's proposal chosen by the owner) |
| Wording | 「アルペジオの設定」 (the screen-reader name of ▾ and of the window). | builder |

### E3 The knobs of a built-in sound

| Where | Rule | Basis |
|---|---|---|
| 「のび」 of a drum kit | Read as "how long a hit rings": electro kit, the decays × 1/4 to × 4; sampled kits, only shorter below 50 % and no change at 50 % and above (a recording cannot ring longer than it was recorded). Heard by the owner, good as it is. | the developers' reading; decided by the owner as it is (user) |
| 「立ち上がり」, 「のび」, 「ゆれ」 | 「立ち上がり」 above 50 % adds up to 400 ms, at 0 % one frame; a sound whose own attack is 0 does not change below 50 %. 「のび」 changes the release of voices let go (the piano's release and pedal sounds are not changed). 「ゆれ」 starts at the note's pitch going up, up to 50 cents. | the developers' decision |
| Typing | "35", "35 %", "35%" are read; a text with no number sends nothing and says nothing. 「音源を入れかえる…」 stays under the four rows. | the developers' decision |
| The scene `paramsSound` | A grand piano with no knobs (which Rust does not send); it pictures the panel an SF2 preset gets. | the developers' decision |
| Wording | 「{track} ・ 「{knob}」をえらんでいます」 (status line), 「{track} ・ {knob} {from} → {to} %」 (history row). | builder |

### E7 The picture of the sound

| Where | Rule | Basis |
|---|---|---|
| The FFT | `rustfft` (`crates/meloet-analysis/src/fft.rs`), which meloet already holds through its resampler: the plan and its scratch are made once, and it allocates only when made (tested). No new crate. | the request ("use the FFT there is when it allocates only when made") |
| When it works | No reader, the setting off, or a silent window: no FFT. When the screen hides the bars for lack of room the analysis still runs (core does not know the width; no new shape for it). | the developers' reading; accepted by the owner (user) |
| A band's level | The power in the band, so a full-scale sine reads 0 dB in its band; narrow low bands read at their middle (a sine there reads −1.8 dB). The fall is in sound time; frames the ring dropped restart the bands from silence. | the developers' decision |
| Sizes | The gap to 「マスター」 is space.1 (space.2 leaves less room for the bars); one device pixel of ground at the right of each band (the width: "Piano roll and top band"); the height is the master's whole box. The bars may show while the song name is folded to its ▾, when the room left is enough; not while the top band's overflow part holds anything (「さっきのを残す」 or 「処理の負荷」). | the developers' decision |

### M3 Finishing meters

| Where | Rule | Basis |
|---|---|---|
| Two meters | 「いまの大きさ」 and 「曲ぜんたい」 come from two meters, not one (so 「曲ぜんたい」 keeps the last play's value and 「いまの大きさ」 shows what is heard now). | the developers' decision |
| What the meters hear with mono on | Every meter of the master shows the mono sound, as heard (the request puts mono before the meter); 「曲ぜんたい」 of a play with mono on part of the time is partly mono. | the developers' reading; decided by the owner as it is (user) |
| The level of mono | `(L + R) / 2` on both sides (a centred sound keeps its level; one side only is 6 dB lower; no new clipping). | the developers' decision |
| The bar of 「いまの大きさ」 | On the meters' scale (−14 LUFS at 37 %), on its own line the whole width of the box (the picture's other scale is not given anywhere). | the developers' decision; decided by the owner as it is (user) |
| Layout and colors | Rows level with the master's meter, the bars filling the rest; 「低い音 ← → 高い音」 under the bars, 「公開の目安は …」 at the bottom; the button in the head row; labels gray.8, 「曲ぜんたい」's number gray.10, other numbers gray.9, the box gray.3 with a gray.10 top line. No sound: 「−∞ LUFS」 / 「−∞ dBTP」. | the developers' decision |
| The play | Playing or recording, not the count-in; a recording after a count-in starts anew when it starts. Moving the play line or a loop going round is not a new play. While the box is scrolled out of view it is still measured (no new shape for it). | the developers' reading; accepted by the owner (user) |

### A2 Whole sections

| Where | Rule | Basis |
|---|---|---|
| 「この前に空きを入れる…」 | Needs a usable section like the other two (so not before the last marker at the song's end). | the developers' decision (the lead's request); decided by the owner as it is (user) |
| Details | Markers on one tick share a section. The mock's first row 「この区間をループに」 is not used (the existing row stays). The reason of a disabled row is shown in the row under the pointer. The loop is not copied. A section longer than `u32::MAX` bars is not usable. | the developers' decision |
| Empty bars and lanes, meter | The bars hold the value at the cut (for a jump on the cut, the value the jump goes to; for a stepped lane, the value before the step); a meter change on the cut's bar stays, so the bars are in the new meter. | the developers' reading |
| Seams | A ramp or slope that meets another value is ended one tick before the seam. Points at a seam that the line is the same without are left out (also ones that were there before), so bars in and out again give the song back (exceptions in architecture 25-30). | the developers' decision |
| Selection, out of range | Everything selected is let go (the piano roll keeps its clip when it is still there). A typed count outside 1–64 is put to the nearer end and the status line says 「小節は 1〜64 なので、64 にしました。」 (the existing sentence). | the developers' decision |
| Wording | 「このマーカーより後ろにクリップがないので、区間がありません」 (disabled rows), 「{count} 小節の空きを入れます」 (status line while the box is open), 「曲が長くなりすぎるので、できませんでした。」 (status line), 「入れる小節の数」 (the box's screen-reader name), 「{name} ・ {bars} 小節」 (the history row). | builder; approved by the owner (user) |

### A7 Turning keys into audio

| Where | Rule | Basis |
|---|---|---|
| The range of 「音のクリップにする」 | The track over that range: clips between the selected ones that were not selected are in the audio too. | the developers' reading |
| Muting | 「元のトラックは…ミュートします」 is followed for 「音のクリップにする」 too: clips outside the range go silent. | the request's text; decided by the owner as it is (user) |
| What is copied | Volume, pan and sends with their automation lanes; instrument, insert and mute lanes stay in the render. The returns are emptied and muted in the render (a plugin there would be started for nothing). | the developers' reading |
| The new track | The color of its place (as 「＋ 歌のトラック」), not selected (selecting would arm it). | the developers' decision |
| Refusals | While the export dialog is open the status line says the dialog is open (so 「書き出しか…」 is not seen then). The AI link's export and measuring are refused while bouncing. A file that comes too late is removed from the work place. | the developers' decision |
| Progress | A status line message with a button (as 「音を作っています」), not the export's bar; the percent is the range's, 99 until the step. `clip_doc` of the AI link does not cover it; `bounce_doc` is its own. | the developers' decision |
| Wording (status line) | 「{track} に音のクリップを置きました。もとのトラックはミュートしました。」, 「音にするのをやめました。」, 「音にできませんでした。{plugin} が止まりました。」, 「音にできませんでした。作業の場所に書けません。」, 「もとのトラックがなくなったので、できた音はすてました。」, 「書き出しか「音にする」の途中なので、終わってからもう一度ためしてください。」, 「このトラックにはクリップがありません。」, 「音にしているあいだは書き出せません。終わってからひらいてください。」 | builder |
| A track whose effect hears another track | The bounce hears its key tracks: a track that an effect of the bounced track hears (and a track that one hears) sounds into the key as it does in the song, with its own fader, mute and lanes, and is not in the audio, as in a file of 「トラックごと」. | user |
| The track changed while it is turned into audio | The audio made matches the song now (the promise of 「クリップをつなげる」): when the notes, the clips, the sound, the tempo or the meter the audio was made from, or a track its effects hear, changed meanwhile, the audio is made again from the song as it is, without a word (the percent starts over), and only the last one becomes the step. A change of what is not in the audio (fader, pan, sends, other tracks) makes nothing again. Chosen clips that are all gone: nothing is made and nothing is said; a track gone or another song: as before. | decided by the lead |
| Solo | The solo goes with the sound: a soloed keys track gives its solo to the new track in the same step (muted, it would leave nothing heard). Undo gives it back and redo moves it again, when it is still where it was left. The one step that moves a solo (A-28: solo is no step). | decided by the lead |

### M5 The master's lane and the fade-out

| Where | Rule | Basis |
|---|---|---|
| Shape of the fade | Lines are straight in the fader's place (not in dB), so half way the fader is half way. No curves. | the developers' decision |
| Where the fade ends and starts | The end is the last clip's end, the one place the export's 「曲ぜんぶ」 also uses (`sections::last_clip_end`). "N bars before": with the end on a bar head, the head of the bar N bars before. With the end inside a bar the start cannot be on a bar head and the fade still be N bars long, so the fade is as long as the N bars before the bar the end is in, counted back from the end (in one meter: the same place in the bar, N bars before). A song with fewer than N bar heads before the end: from the song's head. The history row names the bars the fade touches. | user (the end); the developers' reading (the start) |
| A fade-out again | One rule, no marks kept on points: the lane's last line, when it goes down to −∞, is the fade that is there, whoever drew it. A new fade whose start is after that line's head takes its place, wherever the line ends, and starts from the value at that head (the value from before the old fade); any other start takes the lane's value there (a lane at rest or with no points: the fader). Points before the old fade's head are never changed, points from the new start on go (hand-drawn ones too, as the spec says). The old fade's head goes too when the line comes into it flat or it is the first point: nothing heard before the old fade changes and the lane is two points again; when the line comes into it from another value it stays, and its value is held up to the new start. One step; undo gives back the very lane. | user (from the value before the old fade; the last line is the fade wherever it lies); the developers' decision (the rest of the rule) |
| A fade-out again after the song grew | Clips were added after a fade-out, so that fade ends before the new start: its end point goes with it (the head by the rule above), the lane holds the value from before the old fade from its head up to the new start, and the new fade ends at the new last clip's end. | user |
| A fade-out again: where the old fade ends | It decides nothing; only the old head lying before the new start does. The old end before the new start, on it, between it and the new end, or after the new end (the song got shorter): the same result, the old end goes. When the old head is on or after the new start, both its points go as any point there, and the start takes the lane's value there (the one before the old head). | the developers' decision |
| A fade-out again: a line to −∞ that is not the last | A line down to −∞ with more points after it is not the fade that is there (the rule says "last line"): it stays, also when it ends in silence for a while and comes up again. When the points after it stay at −∞ (the last line lies flat at −∞), there is no value to come back to: the line down stays and the new fade starts at −∞ (silent; the points must be deleted by hand). | the developers' decision |
| A fade-out again: a line to −∞ drawn by hand long before the end | It is the lane's last line, so it is the fade that is there, whoever drew it and wherever it lies: the new fade takes its place and the lane holds the value from before it. A person who wants silence in the middle and sound after it has points after the line, and then it is not the last line. | the developers' decision (from user) |
| A fade-out again on a lane at rest | The old fade's end goes as on a moving lane (or the woken lane would climb from −∞ to the new start); its head stays, and the new fade starts from the fader, as the row below says. | the developers' decision |
| A resting lane, a lane with no points | The fade starts from the fader, and the lane moves again (points before the fade play again too). A lane with no points is as no lane. A point on the start is replaced. Bars outside 1 to 16 reaching core do nothing. | the developers' decision |
| The export's end | 「曲ぜんぶ」 ends at the last clip's end, and the fade ends there too, so the file's last frame is at the fade's end. A fade that ends on the next bar head (made by an older meloet) is not moved when the song is opened; adding the fade-out again puts its end at the clip's end. | user |
| Screen | One row 「マスター 音量」; folded it stays as a low row 「▸ マスター 音量」 (the master has no 「＋ 帯を足す」); the mixer's mark at the right end of the master's value row (decided by the owner as it is (user)). The box opens in the bar ruler with its right edge at the song's end; disabled in the whole-song view. 「全部のトラックを下げる」 leaves the master alone. | the developers' decision |
| Wording | 「曲の終わりの {count} 小節をフェードアウトにします」 (status line while the box is open), 「フェードアウトの小節の数」 (screen-reader name), 「クリップがないので、フェードアウトをつけられませんでした。」 (status line). | builder |

### A8 Comping

| Where | Rule | Basis |
|---|---|---|
| A9 and M7 with a comp | 「逆にする」 and 「ノーマライズ」 are refused (the loudest sample of the shown take is not what the clip plays). 「音程を寄せる」 stays disabled; a tune set before the comp stays and is heard. | the developers' decision (the lead); decided by the owner as it is (user) |
| Stretch with a comp | Made right (one made file per take that sounds), not refused. | the developers' decision |
| Takes going and coming | Deleting a take is refused while there is a comp; removing a missing file takes the comp only when a piece names its takes; a recording over the clip keeps the comp, and the new takes are there to choose (the other choice would lose work silently). | the developers' decision; decided by the owner as it is (user) |
| A recording over a comped clip that reaches past it (before it, between two clips, after it) | Inside each old clip what it played still plays. Where no old clip was, the new take plays, as it does in a clip without a comp; an old take's audio that was trimmed away does not sound again. | the owner's decision (user) |
| No smallest piece | One tick is allowed; seams shrink beside a short piece. The screen cannot make a piece shorter than a grid step without Shift. A list that says what the clip plays already is no step. | the developers' decision |
| The band | Right under the track's row, above its lanes; rows `size.lane` (the mock's are thinner), the heading `size.row`; 「▾ いいとこ取り」 in the head column, the rest on the time side (the mock's heading is one row). 「歌 1 ・ テイク 3」 is the clip's name and the shown take. The newest take on top (the request's text; the mock shows take 1 on top). The menu row is with the take rows. Opening scrolls the band into view. No audition. Waves drawn at volume 1 without fades. | the developers' decision |
| The cross-fade | A straight line over 10 ms (the request says only "10 ms"); an equal-power curve would bump 3 dB on like audio. | the developers' decision |
| Wording | 「テイクが 2 つ以上あるクリップで使えます」, 「いいとこ取りがあるあいだは使えません」 (disabled menu rows on hover). The step name 「いいとこ取りを外す」 is approved with them. | builder; approved by the owner (user) |

### M7 Pulling the pitch toward the scale

| Where | Rule | Basis |
|---|---|---|
| The detector and the smoothing | YIN, as in the paper (25 ms, 0.15; "not sure" above 0.25 is the developers' number). "Smooth over 50 ms" is a zero-lag smoothing whose step response goes 18 % → 82 % in 50 ms; a 5.5 Hz vibrato keeps about half its depth at 100 %. | the developers' reading |
| Limits and unvoiced parts | No limit in the request; ±200 cents in the code. Points within 60 ms of a voice move with it (else the first 50 ms of a note would be half tuned); further away exactly 0. | the developers' decision |
| A separate preset | The transpose is set every 256 frames but the library uses it once per block, so tuned clips use a denser preset (block 0.12 s, interval 0.02 s); a stretched or pitched clip sounds slightly different once also tuned. Heard by the owner (speech and singing), good as it is, the preset too. | the developers' decision; heard by the owner (user) |
| The rows | The strength is a dragged number (`line.mark` per percent; the protocol comment says "bar"); the scale row has no label of its own; the group count is 5. `tune_usable`: a vocal clip of one take sounding, whose file is found; there is no "kind of audio", so the tip is the only warning. Strength 0 is allowed even when not usable. | the developers' decision |
| Wording | 「音程を寄せる {percent} %（ドラッグ中）」 (status line while dragging; in the form of 「音の高さ …（ドラッグ中）」). | builder |

### D4 English wording

| Where | Rule | Basis |
|---|---|---|
| Where the setting is | The request says "in the settings" without a place; the theme, its model, is a row of 「表示」, so 「ことば / Language ▸」 is the row after 「テーマ ▸」 with 「日本語」 and 「English」. Disabled while counting in or recording (the core refuses then). | the developers' decision; decided by the owner as it is (user) |
| The row's words | 「ことば / Language」, 「日本語」, 「English」 are the same in both tables, so a person who cannot read the current language finds them. | the request's 「ことば / Language」, 「日本語／English」 (user) |
| The PC's language | The first of `LC_ALL`, `LC_MESSAGES`, `LANG` that is set and not empty decides (the POSIX order for messages); none set, or `C`, is English. Until a language is chosen it is read at every start, so the setting stays "not chosen". | the developers' decision |
| The PC's language on Windows | The first of the person's Windows display languages (Settings → Time & language → Language & region) decides: Japanese when it starts with `ja`, English otherwise. Only when Windows gives none does the user's regional format decide, the same way. Read at every start until a language is chosen, as on Linux. | the owner's decision |
| Names of new things | 「はじめての曲」 "My first song"; track names: Piano, Guitar, Bass, Drums, Pad, Winds, Synth, Organ, Mallets; SF2 families: Strings, Ensemble, Brass, Reeds, Pipes, Ethnic, Percussion, Sound effects, Synth; 「歌」 "Vocal". At the first start the untouched new song is made in the PC's language; after a change only new things follow it. | the developers' translation; approved by the owner (user) |
| PC file window titles | "Open", "Choose a folder", "Save as", "Export", "Choose a folder to export to". The window's own GTK words (cancel, open, home …) follow the PC's language, not meloet's setting (with a Japanese PC and English chosen, the title is "Open" and the buttons 「キャンセル」「開く」). | the developers' translation; approved by the owner (user); the GTK words decided by the owner as it is (user) |
| Joints | 「 ・ 」 → " · ", 「、」 → ", ", two sentences one after the other get a space; 「（…の帯も消えました）」 goes before the first "." as before the first 「。」. | the developers' decision |
| Numbers | A text whose noun follows a number has a form for 1 and one for any other number (`n(by, one, other)` in en.ts); Japanese is unchanged. | the request |
| Range mark and brackets | 「1〜127」 → "1–127" and 「6 歌（入口 1）」 → "6 Vocal (In 1)", as en.ts writes them; also the range of a plugin parameter, which the core joins in the language it holds. The form for 1 is also taken for a signed 「−1」 (as for 「+1」). | the developers' decision |
| The name of a track turned into audio | 「（元の名前）（音）」 → "(name) (audio)": "Piano (audio)", "Piano (audio) 2" when taken. Songs already saved keep their names. | decided by the lead |
| Two numbers in one text | Each noun takes its own form: "+1 semitone 0 cents", "+2 semitones +1 cent" (`clipParams.pitchValue`, `msg.pitchDragging`; a pair of pairs in en.ts). Japanese is unchanged. | decided by the lead |
| The English table | All the English of `ui/src/text/en.ts` (1535 texts, 99 step names, 107 terms; for example いいとこ取り "Comping", 音程を寄せる "Pull to scale", さっきのを残す "Keep last", はじめての曲 "My first song", 「止」 "■", the short forms "Instr." and "Sel.") was translated by the developers following `glossary.md`. | the developers' translation; approved by the owner (user) |
| Who gives way in English (1280×720) | The rules of E7 and R2 as they are, the same in both languages: the song name folds to 「▾」 and the spectrum (E7) is not shown (the top band's overflow part holds something). With the thick input meter "Arpeggio ▾" and the "PC keys" switch (R2) are in the overflow part in both; with the slim meter English has room for both in the row, where Japanese puts them in the overflow part. | the developers' decision; decided by the owner as it is (user); what shows where, the developers' check |
| Term tips | Looked up by the Japanese word; in English a name shown in English (drum names, …) finds its term too. An explanation leaves out "also called 「ハイカット」" where the English word is that name. | the developers' decision |
| Shortened to fit (a page 853 wide) | 「アレンジ 全体」 "Arrange · all"; 「公開の目安は…」 "Target …"; 「センド B の戻り」 "Send B return"; 「出口 ・ …」 (mixer) "Out · …"; 「もとの位置へ戻す」 (quantize panel) "Put back"; 「新しい版をたしかめる」 "Check for updates"; 「いま … ・ 点 5」 "Now … · 5 pts"; 「録った音の位置」 "Recorded position"; 「次の音までのばす」 "Stretch to next"; 「さがす枠を空にすると…」 "Clear the search to go back to the groups"; the output chooser's help; 「鍵盤を USB でつなぐと…」 "Plug in a USB keyboard and it shows here. Or write with the mouse."; 「音源 202」 (shelf tab) "Instr. 202"; 「選択 80 83」 (velocity band) "Sel. 80 83"; 「止」 (stopped insert) "■". | the developers' decision (the request: reword, do not widen) |
| Shortened to fit (1280×720 at 100 %) | 「音源 ・ …」 (mixer) "Instr. · …", so some of the sound's name shows on a 108 px strip (as 「音源 ・ サイ…」 does; "Instrument · …" shows none of it). | user |
| shoot_ui.py | `--lang=en` adds `&lang=en`, names the files `-en`, puts no mock beside them, and turns the Japanese words the clicks look for into the English ones (`EN_WORDS`). | the developers' decision |

### Scales and the smallest window (user)

| Where | Rule | Basis |
|---|---|---|
| Scales | 100 % and 125 % only (no 150 %). Its key Mod Alt 3 is free and not given to anything else. A settings file that holds 150 (meloet 0.3.x) is read as 125; any other unknown scale as 100. | user |
| The smallest window | 1280×720 at 100 % and 1600×900 at 125 % (1280×720 times the scale). A scale whose smallest window does not fit the screen cannot be chosen. | user |
| What must fit | Everything of the screen can be reached in a page of 1280×720 (1280×720 at 100 %, 1600×900 at 125 %), by the rules of spec 3 “Fitting in the smallest window” (A-34). | user |
| Rules for narrower or lower pages | Rules, wording and scenes only for pages narrower than 1280 or lower than 720 are removed; the ones still reached at a page of 1280×720 stay (the next table). | user |

### Pages that cannot be reached (B-98-38)

Each was checked at a page of 1280×720 (1280×720 at 100 % and 1600×900 at 125 %), in Japanese and in English, with the band rules (`crates/meloet-core/src/layout.rs`) and the fake scenes in Chrome.

| Where | Rule | Basis |
|---|---|---|
| The piano roll in a window 448 high (notes 9 rows, the inside scrolls) and "the piano roll works from 452, the history from 432" (spec 1) | Removed. At a page 720 high or more the band rules never give the piano roll or the history less than its smallest height (292, 248): alone the piano roll gets 368 or more, and two bands stay open only when both smallest heights fit. Only the mixer with the lyrics strip is lower than its smallest (512 at 720; spec 3 “The lyrics strip and the mixer”). | the developers' check (`ui/tests/fixtures/layout.table.json`, windows 720 to 2160) |
| Tests at sizes below the smallest window | None: the examples use reachable sizes that test the same rule (`layout.rs`, `state/tests.rs`). The band rules are a pure function and work for any size; the range tests cover any size. | the developers' decision |
| The split input meter when the halves do not fit (spec 3 94-16; the name cut at 88, `part.meter.name.split-narrow`) | Kept. Still reached at a page 1280 wide (each half is 640). | the developers' check |
| The slim input meter's name lowered to 128 (spec 1) | Removed. At 1280 wide the parts that leave the row go into the overflow part first, so the name keeps 176. | the developers' check; user |
| 「取っている間も弾けます」 alone (spec 3, the short small text of the asking band) | Removed. At 1280 wide the long text fits; a text that still does not fit has its end cut with 「…」. | the developers' check; user |
| The narrow form of the transport (position labels hidden, the master without 「dB」; spec 1, spec 3) | Removed. At 1280 wide it is reached only past bar 1000000; the parts that leave the row go into the overflow part first. | the developers' check; user |
| The export dialog scrolling inside (spec 3) | Kept. At a page 720 high the contents are taller than the room with 「くわしく」 open. | the developers' check |
| The scenes `vocalFit` and `exportFit` and the 853×448 pictures of `tools/design/shoot_ui.py` | None. The forms of the smallest window are in `vocalTrack`, `vocalRec`, `twoRec`, `exportAdvanced` and the other scenes shot at 1280×720 at 100 % and 1600×900 at 125 %; `audioNormalized` and `bouncing` are shot there instead. | the developers' decision |

## A-30 The owner's answers: mute sets, the batch row and more

How the owner's answers to the open questions are built is architecture 25-37.

### Mute sets and the batch row (B-97-1, B-97-2, B-97-3, B-97-5)

| Where | Rule | Basis |
|---|---|---|
| N of 「まとめて変える（N 個）」 | The number of steps the batch made one, which is the number of its operations that changed the song (each makes one step). An operation that changed nothing, and solo or the loop's switch (no steps, not undone), are not counted, so N can be smaller than the number of operations the AI sent. A batch that made one step keeps that step's own row. | the developers' reading of the owner's answer |
| The rest of the batch row | Nothing follows the name (no 「（何を）」) and the right column is empty: the changes can be anywhere. | the developers' decision |
| 「（何を）」 of a rename | Both names, 「サビ → 大サビ」, as a marker or track rename; the other three mute set steps keep the set's name. | the developers' decision |
| A name taken by a rename | Refused, as a save that is not to write over a set is (the rule a save already had); renaming to the name it has is no change and no step. | the developers' decision (the lead: follow the rule saving uses) |
| A set's name | The spaces at its ends are taken off; 1 to 64 characters (the AI tools' limit already); no control characters. The same for a save and a rename, from the screen and from the AI. | the developers' decision |
| How the screen names a set | By its name (a song has one set of a name; the AI names them so; no ids in the file). An intent whose name is no set does nothing; one that does not fit (a name taken, no name, 64 sets) does nothing too, with no status line: the menu has the list and the numbers to prevent it. | the developers' decision |
| `asNow` | True when a recall would change nothing: the tracks the set names that the song still has are muted and soloed as it says, and so are the returns; tracks added since do not count. The same as the AI tools' `as_now`. | the developers' decision |
| English step names | 「ミュートのセットを保存する」 "Save a mute set", 「ミュートのセットを呼び出す」 "Recall a mute set", 「ミュートのセットを消す」 "Delete a mute set", 「ミュートのセットの名前を変える」 "Rename a mute set", 「まとめて変える（N 個）」 "Change together (N)" (the count is always 2 or more; 「まとめて変える」 is "Change together" in the clips panel already). | the developers' translation |

### Mute sets on the screen (B-97-3, B-97-5)

| Where | Rule | Basis |
|---|---|---|
| The button | 「ミュートのセット ▾」 at the head of the mixer band, after the spacer, left of 「メーターの単位」 (nothing the mock shows moves). It is shown only in the room the row leaves (measured with a hidden copy); with no room it goes into the head's overflow part, after 「残したミックス ▾」. At 1280×720 at 100 % and 1600×900 at 125 % with the params panel open it is still in the row (Japanese and English). | the developers' decision (the lead's rule: a new control gives way first) |
| 「トラック ▸ ミュートのセット ▸」 | Because the button has no room there, the same list is also in the 「トラック」 menu, after 「録音待機」 (next to 「ミュート」 and 「ソロ」). | the developers' decision, from the pictures |
| The list | The 「一覧」 of the context menus, opened under the button. A set's row is a choice row: the mark is filled when recalling would change nothing (`asNow`; several can be). Rename and delete are ▸ child lists of the sets, after 「いまのミュートを残す…」, so no new kind of control (a right click inside a list does not exist). Deleting asks nothing (it is one step, and undo brings it back). | the developers' decision |
| A name taken when saving | Saved over that set (`overwrite: true`), in its place; the status line says so before Enter (「Enter で「（名前）」を上書きします」). M1's preset save also writes over a name taken without asking. | the developers' decision |
| The name box | Opens where the list was, as a frame of the list's look with one field of the track name field's look (220 wide; moved inside the window). A rename starts with the old name, chosen. Enter sends only what core would take; a name of another set (rename) turns the field `color.rec` and the status line gives the reason; an empty name does nothing; the field holds at most 64 characters (`maxlength`, counted in UTF-16 units, so a name of characters outside the BMP can be cut sooner than core's 64). Esc and a press outside close it without sending (as the fade-out box); so do counting in, recording, and the renamed set going away. | the developers' decision |
| Long lists | A list taller than the window scrolls with the scroll bar of spec 2 (`ScrollArea`); a ▸ child list sits outside the scrolling part and closes when it scrolls. Needed for 64 sets; every list of the menus gets it. | the developers' decision |
| Wording | 「ミュートのセット ▾」 "Mute sets ▾" (the button); 「ミュートのセット」 "Mute sets" (the 「トラック」 row); 「いまのミュートを残す…」 "Keep the current mutes…"; 「名前を変える」 "Rename"; 「消す」 "Delete"; 「セットは {max} 個までです」 "Up to {max} sets" (the reason on the disabled save row); 「ミュートのセットの名前」 "Name of the mute set" (the field's screen-reader name); 「Enter で「{name}」を残します」 "Enter keeps “{name}”"; 「Enter で「{name}」を上書きします」 "Enter writes over “{name}”"; 「Enter で名前を「{name}」に変えます」 "Enter renames it “{name}”"; 「「{name}」はもうあります」 "“{name}” is already there". To be approved by the owner. | builder; approved by the owner (user) |

### Decided after the answers (user)

| Where | Rule | Basis |
|---|---|---|
| The N of 「まとめて変える（N 個）」 | N is the number of operations that changed the song; a batch with one change keeps that step's own name. | the developers' decision, chosen by the owner (user) |
| Pages that cannot be reached | Rules, wording and scenes only for pages narrower than 1280 or lower than 720 are removed, each after a check at 1280×720 (what went and what stays: "Pages that cannot be reached" above). | the lead's proposal, chosen by the owner (user) |
| The arpeggio on drum tracks | 「再生 ▸ アルペジオ」 and the input meter's button work on drum tracks too (neither the button nor core refuses them). | decided by the owner as it is (user) |

### Piano roll and top band

| Where | Rule | Basis |
|---|---|---|
| Scale colors | The rows outside the scale are `color.row.out` exactly while scale lock is on; there is no switch for it. The song file and the promise keep `highlight`; the screen does not read it and sends back the value it got. | user |
| Rows that cannot be written | No diagonal lines: `color.row.out` alone. | user |
| Bar lines | Two screen dots wide (two `line.hair`; the second dot to the right of the first) in the piano roll note area, the drum rows, the CC lanes and the arrange; beat and fine grid lines stay one dot. The velocity lane has no grid lines. The colors are unchanged. A note or drum square that starts on a bar line covers the line's second dot (they start one dot right of the line). The mocks draw every line 1 px. | user |
| The chord ▾ | The ▾ right of 「書く」 has the on color only while the draw tool is chosen and a chord shape is chosen (the request wrote 「置く」; the tool is 「書く」 on the screen). The chord name stays on 「書く」 with every tool. | user |
| The text right of 「ピアノロール」 | Only the track name (「ピアノ」, without its number). On the toolbar it replaces 「1 ピアノ ・ イントロ ・ 小節 1–4 ・ ノート 23（選択 3）」 (A-PianoRoll), 「… ・ 録音中 ・ ノート 22」 (F-PRRec) and 「1 ピアノ ・ クリップなし」 (spec 3, F-PREmpty); where nothing is shown before (recording where there is no clip) nothing is shown. The rule that hides the text when the row is narrow (after the tool keys) stays. | user |
| The spectrum's width | 72 (`part.spectrum.width`), 24 bars of 3 px at 100 % (a bar of 2 and one device pixel of ground), not 24 × `part.meter.horizontal` (96). The owner asked for about 80; 72 keeps every bar the same width (80 gives bars of 2 and 3 px) and leaves more room. At a page 1280 wide (1280×720 at 100 %, 1600×900 at 125 %) the bars are not shown: the top band's overflow part holds something there (spec 3 E7). Bars and bands stay 24 (the bands come from Rust). | user (narrower bars); the width is the developers' decision |
| The position's width | The position (「小節 . 拍 . ティック」) in the transport keeps at least the width of its text with a 3-digit bar (`min-width` in `ch`; the number font is monospace). A bar of 4 digits, or a beat of 2 digits (a time signature over 9), still widens it. The time beside it is always 「00:00:00.000」 wide (hours of 2 digits), so it needs no reserve. | user (reserve 3 bar digits); the rest the developers' reading |
| The piano roll's band tab | 「ノート 23」 (Main, F-Empty …) becomes the same track name (the folded band's head): the track of the clip the piano roll shows, else the track of 「弾くと鳴る先」, else nothing. | user; which track is the developers' reading (the same as the toolbar) |

### Piano roll rows

| Where | Rule | Basis |
|---|---|---|
| The highlighted row | The row under the pointer, over the note area or the key column, is highlighted from the key column (its name field and its key; on drum tracks the name column) to the right edge of the note area, as one band of the row's height. Normal and drum tracks, also while playing and recording. Only a look: no intent, no selection, no cursor, no step. It goes when the pointer leaves the note area and the key column, leaves the piano roll, or the window loses focus. | user |
| Where it lies in the picture | The row's ground: under the grid lines, the notes, other tracks' notes, the lit notes, the frames and the play line. Also on a row outside a locked scale (there is no hatch: "Rows that cannot be written" above). A lit key keeps its lit look; a lit drum row keeps its gray.5 ground and its lit name. | the developers' reading |
| Its colors | `color.gray.5` in the note area, the name field and on the keys (in the dark themes the white keys already have that gray, so the band runs on through them); the drum name column, whose rows are gray.5, takes `color.gray.6` with the name in `color.gray.10`. No new color. The other candidate is `color.gray.4` (the gray of a selected row): gentler, but the fine grid lines (`color.line.grid`, the same value) vanish on the band and it hardly shows on the name field (gray.3). `contrast.py` lists the pairs on the band; under the minimum: the original position frame (gray.7, 2.4:1, every theme) and, in the light themes, the lit notes' track colors (2.5–3.0:1); with gray.4 only the frame (2.8:1). The owner looked at both in pictures and chose gray.5; the pairs under the minimum on the band are the owner's exceptions in `tools/design/contrast-pairs.json` (one row, only while the pointer is on it). | user (the choice of gray.5); the developers' decision (the rest) |
| During a drag | Moving notes: the row where the grabbed note lies, also where the move stops before the pointer (keys 0 and 127, drum rows whose keys do not match); a length change: the grabbed note's row; drawing: the row, or the chord's root, being written; the draw tool's chord shadow: the root it would write. Box selection, the erase tool, the velocity lane, the CC lanes and the ruler: the row under the pointer while it is over the note area or the key column, else none. | the lead's reading; the length change and the erase tool the developers' reading |
| Letters on the key column | Every row carries its letter, black keys with a sharp (C, C#, D, D#, E, F, F#, G, G#, A, A#, B; never a flat). The C rows also carry the octave (「C3」); the other rows have no number. Drum tracks keep their piece names. Spec 3 (the vertical zoom) says so. | user |
| Low rows | Every letter only where a row is at least as tall as the label's text size (`text.s`: 12 at 100 %, 15 at 125 %): at the row heights 12, 16, 20 and 24. At 8 only the C rows. | the developers' decision |

### Themes

The owner looked at the pictures and approved these forms as built (user): the on button as an accent fill with dark text, the selected note as a gray.10 face with an accent frame, the velocity lane of mintLight, the band tab of the piano roll showing the track name, and the spectrum 72 wide.

The owner chose candidate 「B」 of three for all six themes, renamed pink and mint to sakura and lime, asked for the same bright sakura and lime in the light themes, gave up WCAG AA for the minimum of spec 1 “Contrast”, and said yes to the accent on notes and similar places (user). Below: what the developers chose where the owner did not say.

| Where | Rule | Basis |
|---|---|---|
| Two accents | `color.accent` is the bright color, for fills; `color.accent.ink` is the accent as text, lines, borders and small marks. A third name, `color.accent.fg`, is the text on an accent fill (black in the dark themes, gray.10 in the light sakura and lime themes, white on the blue of light), because no gray is dark on every theme. In dark, light, pinkDark and mintDark, accent and accent.ink have the same value. | the lead (accent.ink); the developers (accent.fg) |
| Fill or ink, per place | Fill (accent): the face of on buttons and toggles (Button, the `.m-btn` on state, M and S, 「固定」, 「モニター」, the automation mark, the chord and progression buttons, the arpeggio, metronome and mono buttons), piano roll notes and drum squares, pressed keys of the piano roll keyboard, a hovered scrollbar thumb. Ink (accent.ink): all accent text, play head, loop, selection frames, line.mark marks (band tab, selected rows, the band keys go to), choice and switch dots, automation and tempo points, the overview frame, clip borders and top edges, the keyboard picture's pressed keys, the input meter's velocity bar, progress bars, slider fills, send bars, the comping bar, a dragged scrollbar thumb, the velocity lane. Every fill has an accent.ink border, frame or mark beside it. Key hints and numbers inside an on button take accent.fg. The count-in beats inside the lit count-in button are drawn in accent.fg. | the developers' decision |
| Notes | Ordinary notes and drum squares: accent over gray.1, half of it up to velocity 69, three quarters from 70 to 89, all of it from 90, with a 1px accent.ink frame; the 2px gray.10 left edge stays. Selected: a gray.10 face with the same frame. Notes under the erase tool stay gray.7; notes being recorded stay rec; lit notes keep the track color; notes of other tracks and the notes inside arrange clips are unchanged. The note being written with 「書く」 looks like an ordinary note at full strength. | the lead (accent on notes); the developers (the selected form, the strengths) |
| The velocity lane | Bars of ordinary notes are accent.ink, bars of selected notes gray.10 (so that it matches the notes). In mintLight the two are 2.9:1 apart; the hue also differs. | the developers' decision |
| Track colors and rec | Where a track color would look like the accent it takes another hue (track.5 apricot in pinkDark, track.4 blue in pinkLight, track.5 blue in mintLight); in the light themes there is no orange (it turns brown). rec leans a little to orange in the sakura themes. | the developers' decision |
| The mic meter ground | gray.4 in the dark themes (candidate B had a value one step below; made equal so the rule of spec 1 stays). | the developers' decision |

### Takes

| Where | Rule | Basis |
|---|---|---|
| The take switch tag with no room above | Spec 2 puts the switch tag just above the chosen clip. When there is no room above it inside the lanes (the first track row, or a row scrolled to the top edge), the tag shows right below the clip instead, so it is not hidden under the rows above the lanes (the owner reported it could not be seen on track 1). | the developers' reading (user) |

## A-31 MIDI export (the owner's request)

Spec 3, "MIDI export". The owner chose the form (「形」 has 「MIDI」, the row 「入れるトラック」), what 「選んでいるトラック」 means, that muted tracks are in, and that only the status line tells when it is done. The texts below are the developers'.

| Where | Text or rule | Basis |
|---|---|---|
| 「形」 | 「MIDI」 | user |
| The row | 「入れるトラック」: 「ぜんぶ」, 「選んでいるトラック」, 「番号で」 | user |
| The number field, empty | 「1-3, 5」 in gray as the hint | the developers' decision |
| The tracks it takes | 「1 ピアノ ・ 2 ベース ほか 2 本」 (two names at most, as the solo line) | the developers' decision |
| A number with no track | 「8 番のトラックはありません」 in `color.rec`; 「書き出す」 disabled | the developers' decision |
| Text that cannot be read | 「番号は「1-3, 5」のように書きます」 in `color.rec`; 「書き出す」 disabled. A range written backwards (「5-3」) is read as 3 to 5. | the developers' decision |
| How numbers are read | Full-width digits are read as digits; 「、」 and 「，」 as a comma; 「－」 「ー」 「‐」 「〜」 「～」 「−」 「~」 as a hyphen (people type with the Japanese input on). Spaces around commas and hyphens do not matter; a space between two digits (「1 2」) cannot be read. Empty parts (「1,,2,」) are passed by. A number named twice is taken once. 0 is a number with no track. | the developers' decision |
| Which missing number is said | The smallest number with no track. The tracks that exist are still listed under it. Text that cannot be read lists none. An empty field is 「入れるトラックがありません」. | the developers' decision |
| A number that names a vocal track | 「3 ボーカル は声のトラックなので入りません」 in gray; the others are still written | the developers' decision |
| No track taken | 「入れるトラックがありません」 in `color.rec`; 「書き出す」 disabled (also a song with only vocal tracks) | the developers' decision |
| 「範囲」 under 「MIDI」 | 「トラックごと ・ 3 つのファイル」 counts the tracks 「入れるトラック」 takes | the developers' reading |
| Done, one file | 「はじめての曲.mid を書き出しました（MIDI ・ 3 トラック）。」 | the developers' decision |
| Done, 「トラックごと」 | 「3 つのファイルを書き出しました（MIDI）。」 | the developers' decision |
| The place at first | As an audio export, with `.mid`; changing 「形」 changes the ending as it does for audio | the developers' reading |
| A track with no notes in the range | Still written (an empty track), so the numbers of the file's tracks follow the choice | the developers' decision |
| Which tracks are drums | Built-in drum kits and SF2 drum kits (bank 128, the GM drum family) are written on channel 10; plugins on channel 1. The AI link's `export_midi` writes the same. | user |
| A song with no clip | MIDI can still be written: the first track and empty tracks. | user |

### Plugins that are both

| Where | Rule | Basis |
|---|---|---|
| Why | Pianoteq 9 showed only as an effect: its VST3 says `Instrument` and `Fx`, and its LV2 class is `lv2:JucePlugin_LV2PluginClass` (a JUCE name left unexpanded). | the owner's question (user) |
| Both lists | A VST3 with `Instrument` and `Fx` in its sub-categories. An LV2 whose classes give no instrument and no known effect class, with a MIDI input, at least one audio output and more audio outputs than inputs. Such a plugin is in the instrument list and in the effect list; it is one entry of the scan, used either way. LV2 MIDI tools (no audio out) and effects that take MIDI for control (as many outputs as inputs) stay effects. An LV2 of unknown class with a MIDI input, no audio input and an audio output stays an instrument only (the older rule comes first). | user; the LV2 condition the developers' decision |

## A-32 Singing, step input, folders and plugin favorites (the owner's request)

The rules are in spec 3, "Singing, step input, folders and plugin favorites"; how each is built is architecture chapter 26. Below: what the developers decided where the spec said nothing, what they read into it, and every text they made up (`builder`, the owner checks them after; the step names are `user`). Points marked "(asked: as it is, user)" were put to the owner, who kept them as built. In "Basis", "the lead" is the developers' lead.

### Rules shared by the features

| Where | Rule | Basis |
|---|---|---|
| Protocol and telemetry | Protocol 41, telemetry 6 (V9's tuner bytes in the mic meters, P3's reference bands after them behind flag bit 3). The song file stays 7, as spec 3 says. | the developers' decision (the lead) |

### V1 The lyrics lane

| Where | Rule | Basis |
|---|---|---|
| One line per tick | A tick holds one line. Moving a line onto a taken tick replaces the line there; a paste replaces lines on the same ticks. Writing on a taken tick does nothing (the screen opens the edit box of that line instead). | the developers' decision |
| The text | Control characters become spaces, the ends are trimmed, at most 80 characters; Enter on an empty box keeps nothing. | the developers' decision |
| Choosing, dragging | A click chooses a line without moving the play line. A drag snaps to beats while they are shown, else to bars; Shift does not free it. | the developers' decision |
| Paste | The k-th non-empty line goes to the clicked bar + k. If any line would go past the song's limit, the whole paste is refused. Ctrl Enter keeps; the box is `size.shelf` wide; the status line says how many lines go from which bar. | the developers' decision |
| Right-click | On an empty place: 「歌詞を貼る…」. On a line: 「歌詞を直す」, 「歌詞を貼る…」, 「消す」. | the developers' decision |
| The lane's look | As the marker lane. | the developers' decision |
| The strip | `size.meter.slim` high, under the input meter; shown only when no band falls under its smallest height and the arrange keeps its track rows. Face `color.gray.0`, the line in `text.l` weight 600 `color.gray.8`, the lit part in `accent.ink`, 「つぎ：…」 in `text.s`. Lit characters = floor(part of the line's time × n) + 1 (counted as graphemes). Before the first line: the first line, unlit; after the last line's time: nothing. During a count-in the record start is used. | the developers' decision |
| The arrange moves | Because the strip takes its height only while playing, the arrange moves 24 px when play starts and stops. (asked: as it is, user) | the developers' note |
| 「表示」 | The two rows come before 「鳴っている音を光らせる」. | the developers' decision |
| History rows | 「（何を）」 is the line's text; an edit shows 「前 → 後」; a paste shows 「N 行」. | the developers' decision |
| Sections | Whole-section operations (A2) move and delete lyric lines with the bars. Line ids are not in the song file. | the developers' decision |
| Not done | AI tools for lyrics; lyric events in MIDI files. | the developers' note |
| Wording | 「つぎ：{text}」 (`lyrics.next`), 「歌詞を直す」 (`menu.editLyric`), 「1 行ずつ、1 小節ごとに並べます。空の行はとばします。」 (`lyrics.pasteHint`), 「貼る」 (`lyrics.paste`), 「{count} 行を {bar} 小節目から並べます」 (`lyrics.readPaste`), 「{count} 行」 (`history.lines`). | builder |

### V2 Effects on what you hear while singing

| Where | Rule | Basis |
|---|---|---|
| Where in the path | Right after the voice input, before the track's inserts and clips; the recording ring is not touched. | the developers' decision |
| Plugins | The monitored voice still goes through the track's inserts (plugins too), so the list's line says 「録音には入りません。聞こえる声だけにかかります」 (user). | the developers' note |
| The reverb | A fixed room: decay 1.8 s, size 70 %, predelay 25 ms, high cut 6 kHz, low cut 250 Hz, width 100 %. The dry voice is kept and the wet sound added at %/100 × 2 (10 % is −22 dB under the voice, 100 % −2 dB). | the developers' decision |
| 「明るさ」 | A high shelf at 4 kHz, Q 0.707. | the developers' decision |
| Keys and steps of the values | 1 % and 0.1 dB a step; ← → change and keep each step; a double-click types a value. | the developers' decision |
| While 「モニター」 is off | The list is disabled with a tip; the values stay as they were. | the developers' decision |
| The song | Kept per track in the session (left out at 0 % and 0.0 dB). Not a step, but it marks the song changed (so the recovery file has it). A duplicated track does not get them. | the developers' decision |
| Where it is shown | Only when the right half of the input meter has room (as the arpeggio's button). | the developers' decision |
| Questions | 「効果 ▾」 does not look lit while an effect is on. Session data that is not a step marks the song changed (V2's rule; V4's punch follows it, user). The button is not lit (user: as it is). | the developers' note |
| Wording | 「モニターの効果」 (`meter.monitorFxMenu`, the list's name for screen readers), 「「モニター」がオンのときに使えます」 (`meter.monitorFxOff`). | builder |

### V3 Voice presets

| Where | Rule | Basis |
|---|---|---|
| How 「強さ」 scales | amount = strength / 60 up to 60 %, then half as fast, 1.5 at 100 %. Parameters that say how much an effect does move from their neutral value by the amount; the compressor's 「持ち上げ」 grows with it so that 100 % is not quieter. | the developers' decision |
| 「（変えてあります）」 | Values moved by automation lanes do not count as a change by hand. | the developers' reading |
| Preview | A drag of 「強さ」 goes through the mixer's previews; when the engine is busy, previews are dropped first. | the developers' decision |
| The strips | While any vocal track exists, every strip keeps one or two rows above its inserts, so that inserts line up. The preset button has the accent; a long name is cut with an ellipsis and a tip. | the developers' decision |
| 「強さ」 keys | ← → ↑ ↓ 1 %, with Shift 10 %, Home 60 %; Enter or a double-click types a value. | the developers' decision |
| The song | Track `voice: {preset, strength}`, inserts the preset put `voice: true`. The strength is written even at 60 %. (asked: as it is, user) | the developers' decision |
| Questions | With automation writing on, 「強さ」 writes no points. Choosing the preset that is on again puts its chain in again: hand changes and lanes on those inserts are gone. 「ラジオ」 at 100 % lifts the sound about 20 dB, and noise with it (to be heard). (asked: as it is, user) | the developers' note |
| Wording | 「インサートがいっぱいで、声の音を入れられません。インサートをあと {free} つ空けてください」 (`msg.voiceNoRoom`), 「{track} ・ {preset}」 (`history.voice`), 「{track} ・ 強さ {from} → {to} %」 (`history.voiceStrength`). English: Voice, Amount, Clear, Gentle, Radio, Big hall, Rap. | builder |

### V4 Punch in

| Where | Rule | Basis |
|---|---|---|
| The take's place | From the range's start (or where recording began, when inside the range) to the range's end. | the developers' reading |
| What is kept | A key pressed inside (start in, end out), its length cut at the end. A key pressed within half a click before the start and held to it is kept from the start; earlier ones are not. Controllers: their moves inside, and the value at the start written at the head. No take when nothing is kept. | the developers' decision |
| With the loop | The window is where the loop and the range overlap; a loop that does not reach the range keeps nothing; one take per pass. | the developers' reading |
| 「重ねる」 | Does nothing while 「パンチ」 is on: inside the range the new take replaces. | the developers' reading |
| Clips at the edges | Cut first (as 「クリップを切る」), all in the one step 「録音」; over an empty place, a clip of the range's length. | the developers' decision |
| Vocal tracks | The file holds the whole pass; the take points at the frames inside the range. Stopped inside the range: the clip still fills the range. Stopped before it: nothing. The recovery file goes the same way. | the developers' decision |
| What is heard | The recording track is silent only inside the range; outside it the old clip plays. | the developers' reading |
| The switch and the range | With no range, turning it on makes one (the chosen clips' span, else 2 bars from the play line's bar). Drawing a range turns 「パンチ」 on. An empty range is not kept. Not while counting in or recording. | the developers' decision |
| The screen | 「パンチ」 between 「ループ」 and 「重ねる」, no key. The red range is shown only while 「パンチ」 is on; Alt-drag draws it, edges drag, to the grid, Shift without it; one intent on release, Esc cancels, no drag while recording. | the developers' decision |
| The song | `session.punchOn`, `session.punch` (left out at their defaults). Older meloet drops them on save. | the developers' decision |
| Not done | AI tools for punch. | the developers' note |
| Wording | No new Japanese text. English: Punch, Recording range. | builder |

### V5 Fixing a sung pitch note by note

| Where | Rule | Basis |
|---|---|---|
| Blobs | Points every 10 ms; unvoiced over 30 ms splits; a new blob where the pitch, averaged over 150 ms, leaves the blob's mean by 0.6 semitones; blobs under 60 ms join a neighbour; in-between slides under 150 ms join; edges moved within ±10 points to where the pitch crosses. | the developers' decision |
| The fixes | Kept on the take (`fixes`: from, to, cents, flatten, in frames of the file); each fix makes a take with a new id. Moves within ±1200 cents. 「スケールに寄せる」 uses the song's scale even with the lock off, to the nearest note (the lower on a tie). Comped clips can be fixed. | the developers' decision |
| The line | The thin line is drawn as the pitch after the fix, not as sung. (asked: as it is, user) | the developers' decision |
| Choosing blobs | The choice is the screen's only and does not come back with undo (as the note selection does). (asked: as it is, user) | the developers' decision |
| Known limit | The pitch is found twice (for the screen and for the made sound). A 3-minute take: 3.5 s to find, 5.7 s to make. | the developers' note |
| Wording | 「—」 (`voice.none`), 「声のノートを選ぶと使えます。上下に引くと半音ずつ、Shift を押しながらだと細かく動きます」 (`voice.hint`), 「声の高さを調べています」 (`voice.listening`), 「音のファイルが読めないので、声の高さを出せません」 (`voice.unreadable`), 「{cents} セント」 (`voice.moveReading`). | builder |

### V9 Tuner

| Where | Rule | Basis |
|---|---|---|
| Which track | The selected vocal track, else the first armed vocal track (the one the input meter shows). | the developers' reading |
| The reading | A pitch point every 10 ms on the input; about 20 readings a second, each the middle of the voiced points among the last five when there are three or more, else 「—」. | the developers' decision |
| Where it is drawn | Under the input meter's canvas (a cover slot), as other 60 Hz parts. | the developers' decision |
| Narrow windows | The label 「モニター」 hides first; the switch hides only when there is no room for it. | the developers' decision |
| The setting | In `settings.json` (a meloet setting, as spec 3 says). | spec 3 |
| Wording | No new text. | — |

### W4 Step input

| Where | Rule | Basis |
|---|---|---|
| Which keys | The keys as pressed (not as the engine plays them): with the arpeggio on, the pressed key is written. It works with no output. With a fixed velocity, the velocity as it sounds. | the developers' reading |
| A chord | The first key writes the note at once; keys pressed while it is held are added to the same step (「ノートを書く（N 個）」), and all its notes are chosen. | the developers' decision |
| Moving on | When all keys are let go, the play line goes to the chord's start + one grid step; not when nothing was written, when the line moved meanwhile, or when another step was made. A grid step stops at the next time-signature change. ← → go to the previous or next grid line (1-bar triplets count 2/3 bar). Undo does not move the play line back. | the developers' decision |
| Scale lock | Keys outside the scale are not written (not for drums, and not for plugins that name their keys). Drum keys without a row are written. | the developers' decision |
| Not written | While a shelf row is auditioned, while an AI batch is open, or while the roll shows a vocal clip. 「さっきのを残す」 collects nothing while it is on. | the developers' decision |
| The switch | Always shown (the fit of the tool row does not change); disabled unless stopped, with a tip. Esc does not turn it off. It turns off on play, count-in, record, closing the roll and another song. | the developers' decision |
| Known | The first chord that makes a new clip makes the roll fit its view again. | the developers' note |
| Wording | 「1 音ずつ ・ 弾くと再生ラインに {grid} のノートを書きます。← → で動かします」 (`status.stepInput`), 「止まっているあいだだけ使えます。」 (`pr.stepInputBusy`). | builder |

### W5 Shaping chosen notes

| Where | Rule | Basis |
|---|---|---|
| 「ストラム」 | Notes that start within 120 ticks (a 64th) of a chord's first note are one chord; the k-th note starts at the first + k × ms (in time). Ends stay unless a start would pass its end (then the note moves, keeping its length). A one-note chord does not change. Enter in the box is 「上から」. | the developers' decision |
| 「ゆれ」 | A whole number of ms within ± the box; lengths kept; a new random seed each press (as 「ばらつき」). | the developers' decision |
| Inside the clip | Starts of 「ストラム」 and 「ゆれ」 stay inside the clip (its start to its end − 1); a note already outside is not pushed further; the clip does not grow; nothing goes before the song's start. | the developers' decision |
| 「移調」 | All chosen notes move the same; at the end of 0–127 they stop where the first note reaches it; no move is no step. | the developers' decision |
| 「上下を反対に」, 「後ろから」 | New key = lowest + highest − old. Starts are mirrored around the middle of the earliest and the latest start; lengths kept; chords stay chords. | the developers' reading |
| The panel | The heading folds and is closed at first; 「上から」 「下から」 go on the next line (the panel is 240 px). No result on the status line. | the developers' decision |
| Wording | 「5〜200」 (`value.strumRange`), 「1〜50」 (`value.jitterRange`), used in the range texts (「ストラムは 5〜200 なので…」). English: Shape notes, Strum, From top, From bottom, Shake, Transpose, Shape, Upside down, Backwards; steps Strum, Shake the timing, Transpose, Turn upside down, Make it backwards. | builder |

### V5 Opening the piano roll on a vocal track

| Where | Rule | Basis |
|---|---|---|
| The clip shown | The clip pressed last, else the track's first chosen clip, else the clip under the play line, else the track's first clip. E does not change the arrange's choice. A vocal track with no clip opens the roll with what it showed before. | the developers' reading (spec 3, user) |
| Tools on a vocal clip | 「書く」, 「消す」, 「和音の形 ▾」, 「調の和音」 and 「進行から並べる ▾」 are 「使えない」 (as on drums); 「選ぶ」 shows lit; 「1 音ずつ」 is 「使えない」 but can be turned off when on. Scale lock and the scale list stay usable (「スケールに寄せる」 needs them). No tip text on the disabled tools. | the developers' decision |
| 「ピアノロールでひらく」 | Not added to vocal tracks' heads or audio clips' menus (spec 3 lists it for keyboard tracks). | the developers' reading |

### V5 「作り方」 of the pitch (user)

| Where | Rule | Basis |
|---|---|---|
| The row | The first row of the right panel (it belongs to the clip, not to the chosen blobs, and the hint below the tools speaks of the tools): 「作り方」 and the choice, which opens a list (spec 2 "List", as 「揃える」 of 「選んだノート」). Picking the choice it has sends nothing. While counting in or recording the row is 「使えない」 and still shows the choice. | the developers' decision |
| When 「声向き（PSOLA）」 cannot be used | When the clip is stretched to the song's tempo, and also when its 「音の高さ」 is moved with 「声の感じを保つ」 off (the voice's engine keeps the character, so the stretcher makes it then): the row shows 「なめらか（Stretch）」, which is what makes the sound, and 「声向き（PSOLA）」 is disabled in the list. No note says why (the wording is not decided; the disabled look only). The clip keeps its choice: once the engine can be used again, 「声向き（PSOLA）」 comes back. | the developers' reading of user |
| What is made again | The made sound's key holds the engine that makes it, so a change of 「作り方」 makes the sound again only where it changes the engine (a tuned or fixed clip that plays its file at its own speed). A clip that is neither tuned nor fixed has nothing made for it either way. | the developers' decision |
| The song file | `shape.pitchMethod: "stretch"`, left out at 「声向き（PSOLA）」; a value meloet does not know reads as 「声向き（PSOLA）」. The file stays version 7; older meloet drops it when it saves. | the developers' decision |
| Wording | 「作り方」 (`voice.method`), 「声向き（PSOLA）」 (`voice.methodPsola`), 「なめらか（Stretch）」 (`voice.methodStretch`), the step 「音程の作り方を変える」; English "Method", "Voice (PSOLA)", "Smooth (Stretch)". The English step name "Change the pitch method" is the developers'. | user |

### P1 Folders

| Where | Rule | Basis |
|---|---|---|
| Choosing several tracks | Shift-click on track heads chooses several (the screen's only, not core's selection). | the developers' decision |
| 「フォルダにまとめる」 | In a track's right-click menu after 「下へ動かす」. Disabled when a chosen track is already in a folder, at 16 folders, and while counting in or recording. New names 「フォルダ」, 「フォルダ 2」 … (「Folder」 in English). | the developers' decision |
| The folder row | `size.row` high. Right-click: rename and 「フォルダをほどく」; a double-click renames. Folded, it draws its tracks' clips thin in the tracks' colors (in the `arrangeLanes` region). Folder rows cannot be dragged. | the developers' decision |
| Dropping a track | On a track: upper half before it, lower half after it (in that track's folder). On a folder row: upper half outside, before the folder; lower half inside (first when open, last when folded). Below the last track of a folder: on that row inside, on the next row outside. The insert line is indented inside a folder. | the developers' decision |
| Members stay together | A folder's tracks are always next to one another (moves are mended). Deleting or taking out its last track removes the folder in the same step. A new, duplicated or bounced track under a folder's track joins it. | the developers' decision |
| M of a folder | A step (「ミュート」 / 「ミュートを外す」), kept in the song, usable while recording. It silences the bus and its tracks with their sends; the tracks' M buttons do not change. Mute sets do not hold folder M. (asked: as it is, user) | the developers' decision |
| S of a folder | Solos all its tracks (a toggle; not a step). | spec 3; the toggle the developers' reading |
| The bus strip | The folder's name, 「{n} トラック」 in the instrument slot, a `color.gray.2` face as the returns, ● disabled. | the developers' decision |
| Automation | Folders have no automation lanes (the returns have none either). (asked: as it is, user) | the developers' decision |
| Keyboard knobs (P5) | A knob can be tied to a folder's strip (`"folder"` in `knobTies`). | the developers' decision (the lead) |
| Export | The song and 「トラックごと」 go through the folder buses. With P4 「通さない」 the folder buses stay and only the master is left out. | the developers' decision |
| Sidechain (P2) | A folder is never a key source; its inserts have no 「何の音で下げるか」 row. | the developers' decision |
| Not done | AI tools for folders; recording into a folded folder shows no clip; the audition of a new track does not go through the folder. | the developers' note |
| Wording | 「{n} トラック」 (`mixer.folderOf`), 「たたむ」 (`arrange.foldFolder`), 「ひらく」 (`arrange.unfoldFolder`), 「フォルダの名前」 (`arrange.folderName`), 「{folder} ・ {count} トラック」 (`history.folder`), 「{track} ・ {folder}」 (`history.trackFolder`). | builder |

### P2 Sidechain

| Where | Rule | Basis |
|---|---|---|
| What is heard | The other track's sound after its fader and pan (as sends take it), the louder of left and right; no delay. | the developers' reading |
| Muted and soloed-away tracks | A muted track gives no key. A track that solo silences still gives its key: it runs silently (20 ms ramps). Its played keys are then not heard either, an exception to the rule that played notes sound under mute and solo. (asked: as it is, user) | the developers' decision |
| Loops | A track whose sound already depends on this one is gray in the list with a tip. A song file with a loop keeps the upper track's key. | the developers' decision |
| Where the row is | Only on track inserts (not the returns or the master). Hidden by the parameter search when it does not match. Replacing the effect resets the key; moving the slot keeps it; deleting the source track resets it in the same step. | the developers' decision |
| The button | 「{name} ▾」; accent when another track is chosen. | the developers' decision |
| 「キックでへこませる」 | −30 dB, 8:1, 1 ms, 150 ms, 持ち上げ 0. With 「このトラック」 it only squashes its own sound; should choosing it pick a drum track? (asked: as it is, user) | the developers' decision |
| Known limit | A plugin with latency after a keyed compressor delays the key. | the developers' note |
| Wording | 「{name} ▾」 (`params.keyChoice`), 「このトラックの音を使っているので、えらべません」 (`params.keyLoop`). | builder |

### P3 A reference track

| Where | Rule | Basis |
|---|---|---|
| Where it is mixed | After the master's inserts, delayed to match the master's latency; 10 ms to switch, 20 ms gain moves. It keeps sounding for the listening delay after stop. | the developers' decision |
| The song's loudness | Integrated loudness of the play going on, once 3 s were measured; between plays the last one holds. Until then the reference goes to the export's target loudness and the status line says the gain comes with playing. | the developers' decision |
| Shorter than the song | After the reference ends there is silence (not the song). (asked: as it is, user) | the developers' decision |
| Removing while heard | The reference fades out in 10 ms, then the song in 10 ms (about 20 ms thin). (asked: as it is, user) | the developers' decision |
| Seeking while heard | A short silence until the read-ahead catches up. | the developers' note |
| The song | `session.reference` (the file's place), left out when there is none. | spec 3 |
| Wording | 「再生しているあいだ、曲の代わりに参考曲を聞きます」 (`transport.referenceTip`), 「参考曲のファイル」 (`transport.referenceMenu`), 「読みこんでいます…」 (`transport.referenceLoading`), 「参考曲にできないファイルです」 (`transport.referenceUnreadable`), 「曲を 3 秒ほど再生すると、大きさをそろえます」 (`msg.referenceUnmatched`), 「「{file}」は参考曲にできません（できるのはモノとステレオの wav ・ flac ・ mp3 ・ ogg ・ aiff）。」 (`msg.referenceUnreadable`). | builder |

### P4 Per-track export without the master

| Where | Rule | Basis |
|---|---|---|
| The row | Under 「形」, above 「音の大きさ」. The choice is kept whenever the dialog is open; it changes the sound only for 「トラックごと」 with an audio format. | the developers' decision |
| 「通さない」 | Leaves out the whole master, its pan too. | the developers' reading |
| The check | The same as without 「通さない」: the largest of all files; counts summed; stopped master plugins still listed. | the developers' decision |
| The AI link | `render_audio` per track still goes through the master. | the developers' decision |
| With P1 | Files of 「通さない」 go through folder buses (not the master). | the developers' decision |
| Wording | 「マスターを通さないので、トラックのフェーダーを下げてください。」 (`export.checkOverHintTracks`, the over-0-dB hint). English: Master, Leave out, Go through; "The files do not go through the master: lower the track faders." | builder |

### P5 Keyboard knobs (MIDI learn)

| Where | Rule | Basis |
|---|---|---|
| A knob | Channel 1–16 and CC 0–119 (the mode messages are not knobs). One to one both ways: tying a knob to a new target unties the old one in the same step. The control change that ties does not move the value. | the developers' decision |
| What a tied CC reaches | Tied CCs, and every CC while learning but one that lets go of a held sustain pedal or modulation wheel (that one goes on as before and ties nothing), stop at the MIDI thread: not the instrument, a recording or the pedal display; what the keyboard held of that controller is let go first. A tie wins over CC 7, 64 and 1. | the developers' decision |
| Learning | Not while counting in or recording. The status line while learning wins over other notices. Untying says nothing. | the developers' decision |
| Value mapping | Faders and sends: v/127 on the fader's scale (0 is −∞, 127 is +6 dB). Pan: 64 is C, 0 L100, 127 R100. Built-in parameters as their panel bar (log for Hz). Sound knobs: v/127 × 100 %. Plugins: v/127 normalized. Values jump. | the developers' decision |
| Steps | One 300 ms timer for all knobs; one step per knob that moved. Undo, redo and 「ここまで戻す」 keep the waiting values first; a replaced song drops them. Lanes as the mixer's drag. A new instrument unties its parameters. Ties that are unknown, doubled or gone are skipped on read. | the developers' decision |
| The screen value | The value on the screen moves only with the step (after 300 ms), not while the knob turns; spec 3 says at once. (asked: as it is, user) | the developers' note |
| Names | Channel 1 is 「CC 21」, the others 「CC 21（チャンネル 2）」. The history's place is 「ミキサー」. | the developers' decision |
| Menus | One row; also on returns; not on stopped plugins or disabled knobs. Esc: after menus and tips, before 「キーで弾く」. | the developers' decision |
| The list's room | The list counts in the meter row's width, so in a narrow row the arpeggio's ▾ goes into the overflow part sooner while there are ties (in Japanese at 1280×720 it is there with or without ties). (asked: as it is, user) | the developers' note |
| Wording | 「つまみを割り当てました：{tie}」 (`msg.knobTied`, e.g. 「CC 21 → 2 ベース の音量」), 「鍵盤のつまみ」 (`knob.listLabel`), 「CC {cc}（チャンネル {channel}）」 (`knob.ccChannel`). | builder |

### P11 Plugins saved with their settings as favorites

| Where | Rule | Basis |
|---|---|---|
| The file | `plugin-favorites.json`, version 1, beside the settings, written the safe way. Ids are only for the running meloet. Names may repeat. Only the state is kept (not a plugin instrument's output sets). The role comes from the slot. | the developers' decision |
| The default name | 「（プラグイン） ・ N」, the smallest free N; the plugin's name cut to fit 40 characters. Categories at most 40 characters; a category that becomes empty goes away; categories in the order made. | the developers' decision |
| In the shelf | Only in 「お気に入り」, under the notices of missing things and before the starred rows; headings open; the count adds those on this PC. The search looks at name, plugin, maker and category. A row has no star and no ▶, and shows the plugin's name and its format mark. | the developers' decision |
| A missing plugin | `color.gray.8` with 「このパソコンにありません」; ↑ ↓ pass it by; right-click works; F and Space do nothing on it. | the developers' decision |
| Menus | In the insert menu after 「とばす」, between separators; in the instrument slot under 「音源を入れかえる…」; disabled for a missing plugin. | the developers' decision |
| The box | At the click, `part.zoomlist.width` wide, rows `size.toolbar`; 「残す」 Enter, 「やめる」 Esc. 「消す」 asks nothing. Everything works while recording. | the developers' decision |
| Loading | Load, then the state is put in, then the plugin plays (the state is in before the first sound). A refused state counts as a failed load. | the developers' decision |
| Known limits | No limit on the number (file size; the file is written on the core thread). No time limit on asking a plugin for its state. | the developers' note |
| Wording | 「お気に入りの名前」 (`favorite.nameLabel`), 「カテゴリの名前」 (`favorite.categoryLabel`), 「「{name}」をお気に入りに残しました」 (`msg.pluginFavoriteKept`). | builder |

### Tips on every cut text (user)

| Where | Rule | Basis |
|---|---|---|
| Which texts | Any text cut with 「…」 by CSS, cut off with no 「…」 (`data-cut-off`: the drum names of the piano roll's key column, the shelf's heading, the stopped plugins of the export, the mixer band's 「メーターの単位」 at 125 %), or shortened by the code (`data-cut-whole`: 「選択 7 ノート ・ C3 E3 G3 C4 …」 on the status line holds the sentence with every name). Resting the pointer 0.6 s shows the whole text in the term tip's box. | user |
| Drum names | A drum row's own tip is its note name. When the drum name is cut, the tip shows the whole name in the term's place, then the note name (「コンガ（高 ・ ミュート） — D#4」). | the developers' decision; kept as it is (user) |
| Rows that cannot be pressed | The name of a disabled output or input row is found by place (the pointer goes through the disabled button to the row), so it shows too. | the developers' decision |
| Not tipped | Text boxes being typed in (search fields, name fields) get no tip: it would cover what is typed. Numbers cut at the edge of a scrolled view (ruler numbers, mixer strips scrolled past the edge) are not cut texts. A band tab count hidden when the row is narrow (spec 3) is hidden, not cut. A marker name covered by the next marker (the piano roll's ruler, the arrange's marker row) is covered, not cut: no tip (user). | the developers' decision |

### Dragged borders (user)

| Where | Rule | Basis |
|---|---|---|
| Which borders | The one under the arrange, the one between two open lower bands, and the left border of the right panel. The request named the shelf's right border; the shelf is on the right rail (spec 3), so the border it has toward the arrange is its left one, which it shares with the params panel. | the developers' reading of user |
| One width for the right panel | The shelf and the params panel share one place and one border (spec 3), so they share one chosen width: bringing the other one to the front does not move the arrange's edge. | the developers' decision |
| The strip that takes the pointer | `space.1` deep, lying just inside the band or panel it sizes (the top of a lower band, the left edge of the right panel), so the scroll bars at the arrange's bottom and right edges stay whole. It takes no room. The pointer has the OS shapes `row-resize` and `col-resize` (spec 2: other cursors use the OS shapes). | the developers' decision |
| Hover and held | No look in the spec or the mocks: while hovered or held, the strip's first hair line is `color.gray.8`, the border of spec 2's hover. | spec 2 (hover) |
| While dragging | The arrange and the bands (or the panel) are drawn at the dragged sizes, once a frame, in whole px at 100 %. The arrange keeps its form (the overview or track rows) until the release, so no WebGL region comes or goes during a drag; Rust decides the form for the released height. | the developers' decision |
| The release | Keeps the heights of every open lower band as shown, not only the two at the border: the newest band grows first, so a band left automatic would take the room given to the arrange. A band can so keep a height it was given in a lower window; a double click gives the automatic heights back. Nothing is sent when nothing moved. | the developers' decision |
| The double click | On either border of the lower bands: every open lower band to its automatic height. On the panel's border: the automatic width. | the developers' decision |
| Heights | A chosen height may be more than the spec's largest (the undo history, 248 smallest and largest, could not change otherwise), never less than its smallest, and never more than fits with the arrange at 40 and the other band at its smallest. | the developers' reading of user |
| Widths | From `size.shelf` up to where the arrange keeps 680 (`WORK_MIN_WIDTH` in `crates/meloet-core/src/layout.rs`; A-34). | the developers' reading of user |
| Known limit | While the lyrics strip is shown (V1), releasing the arrange less than 24 under the height where it becomes track rows takes the strip away, and the arrange gets those 24 back. Not with the mixer alone (A-34). | the developers' note |

## A-33 Tools for intermediate and advanced users (the owner's request)

Readings and texts the developers made up for these features. Each item has its own table below; texts not decided by the owner are marked "(to ask)". The owner kept every reading and text marked "(to ask)" below as built (user), so they count as decided.

### F1 The command palette

| Where | Rule | Basis |
|---|---|---|
| The key | <kbd>Mod</kbd> <kbd>Shift</kbd> <kbd>P</kbd> was free in spec 4 (<kbd>P</kbd> alone is the shelf; <kbd>Mod</kbd> <kbd>Shift</kbd> was only Z, S, E). Pressing it again closes the box. Not while a dialog is in front, like the other keys that act behind it. | the proposal card; the developers' decision |
| Menu row | 「表示」 has the row 「名前でさがして実行…」 with its key (<kbd>Mod</kbd> <kbd>Shift</kbd> <kbd>P</kbd>), after 「パラメータ」 in the band rows, so 「表示」 keeps its two separators (mock R5-Menus); it is also in the key list (「表示」). The palette does not list its own row. | user (the row in 「表示」); the place in the list: the developers' decision |
| Look | A box under the menu bar, at the middle: `part.dialog.width` wide, the search bar of the key list on top, List rows (spec 2) under it; the cursor row has the List hover look. No mock board. | the developers' reading of spec 2 |
| What it finds | Japanese and English names both, hiragana and katakana alike (so 「のーま」 finds 「ノーマライズ」), full and half width alike, case and marks left out; the key text too (「ctrl z」). Hiragana does not find a name written in kanji (「とりけす」 does not find 「取り消す」): there is no reading table. | the developers' decision |
| Order | The ones used lately (newest first), then names that start with the text, then names that have it, then table order; the jumps last; at most 50 rows. With nothing typed: the recent ones, then the table. | the developers' decision |
| Recent | At most 8, kept while the page lives (not in the song or the settings file); changing the language loads the page again and forgets them. Jumps are not kept. | the developers' decision |
| Child rows | Shown as 「親 ▸ 子」 (「テーマ ▸ ライト」). Not 「最近ひらいた曲 ▸」 or 「ミュートのセット ▸」. | the developers' decision |
| Lists made from the song or the PC | The rows of 「雛形から新しい曲 ▸」, 「雛形からトラックを足す ▸」, 「雛形を消す ▸」, 「残したミックス ▸」 and 「受ける鍵盤 ▸」 are named by their place, which changes when a template, a kept mix or a keyboard comes or goes: they are not in the palette or the key list, and stay in their menus. A key kept under one of those places does nothing (it is not written on the menu bar, not shown in the key list, and its key stays taken until the keys are put back), as a key of any operation that no longer exists. A row such a list has whatever the data is named by a word of its own, not by its place: 「今のミックスを残す…」 (`menu.mixSnapshots/keep`) and 「すべての鍵盤」 (`menu.keysFrom/all`) are in the palette and the key list under the same words, with 「トラック」 and 「選んだトラック」, and do what their rows do. A key kept under the ids these two rows had (`menu.mixSnapshots/0`, `menu.keysFrom/0`) is not carried over to them: it does nothing, as above, and the person sets the key again. The template lists have no such row (their 「まだありません」 is there only while there are none, and does nothing). | user |
| Right-click rows | Of the selected track: what its menu has beyond the 「トラック」 menu (「ピアノロールでひらく」, 「このトラックを音にする」, 「トラックを複製」, 「フォルダにまとめる」 for that one track, …). Of the chosen clips: 「名前を変える」, 「逆にする」, 「ノーマライズ」, 「音のクリップにする」, …; the two rows below say which others. Rows that need a pressed place (「ここで切る」, 「ここにクリップを作る」) are not in it. | the developers' reading of the card |
| Right-click rows as operations | A right-click row that acts on one thing and makes sense on the selection too is an operation of its own, in the palette and in 「キーの一覧」 (where a key can be set for it), under the row's words: the operation acts on the selection (the selected track, the chosen clips), the row on the thing right-clicked, as before. Where 「the selection」 has no clear meaning, the row stays without one. A row that does what an operation of the menu bar or the palette already does names that operation and keeps acting on the thing right-clicked. Rows that act only on the thing pressed or choose a value, text field rows and ▾ lists stay as they are, with no operation. | user |
| Right-click operations with a name already used | 「雛形として残す…」 of a track's menu keeps the selected track (`tracks.keepTemplate`; 「ファイル」's row of the same words keeps the song), and 「ピアノロールでひらく」 of a clip's menu opens the piano roll on the chosen clip (`arrange.openInPianoRoll`; the track menu's row of the same words opens it on the selected track): each is listed with its own 「選んだトラック」 or 「選んだクリップ」. The boxes they open from the palette or a key open under the menu bar. | user |
| Jump to a track | Selects it (the same intent as pressing its head) and scrolls the arrange so the whole row shows; a track in a folded folder is only selected. | the developers' decision |

Texts (`builder`, all "(to ask)"):

| Key | Japanese | English |
|---|---|---|
| `key.palette` | P | P |
| `menu.palette` (the 「表示」 row, the key list row, the box's name) | 名前でさがして実行… | Find and run by name… |
| `palette.search` (placeholder) | 操作やトラック、マーカーの名前… | Name of an action, track or marker… |
| `palette.none` | 見つかりません | Nothing found |
| `palette.toTrack` | → トラック「{name}」へ飛ぶ (from the proposal card's sample) | → Go to track “{name}” |
| `palette.toMarker` | → マーカー「{name}」へ飛ぶ | → Go to marker “{name}” |
| `palette.nextMarker` / `palette.prevMarker` | 次のマーカーへ / 前のマーカーへ | To the next marker / To the previous marker |
| `palette.whereClip` / `palette.whereTrack` | 選んだクリップ / 選んだトラック | Chosen clip / Selected track |

### X1 MIDI files from the screen

| What | Reading or text | Source |
|---|---|---|
| Menu row | 「MIDI を読みこむ…」 under 「音のファイルを入れる…」 | the card (user) |
| Step name | 「MIDI を読みこむ」 | developers (to ask) |
| Dialog heading | 「テンポと拍子」 | developers (to ask) |
| Dialog text | 「{file} のテンポと拍子を、曲に入れますか？」, 「ファイル　{bpm} ・ {meter}」, 「曲　{bpm} ・ {meter}」, 「ファイルの中で {count} 回変わります」 | developers (to ask) |
| Dialog buttons | 「やめる」, 「入れない」, 「入れる」 (bright, Enter) | developers (to ask) |
| Box of a held MIDI file | 「落とした小節から、新しい鍵盤のトラックに入れます。」 | developers (to ask) |
| Status line | 「{file} を {tracks} 本の鍵盤のトラックに読みこみました（{notes} ノート）。」, 「{file} は MIDI のファイルとして読めませんでした。」, 「{file} にはノートがありません。」, 「{file} はノートが多すぎます（{max} まで）。」, 「MIDI のファイルを持ってきています ・ 落とすと、枠の小節から新しい鍵盤のトラックに入れます」 | developers (to ask) |
| When to ask | Only when taking the file's tempo and meter would change the song's timeline (a file with no tempo is 120 in 4/4, as the standard says) | developers |
| Program to sound | A small table (`gm_instrument` in crates/meloet-smf/src/import.rs): pianos, mallets, organs, guitars, basses, strings, pads, brass, reeds and pipes, synth leads to the nearest built-in sound; 47 and 113 to 127 to the grand piano | developers |
| Several MIDI files dropped | None is read (each would ask its own question); while they are held no frame shows and the box has the gray.8 border of a file that cannot be added. Text 「MIDI のファイルは 1 つずつ落としてください」 (status line, `msg.midiMany`) and the same with 「。」 in the box (`drop.midiMany`) | user (nothing goes in); the text: developers, builder (to ask) |
| MIDI and audio files dropped together | The audio files go in as they do alone, one MIDI file at the bar of the same place (two or more MIDI files: none); the box and the line speak only of the audio files | developers |
| A MIDI file a plugin dragged out of its window and let go of over meloet's window (a plugin under Wine, architecture 20-17) | Over a keys track of the arrange: into that track, as one new clip from the head of the bar under the pointer to the end of the bar of the last note's end, holding every note of the file (all its tracks and channels). Anywhere else over the window: as a MIDI file dropped (new keys tracks at the end, from the head of the bar under the pointer; from bar 1 when not over the arrange's clip area). Never with the file's tempo and meter, and never asking about them. The step and the status line are those of a file dropped (「1 本の鍵盤のトラックに読みこみました」 for the track it went into) | user |
| Where the pointer was when such a file was let go of | Wine cannot say where over meloet's window that was. The window gets the pointer back right after the button went up over it, so the place is that of a pointer event of the page at most 0.4 s before meloet heard of the drop, else of the next one within 1.5 s; with none it was let go of outside the window, and nothing goes in. A pointer event outside the page, or the pointer leaving the page, forgets the place. Core keeps the file 2 s | developers |
| Such a file let go of over a vocal track, or where a clip of the keys track is in the way | As elsewhere over the window: new keys tracks; the clip in the way stays as it is | developers (to ask) |
| Two or more MIDI files a plugin dragged out at once | None goes in, as when they are dropped on the window, and nothing is said (the plugin chose them, not the person) | developers (to ask) |

### E2 Automation curves and shapes

| Text or reading | Where | Basis |
|---|---|---|
| 「線の曲がり方」 | The row of a lane's right-click list that opens the four ways a line goes | made up (to ask) |
| 「まっすぐ」 | A row of 「線の曲がり方」 | made up (to ask) |
| 「ゆっくり始まる」「速く始まる」「S 字」 | Rows of 「線の曲がり方」 | the words of the proposal card (to ask) |
| 「形を入れる」 | The row that opens the four shapes | made up (to ask) |
| 「波」「のこぎり」「階段」「だんだん」 | Rows of 「形を入れる」 | the words of the proposal card (to ask) |
| 「先に、形を入れる範囲を囲んでえらびます」 | Inside a shape's row while no box was dragged | made up (to ask) |
| 「形の速さ」, 「1/4」 | The row that opens the rates, and a rate | made up; the card's sketch says 「速さ 1/4」 (to ask) |
| 「曲がり 40 %」 | The reading while a line is bent: the amount, −100 to 100 | made up (to ask) |
| 「のび縮み 150 %」 | The reading while points are scaled with Alt | made up (to ask) |
| 「オートメーションの線を曲げる」「オートメーションに形を入れる」「オートメーションの点をのび縮みさせる」 | Step names in the history | made up (to ask) |
| The tools are in the right-click list | The card's sketch has 「形 ▾」 and 「速さ」 in the lane's heading; the heading's two lines are full (write, value, points), so the list of the right click has them. | the developers' decision (to ask) |
| The place a line is held by | An empty square of `part.cc.point` with a `color.gray.10` border, `color.gray.0` inside; hovered: the `color.accent.ink` border a hovered point has. Lines narrower than 4 points on the screen, flat lines and lines of a stepped lane have none. The card's sketch has a white circle; the lane draws rectangles only. | the developers' decision (to ask) |
| The stretch of a shape | The box that selects points. Its left and right edges snap to beats (ticks with Shift) as points do; the shape starts at the value of its left corner and goes to the value of its right corner, so the way the box was dragged gives a rising or a falling shape and its depth. | the developers' decision (to ask) |
| 「のび縮み」 | Read as scaling the values (the lead's reading). Stretching the points in time is not built. | the developers' reading (to ask) |
| Stretching points in time | Not now. | user |
| Scaling | Alt while dragging a selected point. The pivot is the lowest selected value, or the highest when the held point is in the lower half of the group. | the developers' decision (to ask) |
| 「S 字」 and a new point | A point put on an S makes it two bends with a point in its middle, so the line stays as it was. | the developers' decision |
| 「波」 | Two points a turn with an S of the amount 0.43 between them: within 2.7 % of the wave's height from a sine wave. | the developers' decision |


### E7 The chord lane

| Where | Rule | Basis |
|---|---|---|
| Where the lane is | Right under the ruler, above the 「歌詞」 lane, as chord charts put chords above the words; with the chord lane hidden, the 「歌詞」 lane stays right under the ruler. A row of `size.row`, counted as a row of the arrange as the lyrics lane is. | user |
| A chord's span | Until the next chord; the last one until the end of the bar where the last clip ends, at least to the end of its own bar. It is worked out each time, never kept. | the developers' decision |
| Where a chord goes | A written chord goes to the head of the beat (Rust floors to it); a moved one to the grid as drawn (beats, else bars), as a lyric line. A key change goes to the head of the bar. | the developers' decision |
| The kinds | The nine the piano roll knows (major, m, 7, M7, m7, sus4, dim, aug) and sus2, m7(♭5), dim7, add9. No slash chords (on-bass) and no sixth chords: C E G A reads as Am7. | the developers' decision (to ask) |
| Names | As the piano roll's chords (「Dm」「E7」「FM7」「Am7」), the root with sharps. Typed names also take flats, ♭ ♯, full-width letters, 「maj7」「△7」「min」「-」「°」「ø」「+」「sus」「add2」. | the developers' decision |
| The key of a place | The last key change at it or before; else the piano roll's scale while it is locked; else none (the box then lists no 調の和音). | the developers' decision |
| Hearing a chord | Pressing a chord of the box sounds it (root in C4–B4, the fixed velocity or 100) on the selected track while held, through 「試し弾き」 (`NotesCommand::Audition`); no step. Letting go over it writes it; moving off it before letting go writes nothing. | the developers' reading of 「押している間だけその場で聞ける」 |
| Lit rows | `color.gray.4` over each chord's span, on the rows of its notes: between the rows' own grounds and the highlighted row's `color.gray.5`. Always on when the lane has chords. | the developers' decision (to ask) |
| Reading notes (「ノートから読む」) | The notes of the clips' shown takes, cut at the clips' ends. Each bar whole, and as two halves when its meter has an even number of beats. Weights: the ticks each pitch class sounds. A chord's score, in hundredths of the sounding ticks t: 100 × the ticks of its tones − 100 × the others − 15 t for each tone missing (under 5 % of the strongest) + 10 t when the lowest key sounding an eighth of the part or more is its root − 20 t for four notes; its root must sound, and four notes need their third and fourth tone. Ties: the bass as root, all tones in the key, the order of the kinds, the lower root. Under 30 t: nothing. A bar is split when the halves give two chords, each at least 50 per tick, and together over 10 per bar tick better. The lane's chords over the read bars are replaced. | the developers' rule |
| Following (「コードについて行く」) | When a chord is changed, moved or deleted, a following track's note (inside its clip) whose chord changed moves: its chord is the one a 32nd note after its start (a played note comes early). It moves with the root the shorter way (a tritone up when the new root's number is higher). A third, fifth or seventh of the old chord takes the new chord's (a sus chord's 2nd or 4th counts as its third); a role the new chord lacks goes to its nearest note. Other notes move with the root; one that was in the key and lands outside goes to the key's nearest note (ties: the lower). Keys stay in 0–127 by octaves. Two notes coming onto one key over each other: the one starting first stays (together: the longer). Writing a new chord moves nothing: a person writing names over what is played does not want it moved. | the developers' rule (to ask: writing a chord moves nothing) |
| Sections | Chords and key changes move and copy with the bars as lyric lines. At a seam, the chord (and the key) sounding where the right side starts is put there when nothing starts there and the left side ends on another. | the developers' decision |
| Tracks | Only keys tracks that are not drums can follow and be read (Rust: an instrument of the drum group; the screen also leaves out a plugin that names its keys). A deleted track stays in the followers for undo. | the developers' decision |
| Wording (to ask) | 「コードを書く…」 (`menu.writeChord`), 「コードを変える…」 (`menu.changeChord`), 「転調を置く…」 (`menu.addKeyChange`), 「転調を変える…」 (`menu.changeKeyChange`), 「調 {key}」 (`chords.keyMark`), 「コード名」 (`chords.name`), 「Am7 など」 (`chords.typeHint`), 「このコード名は読めません」 (`chords.unread`), 「転調を置くか、スケール固定をオンにすると、その調の和音がならびます。」 (`chords.noKey`), 「ほかの形」 (`chords.shapes`), 「押しているあいだ鳴ります ・ はなすと、そのコードになります」 (`chords.pickHint`), 「{root}sus4」「{root}sus2」「{root}m7(♭5)」「{root}dim7」「{root}add9」, 「{count} コード」 (`history.chords`), 「ノートからコードが読めませんでした」 (`msg.noChordsRead`); the steps 「コードを書く」「コードを変える」「コードを動かす」「コードを消す」「ノートからコードを読む」「進行を並べる」「転調を置く」「転調を変える」「転調を動かす」「転調を消す」「コードについて行くのをやめる」. | builder |
| Wording from the card | 「コード」 (the lane), 「コードの帯」 (`menu.chordsLane`), 「ノートから読む」, 「コードについて行く」 (menu row and step). | user (the proposal card E7) |
| Not done | Slash chords; the piano roll's scale lock following the key changes; reading chords from audio; the AI tools (AI1) and harmonies (R2) reading the lane (the model gives `chord_at`, `chords_in`, `chord_spans`, `key_at`); chords in MIDI files; following on 「ノートから読む」 or 「進行から並べる」. | the developers' note |


### Tracks (1024)

No new text: the one of A3 says 1024 (user).

| What | Reading | Source |
|---|---|---|
| A song file of more than 1024 tracks | Does not open; it reads as broken. An older meloet reads a song of more than 64 tracks as broken; the file's version stays 7. | the developers' decision |
| The AI link's lists of tracks | `render_audio`, `measure_mix`, `analyze_bands` and `export_midi` take 1 to 1024 tracks. | the developers' reading of user |
| "Slower" past 128 tracks | Nothing is left out or shown otherwise past 128; it takes longer. One thing shows: with more than 160 meters in the track heads or the mixer, a meter that scrolls into view may come a frame or two late (only the meters in view are measured). | the developers' decision |

### F2 Keys the person sets

| What | Reading | Source |
|---|---|---|
| A key another operation has | Refused: nothing changes, and the row says who has it (「「ミキサー」で使われています」; 「ほかの操作で使われています」 for an operation of a newer meloet). The other way, moving the key and leaving the other operation with none, was not taken: an operation would lose its key without being looked at. To swap two keys, give one of them a free key first. (to ask: refuse, or move with a question?) | the developers' decision |
| One key for one operation | A key set takes the place of all the default keys of that operation (Mod + also stands for Mod = and the number pad's +); the default keys then do nothing (a Mod key is still not passed to the browser). | the developers' decision |
| Esc | Never set, never given up: it is 「ひとつ戻る」 and the end of a drag. While a row waits for its key, Esc gives up the waiting (the dialog stays open). | the brief of the lead; spec 4 |
| Keys that cannot be set | Enter, Space, Tab, Backspace and the arrows (they belong to buttons, boxes, lists and the parts with focus), marks (they move between keyboard layouts), Mac's Ctrl. Always taken (their operations cannot take another key): K (a marker), Mod F (the parameters' search), the digits 1 2 3 (the tools), Mod Alt 1 2 (the scale), Mod Shift P (the palette). The other default keys are free once their operation has another key. | the developers' decision |
| Operations without a key to give up | Rows whose default key no intent of keys.ts names (「再生」「停止」, the tools, 「マーカーを足す」, the marker steps, 「拡大率 ▸」, 「名前を変える」 of the track and clip menus) cannot take a key: their default would stay too. 「名前を変える」 is set through its key-list row (「トラック ／ クリップの名前を変える」). | the developers' decision |
| Rows of the key list split | 「次のテイク ／ 前のテイク」 and 「横に拡大 ／ 横に縮小」 are two rows each, so that each key can be set. | the developers' decision |
| 「そのほかの操作」 | The command palette's operations that are on no row of spec 4 (menu rows without a key, the right-click rows of the selected track and the chosen clip), with the menu or the part as thin text, as in the palette. A right-click row runs on what is selected when its key is pressed. | the developers' reading of the card |
| Where keys work | As the default keys: one letter, digit, Shift or Alt with a letter: not while typing, nor while 「キーで弾く」 is on; Mod keys (but Mod A X C V, which belong to the text) and F keys: while typing too. In the shelf and the undo history band their own keys come first (F, Home). With a dialog in front, only the operations that work over dialogs (play and stop, the 「ファイル」 rows, undo, the view, 「キーで弾く」). Delete with points or a marker chosen, F2 with a marker chosen, K and Alt ← → keep going to the timeline first. | the developers' decision |
| 「はじめに戻す」 | Gives the operation its default key back; refused (with who has it) while another operation has that key. 「すべてはじめに戻す」 forgets every key set, those of a newer meloet too. | the developers' decision |
| Kept | A meloet setting, not a step: `settings.json` `"shortcuts": {"<id>": "<key>"}`, so also in the settings file. An entry of another shape (a newer meloet's) is kept and written back. Reading a settings file takes its keys as the other settings (a file without keys leaves none set). Ids are the command palette's (architecture 27-3). | the developers' decision |
| How a key is written | 「Ctrl Shift K」, 「Cmd Option K」, as in the menus; Home and Delete as in spec 4; End, Insert, PageUp, PageDown, F1–F12 and letters as the key caps say. | the developers' decision |

Texts (`builder`, all "(to ask)"):

| Key | Japanese | English |
|---|---|---|
| `keyList.group.others` | そのほかの操作 | Other actions |
| `keyList.setKey` (tip of the key button) | 押してから、新しいキーを押します | Click, then press the new key |
| `keyList.pressKey` | 新しいキーを押してください | Press the new key |
| `keyList.noKey` | キーなし | No key |
| `keyList.reset` | はじめに戻す (the word of the proposal card) | Back to default |
| `keyList.resetAll` | すべてはじめに戻す | All back to defaults |
| `keyList.taken` | 「{name}」で使われています | Used by “{name}” |
| `keyList.takenOther` | ほかの操作で使われています | Used by another action |
| `keyList.notAllowed` | このキーは使えません | This key cannot be used |


### E3 Warp

| What | Reading | Source |
|---|---|---|
| Where the parts are | The card's mock shows a bar of its own («3 ギター ・ テイク 2», 「ワープ」, 「頭を拍に寄せる」, 「1/8」, 「テンポの見立て 92.4」) and says it is not true to the screen. The parts are a group 「ワープ」 of the panel 「選んだクリップ」 (parameter rows, the 12×12 switch, Buttons), and the marks are drawn over the clip in the arrange (the `arrangeLanes` region; no new region). | the developers' decision |
| The marks | `line.hair` wide, the height of the waveform; `color.accent` on the grid and `color.gray.10` off it (the card: 「だいだい色は拍に合っている頭、白はずれている頭」). "On the grid": within a hundredth of a quarter note (19 ticks). Only the clip of the panel shows them. | the proposal card E3; the tolerance is the developers' decision |
| What stretches when a mark is dragged | The audio between the mark and the onsets beside it; where there is none on a side, up to the end of the audio (the take). A marker already between them is the nearer neighbour. | the proposal card E3 («印を引くと、その前後だけ伸び縮みする»); the ends are the developers' decision |
| How far | A stretch between two markers is at most twice or half the file's speed (the stretcher keeps places right up to there); a drag stops there. | the developers' decision |
| Sticking to the grid | A dragged onset within 6 px (`part.audioclip.handle`) of a line of the chosen grid goes onto it; elsewhere it is free. | the developers' decision |
| 「頭を拍に寄せる」 | Over what the clip sounds; the clip's two ends are held, so a clip cut in two (S) still meets its other half. The grid's lines are counted from the head of each meter change, as the lines drawn are and as 「頭を拍に寄せる」 of a voice counts them (decided by the lead). Markers inside the clip are replaced; those outside stay. The stronger onset wins a line. | the developers' decision |
| Follow | Warp does not turn 「曲のテンポについていく」 on. The markers say "this audio sounds when that frame would have sounded", so they follow whatever the clip does: ticks for a following clip, seconds for one that does not. | the developers' decision |
| 「テンポの見立て」 | Shown only while 「音の頭を見せる」 is on (the onsets are looked for then). Bringing a file in does not set its tempo by itself (it stays 「—」): 「さがす」 takes the guess. | the developers' reading of the card («テンポの分からないファイルは、頭の並びからテンポを推す») |
| 「作り方」 | (See also R4, below.) A warped clip that is tuned or fixed: with 「声向き（PSOLA）」 the voice's own engine makes the pitch and the stretcher lays the warp over it; with 「なめらか（Stretch）」 the stretcher makes both. | the developers' decision |
| Other takes | Warp is of the shown take. A clip of 「いいとこ取り」 can be warped take by take; the waveform shows the warp of the shown take only. 「逆にする」 makes a new file without the markers, as it does with the pitch fixes. | the developers' decision |
| Wording from the card | 「ワープ」 (`clipParams.groupWarp`), 「頭を拍に寄せる」 (`clipParams.snapOnsets`, and the step), 「テンポの見立て」 (`clipParams.tempoGuess`), 「音の頭」 (`clipParams.onsets`). | user (the proposal card E3) |
| Wording (to ask) | 「音の頭を見せる」 (`clipParams.warpShow`), 「{count} 個」 (`clipParams.onsetsCount`), 「さがしています」 (`clipParams.onsetsListening`), 「ワープを消す」 (`clipParams.clearWarp`, and the step), 「{clip} の音の頭 {position}（ドラッグ中）・ 離すと決まります ・ やめるには {cancelKey}」 (`msg.warpDragging`), the step 「音の頭を動かす」 (`warpAudio`). | builder |
| Not done | Adding a marker where no onset was found, and taking one marker away; a status line for 「頭を拍に寄せる」 that moved nothing; the grid's triplets; the key list; the AI link; the warp of takes that are not shown in the waveform of 「いいとこ取り」. | — |


### R1 Several tracks recorded at once

| What | Reading or text | Source |
|---|---|---|
| Status line while recording | 「{count} 本に録っています ・ 止めるには {stopKey}」 after the tag 「● 録音中」 | 「3 本に録っています」 is the card's (user); the rest as the lines of 24-C, developers (to ask) |
| Row of a keyboard track's right-click list | 「ほかのトラックといっしょに録る」 (a check row), after 「録音待機」 | developers (to ask) |
| Row of the same list | 「受ける鍵盤 ▸」 with 「すべての鍵盤」, the keyboards' names, and 「{keyboard}（つながっていません）」 | the card says 「どの鍵盤から受けるか」; the texts are the developers' (to ask) |
| Head of a keyboard track | 「{keyboard} ▾」 after the sound's name, cut with 「…」 at 40 % of the line | developers (to ask); the form of 「入口 1 ・ モノ ▾」 |
| Status line | 「いっしょに録れる鍵盤のトラックは {max} 本までです。」 | developers (to ask) |
| How a second ● is set | Shift and a press on a ●, or the row above; from then on a plain press on any ● of a keyboard track is a switch | developers (to ask): 12-A (a press on a ● selects the track) stays as it is until then |
| The selected track without a ● | Once a ● is set by hand the selected keyboard track sounds what is played and is not recorded unless its ● is lit (the card: 「● のついたトラックだけに録る」) | developers' reading of the card |
| 8 keyboard tracks at most | The engine keeps a fixed table of the tracks that take keyboards (the audio thread allocates nothing) | developers |
| Two keyboards of one name | The list tells them apart by their address (「Keystation 49 MK3（24:0）」) | developers |
| Two keyboards of one name, on Windows | The address is the keyboard's number among the plugged-in keyboards of its name (「Keystation 49 MK3（1）」「Keystation 49 MK3（2）」): one plugged in takes the lowest free number and keeps it while it stays plugged in; the only one of its name has 1 too (shown only when two share the name). The port's device interface id is too long to show | the owner |
| 「トラック」 menu | No new row (its rows are the spec's); 「録音待機」 there is the switch of the selected track once a ● is set by hand | developers |
| The pedal held when a recording starts | A track that takes one keyboard starts with what that keyboard holds (pedal, bend, modulation), not with another keyboard's | developers |
| 「重ねる」 on the other keyboard tracks | All passes go on top of what the track holds when the recording stops (one step with the rest); pass by pass only on the selected track | developers (a limit, to ask) |
| The arpeggio on the other keyboard tracks | Not played: they sound and record the keys as played | developers (a limit, to ask) |
| The take number on the clip being recorded | Of a keyboard track other than the selected one: the number its first take of this recording gets (it does not count the passes of a loop) | developers (a limit) |
| A keyboard pulled out | Everything the keyboards hold is let go in the sound (also the other keyboard's keys); in the recording only the pulled keyboard's keys end there | developers; the old rule kept (to ask) |


### M11 Level-matched A/B

| What | Reading | Source |
|---|---|---|
| What is compared | One insert, with its effect and without it ("切る"). Presets, M10's mixes and AI3's proposals are later items on the same seam (architecture 27-9). | the developers' reading of the card |
| Where it opens | 「聞きくらべる…」 of the slot's right-click menu, under 「とばす」; the box stands right of the slot (left of it when there is no room), and at the top right while the slot is not on the screen. | the developers' decision (to ask) |
| What is heard at first | What the song has; 「音量をそろえる」 on (as the card's box shows it). Neither is remembered. | the developers' decision |
| Which side comes down | The louder one, by the difference: nothing is ever made louder than the song has it (no clipping that was not there). | the developers' decision (to ask) |
| How it is measured | Integrated loudness (BS.1770-4, gated) of what goes into the slot and of what comes out of its effect, over the same frames, from the last change of the insert; ready after 3 s of sound over the gates in both. Every gating block is kept (not the 0.1 LU steps of a histogram, which would make the difference off by up to 0.1 dB); after 8 minutes of sound it starts again. | the developers' decision |
| Silence | Under the absolute gate (−70 LUFS): it counts for nothing. Before the first number nothing is brought down; afterwards the gains stay where they are. An effect that silences what it is given is never measured. | the developers' decision |
| A change of the insert | Its values heard (a drag too), its slot, what it listens to: measured anew; the old number stays (with the line 「変わったので、はかりなおしています」) and the gains with it. 「とばす」 is not a change of the measurement: what is heard follows it. | the developers' decision |
| At most | 24 dB is taken away; a larger difference is shown as it is. | the developers' decision |
| The slot | 「切って聞いています」 in place of the effect's name while 「切る」 is heard and the song has it in; 「入れて聞いています」 while 「入れる」 is heard and the song passes it by. The strip has no room for both; the name is in the tip. The card's box shows the name and the words together. | the developers' reading of the card's box |
| Wording from the card | 「聞きくらべ（聞くだけ。曲と書き出しは変わりません）」 (`compare.title`), 「入れる」 (`compare.in`), 「切る」 (`compare.out`), 「音量をそろえる」 (`compare.match`), 「入れると」 (`compare.ifIn`), 「大きくなっていました」 (`compare.louder`), 「そろえて聞くと、ちがいは音の質だけになります」 (`compare.note`), 「切って聞いています」 (`compare.heardOut`). | user (the proposal card M11) |
| Wording (to ask) | 「聞きくらべる…」 (`insert.compare`), 「小さくなっていました」 (`compare.quieter`), 「入れても大きさは変わりませんでした」 (`compare.same`), 「大きさをはかっています。音が 3 秒ほど出ると出ます」 (`compare.measuring`), 「変わったので、はかりなおしています」 (`compare.measuringAgain`), 「入れて聞いています」 (`compare.heardIn`). 「閉じる」 is `button.close`. | builder |
| Not done | Presets compared (the card's 「プリセットの切りかえ」), and an AI's proposal heard at the same loudness (AI3: the loudness of the whole mix measured one after the other, as M10 does by rendering, architecture 27-18). A plugin's values changed in its own window do not start a new measurement. | the developers' note |


### M1 Sends and buses

The card: 「いまのリターンは A と B の 2 本だけ。これを 8 本まで足せるようにする。センドごとに「フェーダーの前から送る／後から送る」を選べる。トラックやフォルダの出し先に、マスターのほか別のフォルダ（バス）も選べる。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| Which returns there are | A and B are always there, as Y9 has them (never deleted), so an older song and a new track's sends keep working. The six more are C to H; each keeps its letter while it is there (deleting C leaves D as D), and a new one takes the first free letter. | the developers' decision |
| A new return | 0.0 dB, the middle, no effects, not muted; nothing is sent to it (a return added again on a letter does not get the sends the old one had). | the developers' decision |
| Deleting a return | Its effects (and their plugins' windows), every send to it, the "before the fader" marks and the lanes of those sends go in the one step; undo brings all of it back. | the developers' decision |
| "Before the fader" | After the track's inserts and before its fader and pan (the pan is with the fader, as A-11 has the send after both). A lane of the fader does not move it either. | the developers' reading of the card |
| Mute, solo and a send before the fader | Mute stops the track's clips, so nothing is sent; a track that solo silences sends nothing, before the fader or after. | the developers' decision (to ask: some mixers let a send before the fader through a mute) |
| Changing where a send is taken while it sounds | One way goes over into the other in 20 ms, as a value does. | CLAUDE.md (values move over 20 ms) |
| What "a bus" is | The bus of a folder (P1 of A-32). There is no bus without a folder: a folder of one track is one. | the card (「別のフォルダ（バス）」) |
| A track's 「出し先」 | By itself the bus of its folder, else the master. A choice is kept only when it differs from that, so a track sent "to its own folder" follows its folder again. Choosing does not move the track's row or change which folder it is in (the folder's M and fold still take it). | the developers' decision |
| A folder's 「出し先」 | The master, or another folder's bus; never round in a loop. A track cannot make a loop (nothing goes into a track), a return goes only to the master, and what a compressor listens to is a track after its fader, never a bus: so only the buses can go round. | the developers' decision |
| A folder that goes | The choices that named it are let go of in the same step. | the developers' decision |
| Where 「出し先」 shows | A row under the sends, on every strip, only while the song has a folder (there is nothing to choose otherwise); returns and the master keep the row empty. | the developers' decision (to ask) |
| Sends of a folder's bus, and where a return goes | A folder's bus has no sends, and a return always goes to the master. | not asked for by the card |
| Mute sets | A set keeps the M of returns A and B only, as its file shape has it. | the developers' decision (later work) |
| While counting in or recording | Returns are not added or deleted and no output is changed (as folders); where a send is taken can be changed (as its amount). | the developers' decision |
| The meters of the returns after B | In the telemetry after the folders' peaks, their count in the byte that was empty after the limiter's reduction; with only the two returns the message is the same as without them, so the telemetry stays version 6. | the developers' decision (to ask the lead: or version 7) |
| The song file | Version 7: `mixer.returns` gains `"c"`…`"h"`, a track's `sends` gains `"c"`…`"h"` (left out at −∞) and the track has `sendsPre` (a list of letters) and `output` (`"master"` or a folder's id); a folder has `output` (a folder's id). All left out at their default. An older meloet opens such a song with its two returns and drops the rest when it saves. | CLAUDE.md (version 7, fields left out at the default) |
| Wording from the card | 「フェーダーの前から送る」 (`mixer.sendPre`, step `sendBeforeFader`), 「フェーダーの後から送る」 (`mixer.sendPost`, step `sendAfterFader`); 「出し先」 as a word. | user (the proposal card M1) |
| Wording (to ask) | 「出し先 ・ {name}」 (`mixer.outTo`, the tip and the name read aloud), 「→ {name}」 (`mixer.outToShort`, the row), 「音がひとまわりして戻ってくるので選べません」 (`mixer.outLoop`), 「リターンを足す」 (`mixer.addReturn`, step `addReturn`), 「＋」 (`mixer.addReturnShort`), 「このリターンを消す」 (`mixer.removeReturn`), 「リターンを消す」 (step `removeReturn`), 「リターンは {max} 本までです」 (`mixer.returnsFull`), 「A と B は消せません」 (`mixer.returnStays`), 「出し先を変える」 (step `setOutput`), 「音がひとまわりして戻ってくるので、出し先は変えませんでした」 (`msg.outputLoop`), 「リターンは {max} 本までなので、これ以上足せません」 (`msg.tooManyReturns`), 「{track} ・ センド {bus}」 (`history.sendOf`), 「{strip} → {to}」 (`history.output`). | builder |
| Looks (to ask) | The letter of a send taken before the fader: `color.accent.ink` with a hair line under it. 「＋」 after the returns: a button (spec 2) of `size.row` in a narrow column of the returns' gray. 「出し先」: the look of the instrument slot of a strip. No new color or size. | the developers' decision |
| Not done | Sends on a folder's bus or on a return; a return into a bus; the audition of a new track through its output; mute sets for returns C to H; the AI tools that add or delete returns, put a send before the fader or choose outputs (`get_mixer` reads them, `set_send` and the `bus` arguments take `c` to `h`); the delay of a bus's plugins is not made up for in the sends. | the developers' decision |

### M3 Multiband compressor and dynamic EQ

The card: 「内蔵エフェクトを 2 つ足す。マルチバンドコンプ（低・中・高の 3 つに分けて別々におさえる）と、ダイナミック EQ（決めた帯域が大きくなった時だけ下げる）。どちらもサイドチェイン（「何の音で下げるか」）が使える。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| How many bands | The multiband compressor has three (the card). The dynamic EQ has three bells, each free over a wide range. | the card; the developers' decision for the dynamic EQ |
| The rows of the multiband compressor | Two borders, one 「おさえるまで」 and 「もどるまで」 for all bands, and 「おさえはじめ」, 「おさえる強さ」, 「持ち上げ」 for each band: the compressor's rows and ranges. As it is new: −18 dB, 2 : 1 (the compressor has 4 : 1; three bands at 4 : 1 change the tone much more than one compressor does). | the developers' decision (to ask) |
| The rows of the dynamic EQ | 「高さ」 and 「幅」 as the EQ's peaks, 「しきい値」 as the de-esser, and one signed row 「上げ下げ」 −18.0–+6.0 dB per band, as the EQ's gain: below 0 the band goes down by what is over the threshold, at most the amount (the de-esser's rule); above 0 it goes up the same way, at most 6 dB. Not a second row for raising: one row cannot ask for both at once, and its sign reads as the EQ's does (「−6.0 dB」, 「+6.0 dB」). Attack 3 ms and release 80 ms are fixed, as the de-esser's are, the same up and down. Without a key a band watches the sound that comes into it, not what it made, so raising does not feed itself. | the developers' decision (to ask) |
| Down and up | The card says 「下げる」 only; the owner wants it to raise too, up to +6 dB. The 6 dB is the most of one band; bands set on one place add up. | user |
| Songs and presets of before | A song or a person's preset saved while the row was 「下げる量」 (`lowReduction`, `midReduction`, `highReduction`, 0–18 dB, down) opens with the same cut: the value is negated into `lowGain` and so on; an automation lane on it keeps its cuts (each point is put where the same cut is on the new bar) and a folded one stays folded; written back by the new names. A MIDI learn tie names its parameter by number, so it stays on the same row and moves 「上げ下げ」 along its whole bar (the knob's low end is the most cut). The song file stays at version 7. | the developers' decision |
| As it is new | The dynamic EQ moves nothing (「上げ下げ」 0 dB on every band), as the EQ is flat when new. The multiband compressor works at once, as the compressor does. | the developers' decision (to ask) |
| The key in bands | Each band listens to the key in its own range, not to the whole key. | the developers' decision |
| Presets | None (the card asks for none). 「プリセット ▾」 shows only 「自分で残したもの」. | the card |
| Wording from the card | 「マルチバンドコンプ」 (`effect.multiband`), 「ダイナミック EQ」 (`effect.dynamicEq`). | user (the proposal card M3) |
| Wording (to ask) | 「低と中の境目」 (`param.multiband.lowSplit`), 「中と高の境目」 (`param.multiband.highSplit`), the band heading 「中の音」 (`param.multiband.group.mid`, `param.dynamicEq.group.mid`). The other rows and headings reuse words the owner gave for the EQ (「低い音」, 「高い音」, 「高さ」, 「幅」, and 「上げ下げ」 for the dynamic EQ's amount, `param.dynamicEq.lowGain` and so on, not 「下げる量」, because it can raise), the compressor (「おさえるまで」, 「もどるまで」, 「おさえはじめ」, 「おさえる強さ」, 「持ち上げ」) and the de-esser (「しきい値」), under new keys. 「何の音で下げるか」 (P2 of A-32) stays as it is, also for a band that goes up with a key. | builder |
| The shelf's count | 「エフェクト 11」 (the mocks show 9). | follows from the card |
| Not done | Attack and release per band; a band that moves when the sound is under the threshold; a meter of how far each band is held down or raised (the strip's reduction is the band lowered the most, a raised band counts 0); presets. The AI link needs nothing new (the insert tool takes `multiband` and `dynamicEq`, and lists the rows by their names). | — |



### R4 The timing of a sung line

| What | Reading or text | Source |
|---|---|---|
| Where the parts are | The card's mock shows a bar of its own (「歌の音程」, 「揺れを平らに」, 「頭を拍に寄せる」, 「主旋律にそろえる」, 「選択：「こ」 28 ms おそい」) and says it is not true to the screen. The parts are rows and buttons of the piano roll's right panel for a vocal clip (V5), under 「スケールに寄せる」: the row 「頭」, 「頭を拍に寄せる」, the row 「主旋律」 (a list), 「主旋律にそろえる」. The blobs are drawn in the piano roll's own region. | the developers' decision |
| One model of time | A move in time is warp markers on the take (E3), at the edges of blobs; there is no second map. So 「ワープ」 of the panel 「選んだクリップ」 shows the same markers, and 「ワープを消す」 takes the timing moves away too. | the developers' decision (the lead's request) |
| Up, down or to the side | Decided once, when the drag leaves the press: further to the side than up or down is time. An end of a blob (within `part.note.resize`, a third of a short blob at most) goes only to the side. | the developers' decision |
| Shift | Without Shift the held head (or end) goes to the lines of the grid, as a dragged note does; with Shift anywhere. (For the pitch: without Shift the keys, with Shift cents.) | the developers' decision |
| What holds | Only heads hold: of the blob before the first moved frame and of the blob after the last. The end of a blob is not held, so a blob beside a moved one shares the stretch with the silence next to it. A blob that touches the next one takes that one's head along when it is dragged as a whole. The ends of the take do not hold (E3's dragged onset holds them). | the developers' decision |
| 「頭を拍に寄せる」 | Of the chosen blobs only (E3's is of every onset of the clip). The grid is the piano roll's: the lines the roll draws, counted from the head of each time signature. | the developers' decision |
| 「主旋律にそろえる」: which blob to which | By nearest head with the order kept: the pairs keep the order of both voices, no two share a partner, none is further apart than 150 ms, and of those the matching with the least distance in sum is taken (a head with no partner counts 150 ms). Not by lyric line: a sung line need not have lyrics. The lead is another vocal track; its clips under the shown clip (the first four), each with its shown take, heard where its own warp puts it. | the developers' decision |
| The original place | The `color.gray.7` border is where the blob was sung (in the file), in pitch and in time. While blobs are dragged to the side, where they were before the drag is a `color.gray.7` border too, as CLAUDE.md asks for the place before a drag. The two are told apart by when they show: during the drag a dragged blob has only the border of where it was before the drag (its border of where it was sung is left out), and once it is let go only the border of where it was sung. For a blob that was never moved the two are the same place. A blob that is not dragged keeps its border of where it was sung (also one that the drag stretches beside a dragged one). The pitch drag of V5 (up or down) keeps its `color.accent.ink` border, as spec 2 has for selected notes. | user (gray.7); the developers' decision (when each shows) |
| 「作り方」 of a clip moved in time | Overrides E3's reading: a warped clip that is tuned or fixed is not always the stretcher's. With 「声向き（PSOLA）」 the voice's own engine makes the pitch and the stretcher only the time; 「声向き（PSOLA）」 stays usable. | the developers' decision |
| Wording from the card | 「頭を拍に寄せる」 (`voice.snapHeads`, and the step `snapVoice`), 「主旋律にそろえる」 (`voice.align`, and the step `alignVoice`), 「{ms} ms おそい」 (`voice.headLate`). | user (the proposal card R4) |
| Wording (to ask) | 「{ms} ms はやい」 (`voice.headEarly`), 「拍の上」 (`voice.headOn`), 「頭」 (`voice.head`), 「主旋律」 (`voice.lead`), 「なし」 (`voice.leadNone`), 「主旋律の声の高さを調べています」 (`voice.leadListening`), 「主旋律のトラックの、この場所の歌が読めません」 (`voice.leadUnreadable`), 「{ms} ms」 (`voice.timeReading`, beside the pointer), 「左右に引くとタイミングが動きます（Shift を押しながらだと拍の線に寄りません）。端を引くと長さが変わります」 (`voice.hintTime`), the step 「歌のタイミングを動かす」 (`moveVoiceTime`). | builder |
| Not done | The lead's blobs are not drawn; the dotted line of the card's mock at the place on the beat; a lead that is another take of the same track; lyric lines in the matching; a status line for a button that moved nothing; the key list; the AI link; the blobs of the takes of 「いいとこ取り」 that are not shown. | — |


### M7 Freeze

| What | Reading | Source |
|---|---|---|
| Which tracks | Keys tracks only. A vocal track with heavy inserts is not frozen (its clips already go through the same reader the baked sound uses). | the developers' decision (to ask) |
| When the step is made | At the press, before the baked sound exists; the track sounds live until it does. So the ❄ answers at once, and a long render never holds the song. | the developers' decision |
| What stays live | Fader, pan, sends, output, mute, solo and their lanes (the card: 「フェーダー・パン・センドはフリーズ中も動かせる」). The mute lane is played over the baked sound: a mute cuts it in 10 ms where a live instrument would ring out. | the card; the developers' decision for the lanes |
| Lanes of the inserts and of the sound | Baked in, and locked with the rest of the sound while frozen. | the developers' decision |
| Editing a frozen track | Refused with a message, not thawed by itself: thawing loads plugins, which takes seconds and CPU the person froze the track to save. | the developers' decision (to ask) |
| The ● of a frozen track | Shown disabled and never lit, in the track head and the mixer strip, also when the view names the track armed; a press sends nothing, and so do 「録音待機」 and 「ほかのトラックといっしょに録る」 in the menus and a key set for them. | user |
| The sound controls of a frozen track | What core refuses for a frozen track is shown disabled and sends nothing: the rows of its sound and of its inserts (the knobs of a built-in sound, the sampler's, a plugin's, a built-in effect's), 「窓をひらく」, 「とばす」 (the button, the on mark of the slot and its key), using a preset, 「＋ 帯域」 and the drawn EQ, 「何の音で下げるか」, an empty insert slot, moving, replacing, comparing and removing an insert, putting a kept chain, and 「音源を入れかえる…」 (the params panel, the track head, the mixer and the command palette). A sound of the song's audio is disabled on every track that plays it while one of them is frozen. What core lets through stays as it is: choosing a row or an insert (also with ↑ ↓), 「スペクトル」, keeping a preset or a chain, the fader, pan, sends, M and S. No new look or wording. | CLAUDE.md (parts with nothing to do are shown disabled) |
| The tempo changed | The baked sound is stale; the track is heard live until a new one is made by itself. What is heard is always the song as it is. | the developers' decision (to ask) |
| The export | Always live, through the plugins, never the baked sound. | the developers' decision |
| A compared slot (M11) | 「聞きくらべる…」 does nothing for a slot of a frozen track, and freezing a track closes the box of one of its slots: the slots do not run. | the developers' decision |
| Standing in for the PC | "Cannot keep up" is three xruns within 10 seconds while the song moves; a track is "not touched for a while" after 20 seconds without a change to its sound, and is baked only while the song stands still. Standing in ends by a touch, never by itself. | the developers' decision (to ask) |
| Standing in for a plugin | While one of the track's plugins is stopped, did not load, or is being loaded. A plugin this PC does not have is not stood in for unless the track is frozen. | the developers' decision (to ask) |
| The song never changes by itself | Standing in is no step and is not saved; the ❄ shows it and the status line says it. The one step meloet makes by itself is 「フリーズをとく」 for a baked file that is lost, as the rule of M7 asks, and it is said and can be undone. | the developers' decision |
| The song file | Version 7: `song.frozen` (track ids) and `session.baked` (for frozen tracks: track, key, file, uid, frames, rate, channels, bits, start). Both left out when no track is frozen. An older meloet opens such a song with the tracks live and drops both when it saves. | the developers' decision |
| Wording from the card | 「❄」 (`arrange.freezeShort`), 「フリーズ」 (`arrange.freeze`, step `freeze`). | user (the proposal card M7) |
| Wording (to ask) | 「フリーズをとく」 (step `unfreeze`); the tips 「フリーズ ・ このトラックを音にして、プラグインを止めます」 (`freeze.tip.off`), 「フリーズ中 ・ もう一度押すと元に戻り、ノートを直せます」 (`freeze.tip.frozen`), 「音にしています… {percent}% ・ できるまでは今のまま鳴ります」 (`freeze.tip.preparing`), 「音にするのを待っています ・ できるまでは今のまま鳴ります」 (`freeze.tip.waiting`), 「PC が追いつかないので、音にしたもので鳴らしています ・ 押すとプラグインに戻します」 (`freeze.tip.standInOverload`), 「プラグインが止まっているので、音にしたもので鳴らしています」 (`freeze.tip.standInPlugin`), 「クリップがないのでフリーズできません」 (`freeze.blocked.nothing`), 「ほかのトラックの音で動くエフェクトがあるのでフリーズできません」 (`freeze.blocked.keyed`); the status lines 「{track} はフリーズ中なので変えられません ・ ❄ をもう一度押すと直せます」 (`msg.frozenTrack`), 「{track} を音にできなかったので、プラグインのまま鳴らしています」 (`msg.freezeFailed`), 「音にしたファイルが見つからないので、{count} 本のフリーズをときました」 (`msg.frozenLost`), 「PC が追いつかないので、{count} 本を音にしたもので鳴らしています ・ トラックの ❄ を押すと戻ります」 (`msg.stoodInOverload`), 「プラグインが止まったので、{count} 本を音にしたもので鳴らしています」 (`msg.stoodInPlugin`); the file name 「（トラック名）（フリーズ） N.wav」. | builder |
| Looks (to ask) | ❄ is a toggle of the track head (spec 2), lit as 「M」 is while frozen; while the baked sound stands in by itself it is not lit and has `color.accent.ink` on its border and mark. No new color or size. | the developers' decision |
| Not done | Vocal tracks; a ❄ in the mixer, the track menu and the command palette; a setting to turn standing in off; the plugin of a frozen track reads 「読みこみ中」 in the panel; AI tools. | — |


### X3 The materials of the shelf

The card: 「棚に「素材」の段を足す。自分で選んだフォルダ（いくつでも）の中の wav・flac・mp3・ogg を一覧にして、選ぶと曲のテンポに合わせて試し聞きできる（再生中は拍に合わせて始まる）。Enter か、引いてアレンジに置く。ファイル名の BPM やキー（「120bpm」「Am」）を読み、名前とフォルダで絞りこめる。お気に入りの印もつく。」 Its picture (「いまの画面に忠実ではありません」) is the only look there is; nothing is in the mocks.

| What | Reading | Source |
|---|---|---|
| Where the list is | A third switch 「素材 N」 in the shelf's heading, after 「エフェクト N」 (the card's picture has tabs 「音色 ・ プラグイン ・ 素材」; the shelf has two switches with counts, so a third one of the same kind). It fits the heading at 1280 × 720 at 100 % and 1600 × 900 at 125 %. Opening the shelf shows the instruments, the materials while one is chosen. | the developers' reading of the card |
| 「いくつでも」 folders | At most 32, so that a list of folders never grows without end; at most 5000 files listed over all of them, at most 12 folders deep, at most 200 000 entries of folders read in one folder (a folder as large as a disk ends there). Folders whose names start with a dot and links to folders are passed over. | the developers' decision |
| The folders and the stars | Settings of this PC (`settings.json`: `material_folders`, `material_stars`, each a full place), not of the song, not steps. They go in the settings file: they name places on this PC, as the places to look for plugins in do, which the settings file has; the rule of the settings file (spec 3) leaves out only what names a device (the output, the input) and the sound pack's fetch. A star stays with its file's place when its folder is taken off and comes back with it. | the developers' decision (to ask) |
| When the folders are looked through | After the screen's greeting at start, when a folder is added, and with 「さがしなおす」; never while nobody added a folder. No watch of the folders: files added later show after 「さがしなおす」 or the next start. | the developers' decision |
| A tempo in the name | 「120bpm」, 「120 BPM」, 「bpm120」, 「BPM_120」 (40 to 300) as written. A plain number (「loop_96_Am」, 60 to 200, two or three digits) only when the file is two beats or more long at it and within 2 % of a whole number of beats, so that 「kick_100」 or 「take_120」 of a short hit is not a tempo. | the developers' decision |
| A key in the name | A part (between spaces, `_`, `-`, brackets) that is a capital A to G, with #, b, ♯ or ♭, and m, min, minor, maj, major or M; the last one. Small letters (「am」) are words, not keys. Shown as meloet names notes, with sharps (「Bbm」 is 「A#m」), as the piano roll does. The key is only shown; nothing is transposed (the card asks for none). | the developers' decision |
| No tempo in the name | E3's onsets and `guess_tempo`, made exact by the length as 「さがす」 is (`pick_onset_guess`), the first time the file is tried or placed, not while the folders are looked through (that would read every file whole). Kept while meloet runs. A tip on the row: 「名前にテンポがないので、音の頭の間かくから見立てました」. Onsets that keep no beat: a one-shot. | the developers' decision (to ask) |
| Which tempo a loop is heard at | Its tempo taken twice or half as fast as often as brings it nearest the song's (as 「さがす」 picks between octaves): a loop of 174 in a song of 87 is heard at its own speed, two of its beats to one. The placed clip's 「この音のテンポ」 is that tempo too, so the trial and the clip sound alike. | the developers' decision |
| The song's tempo | Where the play line is (where the song is heard while it plays). A tempo change during a trial does not change the trial. | the developers' decision |
| 「拍に合わせて始まる」 | The next beat of the metronome's grid (`Meter::ticks_per_click`), heard or not, exactly on its frame; while the song stands still, at once. | the developers' reading of the card |
| How long a trial plays | Once, to its end; at most the first 30 s of the file (cut with a 10 ms fade). Not again and again: the card does not ask for a repeating trial. | the developers' decision (to ask) |
| What ends a trial | ■ or Space, another row (while the song plays, at that one's beat), Esc, closing the shelf, another sample of the shelf, the output going away. | the developers' decision |
| While counting in or recording | Nothing sounds and nothing is placed; the list, the stars and the folders still work. | the developers' decision |
| Placing | As an audio file let go of over the window (the rows, the new vocal track, the beat, the file copied into the song); a keys track under the pointer makes a new vocal track, as for files. Enter: the selected track when it is a vocal track, else a new vocal track, at the play line (as 「音のファイルを入れる…」). One step, the step of files brought in, 「音のファイルを入れる」 (no new step name: the step names stay 151). A loop whose tempo is not known yet waits for its onsets, then goes in. | the developers' decision |
| Enter while the tempo is still looked for | The material goes where the play line was at the Enter, not where it is when the tempo is found. When a recording starts before the tempo is found, the material is placed when the recording ends, at the tick of the Enter, with no words. | user |
| The frame while held | `color.gray.7` as for files, as long as the material (its length at its tempo; a one-shot's at the song's), two bars when not known. The pointer must move 4 px before a press is a drag. | the developers' decision |
| Wording from the card | 「素材」 (`shelf.materialCount` 「素材 {count}」), 「{count} 個」 (`material.count`), 「{seconds} 秒」 (`material.seconds`), 「{bars} 小節」 (`material.bars`), 「↑ ↓ で選ぶと鳴る。ループは曲のテンポに合わせて鳴る。Enter で再生線の所に置く。」 (`material.hint`). | user (the proposal card X3) |
| Wording (to ask) | 「{from} → {to}」 (`material.fit`: the card's 「120 → 96 に合わせる」 without 「に合わせる」, which leaves a file's name no room in a row of a shelf 320 wide), 「自分のフォルダ」 (`material.section`), 「フォルダを足す…」 (`material.addFolder`), 「ループやワンショットの入ったフォルダを足すと、中の音がここにならびます。」 (`material.empty`), 「フォルダの中をさがしています…」 (`material.scanning`), 「多すぎるので、はじめの {max} 個だけをならべています」 (`material.cut`), 「見つかりません」 (`material.missing`), 「さがしなおす」 (`material.rescan`), 「棚から外す」 (`material.remove`), 「試し聞き」 (`material.play`), 「鳴らせません」 (`material.unreadable`), 「名前にテンポがないので、音の頭の間かくから見立てました」 (`material.guessed`), 「名前 ・ フォルダ」 (`material.searchLabel`), 「試し聞き {playKey} ・ 印 {favoriteKey}」 (`material.keys`), 「{file} を鳴らせませんでした」 (`msg.materialUnreadable`), 「素材のフォルダは {max} 個までです」 (`msg.tooManyMaterialFolders`). English: 「素材」 is "Loops" (short enough for the switch). | builder (to ask) |
| Looks (to ask) | The rows, the headings, the star, ▶ / ■ and the chosen row are those of the instrument rows of the shelf (spec 2); the section row 「自分のフォルダ」 is that of 「あとから入れたもの」; the empty notice is the shelf's notice; the line under the list is `m-lbl` over a thin line. No new color or size. | the developers' decision |
| Files only in the cloud | A file whose bytes are not on the PC (OneDrive's "online only" files on Windows) is listed without being read, so it has no length; its tempo and key are its name's. Its row says 「クラウドにだけあります」 (`material.onlineOnly`) where the length would be, in `m-lbl` as the row's notes of a trial are (those notes come first on the chosen row). Trying it or placing it (a press, ↑ ↓, ▶, Enter, a drag) puts 「このファイルはまだ PC にありません。使うと、ダウンロードします。」 on the status line (`msg.materialOnlineOnly`) and goes on as for any file: Windows downloads it while meloet reads it, off the screen's path. meloet never downloads by itself. The mark goes once meloet has read the file. Never on Linux. | user |
| Not done | Tags, a search for sounds like this one, sorting by tempo or key, transposing a trial to the song's key, a repeating trial, a watch of the folders, the guessed tempos kept after meloet ends, AI tools for the materials. | the developers' decision |



### R5 Vocal level

The card: 「音のクリップの中に、音量の線（点）を書ける。「大きさをそろえる」を押すと、言葉ごとの大きさを測って、小さい所を上げ大きい所を下げる線が入る（あとで手で直せる）。トラックのオートメーションとは別で、クリップと一緒に動く。線をトラックの音量のオートメーションとして書くこともえらべる（伴奏の大きさも曲ぜんたいで測り、歌がいつも同じくらい前に出るようにする）。」 Its mock: a button 「大きさをそろえる」, 「強さ」 60 %, and the line in the accent over the waveform.

| What | Reading | Source |
|---|---|---|
| Which line | The clip's gain line of 39-B with points: one accent line, the clip's 「音量」 plus the line's gain, on the fader's scale. Not a second line. The card's mock draws the line in the accent, the gain line's color. | the developers' reading of the card |
| Where it lives | On the clip (a take never changes), in ticks from its start; the song file has `clips[i].level` as `[[tick, centi-dB], …]`, left out when there is none (still version 7; an older meloet drops it when it saves). | the developers' decision |
| A cut, a trim, a recording over it, 「逆にする」 | Each half keeps its part, cut at the edge with the value the line had there; a trimmed edge cuts it there and the points outside go (they do not come back when the edge is pulled out again; undo does); a recording over clips joins their lines (a clip without one counts as 0 dB), as 「いいとこ取り」 is joined; 「逆にする」 turns it round. Points stay on their ticks when the song's tempo changes, as fades do. | the developers' decision (to ask) |
| What the words are | The lyric lines (V1) say where a line begins, not where its words are; the blobs of 「音程を直す」 end at every change of note, also in the middle of a held word, and leave out the consonants. So a word is a stretch of the voice between two rests (60 ms or more, 30 dB under the loud parts of the take), measured K-weighted every 10 ms; the line moves only in the rests, never inside a sound. A long legato phrase with no rest is one word. | the developers' decision (to ask; the lead's request named the lyrics and the blobs) |
| A word's loudness | The mean K-weighted power of its 10 ms parts within 10 dB of its loudest (a long soft ending does not make a loud word quiet), as LUFS of one block. Measured on the take's file as it is (before the pitch, the inserts and the clip's volume). | the developers' decision |
| The target | 「まんなか」: the middle (median) of the words' loudness, so the clip keeps its overall loudness; a typed value is a loudness in dB as the words are measured. Into the lane: how far the voice is above the accompaniment in the middle of the words, or the typed value (「伴奏より +3.0 dB」). | the developers' decision (to ask; 「目標」 and 「上げ下げの上限」 are from the lead's request, not the card) |
| Into the lane: the accompaniment | The song without the clip's track's clips, rendered as the export renders over the clip and 1.5 s around it, measured every 100 ms (RMS); a word's accompaniment is the mean over 1.5 s on each side. Where it is more than 20 dB under its middle it counts as 20 dB under (a place with no accompaniment does not take the voice away). The voice is measured before the track's inserts: a compressor there makes the change heard smaller than written. | the developers' decision (to ask) |
| Into the lane: what is written | Over the clip, the lane's own line (or the fader's value) plus each word's change, its own points kept as places, up to the fader's +6 dB; the lane is made or woken from 「休み」. | the developers' decision |
| Gestures | A point: drag; twice to take it away (as automation points). Alt and a press on the line: a point there (also on a clip with no points: with two more at its ends at 0 dB). The line itself: the clip's 「音量」. No grid for the points. No right-click row. | the developers' decision (to ask: the card says only 「書ける」; Alt is not found by a beginner, the panel's tip tells it) |
| Points close on the screen | A point less than two squares (12 px) after the square before it has no square and cannot be held, until zoomed in. | the developers' decision |
| The waveform | Not scaled by the line (it is by the clip's 「音量」); the line over it shows the change. | the developers' decision (later work) |
| In the engine | The line multiplies the clip's sound with its fades and volume, worked out as a factor every 64 frames of the song and straight between, so the export hears what is played; a change comes in over 20 ms. Between two points it is straight in dB over the song's time; where the tempo changes inside, it may stray from the drawn line by a little. | the developers' decision |
| Wording from the card | 「音量の線」 (`clipParams.groupLevel`), 「大きさをそろえる」 (`clipParams.evenLevel`, step `evenLevel`), 「強さ」 (`clipParams.levelStrength`). | user (the proposal card R5) |
| Wording (to ask) | 「点」 (`clipParams.levelPoints`), 「{count} 個」 (`clipParams.levelPointCount`), 「なし」 (`clipParams.levelNone`), 「線を消す」 (`clipParams.levelClear`), the tip 「Alt を押しながら線を押すと、そこに点を足せます。点はドラッグで動かし、2 回押すと消えます。」 (`clipParams.levelTip`), 「上げ下げの上限」 (`clipParams.levelMost`), 「± {value} dB」 (`clipParams.levelMostValue`), 「目標」 (`clipParams.levelTarget`), 「まんなか」 (`clipParams.levelTargetMiddle`), 「伴奏より {value}」 (`clipParams.levelTargetOver`), 「書く先」 (`clipParams.levelInto`), 「クリップ」 (`clipParams.levelIntoClip`), 「トラックの音量」 (`clipParams.levelIntoTrack`), the tip 「「トラックの音量」は、このクリップの所の音量のオートメーションに書きます。まわりの伴奏の大きさもはかって、歌がいつも同じくらい前に出るようにします。」 (`clipParams.levelIntoTip`), 「言葉をはかっています」 (`clipParams.levelListening`), 「伴奏をはかっています {percent} %」 (`clipParams.levelAccompaniment`), 「{clip} の音量の点 {value}（ドラッグ中）・ 離すと決まります ・ やめるには {cancelKey}」 (`msg.levelPointDragging`), 「{clip} の {words} 個の言葉の大きさをそろえました」 (`msg.levelEvened`), 「{clip} には歌の言葉が見つからなかったので、そのままにしました」 (`msg.levelNoWords`), 「{clip} の音を読めなかったので、大きさをそろえられませんでした」 (`msg.levelFailed`); steps 「音量の点を書く」 (`addLevelPoint`), 「音量の点を動かす」 (`moveLevelPoint`), 「音量の点を消す」 (`deleteLevelPoint`), 「音量の線を消す」 (`clearLevel`). | builder |
| Looks (to ask) | The line `line.hair` `color.accent.ink`, the squares `part.audioclip.handle` `color.gray.10`, the hovered point a hair accent frame, the old line and points `color.gray.7` while dragged. The panel's rows are the ones of 「ワープ」 (switch-less): buttons and numbers dragged up and down. No new color or size. | the developers' decision |
| Not done | The waveform scaled by the line; a right-click row to add a point; several points chosen and moved together; AI tools for the line. | — |


### E4 Sounds of the song's own audio (the sampler)

The card: 「音のクリップやファイルを「音色」にする。1 つの音を鍵盤全体に高さを変えて並べる形（始まり・終わり・ループ・ADSR つき）と、拍や音の頭ごとに切ってドラムの行に並べる形がある。棚から選べる音色として曲に残る。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| Where a sound is made | From a vocal clip's right-click menu (three ways to lay it out), or from a file through the shelf (laid out on the keys; 「並べ方」 changes it afterwards). Each makes a new keyboard track right below (for a file, at the end), selected, its panel shown. | the developers' decision (to ask) |
| What of a clip | The audio the shown take sounds in the clip, as the file has it: no fades, gain, stretch, pitch fixes or warp; the first 60 seconds of it. A clip with 「いいとこ取り」 is not made into a sound. | the developers' decision |
| 「棚から選べる音色として曲に残る」 | The sound is the instrument of its tracks; the shelf lists each sound the song's tracks play, once, under 「この曲の音色」. A sound no track plays any more is gone from the shelf (undo brings it back). Tracks that play one sound share it: a change of it changes all of them. | the developers' reading of the card (to ask: a list of the song's sounds kept even when no track plays them) |
| Where its audio is kept | In the song's audio table, as the files of vocal clips: saved into 「音/」 beside the song, in the recovery file's work place before that. A file brought in for a sound is copied in as 「音のファイルを入れる…」 copies. | CLAUDE.md (the request: "copied into the song's own storage") |
| ADSR | 「立ち上がり」 and 「のび」 are the knobs' words; the decay is the time to reach the level held, and the release the time from it to silence (the envelope falls in a straight line in dB, as an SF2 zone's). 「サステイン」 is not used: in meloet it is the pedal (spec 5). | the developers' decision (to ask) |
| The slices | One on each key from C1 (GM's kick) up, at their own pitch, played whole (as a drum kit's hits); 1 ms faded in and 4 ms faded out so a cut does not click. Rows of the drum piano roll as an SF2 kit's: the highest key on top. | the developers' decision |
| 「拍で切る」 | The beat of the audio's own tempo (E3's guess), not the song's grid: the sound is not tied to a place in the song. | the developers' decision |
| A loop | The end of the loop is faded over 10 ms into what comes before its start, so the turn is smooth. | the developers' decision |
| Changing a sound while a note sounds | The track's instrument is made anew from the audio in memory and swapped in over 10 ms (as when an instrument is replaced): a held note stops. | CLAUDE.md (10 ms overlap) |
| A sound whose file is not found | The sine wave, as an SF2 preset whose file is missing (spec 3); its file is in the list of the song's missing files. | the developers' decision |
| Not on the keys yet | No ▶ phrase of its own: the ▶ of its shelf row plays its group's phrase (a sound on the keys is a synth, slices are drums). The AI link sees it (`get_song`, the keys of `get_key_names`) but cannot make or change one. | the developers' decision |
| Wording (to ask) | 「音色にする」 (`menu.makeSampler`, and the step `makeSampler`), 「鍵盤に並べる」 (`sampler.layoutKeys`), 「音の頭で切る」 (`sampler.layoutOnsets`), 「拍で切る」 (`sampler.layoutBeats`), 「この曲の音色」 (`shelf.songSounds`), 「音のファイルから作る…」 (`button.samplerFromFile`), 「{count} 切れ」 (`shelf.sliceCount`), 「曲の音から」 (`sampler.mark`), 「{seconds} 秒の音 ・ {channels}」 (`sampler.piece`) with 「モノ」 「ステレオ」 (`sampler.mono`, `sampler.stereo`), 「並べ方」 (`sampler.layout`), 「はじめ」 「おわり」 「ループ」 「ループのはじめ」 「ループのおわり」 「もとの高さ」 「おちつくまで」 「おちつく大きさ」 (`sampler.start` … `sampler.sustain`), 「{count} 切れ ・ C1 から上の鍵盤に 1 つずつ」 (`sampler.slices`), 「切れ {number}」 (`sampler.slice`, the drum rows), 「「{name}」の音が読めなかったので、音色にできませんでした」 (`msg.samplerUnreadable`), 「拍が見つからなかったので、音の頭で切りました」 (`msg.samplerNoBeat`), the step 「音色を変える」 (`setSampler`). 「立ち上がり」 and 「のび」 are `knob.attack` and `knob.release`. | builder |
| Looks | The panel's rows are parameter rows (spec 2), 「並べ方」 three Buttons; the shelf's section is the row of 「あとから入れたもの」; no new color or size. | the developers' decision |
| Not done | A picture of the sound to drag its ends and its loop on; moving one cut by hand, or a slice's own pitch, level or loop; a clip of notes that plays the slices where they were (the card cites Ableton's "Slice to New MIDI Track"); the pitch of the sound found by itself for 「もとの高さ」; a list of the song's sounds kept when no track plays them; sounds made from a selection of several clips; the AI tools; the command palette's rows for 「音色にする」. | the developers' note |


### R2 A harmony

The card: 「歌のクリップから、スケールに沿って 3 度上・3 度下・オクターブのハモリを新しい歌のトラックに作る。「音程を直す」の塊（ノート）をもとにするので、作ったあと 1 音ずつ直せる。コードの帯（E7）があれば、コードの音に寄せる。」 Nothing of it is in the mocks.

| What | Reading or text | Source |
|---|---|---|
| Where the part is | A button 「ハモリを作る…」 in the piano roll's right panel of a vocal clip, under 「主旋律にそろえる」; it opens a list of the four kinds. | the card's code list names `VoicePanel.svelte` (「ハモリを作る…」); the list is the developers' decision |
| 「オクターブ」 | Both ways: 「オクターブ上」 and 「オクターブ下」 (a low voice wants the one, a high voice the other). | the developers' decision (to ask) |
| What a harmony is in the song | A new vocal track right below, one clip, one take with a new id over the same file; the pitch is fixes of 「音程を直す」 (a third) or the clip's 「半音」 (an octave). No audio is made into a file: the made-sound path of fixed takes plays it, and export and 「クリップをつなげる」 read the same. | the developers' decision (a take never changes; the card: 「作ったあと 1 音ずつ直せる」) |
| The whole clip | Every blob of the shown take, not the chosen ones. | the developers' decision (to ask) |
| Onto the key | A blob of the harmony lands on its key exactly; how far the lead was off its key is not copied. | the developers' decision (to ask: the other way is to keep the lead's distance from its key) |
| The scale with no key in the lane | The piano roll's scale, locked or not (as 「スケールに寄せる」 uses it). There is always one, so no fixed number of semitones is needed. | the developers' decision (the card: 「スケールに沿って」) |
| A third with a chord | The chord's note 3, 4 or 5 semitones away (a third, else a fourth); the scale's third when the chord has it or has none of them. Never a second from the lead. | the developers' reading of 「コードの音に寄せる」 (to ask) |
| Which chord | The one that sounds for the most of the blob, not the one a 32nd after its start (E7's rule for notes): a sung note is long and often comes in before the bar. | the developers' decision |
| Between two keys | More than 30 cents from the nearest key and only the other one is a note of the chord or the scale: the other one. | the developers' decision |
| Short blobs | Under 120 ms and touching (30 ms) a longer blob: the same move as that one (of two, the one nearer in pitch, else the earlier). | the developers' decision |
| The new track | Named 「ハモリ」 (「Harmony」 in English), numbered from 2 when the name is taken; the lead's input, no effects, volume 0 dB, not selected, not armed. The clip keeps the lead's name. | the developers' decision (to ask: copying the lead's effects and 「声の音」) |
| A clip of 「いいとこ取り」 | No harmony: the button is disabled (the voice shown is of one take only). 「クリップをつなげる」 first makes one take of it. | the developers' decision (later work) |
| Wording from the card | 「ハモリを作る…」 (`voice.harmony`), the step 「ハモリを作る」 (`makeHarmony`), 「3 度上」 (`voice.harmonyThirdAbove`), 「3 度下」 (`voice.harmonyThirdBelow`). | user (the proposal card R2) |
| Wording (to ask) | 「オクターブ上」 (`voice.harmonyOctaveAbove`), 「オクターブ下」 (`voice.harmonyOctaveBelow`), the track's name 「ハモリ」 (`meloet_model::harmony_track_name`). | builder |
| Not done | A sixth or a fifth, a harmony of only the chosen blobs, a second harmony that avoids the first one's notes, a status line after the step, AI tools, the command palette, a harmony of a clip of 「いいとこ取り」, 「音程を寄せる」 of the lead counted when its key is found. | — |



### M10 Mix snapshots, and hearing an old mix

The card: 「いまのミキサーの状態（フェーダー・パン・センド・エフェクトの値）に名前をつけて曲に残し、ボタンで切りかえて聞きくらべる（いまのミュートのセットを広げる）。さらに、残していなくても、取り消しの履歴で昔のステップを選んで「ミックスだけこの時にして聞く」ができる：ノートやクリップは今のまま、ミキサーだけがその時の値で鳴る。離すと今に戻る。気に入れば「この時のミックスにする」で 1 ステップ（トラック 1 本だけ、も選べる）。」 Nothing of it is in the mocks.

What a mix is (`meloet_model::mix_snapshots::Mix`; one rule for hearing and for applying, `mix_diff`):

| Part of the mixer | In a mix | Why |
|---|---|---|
| Fader and pan of every strip (tracks, folders' buses, returns, master) | Yes | the card |
| Sends of a track: the level to each return | Yes. To a return the mix did not have yet: −∞ (nothing went there then). To a return the song does not have any more: passed over. | the card; the developers' decision |
| Sends before or after the fader | Yes | it changes how loud the send is (the developers' decision) |
| An effect of meloet: 「とばす」 and its values | Yes, by the insert's id, wherever its slot is now | the card |
| A plugin: 「とばす」 | Yes | architecture 27-9 |
| A plugin: what it is set to inside (its state) | No: it sounds as it is set now | a plugin's state is never touched for listening (27-9), and what is applied must be what was heard |
| An effect the song has and the mix did not | Heard passed by; applying turns its 「とばす」 on (it stays in its slot with its values) | it was not in the sound then (27-9) |
| An effect the mix had and the song does not have | Cannot be heard and is not put back; the box says how many | an effect made only for listening is not built (27-9) |
| The order of the slots, 「何の音で下げるか」 | No: as the song has them now | the developers' decision |
| Mute and solo | No | mute sets keep those; the notes and clips heard are today's (the developers' decision, to ask) |
| Where a track or a bus goes (「出し先」), folders, the returns there are | No | the shape of the mixer, not its values |
| Automation lanes | No: today's lanes go on moving what they move; a mix has the value put by hand under a lane | the developers' decision (to ask) |
| The knobs of a built-in sound, the arpeggio, a clip's volume | No | not the mixer |
| A track, folder or return added since | Stays as it is | as a mute set does |
| The effects of a frozen track | Stay as they are (its fader, pan and sends are part of the mix) | they are in the baked sound, and a change of them is refused (M7) |

| What | Reading | Source |
|---|---|---|
| 「昔のステップ」 | The mix the song had after the step of that row; rows that can be redone too. The row 「いまここ」 has no button (it is the song's mix). | the developers' decision |
| 「離すと今に戻る」 | 「やめる」, Esc, 「今」 (the box stays), and by itself when the song's own mix changes, when what was heard is gone, and with another song. Notes, clips, recording, mute and solo leave it on. | the developers' decision |
| Touching the mixer while a mix is heard | A drag is heard over the mix; its release is a step of the song's mix, so the song's mix is heard again. | the developers' decision (to ask) |
| 「この時のミックスにする」 | One step of exactly what was heard. Nothing when the song sounds so already. | the card |
| 「トラック 1 本だけ」 | 「選んだトラックだけ」: the strip of the selected track (with its sends). Returns, buses and the master one at a time are in the protocol (`ApplyMix.strip`) and not on the screen. | the developers' decision |
| Kept mixes | At most 32 in a song, by name (as mute sets), one step each to keep, write over, name and delete. In the song file as `mixSnapshots`, left out when none (version 7). | the developers' decision |
| 「音量をそろえて」 (M11's card names M10) | Each mix is measured in turn over one range (user), by rendering it as 「書き出し」 does, faster than it plays and with no sound: no waiting for the range to play twice, nothing heard while measuring, and no need for the transport. What is rendered for 「この時」 is the song with the same changes that are heard (and that 「この時のミックスにする」 makes). The loudness is the export's BS.1770-4 (integrated, gated, every block kept), not M11's ebur128 on the analysis thread; both measure the same thing. | the developers' decision (architecture 27-18) |
| The range at first | The loop while it is on, else 8 bars from the head of the bar the play line is in, taken when it is chosen (it does not follow the play line). The list has the loop, those 8 bars, each box of the section lane and 「曲ぜんぶ」. | user (the loop, else 8 bars from the play position); the list is the developers' decision |
| What brings the louder down | A listen-only gain after the master's effects, so the sound comes down by exactly the difference (the master's fader is before them, and a limiter there would not pass a fader's change on). Whichever of 「この時」「今」 is louder comes down while it is heard, as in 「聞きくらべ」: never anything brought up, at most 24 dB. | the developers' decision |
| What the two renderings have | The song's mutes, not its solo (as 「書き出し」); every plugin as it is set now; no tail after the range; what rings into the range from before it is in neither. | the developers' decision (to ask) |
| Measured anew | Every change of the song that leaves the hearing on (any step that is not of the mix) and a range chosen again; the number and the gain stay until the new number. Not a plugin's own window. Nothing starts while counting in or recording. | as 「聞きくらべ」 (the developers' decision) |
| Wording reused | 「音量をそろえる」 (`compare.match`), 「大きくなっていました」 「小さくなっていました」 (`compare.louder`, `compare.quieter`), 「変わったので、はかりなおしています」 (`compare.measuringAgain`), 「そろえて聞くと、ちがいは音の質だけになります」 (`compare.note`) of M11; 「範囲」 (`export.range`), 「ループ 5〜9」 (`export.rangeLoop`), 「曲ぜんぶ」 (`export.rangeSong`) of 「書き出し」; 「ループ」 (`transport.loop`) for the loop row with no loop range, as the export dialog. | — |
| Wording (to ask) | 「この時のミックスだと」 (`mixListen.ifThen`), 「この時のミックスでも、大きさは変わりませんでした」 (`mixListen.levelSame`), 「大きさをはかっています（{percent} %）」 (`mixListen.measuring`), 「この範囲は音が小さすぎて、くらべられませんでした」 (`mixListen.silent`), 「この範囲を鳴らせなかったので、はかれませんでした」 (`mixListen.failed`), 「この範囲には何もありません」 (`mixListen.noRange`), 「再生位置から {bars} 小節」 (`mixListen.rangeHere`), 「再生位置から {bars} 小節（{from}〜{to}）」 (`mixListen.rangeHereAt`), 「{name}（{from}〜{to}）」 (`mixListen.rangeSection`). | builder |
| Wording from the card | 「ミックスだけこの時にして聞く」 (`history.listenMix`), 「この時のミックスにする」 (`mixListen.apply`, step `applyMix`). | user (the proposal card M10) |
| Wording (to ask) | 「残したミックス ▾」 (`mixer.mixSnapshots`), 「残したミックス」 (`menu.mixSnapshots`), 「今のミックスを残す…」 (`mixer.mixSnapshotSave`), 「聞く」 (`mixer.mixSnapshotListen`), 「このミックスにする」 (`mixer.mixSnapshotApply`), 「今のミックスで上書きする」 (`mixer.mixSnapshotOverwrite`), 「名前を変える…」 (`mixer.mixSnapshotRename`), 「消す」 (`mixer.mixSnapshotDelete`), 「残せるミックスは {max} 個までです」 (`mixer.mixSnapshotsFull`), 「残すミックスの名前」 (`mixer.mixSnapshotName`), 「このミックスで聞いています」 (`history.mixHeard`), 「{index} 手目のミックスで聞いています」 (`mixListen.titleStep`), 「「{name}」のミックスで聞いています」 (`mixListen.titleSnapshot`), 「この時」 (`mixListen.then`), 「今」 (`mixListen.now`), 「今のミックスと同じです」 (`mixListen.same`), 「この時になかったエフェクト {count} 個は、とばして鳴らしています」 (`mixListen.passed`), 「この時にあったエフェクト {count} 個は、今の曲にないので鳴りません」 (`mixListen.lost`), 「選んだトラックだけ」 (`mixListen.applyTrack`), 「やめる」 (`mixListen.end`); the steps 「ミックスを残す」 (`saveMixSnapshot`), 「残したミックスを消す」 (`deleteMixSnapshot`), 「残したミックスの名前を変える」 (`renameMixSnapshot`). The naming box reads with the mute sets' lines (`mixer.muteSetReadSave` and the three beside it). | builder |
| Looks (to ask) | The box has the look of 「聞きくらべ」 (M11), fixed in the middle above the row of bands; it may cover the foot of the faders. The button at the head of the mixer band is a Button as 「ミュートのセット ▾」. 「音量をそろえる」 sits on the row of 「この時」「今」 as in 「聞きくらべ」; 「範囲」 is a row of its own with a button 「ループ 5〜9 ▾」 whose list is a List (spec 2) under it; the line of the result and the thin line come under that, so the box has up to two rows more than 「聞きくらべ」's. No new color or size. | the developers' decision |
| Not done | An effect of the old mix made for listening; the mix of one strip heard alone; a kept mix's plugin states; AI tools; numbers kept for a range measured before (each change renders again). | — |


### K1 The section lane

The card: 「いまのマーカーと「区間ごと動かす」の上に、名前と色のついたセクションの帯を置く。帯の箱をドラッグすると、全部のトラックの中身・オートメーション・テンポ・歌詞が一緒に動く。Alt を押しながら引くと複製。再生中に箱を押すと、その小節の終わりで飛ぶ。何も動かさずに別の順番で聞く「並べかえの試し聞き」も付ける：セクションを小さな列に並べて（A → B → サビ → B → サビ ×2）再生し、気に入れば「この順にする」で 1 ステップとして本当に並べかえる。」 Its picture: a lane 「セクション」 above the track rows, with a dotted line where the dragged box goes. Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| What a section is | Not new data: 「いまのマーカー … の上に」 is read as "the sections are the markers' sections" (A2: a marker to the next later one, or to the song's end). The lane is another view of the markers; a section is made by adding a marker and named by naming it. Only the color is new (kept on the marker). | the card; the developers' decision |
| Where the lane is | Under the ruler, above 「コード」 and 「歌詞」 (the request: "else above chords, and ask"); shown while the song has a section, with no setting of its own. | the developers' decision (to ask: the owner put 「コード」 right under the ruler, user) |
| The colors | The five track colors (`color.track.1`–`5`), or none (gray.7): no new color. | CLAUDE.md (spec tokens only) |
| What moves | Everything A2's whole-section rows move, by the same rule at every seam (the new song is made of pieces of the old one, each seam a seam of 「区間を複製」). Warp, the volume line, fades and pitch fixes ride on their clips and takes. | the card; spec 3 A2 |
| A clip, a held note, a curve, a tempo ramp over an edge | As A2: cut at the edge. Every cut is the head of a bar, so a section whose end is not one does not move. | spec 3 A2 |
| Where a box can be dropped | Only between sections (and after the last), never inside one: a section is never split by a drop. | the card's picture (the line is between two boxes) |
| What is before the first marker, and after the last section | Stay where they are (the head and the tail): in a drag, in 「この順にする」 and in what is heard. The tail keeps its tempo and meter, so a tempo point may come at the end of the last section. | the developers' decision |
| Ids | A moved section keeps its markers, clips, lyric lines and chords (the piano roll keeps showing its clip). Of a copy, the one that stays keeps them. | architecture 16 |
| The loop | With its section when all inside one; else at its ticks (A2 moves the loop's ends with what moves; here a section can go anywhere). | the developers' decision |
| 「その小節の終わりで飛ぶ」 | On the frame of the next bar line, by the engine. The notes that sound are let go there and the vocal clips come in again after their short fade, as when the position is moved while playing (the loop's seamless turn is not used: a jump can go forward). With the loop on, at the loop's end when it comes before the bar line. A press less than 0.2 s before the line jumps a bar later (the engine is ahead of what is heard). | the card; the developers' decision |
| A box pressed while stopped | The position goes to the head of the box (the card says nothing). | the developers' decision (to ask) |
| 「並べかえの試し聞き」 | A box of small-window form opened from the lane's head, not a second lane: the heights of the bands do not change. The row is the screen's; what is heard is Rust's (the listen-only state of M11, its song-swap arm). | the developers' decision |
| What ends listening | The stop, any step (a fader let go too), undo and redo, another song, a new output, another listen-only state (「聞きくらべ」). The song is stopped at the position it had before. Mixing while another order is heard is not possible yet. | the developers' decision |
| Sections left out of the row | Not heard, and gone with 「この順にする」 (one undo brings them back). | the card (「2 番を短く」) |
| Frozen tracks | 「この順にする」 and a drag are refused while a frozen track would change (M7), and so is 「聞く」, with the same words. | spec 3 M7 |
| Wording from the card | 「セクション」 (`arrange.sections`), 「並べかえの試し聞き」 (`sections.orderTitle`, `menu.sectionOrder` with 「…」), 「この順にする」 (`sections.apply`). | user |
| Wording (to ask) | 「並べかえ」 (`sections.order`), 「聞く」 (`sections.hear`), 「止める」 (`sections.stop`), 「閉じる」 (`sections.close`), 「×{count}」 (`sections.times`), 「前へ」 (`sections.earlier`), 「後ろへ」 (`sections.later`), 「−1 回」 (`sections.fewer`), 「＋1 回」 (`sections.more`), 「外す」 (`sections.remove`), 「足す」 (`sections.add`), 「色なし」 (`menu.sectionNoColor`); the steps 「セクションを動かす」 (`moveSection`), 「セクションを複製」 (`copySection`), 「セクションを並べかえる」 (`reorderSections`), 「セクションの色を変える」 (`setSectionColor`). A2's rows say 「区間」 for the same thing: one of the two words should go. | builder |
| Looks | The lane is a row of the arrange like 「歌詞」 (gray.3, plain HTML); a box is gray.4 with a line.mark edge in its color; the place it goes is a dotted line.mark line in accent.ink; a box that waits has an accent.ink border; the original place gray.7. The box of the row has the look of 「歌詞を貼る…」. No new color or size. | the developers' decision |
| Not done | Dragging the boxes of the row; dragging several sections at once; a setting to hide the lane; the lane in the piano roll; AI tools; Alt in the key list; mixing while another order is heard; the vocal clips going on without a gap at a jump. | — |


### M5 The drawn EQ

The card: 「内蔵の EQ を、線と山の絵で見せる。山の点をつかんで左右（周波数）・上下（量）、ホイールで幅を変える。うしろに、そのトラックのいまの音のスペクトルを重ねる。帯域は 4 つから 8 つまで増やせ、ハイパスとローパスの傾きも選べる。」 Its sample: 「スペクトル」 (on), 「選択：帯域 3 ・ 2.4 kHz ・ −4.5 dB ・ 幅 1.2」, the blue of the sound behind, the orange line, the white point that is held. Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| One EQ or a new one | The built-in 「EQ 4 バンド」 grows (20 more rows after its 10; the song file writes them only when not at their defaults), so old songs, presets, voice presets, lanes and knob ties keep working and get the drawn view. The name stays 「EQ 4 バンド」 (spec 3's word) though it can have 8 bands. | the developers' decision (to ask: a name such as 「EQ」) |
| 「4 つから 8 つまで」 | Bands 1–4 are the four bands of 「EQ 4 バンド」 and are always there; 5–8 are peaks put in use and out of use. | the developers' reading of the card |
| 「ハイパスとローパス」 | 「低い音を落とす」 of band 1 and 「高い音を落とす」 of band 4 (the words of the delay's and the reverb's cuts), each in place of the band's shelf; 「傾き」 12/24/36/48 dB/oct, Butterworth (3 dB down at 「高さ」). | the developers' decision |
| 「そのトラックのいまの音」 | What comes out of the EQ itself (after its own bands, before the inserts after it and the fader): it shows what the EQ did. On a return or the master, theirs. 96 bands from 20 Hz to 20 kHz, read like the bars of 「音の動きを見せる」 (−72 to 0 dB to the view's height, falling 30 dB a second), FFTs of 4096 frames. Only while the panel shows the EQ in front and 「スペクトル」 is on; the engine copies that one slot's sound only then. | the developers' decision |
| Where the points are | A peak and a shelf at their 「高さ」 and 「上げ下げ」; a cut on the 0 dB line at its 「高さ」. The line's scale is ±20 dB; the sound's is its own (−72 to 0 dB). | the developers' decision |
| The wheel | Up: wider (×1.12 a notch), down: narrower; heard at once, one step 1 s after the last notch (as the keys of a fader, spec 3 (86-7)). Over a point that is not a peak, the chosen peak; otherwise nothing. | the developers' decision (to ask) |
| Adding and taking away | A double click where there is no point, and 「＋ 帯域」 (at the band's own place: 200, 1000, 6000, 12000 Hz, 0 dB); 「帯域を外す」 in the right-click menu of a point and the row 「使う」. A band taken away keeps its values in the song but is put back at its own place by 「＋ 帯域」. | the developers' decision (to ask) |
| Chosen band | The band of the chosen row (`SelectedInsert.row`): pressing a point chooses its 「高さ」 row, choosing any row of a band chooses the band. | the developers' decision |
| 「スペクトル」 | A setting of this PC (`eq_spectrum` in settings.json, written only when off), not of the song. | the developers' decision |
| Wording from the card | 「スペクトル」 (`eq.spectrum`), 「選択：帯域 {band} ・ {freq} ・ {gain} ・ 幅 {width}」 (`eq.selected`). | the proposal card M5's sample (builder; to ask) |
| Wording (to ask) | 「低い音を落とす」 (`param.eq4.lowCut`), 「高い音を落とす」 (`param.eq4.highCut`), 「傾き」 (`param.eq4.lowSlope`, `highSlope`), 「12 dB/oct」 … 「48 dB/oct」 (`param.eq4.step.db12` …), 「帯域 5」 … 「帯域 8」 (`param.eq4.group.band5` …), 「使う」 (`param.eq4.band5On` …), 「＋ 帯域」 (`eq.addBand`), 「選択：帯域 {band} ・ {freq} ・ {gain}」 (`eq.selectedShelf`), 「選択：帯域 {band} ・ {freq} ・ {slope}」 (`eq.selectedCut`), 「{value} Hz」 「{value} kHz」 (`eq.hz`, `eq.khz`), 「{value}k」 (`eq.axisK`), 「点をつかんで動かします」 (`eq.hint`), 「帯域を外す」 (`eq.removeBand`), 「EQ の線。点をつかんで動かし、ホイールで幅を変えます。空いた所をダブルクリックすると帯域を足します」 (`eq.graph`, for the screen reader); steps 「{effect}の「帯域 {band}」を動かす」 (`moveEqBand`), 「{effect}に「帯域 {band}」を足す」 (`addEqBand`), 「{effect}の「帯域 {band}」を外す」 (`removeEqBand`). The rows 「高さ」 「上げ下げ」 「幅」 of bands 5–8 are those of bands 1–4 (user). | builder |
| Looks (to ask) | The view's ground `color.meter.ground`, height 2 × `size.lane.vel`; the sound `color.gray.5` with a `line.hair` `color.track.2` top (the renderer paints without see-through, so the card's see-through blue is a gray with a blue edge); the lines at 50 Hz … 10 kHz and ±12 dB `color.line.grid`, 0 dB `color.line.thin`; the EQ's line `line.mark` `color.accent`; points `space.2` across in `color.accent`, the chosen one `space.3` in `color.gray.10`; while dragged the song's line and point `color.gray.7`; the marks under it `text.s` gray.8 in a `size.row.s` row; the chosen band's row `size.row`. No new color or size. | the developers' decision |
| Not done | Per-band lines under the whole one; a band's own on/off without taking it away; other shapes for bands 5–8 (shelves, notches); dragging a band while its lane plays (the lane is not rested or written, unlike a row's drag); the sound before the EQ beside the one after; Shift for fine moves; keys on the view (arrows, Delete). | the developers' note |

### Removing sounds added later

The owner's words (user): 「音源で、後から追加したものを消せるようにしたい。今は追加のみで消すことができない」. Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| What 「後から追加したもの」 are | The SF2 files meloet copied into its folder (`~/.local/share/meloet/sf2`), and SFZ files (X6), whose copies meloet keeps too. Plugins are the PC's own installs, found by scanning places; the other added things have their own way out: a place the person added (「プラグインの場所」 「外す」), favorites kept with settings (「消す」), materials' folders (「棚から外す」). | the developers' reading (to ask: whether a single plugin should be hidden from the shelf too) |
| Where | The right-click menu of the file's heading in the shelf, and of the rows under it. No button: the heading row has room only for the mark and the count. An SFZ file is a row of its own under the heading 「SFZ」, so its row has the menu and the heading (all SFZ files) has none; the name shown is the file's name with 「.sfz」 (「Upright.sfz を外す」), as the dialog and the status line say it, not the row's name. | the developers' decision (to ask) |
| Asking | Only when the open song uses the file (its tracks are named); otherwise at once, with the status line. | the owner's request as the lead wrote it (user) |
| What is deleted | meloet's copy and its hash note (`<file>.sha256`); for an SFZ file its folder `sfz/<file>/` (with the samples copied in) and one put aside for a new copy. Never the file chosen or dropped, nor its samples. The file goes off the shelf and the stars at once; the copy is deleted on the SF2 thread, after the jobs sent before. | the developers' decision |
| The song | Not changed and no step: removing is the PC's library. Its tracks behave as with a missing SF2 (the sine wave, the notice with 「SF2 を足す…」 and 「曲から外す」), or a missing SFZ (the same with 「SFZ を足す…」). | the lead's request (user) |
| Not now | While counting in or recording, while files are being added (SF2 and SFZ alike: an add of the same name queued before the delete would be deleted after it), while a sound of the file is being read: the menu row is disabled and the intent does nothing. | the lead's request |
| Wording (to ask) | 「{name} を外す」 (`unadd.menu`); the dialog 「音源を外す」 (`unadd.title`), 「{name} を meloet から外します。meloet が持っている写しを消します。もとのファイルは消しません。」 (`unadd.body`), 「いまの曲の {count} 本のトラックが使っています：{tracks}」 (`unadd.tracks`), 「外したあとは、サイン波で鳴らします。曲はそのままなので、もう一度足すと、もとの音で鳴ります。」 (`unadd.after`); its buttons are 「やめる」 and 「外す」 (spec 6's `button.cancel`, `button.remove`); the status line 「{name} を外しました。」 (`msg.addedFileRemoved`) and 「{name} を外しました。{count} 本のトラックはサイン波で鳴らしています。」 (`msg.addedFileRemovedTracks`, its second sentence as spec 6 「SF2 が見つからない」). | builder |
| Looks | The dialog is the frame of the MIDI question (spec 2 "Dialog"); its last line in `color.gray.8`. No new color or size. | the developers' decision |
| Not done | Removing many files at once; undoing a removal (add the file again); a way from the track's own menu. | the developers' note |



### F3 Templates

The card: 「トラックの構成（音源・エフェクトの並びと値・音量・センド・色）を名前をつけて PC に残し、トラックの追加で呼び出す。インサートの並びだけを残して、ほかのトラックに入れることもできる。曲ぜんたい（トラックの組・フォルダ・リターン・テンポ）も「雛形として残す…」で残り、「新しい曲」で選べる。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| Where they are kept | `templates.json` next to the settings (like the plugin favorites), each template a small song in the song file's own shape, so plugin states (base64) and SF2 presets come back as kept; and a 「templates」 part in the settings file of 「設定を書き出す…」 (the card names `settings_file.rs`). A template can be large (plugin states). | the developers' decision |
| 「トラックの追加で呼び出す」 | 「雛形からトラックを足す ▸」 in the 「トラック」 menu, under 「歌のトラックを足す」; not in the shelf or the arrange's ＋ buttons. | the developers' decision (to ask) |
| 「「新しい曲」で選べる」 | A row 「雛形から新しい曲 ▸」 under 「名前をつけて保存…」, so 「新しい曲」 keeps its key (Mod N) and does not become a list. | the developers' decision (to ask) |
| What a track template keeps | Its set-up, not what ties it to its song: no clips, lanes, mute, output, or 「何の音で下げるか」. A sampler sound (E4) is the sine wave: its audio lives in the song's folder. | the developers' reading of the card |
| What a song template keeps | The card's list plus the meter, the markers (sections), the master, the piano roll's grid and scale and the vocal monitors' effects; not lyrics, chords, mute sets, kept mixes, knob ties, freezes or the master's lane. | the developers' decision (to ask: the markers) |
| Putting a chain in | After what the strip has, in its free slots in order; refused with a notice when it does not fit (nothing is replaced). | the developers' decision (to ask: replace the strip's chain instead) |
| Plugin states | The ones the song has (a window's changes are the song's once the visit ends); the plugins are not asked, unlike 「トラックを複製」 and 「設定ごとお気に入りに…」. | the developers' decision |
| Same name | A template of the same kind and name is written over in its place (as effect presets). There is no 「名前を変える」. | the developers' decision |
| Wording from the card | 「雛形として残す…」 (`menu.keepTemplate`, a track head's and 「ファイル」's). | user |
| Wording (to ask) | 「雛形から新しい曲」 (`menu.newSongFromTemplate`), 「雛形からトラックを足す」 (`menu.addTrackFromTemplate`, also the step `addTrackFromTemplate`), 「雛形を消す」 (`menu.deleteTemplate`), 「エフェクトの並びを残す…」 (`insert.keepChain`), 「残した並びを入れる」 (`insert.putChain`), the headings 「曲」 「トラック」 「エフェクトの並び」 (`template.kind*`), 「雛形の名前」 (`template.nameLabel`, for the screen reader), 「「{name}」を雛形として残しました」 (`msg.templateKept`), 「エフェクトの空きが {effects} つないので、並びを入れられません」 (`msg.chainDoesNotFit`), the step 「エフェクトの並びを入れる」 (`putEffectChain`). 「まだありません」 (`menu.noTemplates`) is the words of 「最近ひらいた曲 ▸」 (user). | builder |
| Looks | Menu rows and the one-field name box of the mute sets; no new color or size. | the developers' decision |
| Not done | Renaming a template; templates in the shelf; the AI link's tools; asking the plugins for their states as the template is kept. | — |



### R8 Keys takes compared note by note

The card: 「ピアノロールで 2 つのテイクを重ねて見せ、「片方にしかない音」「位置がずれた音」「強さが違う音」を形（枠・うすさ）で分ける。違う音を選んで「こちらをもらう」で、今のテイクに 1 ステップで入れる（左手はテイク 2、右手の 3 拍目だけテイク 4）。「真ん中をとる」は、何回かのテイクからノートごとに位置・長さ・強さの中央の値をとり、半分より多くのテイクにある音だけを残した新しいテイクを作る。」 Its sample: 「1 ピアノ ・ テイク 2」, 「テイク 4 とくらべる」 (on), 「こちらをもらう」, 「真ん中をとる…」, 「違う音 5 個」, and under it 「だいだい色は今のテイク。白い枠はテイク 4 にしかない音、点線は位置がずれた音、うすい音は今のテイクにしかない音。」 Nothing of it is in the mocks.

| What | Reading or text | Source |
|---|---|---|
| Where the parts are | A row of its own under the row of the chords, only for a clip of notes with two takes or more. It takes 24 from the note area (two rows of keys) while it is there; 「Adding up the piano roll height」 of spec 3 does not count it. | the developers' decision (to ask: the tool row has no room; the other way is to put the parts in a list of the take tag 「テイク 2 / 4」) |
| The same played note | Same key, starts within a 32nd note (240 ticks), in order, the nearest pairing in all. In ticks, not ms: the takes of a clip are at the same place of the song, so the tempo is the same for both. A note later than a 32nd counts as another note (one that goes and one that comes). | the developers' decision (to ask: the width) |
| 「位置がずれた音」 | The starts are a 64th note (120 ticks, 31 ms at 120) or more apart. Below that, played notes always differ a little and every note would be marked. | the developers' decision (to ask: the width) |
| 「強さが違う音」 | The velocities are 16 or more apart. Its form is not in the sample: a white frame over the note. | the developers' decision (to ask) |
| Length | A length that differs is not marked by itself (two played takes never have the same lengths); a note that comes brings its length. | the developers' decision |
| 「こちらをもらう」 on a note only the shown take has | It is removed: where the selection is, the shown take becomes as the other take is (the card: 「右手の 3 拍目だけテイク 4」). | the developers' reading of the card (to ask) |
| 「こちらをもらう」 on a note that does not differ enough to be marked | It still gets the other take's start, length and velocity when it is selected. | the developers' decision |
| Picking a frame | A press with the select tool where no note of the shown take is; the box picks frames too. Frames picked are the screen's (Rust holds the selection of the shown take), and are let go when either take is another. | the developers' decision |
| 「真ん中をとる」 makes a new take | Added at the end of the clip's takes and shown; the rule 「the number of takes does not grow」 is for edits of notes, and this makes a take as a recording does. | the developers' reading of 「新しいテイクを作る」 |
| Which takes | A list with every take taken at first (the 「…」 of the sample); two or more. | the developers' decision |
| 「半分より多く」 | Strictly more than half: of two takes both, of four takes three. | the card |
| The middle of an even number | The mean of the two in the middle, rounded down. | the developers' decision |
| Control points of the new take (pedal, bend) | Those of the take shown before; a middle of pedal moves is not made. | the developers' decision (to ask) |
| Drums | The same rules; frames are squares, and a note at another place has a whole frame as its square is small. | the developers' decision |
| Wording from the card | 「こちらをもらう」 (`takes.takeThese`), 「真ん中をとる…」 (`takes.median`). | user |
| Wording (to ask) | 「テイク {take} とくらべる」 (`takes.compare`), 「違う音 {count} 個」 (`takes.differ`), 「白い枠はテイク {take} にしかない音、点線は位置がずれた音、うすい音は今のテイクにしかない音です。」 (`takes.differTip`; these three after the card's sample), 「くらべるテイク」 (`takes.compareWith`), 「くらべているテイクの音を、選んだところだけ今のテイクに入れます。ノートか白い枠を選ぶと使えます。」 (`takes.takeTheseTip`), 「真ん中をとるテイク」 (`takes.medianHeading`), 「{count} 個のテイクから作る」 (`takes.medianMake`), the step names 「ほかのテイクからもらう」 (`takeFromTake`) and 「テイクの真ん中をとる」 (`medianTake`). | builder |
| Looks (to ask) | The frames `color.gray.10`, `line.hair` wide; dashes 3 px with gaps of 2 px; a picked frame as a selected note (`color.gray.10` with a `color.accent.ink` frame); a note that goes at 40 % of its colors over `color.gray.1` (the sample's opacity .4; the renderer paints without see-through, so the colors are mixed). The row as the row of the chords (`color.gray.3`, `size.row`). | the card's sample; the developers' decision |
| Not done | Comparing with more than one take at once; hearing the other take; keys for the three parts and rows in the menu and the command palette; AI tools; the velocity lane and the note list do not show what differs. | — |



### E1 Groove types

The card: 「いまのクオンタイズには強さとスウィングがある。そこに「型」を足す（「ハネる 16 分」「後ろノリ」「前のめり」など）。位置だけでなく強さ（ベロシティ）も型に寄せられる。選んだクリップや音のクリップからノリを取りこんで、ほかのトラックにかけることもできる。あるトラック（ドラムや、録った生のベース）を「ノリの親」に選ぶと、ほかのトラックのクオンタイズの的が、マス目ではなく親の音の位置になる。親を直したら、ついて行く側もやり直せる。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| The built-in grooves | Six, written for meloet as numbers in `meloet-model/src/groove.rs` (no file or template of another product was read): the second of each pair of sixteenths at 54 %, 58 % and 2/3 of the pair (38, 77, 160 ticks late), the second eighth on the triplet (320 late), 「後ろノリ」 (every sixteenth but the first of two beats 14 to 36 ticks late, the second beat the most), 「前のめり」 (12 to 30 early). Each cell has a velocity (64 to 108). Their rows are one or two beats long, so they line up with any meter of quarters. | the developers' decision (to ask: which grooves, their numbers) |
| The grid with a groove | A built-in or a kept groove has its own cell length: the panel's 「グリッド」 and 「スウィング」 are not used by the quantize. Only 「スウィング」 is shown 「使えない」; 「グリッド」 stays usable because 「ノリを取り出す」 and 「ノリの親」 use it. | the developers' decision (to ask) |
| 「強さも寄せる」 | A switch of the panel, off at first. The velocity goes toward the cell's by 「強さ」, starting from the velocity the note was played with (so 「かけなおす」 does not add up). 「もとの位置へ戻す」 takes the places back, not the velocities, as its name says. | the developers' decision (to ask: velocities back too?) |
| 「ノリを取り出す」 | The cells are those of the panel's grid, counted from the head of the song (of the meter stretch), over the whole bars the clip covers, at most 128 cells (fewer bars when they do not fit). A cell gets the mean of the notes nearest to its line; a cell with no note says nothing (a note quantized to it goes to the line). The name is the clip's (the track's when it has none), with 「 2」, 「 3」 when taken. No name box and no renaming. | the developers' decision |
| Audio | The onsets of the clip's shown take (27-6), where they sound now (warp counted); every onset counts the same, no velocity. The intent waits until they are found and is dropped when the take is not the shown one any more. A clip of 「いいとこ取り」 gives only its shown take. | the developers' decision |
| 「ノリの親」 | One track of the song. A note follows the parent's nearest sound within half a step of the panel's grid (the swing counts in the grid where the parent is silent); no velocities. The followers are not moved when the parent changes: the person presses 「かけなおす」 (the card: 「やり直せる」). A deleted parent is no parent. | the developers' reading of the card |
| Where the choice lives | In the song's settings like the other quantize settings (not undone). A choice that names a groove or a parent the song no longer has (deleted, or undone) goes back to 「なし」. | the developers' decision |
| Wording from the card | 「型」 (`inspector.groove`), 「ハネる 16 分」, 「後ろノリ」, 「前のめり」 (`groove.builtin.swing16`, `laidBack`, `pushed`), 「ノリの親」 (`groove.parent`). | user |
| Wording (to ask) | 「なし」 (`groove.none`), 「ハネる 16 分 ・ 軽め」, 「ハネる 16 分 ・ 強め」, 「ハネる 8 分」 (`groove.builtin.swing16Light`, `swing16Heavy`, `swing8`), 「取り出したノリ」 (`groove.stored`), 「強さも寄せる」 (`inspector.grooveVelocity`), 「ノリを取り出す」 (`inspector.grooveExtract`, `menu.extractGroove`, the step `extractGroove`), 「このノリを消す」 (`inspector.grooveDelete`), 「ノリの親にする」 (`menu.grooveParent`, the step `setGrooveParent`), 「ノリの親をやめる」 (`history.grooveParentOff`), 「取り出したノリを消す」 (the step `deleteGroove`), 「「{name}」のノリを取り出しました」 (`msg.grooveTaken`), 「ノートや音の頭が見つからなかったので、ノリを取り出せませんでした」 (`msg.grooveNotTaken.noHits`), 「取り出したノリは {max} 個まで残せます」 (`msg.grooveNotTaken.full`), 「音が読めなかったので、ノリを取り出せませんでした」 (`msg.grooveNotTaken.unreadable`). | builder |
| Looks | The row 「型」 is a row of the panel like 「グリッド」 (the value opens a 「一覧」, the switch on its right looks like 「三連符」); the two buttons are a second row of buttons under 「かけなおす」. A slider that is 「使えない」: label and value gray.7, fill and handle gray.7. No new color or size. | the developers' decision |
| Not done | Nothing shows that a quantize waits for the parent's audio (it takes a moment); the parent has no mark on its track head (only the check in the menu); renaming a kept groove; a groove shown as a picture; a groove's amount of timing and velocity apart; random 「ゆれ」; grooves kept across songs; 「ノート」 menu rows and keys; AI tools; the status line and the history say a quantize with a groove like one on the grid (「1/16 ・ 12 ノート」). | — |


### M12 The clash map

The card: 「トラックを 1 本選ぶと、曲の時間にそって「どのトラックと、どの帯域（低・中低・中・高）でぶつかっているか」を、アレンジのクリップの下に細い帯で出す。濃い所を押すと相手のトラックと帯域が分かり、「相手の EQ をここで下げる」「この音でへこませる（サイドチェイン）」を選べる。ミキサーでは、選んだ何本かのスペクトルを重ねて見ることもできる。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| 「クリップの下に細い帯」 | A strip of `size.row` right under the chosen track's row (its clips), not under every track: the map is of one track. It moves with the track's row and is drawn in the arrange's own region (no new WebGL region). | the developers' reading of the card |
| The four bands | Groups of the octave bands the AI link's `analyze_bands` measures (base 10): 「低」 31.5–125 Hz (below 178 Hz), 「中低」 250 and 500 Hz (to 708 Hz), 「中」 1 and 2 kHz (to 2.8 kHz), 「高」 4 to 16 kHz. A fix goes to the middle of one octave, so it is finer than the band. | the developers' decision |
| Over time | A cell for each bar (「どの小節か」 of the card's reason), two bars or more past 1024 bars. Windows of about 0.17 s (half overlapping) go to the bar that holds their middle. | the developers' decision |
| How much 「ぶつかる」 | In each window and octave band, a part of the chosen track counts when it is no more than 24 dB under its loudest band in that window, the more the nearer (a window counts only when its loudest band is no more than 30 dB under the track's loud windows). The other tracks together cover it fully when as loud or louder in that octave band, by part when up to 10 dB under, not at all further down. A cell is the share of the chosen track's counted sound (weighted by its power) that is covered, 0 to 100 %; where the chosen track sounds in under a tenth of the bar's windows, the cell is empty. The track named is the one that alone covers the most (of two that cover as much, the louder); a second is named when the first covers less than 60 % of what they all cover. A guide, not a model of hearing: left and right are added (panning is not seen), and a short hit counts for less than it sounds. | the developers' decision |
| Which tracks | Those whose clips overlap the chosen track's in time, not muted, not in a muted folder; at most 31 (those that overlap the longest). Each is rendered alone through the export's engine, as `analyze_bands` renders them; the tracks an effect of theirs listens to are rendered too (for the sidechain), but not compared. | the developers' decision |
| 「相手の EQ をここで下げる」 | −4.0 dB, one octave wide, at the octave's middle: a band of the first built-in EQ of that track with one of bands 5–8 to spare (M5), else a new 「EQ 4 バンド」 in its first empty slot with band 5 there. One step, the existing one of that edit. The EQ is then shown with that band chosen (M5's drawn view). | the developers' decision (to ask: how deep) |
| 「この音でへこませる（サイドチェイン）」 | A new 「ダイナミック EQ」 (M3) in the first empty slot of that track, listening to the chosen track: the bell of the band (low for 「低」 and 「中低」, mid for 「中」, high for 「高」) at the octave's middle, 「上げ下げ」 −6.0 dB, 「しきい値」 10 dB under the chosen track's median level there as the bell hears it. One step 「エフェクトを入れる」. A dynamic EQ and not the compressor, so only the band goes down. It comes first in the menu when that track sounds in the band mostly (60 % of its windows or more) without the chosen one. | the developers' decision (to ask) |
| After a change | The map is kept as measured; the head says 「はかり直す」 with the tip 「曲が変わりました」 (any step; undoing back makes it current). Not measured again by itself: a measure renders every track. | the developers' decision |
| Wording from the card | 「ぶつかり地図」 (`clash.title`), 「低」「中低」「中」「高」 (`clash.band0` … `clash.band3`). | the proposal card M12 (user) |
| Wording (to ask) | 「ぶつかり地図を見る」 (`menu.showClash`), 「はかっています {percent} %」 (`clash.measuring`), 「{count} 本とくらべました」 (`clash.compared`), 「ほかの {count} 本はくらべていません」 (`clash.leftOut`), 「いっしょに鳴るトラックがありません」 (`clash.nothing`), 「はかれませんでした」 (`clash.failed`), 「曲が変わりました」 (`clash.stale`), 「はかり直す」 (`clash.again`), 「{bar} 小節」 (`clash.bar`), 「{from}〜{to} 小節」 (`clash.bars`), 「{amount} % が隠れています」 (`clash.hidden`), 「おもに {track}」 (`clash.mostly`), 「おもに {track} と {other}」 (`clash.mostlyTwo`), 「このトラックは鳴っていません」 (`clash.silent`), 「隠しているトラックはありません」 (`clash.nobody`), 「{track} の EQ で {hz} を下げる」 (`clash.cut`), 「{track} をこの音でへこませる（サイドチェイン）」 (`clash.duck`); the status line 「{track} の EQ で {hz} のあたりを下げました」 (`msg.clashCut`), 「このトラックが鳴る間だけ、{track} の {hz} のあたりが下がるようにしました」 (`msg.clashDuck`), 「{track} にはエフェクトを入れる空きがありません」 (`msg.clashNoSlot`), 「音の流れが輪になるので、{track} をこの音でへこませることはできません」 (`msg.clashCannotDuck`). The words 「隠れる」 for masking. | builder |
| Looks (to ask) | The strip's ground `color.gray.2` with a `line.hair` `color.line.thin` foot, as the band 「いいとこ取り」; four rows of a quarter of `size.row` each, the high band on top; a cell under 30 % `color.gray.5`, from 30 % `color.meter.hot`, from 60 % `color.meter.clip` (the meter's words for "getting full" and "too much"; the card's 「濃い所」 as steps, since the renderer has no see-through), a hair of gap after a bar when it is wide enough. The head as 「▾ いいとこ取り」's. No new color or size. | the developers' decision |
| Not done | 「ミキサーでは、選んだ何本かのスペクトルを重ねて見ることもできる」: not built (it needs a spectrum of several strips at once, live or measured, and a drawing place in the mixer; to ask). The map is measured, never live. Panning is not seen. A fix acts on the other track only (not a cut on the chosen one). No AI tool reads the map. The mixer has no way to open it (only the track menu). | the developers' note |



### R9 Guide line and redo list

The card: 「歌を録るとき、同じ場所のキーのクリップ（メロディ）をお手本としてピアノロールに出し、その上に今の声の高さの線を流す。録り終わると、音程が大きく外れた所・音が割れた所・入りが遅れた所を、歌詞の行ごとに「歌い直しリスト」に並べる。行を押すと、その行にパンチの範囲が合い、少し前から再生して録り直せる。」 Its sample: 「歌い直しリスト ・ 2 歌」, 「3 行に気になる所があります」, rows 「5 小節」 「きみのこえがとどくまで」 「「とど」が 40 セント低い」 「ここを録り直す」, 「入りが 60 ms おそい」, 「音が割れた（1 か所）」, and 「行を押すと、パンチの範囲がその行に合い、1 小節前から再生する。」 Nothing of it is in the mocks.

| What | Reading or decision | Source |
|---|---|---|
| Which keys track is the guide | 「お手本」: 「自動」 at first, else a keys track the person picks, or 「なし」. 「自動」: of the keys tracks that are neither drums nor bass (by the instrument's group), those whose notes sound one at a time at least twice as long as several at a time, the one whose notes are highest on average; of two as high, the upper. A plugin drum kit counts as a synth here. | the developers' reading of 「同じ場所のキーのクリップ（メロディ）」 (to ask: whether 「自動」 is wanted at all) |
| Where the guide is kept | Not in the song and not a step, as 「主旋律」 of R4; another song puts it back to 「自動」. | the developers' decision (to ask) |
| The guide in the piano roll | Its notes drawn faintly behind a vocal clip's blobs, as 「ほかのトラックも見る」 draws other tracks (the same look; the guide's own clips are not shown as the clip). | the developers' decision |
| 「今の声の高さの線」 | The tuner's pitch (V9, about 20 readings a second, each the middle of the last five points), read also while 「チューナー」 is off, while the piano roll is open and the song moves. Each reading carries when its voice was sung (the input's capture time, less the measured latency the recording is placed with), so the line lies where the recording will put the voice. Kept for the pass, gone when the song stops. The audio thread does no new work: the input callback copies into the tuner's ring as it does while 「チューナー」 is on. | the developers' decision |
| The line's look | `line.mark` thick, `color.accent.ink` while playing, `color.rec` while counting in or recording (as the play line); not joined across 150 ms without a pitch or a jump back. | the developers' decision (to ask) |
| Which take is measured | Every clip of the track over the lyric lines, the shown take; with 「いいとこ取り」 each take where it sounds. | the developers' decision |
| Far off in pitch | A guide note that starts in the line: the middle (median) of the points with a pitch over the note, without its first 80 ms (at most a third of the note: the voice slides into a note), each point taken to the octave nearest the guide's note; at least 5 points (50 ms). **35 cents** or more from the guide's note is listed. The text names the guide's note (「D4 が 40 セント低い」), not the syllable of the card's 「「とど」が」: meloet does not know where each syllable is sung. | the developers' decision (to ask: the threshold) |
| Late entry | An entry is a guide note after a rest of the guide of **100 ms** or more (and the guide's first note). The voice's start is where a sung word starts, by loudness (R5's rule: 30 dB under the take's loud parts for 60 ms ends a word; words of 80 ms or more), so a consonant counts. A word that starts from 250 ms before the entry to less than **60 ms** after it, or one held over it, is in time; else the first word that starts from 60 ms after it, within 400 ms and before the note ends, is late by that much. No word there: nothing is said. Only late, not early (the card says late). | the developers' decision (to ask: the thresholds, and whether early entries are wanted) |
| Clipped sound | **3 samples in a row** at **0.999** (−0.01 dBFS) or louder on one channel; places less than 100 ms apart are one. Read from the take's audio when its pitch is looked for (V5). | the developers' decision (to ask) |
| Without a guide | Only clipped sound is looked for; the box says 「お手本がないので、音の割れだけを見ています」. | the developers' decision |
| A line's range | From its tick to the next line's (the last one: four bars), as V1 draws it. A long instrumental before the next line is part of the range. | spec 3 V1 |
| A row pressed | 「録音の範囲」 = the line, 「パンチ」 on (not a step: V4's range is not one), the list's track selected, the play line at the head of the bar before the line's bar, and play. The loop, when on, is kept: play and recording start from its start as they do. | the card (「1 小節前から再生する」); the developers' decision |
| 「ここを録り直す」 | The same as the row, and records instead of playing; a song that plays stops first so that the recording starts where the list says (with the count-in as set). | the developers' reading of the card's button (to ask: two actions, or one) |
| When the list opens | By itself when a vocal recording on a song with lyric lines goes into the song (the first vocal track recorded), and by 「歌い直しリスト」 in the right panel of a vocal clip; 「閉じる」 closes it. Not part of the song. | the developers' decision (to ask: opening by itself after every recording) |
| Wording from the card | 「歌い直しリスト ・ {track}」 (`retake.title`), 「{count} 行に気になる所があります」 (`retake.summary`), 「{bar} 小節」 (`retake.bar`), 「入りが {ms} ms おそい」 (`retake.late`), 「音が割れた（{count} か所）」 (`retake.clipped`), 「ここを録り直す」 (`retake.redo`), 「お手本」 (`retake.guide`), 「歌い直しリスト」 (`retake.open`). | user (the proposal card R9) |
| Wording (to ask) | 「{note} が {cents} セント低い」 (`retake.offLow`), 「{note} が {cents} セント高い」 (`retake.offHigh`), 「（ほか {count} か所）」 (`retake.more`), 「歌った {count} 行に気になる所はありません」 (`retake.allGood`), 「声をしらべています」 (`retake.listening`), 「歌詞の帯に行がないので、行ごとに分けられません」 (`retake.noLyrics`), 「歌詞のある所に、まだ歌がありません」 (`retake.nothingSung`), 「お手本がないので、音の割れだけを見ています」 (`retake.noGuide`), 「自動」 (`retake.guideAuto`), 「自動（{track}）」 (`retake.guideAutoWith`), 「なし」 (`retake.guideOff`). | builder |
| Looks | The box has the look of CompareBox and MixListenBox (gray.3, a gray.8 hair border), at the right above the row of bands; rows `size.row`, a row pressed last gray.4 with a `line.mark` accent.ink edge and its button lit. No new color or size. | the developers' decision |
| Not done | Early entries; per-syllable places; a guide from another vocal track; showing which take of 「いいとこ取り」 a mark is in; AI tools; the command palette. | — |



### X6 SFZ files

The card: 「SF2 に加えて、SFZ（テキストとサンプルのフォルダでできた音色の形式）を棚に足せるようにする。よく使われる書き方（鍵の範囲、強さの段、ループ、ラウンドロビン、ADSR）だけを読む。読めなかった書き方は知らせる。」 Nothing of it is in the mocks. How sfizz reads SFZ was looked up on sfzformat.com and in the sfizz source (A; read on 2026-12-01, the `develop` branch).

| What | Reading | Source |
|---|---|---|
| Where to add one | 「SFZ を足す…」 on the right of a heading 「SFZ」 under 「あとから入れたもの」, there with no SFZ file too, but not in the shelf's form without headings (which stays as the mocks F4 and R8 have it); the window of 「SF2 を足す…」 offers SFZ files too; dropping. Two buttons on the row 「あとから入れたもの」 cut its words at the shelf's width. | the developers' decision (to ask) |
| What is copied | The SFZ file, its `#include` files and the sound files found, kept in their places under the deepest folder that holds them all (so `..\Samples\` still works), in `<the SF2 folder>/sfz/<file name>/`. Files nothing names are not copied. | the developers' decision |
| The limits | Copy: at most 4 GB, with 256 MB left on the disk. Reading: at most 20 000 regions, 8 000 sound files, texts of 4 MB, 64 included files 8 deep; at most 2048 MB of samples in memory (16 bits). | the developers' decision (to ask) |
| A file's name | The file's name ties a song to it, as for SF2; one of the same name takes the place of the one before. | spec 3 (SF2), the developers' reading |
| 「読めなかった書き方は知らせる」 | Each opcode or header not followed, numbers written N, on the shelf row (how many kinds) and its hover and in the parameters panel (the names); also the status line when added. Conditions taken as they are before anything is played (key switches, controllers) are listed too. | the developers' reading of the card |
| 「ラウンドロビン」 | `seq_length` and `seq_position`; `lorand` and `hirand` taken as turns in the order of `lorand`, as the player has no chance. | the developers' decision (to ask) |
| ADSR | `ampeg_*` as sfizz: the attack a straight line, the decay and the release fall 78 dB (e^-9) in their time, at least 6 ms; the release default 0.001 s. | sfizz `ADSREnvelope.cpp` (A) |
| Loudness | A region at full velocity plays its file at its own level (a mono file at its level on both sides), as a sound of E4; `volume` in dB on top. Controllers 7, 10 and 11 move it as an SF2 preset. | the developers' decision |
| A kit | Every region on at most three keys, and `pitch_keytrack=0` everywhere or 「drum」「kit」「perc」 in the file's or its folder's name. Decided when added; the song keeps it. | the developers' decision (to ask) |
| A stereo file | Two voices, one on each side (as a stereo SF2 sample); `pan` moves both. `width` is not read. | the developers' decision |
| Notes and roots | A note name as sfizz reads it (c4 is 60); `pitch_keycenter=sample` takes the key of the WAV file's `smpl` chunk, 60 when it has none (sfzformat.com says 0). `release` and `release_key` regions play to their end. | sfizz `Opcode.cpp`, `Synth.cpp` (A); the developers' decision for 60 |
| Wording (to ask) | 「SFZ を足す…」 (`button.addSfz`), 「SFZ」 (`shelf.sfzHeading`, `shelf.sfzMark`), 「キット」 (`shelf.sfzKit`), 「読めない書き方 {count}」 (`shelf.sfzSkipped`), 「この SFZ には、meloet が読まない書き方があります：{names}。そのぶん、ほかのプレーヤーとは音がちがうかもしれません。」 (`sfz.skippedTip`), 「{names} ほか {count}」 (`sfz.skippedMore`), 「鳴らさないリージョン {count}（キースイッチやペダルで切りかわる物、見つからない音のファイル）」 (`sfz.leftOutTip`), 「{file} を足しました。リージョン {regions}」 (`sfz.added`), 「{file} を足しました。リージョン {regions} ・ 読めない書き方 {skipped}」 (`sfz.addedSkipped`), 「{file} は読めませんでした。ファイルがこわれているか、SFZ ではないかもしれません。」 (`sfz.notSfz`), 「{file} の音のファイルが見つかりませんでした。SFZ のファイルといっしょの場所にあるか確かめてください。」 (`sfz.noSamples`), 「{file} は大きすぎるので足せません（音は {mb} MB まで）。」 (`sfz.tooBig`), 「ディスクがいっぱいで、{file} をうつせません（あと {mb} MB 要ります）。」 (`sfz.diskFull`), 「{file} の音を読みこめなかったので、サイン波で鳴らしています。」 (`sfz.unplayable`), 「{file} は大きすぎて読みこめないので、サイン波で鳴らしています（音は {mb} MB まで）。」 (`sfz.unplayableTooBig`), 「曲で使っている {file} が見つかりません。{count} 本のトラックはサイン波で鳴らしています。」 (`sfz.missing`), 「SFZ のファイルを持ってきています」 (`sfz.dragging`), 「ここに落とすと、棚に SFZ を足します。音のファイルもいっしょに meloet の中にうつします。」 (`sfz.dropHere`), 「{files} つのファイル ・ SFZ は {sfz} つ」 (`sfz.manyFiles`). The forms of the SF2 ones of spec 6. | builder |
| Looks | The heading 「SFZ」 is a shelf heading with a Button on its right; the row's note is `m-lbl`; the mark 「SFZ」 of the parameters panel is the SF2 mark's. No new color or size. | the developers' decision |
| Not done | Filters (`cutoff`, `fil_*`), LFOs and the pitch and filter envelopes, velocity curves (`amp_velcurve_N`), crossfades (`xf*`), key switches and controllers while playing, `trigger=legato`, `polyphony`, `<effect>`, `<curve>`, the waves `*sine` and others, kinds of sound files other than wav, aiff, flac, ogg and mp3 (an aiff's own loop and key, in its `INST` and `MARK` chunks, are not read), the bend range of a file; several SFZ files of one library share no copy of their samples (each has its own). | the developers' note |


### E11 A quantize that keeps your habit

The card: 「録ったテイクのずれを「いつも同じ向きのずれ（クセ：裏拍が少し遅い、など）」と「その時だけのずれ」に分け、後ろだけを直す。先に「タイミングのクセ」を小さな図で見せる（拍の中の場所ごとの平均と散らばり、ms とティック）。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| The cells | The card says 「拍の中の場所ごと」. A habit such as "late on 2 and 4" repeats by the bar, not by the beat, so a cell is a place in the **bar**; the place in the beat is used where a cell of the bar has too few notes (a short clip). The beat is the metronome's click (a dotted quarter in 6/8). | the developers' decision |
| 「平均」 | The median, not the mean: one wild note must not move the habit. The chart's 「散らばり」 is the mean distance from the median. | the developers' decision |
| 「いつも同じ向き」 | 4 notes or more in the cell, and three of four or more on the median's side of the target (a note on the target is on no side). A cell that fails has no habit: its notes go to the target. There is no part-way: a cell is kept or not. | the developers' decision |
| Which notes | The whole clip's notes that start inside it, at their recorded places, whichever notes are selected: a habit is the player's, and a few selected notes could not show one. Notes drawn by hand count like played ones (the model cannot tell them apart). | the developers' decision |
| Against what | Against the target of the panel as it is set (grid and swing, 「型」, 「ノリの親」), so the habit works with E1. The chart with 「ノリの親」 is measured against the parent's keys only (its audio is listened to only when a quantize asks). | the developers' decision |
| Ends and velocities | Only starts have a habit; ends go to their targets; velocities are left alone (the card speaks of timing). | the developers' decision |
| When the chart shows | Only while 「クセを残す」 is on (the measuring runs with every state sent, so it is not done while off). The chart is one bar of the meter at the clip's head; ms use the tempo at the clip's head. | the developers' decision |
| Wording from the card | 「タイミングのクセ」 (`habit.title`), 「散らばり」 (`habit.spread`). | user |
| Wording (to ask) | 「クセを残す」 (`habit.keep`), 「遅い」 (`habit.late`), 「早い」 (`habit.early`), 「{beat} 拍目 ・ {hits} 回」 (`habit.place`), 「クセとして残す」 (`habit.kept`), 「直す」 (`habit.fixed`), 「いつも」 (`habit.usual`), 「{ticks} ティック（{ms} ms）{side}」 (`habit.offset`), 「ぴったり」 (`habit.onIt`), 「±{ticks} ティック（{ms} ms）」 (`habit.spreadValue`), 「ノートがないので、クセは見えません」 (`habit.empty`). | builder |
| Looks | The row is a row of the panel with a switch like 「三連符」. The chart is three rows high (`size.row` × 3) on gray.2, the middle line `color.line.beat`, lines between beats `color.line.grid`, bars accent (kept) or gray.7, the spread a hair line of gray.9, the cell read out on gray.4. | the developers' decision |
| Not done | The AI's `quantize_notes` has no habit. How much of the habit to keep is not a number (all or nothing). A chart of many cells (1/64 in a long bar) gets very thin columns. | — |


### F5 Macros made from the history

| What | Reading or made-up text | Source |
|---|---|---|
| How a macro is recorded | A step of the history is the song before it, not an operation. Core keeps, beside each step one intent of the screen made, that intent; a macro is the list of those intents without the ids they named. | the developers' decision |
| What 「別の選択・別のトラックに対して」 means | Each step goes to what is selected when its turn comes (notes of the shown take, clips, the selected track and its strip), whatever it was done to when it was made. Two steps made on two different tracks both go to the selected track. | the developers' reading of the card |
| A step that changes nothing | Passed over and said; the rest is done. Refusing the whole macro would make 「EQ → コンプ → センド 20 %」 useless on a track whose send is 20 % already. | the developers' decision (to ask) |
| A step that cannot make what the next are done to | Everything is taken back and said (the next steps would be done to something else). | the developers' decision (to ask) |
| A name a macro has | Refused; the person deletes the old one first (no silent replacing). | the developers' decision (to ask) |
| Quantize | Done with the settings of the quantize panel at the time the step was made; the panel's settings now stay. | the developers' decision |
| 「トグル」 steps (mute, bypass) | Done as the press they were: on a track that is muted already, the macro's mute step takes the mute off. | the developers' decision (to ask) |
| Limits | 32 steps, 40 characters. | the developers' decision |
| Where it runs from | 「編集 ▸ 型を行う ▸」, the command palette, a key (F2). The right-click menus have no rows for macros. | the card (「メニューやキー、コマンドパレットから」) |
| Wording from the card | 「型にする」 (`history.makeMacro`). | user |
| Wording (to ask) | 「型にする手をえらんでください（{count} 個）」 (`history.macroPick`), 「型の名前」 (`history.macroName`), 「残す」 (`history.macroKeep`), 「型に入れる」 (`history.macroPicked`), 「型にできません（画面の操作ではない手）」 (`history.noMacroNoRecord`), 「型にできません（この曲の場所や物への手）」 (`history.noMacroOnlyHere`), 「型を行う」 (`menu.macros`), 「履歴から型にする…」 (`menu.makeMacro`), 「型を消す」 (`menu.deleteMacro`), 「型「{name}」を行う」 (`palette.macro`), 「型」 (`palette.whereMacro`), the step name 「型「{name}」を行う（{count} 個）」 (`runMacro`). | builder |
| Status line (to ask) | 「{steps} 個の手を、型「{name}」として残しました」, 「型にできませんでした。えらんだ手が、もう履歴にありません」, 「型にできませんでした。画面の操作ではない手が入っています」, 「型にできませんでした。この曲の場所や物への手が入っています」, 「「{name}」という型は、もうあります。別の名前にしてください」, 「型「{name}」を行いました（{steps} 個）」, 「型「{name}」を行いました。{steps} 個のうち {skipped} 個は、何も変えませんでした」, 「型「{name}」は、何も変えませんでした」, 「型「{name}」を行うには、ノート（クリップ、トラック）をえらんでください」, 「型「{name}」の {at} 個目ができなかったので、何もしませんでした」 (`msg.macro…`). | builder |
| Looks (to ask) | The heading row's name field is the one-field boxes' field (the template name box), as wide as the list's name column; a picked row has the lit row's background (`color.gray.4`) and 「型に入れる」 in `color.accent.ink` at its right end, as 「いまここ」; a row that cannot be picked has the 「使えない」 text (`color.gray.7`). No new token. | the developers' decision |
| Not done | Changing or renaming a macro, seeing its steps, running it on several tracks at once; control points of the piano roll, automation points, lyrics, chords and sections as steps of a macro; E1's groove; AI tools. | — |


### N2 Replay replaces only what you replay

The card: 「もう録ってあるキーのクリップの上で、まちがえた所をもう一度弾くと、弾いた音に当たる古い音だけが入れ替わる。当たる音とは、「弾き直した時間の中」にあって「同じ高さのあたり（同じ手）」の音。もう片方の手、のばしている低い音、前後の音はそのまま残る。ドラムでは、たたいた太鼓のキーだけが入れ替わる。パンチの範囲は引かない。録音を押していなくてもよい：再生に合わせて弾いたあとで「さっきのを、弾き直しとして入れる」を押せば、同じことが起きる（いまの「さっきのを残す」の仲間）。入れ替わって消える音は先に枠だけで見せ、結果は 1 ステップ（新しいテイクが同じ場所に入り、テイクの数は増えない）。」 Its sample: the badge 「弾き直し」, the button 「さっきのを、弾き直しとして入れる」.

| What | Reading or text | Source |
|---|---|---|
| 「弾き直した時間の中」 | The played notes are cut into phrases: a note starts a new phrase when it starts more than a half note (3840 ticks) after everything before it was let go. A phrase covers from a 32nd note (240 ticks) before its first note to the last release less a 32nd, and at least a 32nd past each start. An old note counts by its start. So two places fixed in one recording leave what is between them. | the developers' decision (to ask: the numbers) |
| 「同じ高さのあたり（同じ手）」 | Around the old note, the played notes that sound or start within a half note are "the hand there". Their keys are split where two neighbours are more than an octave (12 keys) apart; the old note goes when its key lies inside one group (on a key of it or between two). The hand is read where the old note is, not over the whole phrase, so a line that climbs does not take the other hand's notes from where it was still low. Two hands played again that are an octave or less apart count as one. | the developers' decision (to ask) |
| A wrong note played right alone | A played note with no old note of its own key within a 32nd takes one old note that starts within a 32nd of it and is at most 2 keys away (the nearest in key, then in time). A wrong note a third or more away is replaced only when the notes around it are played too. | the developers' decision (to ask: 2 keys) |
| Drums | An old note goes when it starts in a phrase in which its own key was struck, wherever in the phrase. A track is drums as the piano roll shows it (a kit, or a plugin that names its keys). | the card; the developers' decision |
| The same key struck again under a long old note | The old note stays and ends where the new one starts. | the developers' decision |
| Notes trimmed off by the clip | Not replaced (they do not sound). | the developers' decision |
| Pedal, bend and modulation | The old points stay; the played ones are added as with 「重ねる」. | the developers' decision (to ask) |
| Where it is switched on | 「弾き直し」 right of 「重ねる」; one of the two at most. Not kept when meloet closes (a mode that removes notes starts off). No key. | the card (「「重ねる」のとなりに切りかえ」); the developers' decision |
| 「先に枠だけで見せ」 | R8's piece is used as it is (the card: 「R8 があると、消える音と入る音の見せ方を共有できる」): a note that goes is faint, a note that comes is a white frame. The card's sample has it the other way round (white for the played notes, dashed frames for the notes that go). | the developers' decision (to ask) |
| When the notes are shown ahead | For what was played without recording: once the playing is over (the song stopped, or the keys went to something else), so the picture does not move under the eyes; before that the menu row can be pressed, with nothing shown. While recording: each time a key goes down or up. | the developers' decision |
| What was played while the song stood still | Not a replay: it has no place of its own in the song. 「さっきのを、弾き直しとして入れる」 says 「残せる演奏がありません」 and the playing stays for 「さっきのを残す」. | the developers' decision |
| A loop | Each pass replaces on top of the pass before (the last try wins). The pass goes to the engine when it is over, not ahead of its end as with 「重ねる」: the very start of the next pass may still sound the old notes. | the developers' decision |
| Wording from the card | 「弾き直し」 (`transport.replay`), 「さっきのを、弾き直しとして入れる」 (`replay.putPlayed`; the row's button and the menu row). | user |
| Wording (to ask) | The step name 「弾き直し」 (`replay`). | builder |
| Not done | No key for either; the old notes are not muted while they are replayed (they sound with the new ones until the step); nothing is shown ahead while the playing along still goes on; other keys tracks recorded at once (R1) replace too but show nothing ahead; the old notes of a 「重ねる」 recording are still hidden in the piano roll while recording (only 「弾き直し」 shows them). | — |


### N1 The take table

| What | Reading | Source |
|---|---|---|
| Which clip, which takes | The card says 「歌を何回か録ったあと」. A comp belongs to one clip, so the table is of one vocal clip, and its columns are all the takes of that clip, the oldest first (the band 「いいとこ取り」 shows the newest 8; the table scrolls). | the developers' decision |
| Rows | The lyric lines that reach into the clip; what is before the first line belongs to its row, the last row reaches the clip's end. No line there: phrases, split where every take is silent for 600 ms or more, in the middle of the silence. | the developers' decision (the card: 「歌詞がなければ、無音で区切ったフレーズ」) |
| Silence | The sung words R5 and R9 already find in a take (`Voice::words`, 10 ms steps), not the peaks files: one measure for the marks and the cuts, in the take's own time (through its warp and tempo). | the developers' decision |
| The cut | One cut for all takes at each line's start, moved to the nearest place where the fewest takes sing, within 500 ms before and 150 ms after the start and at most half of the line on that side; words count 30 ms longer at both ends; of two places as near, the earlier. It does not depend on which takes are chosen, so a cell always means the same ticks. | the developers' decision |
| 「歌っていない」 (—) | A take whose words in the row last less than half as long as those of the take that sings longest there, or whose file does not read. | the developers' decision |
| The marks | R9's measures over the row as it is cut: × clipped; △ a note 35 cents or more off (低い / 高い, the furthest) or an entry 60 ms or more late (遅い); ○ nothing; ◎ the best take of the row when it has no marks and its pitch was measured. The card's sample shows one word per cell; a cell here shows all that was found, joined with 「 ・ 」. | the developers' decision |
| 「印のいちばん少ないテイク」 | Fewest marks (notes off + late entries + clipped places); then a take whose pitch was measured before one whose was not; then the smaller mean distance from the notes (whole cents); then the take the row plays; then the newest. | the developers' decision |
| 「少し前から」 | From the head of the bar before the bar the line starts in (as R9's list plays a line), to a quarter note after the row's end; then stop, and the play line goes back to where it played from. The loop is off for it. | the developers' decision (to ask: a shorter lead may be wanted) |
| One step | Each Enter is one step (heard at once, undone one by one); 「おすすめで埋める」 is one step. The step name is 「いいとこ取り」 (the same `SetComp`): no new step name. | the developers' decision |
| Choosing with the mouse | A double click on a cell chooses it (the card names only Enter). | the developers' decision (to ask) |
| Where it opens | 「テイク表」 in the clip's right-click menu under 「いいとこ取り」; the box stands at the left above the row of bands (「歌い直しリスト」 is at the right). No button in the band's heading yet. | the developers' decision (to ask) |
| Esc | Closes the table at its turn of the global order (after a drag, menus, dialogs, the shelf's audition, 「聞きくらべ」, a heard mix; before a band). | the developers' decision |
| Wording (to ask) | From the card's sample: 「テイク表」 (`takeTable.open`), 「テイク表 ・ {track} ・ {clip}」 (`takeTable.title`), 「↑ ↓ 行　← → テイク　Enter えらぶ」 (`takeTable.keys`), 「おすすめで埋める」 (`takeTable.fill`), 「歌詞の行」 (`takeTable.lines`), 「低い」 (`takeTable.low`), 「遅い」 (`takeTable.late`), 「割れ」 (`takeTable.clipped`), 「◎」 「○」 「△」 「×」 「—」 「▶」 (`takeTable.best`, `good`, `marked`, `bad`, `none`, `heard`). Made up: 「高い」 (`takeTable.high`), 「フレーズ」 (`takeTable.phrases`), 「フレーズ {number}」 (`takeTable.phrase`), 「ここに歌詞の行がないので、無音で区切っています」 (`takeTable.noLines`), 「フリーズ中は、聞くことも選ぶこともできません」 (`takeTable.frozen`). Reused: 「声をしらべています」, 「お手本がないので、音の割れだけを見ています」 (R9), 「テイク {take}」 (`comp.take`), 「閉じる」. | builder |
| Looks | The box of 「歌い直しリスト」 (gray.3, a gray.8 hairline, rows of `size.row`, the heading rows `size.toolbar`); the chosen cell accent with `color.accent.fg`, the cursor a `line.mark` frame of `color.accent.ink` (gray.10 on a chosen cell), cells that cannot be pressed gray.7. No new color or size. | the developers' decision |
| Not done | A take that is stretched or tuned and is not in the comp plays its file as it is the first time it is heard, until its audio is made. The marks of a punched-in take that starts inside a row are measured as if it started with the row (R9's rule). No button for the table in the band's heading. The lead before a row is not a setting. | — |


### O2 Clearing a muddy pedal

The card: 「録ったテイクの中で、ノートから和音の変わり目を見つけ、その時に「ペダルだけで伸びている、前の和音の音」が残っている所を自動で探す。見つけた所は、一覧とピアノロールに出す。直す時は、その人のペダルの「離す」と「踏み直す」の時刻を、ふつうの踏みかえの形（新しい和音を弾いた直後に離し、前の鍵から指が離れた後に踏み直す）へ動かす。」 The card has a sample picture ("not true to the screen as it is"); nothing of it is in the mocks.

**Patents (kept from the card)**: the card says 「作る前に、近くの特許（ヤマハの 2 つ）を専門の人に見てもらう」: US 12437737 B2 and US 12249305 B2 (both make pedal data with a trained model; filed 2021 and 2022, status not checked). It is built as the card describes: a fixed procedure that moves the pedal the person recorded, no model, no pedal added where there was none.

| What | Reading | Source |
|---|---|---|
| A chord change | From the chord lane when it has a chord sounding over the clip; else from the clip's own notes with E7's reading (a bar, or two halves). A chord the same as the one before is no change. So without the lane a change on beat 2 or 4 is not seen. | the developers' decision |
| Where the change is played | The note start nearest to the lane's place (the earlier of two as near), at most a sixteenth note (480 ticks) from it; then the first start of that strike (starts 50 ms apart or less: a rolled chord). A change with no such start is passed over. | the developers' decision |
| 「前の和音の音」 | A note that starts before the strike and is no tone of the new chord and of no key played in the strike (within 50 ms of its start). A tone both chords share is not muddy. | the developers' decision |
| 「ペダルだけで伸びている」 | Counted as the song is played: the pedal is down from 64 (a pedal that sends many values is down while 64 or more), only what is inside the clip sounds, and at one tick a release comes before the pedal and the pedal before a press. | architecture 11, `playback.rs` |
| How late is late | The note rings by the pedal alone for 60 ms or more after the chord (「全部」), 100 ms (「ふつう」), 150 ms (「はっきりにごる所だけ」). In ms, not scaled by the tempo: how muddy it sounds does not depend on the tempo. The card's picture has 150 and 180 ms as spots. | the developers' decision |
| A late change, or none | Late: the pedal is let go at most 600 ms after the chord, and nearer to it than to the next change. Else the release belongs to another chord: 「踏みかえていません」, shown and not moved (the card speaks only of moving a release and a press that are there; putting in a pedal change is not built). | the developers' decision |
| The usual form | The release goes to 20 ms after the new chord (「新しい和音を弾いた直後に離し」). The second press keeps its distance from the release as played (the person's own way of changing), and waits for every finger that left a key between the old release and the old press (「前の鍵から指が離れた後に踏み直す」); it never goes later than it was played. So what the old change cleared stays cleared, and the new chord is caught earlier than before. | the developers' decision |
| 「踏み直しが早い」 | A note of the chord before is still held by a finger at the second press and then rings by the pedal alone for 60 ms or more. The press moves to one tick after the last such finger, when that is at most 300 ms after the chord and no other note (of the new chord, or a tone both share) is let go between the old press and the new one: such a note would lose the pedal. Else 「ここは指で残っています」. | the developers' decision |
| 「ここは指で残っています」 | Shown for the case above only (fingers and then the pedal); a note held by a finger alone over a chord change, with no pedal after it, is not listed: it is how a melody is played. A late release with such notes is still moved and says both. | the developers' decision |
| Points passed over | A pedal point between the old and the new place of a moved point is taken out (values of a down pedal after the new release, of an up pedal after the new press): left behind it would press or let go again. Other controllers and all notes stay. | the developers' decision |
| 「聞きくらべて」 | Not built: hearing the fix before it is made needs the listen-only other song of architecture 27-9 (K1's part), which is not there. 「聞く」 plays the take as it is from a quarter note before the chord; after 「直す」 the same button plays the fixed take, and undo brings the played one back. | the developers' decision |
| 「離すのが早すぎて音がとぎれる」 | Named on the card as a thing that happens, not as something found; not built (a pedal lifted before a chord is often meant). | the developers' decision |
| Where it is | 「にごり n」 after 「サステイン」 in the row of CC tabs, only while the shown take has a spot; the box stands at the right like 「歌い直しリスト」. The card says the place and the words are for the owner to decide. | the developers' decision (to ask) |
| Wording from the card | 「ペダルのにごり取り」 (`pedal.title`), 「はっきりにごる所だけ」 (`pedal.strengthClear`), 「全部」 (`pedal.strengthAll`), 「ここは指で残っています」 (`pedal.fingerHeld`). | user |
| Wording from the card's picture (to ask) | 「見つけた所：{count} つ」 (`pedal.found`), 「{bar} 小節 {beat} 拍」 (`pedal.place`), 「離すのが {ms} ms 遅い」 (`pedal.late`), 「踏み直しが早い（前の音をもう一度つかんでいる）」 (`pedal.earlyRepress`), 「にごる音 {notes}」 (`pedal.notes`), 「聞く」 (`pedal.listen`), 「直しから外す」 (`pedal.exclude`), 「動かすのは、見つけた所のペダルだけ。弾いたままのテイクは残る。」 (`pedal.note`). | builder |
| Wording (to ask) | 「にごり {count}」 (`pedal.open`), 「にごる所は見つかりませんでした」 (`pedal.none`), 「強さ」 (`pedal.strength`), 「ふつう」 (`pedal.strengthUsual`), 「踏みかえていません」 (`pedal.noChange`), 「指で残っている音 {notes}」 (`pedal.fingerNotes`), 「直しに入れる」 (`pedal.include`), 「直す（{count} か所）」 (`pedal.fix`), the step name 「ペダルのにごり取り」 (`fixPedal`). | builder |
| Looks | The box as `RetakeBox` (gray.3, hair line gray.8, rows of `size.row`); a row taken out or shown only has its words in gray.7; 「直す」 is accent while it has something to do. The frames on the sustain lane: a hair line of `color.accent.ink` (the card's 「だいだい色」) for a spot that would move, gray.8 for the others. | the developers' decision |
| Not done | See above (hearing before and after, a release that is too early, putting in a missing change). The status line says nothing after 「直す」 (the step is in 「操作の記録」). No row in the menus or the command palette. | — |


### E12 The ear-copy desk

The card: 「参考曲や音のクリップの一部を、高さを変えずに 50〜100 % の速さでループし、その部分の音の高さを「音程を直す」と同じ塊でピアノロールに出す。「低い所だけ聞く／真ん中だけ聞く」の切りかえを付け、塊を押すとノートになる。曲そのものは変わらない（聞くだけ）。和音の聞き取りはしない（単音だけ）。」 It has no sample, and nothing of it is in the mocks.

| What | Reading or text | Source |
|---|---|---|
| Where the desk is | A toggle of the piano roll's toolbar (between 「三連符」 and scale lock: the place after 「1 音ずつ」 is the tools' and the zoom's, which the W4 reading keeps together) and a row of its own under the row of the takes, as R8's. It takes 24 from the note area while it is open; 「Adding up the piano roll height」 of spec 3 does not count it. | the developers' decision (to ask) |
| 「一部」 | The song's loop range, on or off: it is drawn on both rulers already and set by a drag, so the desk needs no range of its own. At most 30 seconds of the song (60 s of sound at 50 %); a longer range says so and is not listened to. | the developers' reading of the card (to ask: the limit) |
| 「音のクリップ」 | The audio clips of a vocal track, chosen by the track: the range may cross several clips. They are read as the song plays them (made audio where it is there; a stretched clip whose audio is still being made is read as its file, and listened to again once its audio is made), before the fader and the effects, without the clips' volume line and fades. | the developers' reading of the card |
| The reference | From the song's head, as its toggle plays it, at the gain that makes it as loud as the song. It is the first choice when the song has one. | the developers' decision |
| The speed | A list of 100, 90, 80, 75, 70, 60 and 50 % (75 at first), not a slider: one choice, one new slowed sound. Not a step, not saved; kept while meloet runs. | the developers' decision (to ask) |
| How it is heard | On the sample seat (as the shelf's ▶ and a material's trial), into the master, again and again from the head of the part, 5 ms in and out at the seam. Only while the song stands still; the song's play line does not move. The song plays, a sample, a material, the desk or the piano roll closing stop it; ▶ again starts it from the head. | the developers' decision |
| The focus | 「低い所だけ聞く」: under 300 Hz; 「真ん中だけ聞く」: 200 Hz to 3 kHz (filters run forward and back, so nothing moves in time). The same focus is heard and looked at. 「全部聞く」 is the third choice (not on the card). | the developers' reading of the card (to ask: the edges) |
| 「単音だけ」 in a mix | At each 10 ms the one pitch the detector (the YIN of V5, in a wider range: down to 30 Hz under the low focus) hears most clearly, or none. Under a chord that is one of its notes, or nothing; nothing is guessed. A note played again on the same key is cut where the sound begins again (E3's onsets). | the developers' decision |
| 「塊」 | Drawn as notes at their pitch (as V5 draws a voice's blobs: between two rows when not on a key), `color.gray.5` with a `color.gray.8` frame, under the notes of the shown take (V5's blobs are notes of their own; here they must not look like notes yet). No pitch line. | the developers' decision (to ask: the looks) |
| A press on a 「塊」 | With the select or the draw tool, where no note of the shown take is: the nearest key, from where the 「塊」 starts to where it ends (not on the grid; Q quantizes it after), with the draw tool's velocity, as one step 「ノートを書く」. The key sounds as the draw tool's does. | the developers' decision |
| The line | `color.gray.10`, `line.hair` wide, from the top of the note area to its bottom (as the play line); it moves by the screen's clock from when the part starts again, so it may be a few ms off what is heard. | the developers' decision |
| Wording from the card | 「低い所だけ聞く」 (`ear.focusLow`), 「真ん中だけ聞く」 (`ear.focusMiddle`). | user |
| Wording (to ask) | 「耳コピ」 (`ear.toggle`), 「耳コピは、鍵盤のトラックのピアノロールで使えます」 (`ear.toggleTip`), 「聞く音」 (`ear.source`), 「参考曲 ・ {name}」 (`ear.sourceReference`), 「なし」 (`ear.sourceNone`), 「ゆっくり聞く」 (`ear.play`), 「止める」 (`ear.stop`), 「速さ」 (`ear.speed`), 「{percent} %」 (`ear.speedValue`), 「全部聞く」 (`ear.focusAll`), 「300 Hz より下だけを聞きます。ベースの音を拾うときに」 (`ear.focusLowTip`), 「200 Hz から 3 kHz までだけを聞きます。メロディを拾うときに」 (`ear.focusMiddleTip`), 「参考曲か歌のトラックがあると聞けます」 (`ear.noSource`), 「ルーラーをドラッグして、聞く所をループの範囲にしてください」 (`ear.noRange`), 「ループの範囲は {seconds} 秒までにしてください」 (`ear.tooLong`), 「出力がないので聞けません」 (`ear.noOutput`), 「音の高さをさがしています…」 (`ear.finding`), 「音 {count} 個 ・ 押すとノートになります」 (`ear.found`), 「音の高さが見つかりませんでした」 (`ear.nothing`), 「音のファイルが読めません」 (`ear.unreadable`). | builder |
| Not done | Chords; the clips' volume line and fades in what is heard; a range of the desk's own; changing the speed while it plays without a stop (the new sound is made first); notes found shown on drum rows or over a voice; the pitch line; marking the 「塊」 already written; AI tools; keys and menu rows. | — |


### X2 Outside synths

The card: 「トラックの音源に「外の機械」を選ぶと、そのトラックのノートと CC を、選んだ MIDI の出口（ALSA シーケンサーのポート）へ送る。戻ってくる音は歌のトラックの入口で聞き、録る。MIDI クロックと再生・停止を送って、外のドラムマシンやアルペジエーターをテンポに合わせることもできる。出すタイミングは、出口の遅れの分だけ早める。往復の遅れは「遅れを測る」と同じ考え方で測る。「外の音を音にする」で、送る・戻りを録る・耳に届く位置へ置く、を 1 回で行う。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| Which ports | Every port of the ALSA sequencer anyone may write to (WRITE and SUBS_WRITE), but the system's, the kernel's 「Midi Through」 loop and meloet's own; PipeWire's own clients have no SUBS_WRITE. The test synth (`meloet-vkeys`) only with `MELOET_ACCEPT_VIRTUAL`. | the developers' decision |
| A port's id | 「client name:port name」 (and 「#2」 for a second of the same names), as a keyboard's id: the same when the device is plugged in again. | the developers' decision |
| The shelf's section | Only while the PC has a port: a beginner with no device sees nothing new. | the developers' decision (to ask) |
| 「出口の遅れの分だけ早める」 | 「早めに出す」 per track (the request said a per-port offset saved per track): 0–500 ms, typed. Song notes only; keys played go out at once. The clock is not early. | the developers' decision (to ask) |
| 「往復の遅れを測る」 | Not built: 「早めに出す」 is set by hand. With it as late as the device (the time from the note going out to the device's sound at the input, less the measured latency of 遅れの補正), the recorded sound lands on the beat, by the rule of 22-6. | not done |
| 「外の音を音にする」 in one press | Two steps: 「外の音を録る準備」 (a vocal track below, ● lit), then R as any recording. One press would also have to choose the input, the range and when to stop. | the developers' decision (to ask) |
| The clock's start | The position on the next sixteenth (a receiver can only be put on one), the first clock there; Start, Continue and the song position 1 ms before it (the MIDI 1.0 specification asks for at least 1 ms). No clock while stopped and during the count-in. | the developers' reading of the MIDI 1.0 Detailed Specification (A for the rules; which clock plays the position is C) |
| Wording from the card | 「外の機械」 (`shelf.outside`). | the proposal card X2 (builder; to ask) |
| Wording (to ask) | 「外の機械」 as the mark of the panel (`outside.mark`), 「{name}（つながっていません）」 (`outside.missing`), 「出口」 (`outside.port`), 「チャンネル」 (`outside.channel`), 「早めに出す」 (`outside.early`), 「ms」 (`outside.earlyUnit`), 「{ms} ms」 (`outside.earlyValue`), 「外の機械の音が遅れて聞こえるときは、その分だけ早めます」 (`outside.earlyHint`), 「外の音を録る準備」 (`button.prepareOutside`), 「下に歌のトラックを足して ● をつけます。外の機械の音を入口につないで、R で録ります」 (`outside.prepareHint`), 「この音は meloet の外で鳴ります。書き出しとフリーズには入りません」 (`outside.silent`), 「MIDI クロックを送る」 (`settings.midiClock`), 「送らない」 (`settings.midiClockOff`), 「再生と録音の間、テンポと位置を外の機械に送ります」 (`settings.midiClockNote`), 「外の機械の音は meloet の中にないので、フリーズできません」 (`freeze.blocked.outside`), 「{track} に外の機械の音を録ります ・ R で録音」 (`msg.outsideRecordingReady`); the step 「外の機械の設定を変える」 (`setOutside`); the vocal track's name 「（device）の音」 / 「（device） audio」 (the model's `add_outside_return`). | builder |
| Looks | The panel's rows have the form of the sampler's (`part.param.name` labels, NumberField); a device pulled out is gray.8 as a keyboard pulled out; the clock is a row of the advanced settings with the dropdown of 「録る形」. No new color or size. | the developers' decision |
| Not done | Measuring the round trip; one press for 「外の音を音にする」; a program change and a bank on the track; clock while stopped; clock early; the export saying that outside tracks are silent in it; 「音にする」 (A7) of an outside track (it makes silence); AI tools. | — |


### X4 The hand-off package

The card: 「「ほかのソフトへ渡す…」で、1 つのフォルダに次を書く：トラックごとの音（頭をそろえた wav）、全部の MIDI、テンポと拍子とマーカーの入った MIDI、歌詞のテキスト、トラックの一覧（名前・音量・パン）。そのあと、開いた形式の DAWproject … で書くことも考える。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| Where it lives | A fourth choice of 「範囲」 in the export dialog, opened by the menu row the card names: the check, 「くわしく」, the place, the question before writing over and the run of the status line are the export's, so nothing of them is made twice. | the developers' decision (to ask) |
| The audio | As 「トラックごと」 renders (its 「マスター」, 「通さない」 at first: the receiver mixes), wav only (the card says wav), every file padded with silence to the longest, so they all start at 0 seconds and end together. Muted tracks are written silent, as 「トラックごと」 writes them. | the developers' decision (to ask about muted tracks) |
| 「全部の MIDI」 and 「テンポと拍子とマーカーの入った MIDI」 | One file of every keys track with the tempos, meters and markers in its first track, and one more with only the first track, for an app that takes the tempo map alone. Markers are written only here, not by the MIDI export of the dialog (spec 3 "MIDI export" lists what that file has). | the developers' decision |
| The track list | The card's name, volume and pan, and also the kind, the sound, the effects, mute, the color, the audio file and the MIDI track. A built-in sound or effect is named by its id (「meloet の音 (grandPiano)」, 「meloet eq4」): their names on the screen live in the screen's texts, not in Rust. A color is its number and the dark theme's value (`color.track.1` 「1 #09E0DB」). CSV with a byte order mark, so that spreadsheets read the letters. | the developers' decision (to ask) |
| Places and times | 「5. 1. 0000」 and 「00:00:16.562」, as the screen writes them. | the developers' decision |
| A folder with files | Asked about, then written into: only the files of the same names are written over, nothing else is taken away. An empty folder is taken without asking. | the developers' decision |
| Room | Before rendering: each kept rendering of the range as 32-bit float; before writing: the files as they will be. 256 MB left over, as for SFZ files. Checked for every export. | the developers' decision |
| DAWproject | Not made; architecture 27-35 says what it would take. | the card |
| Wording from the card | 「ほかのソフトへ渡す…」 (`menu.handoff`), 「ほかのソフトへ渡す」 (`export.rangeHandoff`). | user |
| Wording (to ask) | 「トラックごとの音 {count} 本（wav、頭をそろえて同じ長さ）、鍵盤のトラックの MIDI、テンポマップ、歌詞、トラックの一覧を、1 つの新しいフォルダに書きます。」 (`export.handoffWhat`), 「「{file}」にはもうファイルがあります。同じ名前のファイルは上書きします。」 (`export.replaceFolder`), 「ディスクの空きが足りません（あと {mb} MB 要ります）」 (`export.checkFailedRoom`), 「書き出せませんでした。ディスクの空きが足りません（あと {mb} MB 要ります）。」 (`msg.exportFailedRoom`). | builder |
| Names and words in the folder (to ask; made in Rust, `crates/meloet-core/src/exporting/handoff.rs`, English when the screen is) | The folder 「{曲}（渡す用）」 / "{song} (handoff)"; 「トラックの音」 / "Track audio"; 「{番号} {トラック}.wav」; 「{曲}.mid」; 「テンポマップ.mid」 / "Tempo map.mid"; 「テンポマップ.csv」 / "Tempo map.csv" (種類, 位置, 時間, テンポ, 変わり方 「すぐ」「次のテンポまでだんだん」, 拍子, マーカー); 「歌詞.txt」 / "Lyrics.txt" (位置, 時間, 歌詞, split by tabs); 「トラックの一覧.csv」 / "Tracks.csv" (番号, 名前, 種類 「鍵盤」「歌」, 音色, エフェクト, 音量（dB）, パン, ミュート 「はい」, 色, 音のファイル, MIDI のトラック); 「はじめに読んでください.txt」 / "Read me first.txt" (what is where, the rate and bits, that every file starts at 0 seconds, whether the master is in). | builder |
| Looks | The line of what the folder gets is a wrapping gray.8 line under the span, as the solo line; nothing new. | the developers' decision |
| Not done | DAWproject; send returns as files of their own (they are in each track's file); the plugins' states or presets; the stems of folder buses; an AI tool. | — |

### AI4 Pointing for the AI

The card: 「meloet の中で範囲・トラック・ノート・パラメータを選んで「AI に見せる」を押すと、AI 側の道具から「人が今さしている物」（選択、再生位置、ループ、直前の数ステップ、ひとことメモ）が読める。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| What is shown | What core already holds as selected: the selected track, the selected clips, the selected notes of the clip the piano roll shows, and what the parameters panel shows with its chosen row (the card's 「パラメータ」). The card's 「範囲」 is not a selection of its own in meloet: the tool gives the span of the notes, else of the clips, and the loop. Control points, automation points and the selected marker are not shown. | the developers' decision (to ask) |
| When it is taken | When the person shows, as it is then (a snapshot), not live: "this part" stays what they pointed at while they go on working. The AI is told whether the song changed since, and whether the notes' take is still the one shown. | the developers' decision (to ask) |
| 「直前の数ステップ」 | The five newest steps done before, as the history band names them. | the developers' decision (to ask) |
| How many are kept | Only the newest one; showing again replaces it. Not a step, not saved, not in the recovery file. It goes with 「AI に見せるのをやめる」, another song (new, open, recovery), meloet ending, and while 「AI とつなぐ」 is off. | the developers' decision (to ask) |
| Where it lives | 「編集」 (after the macros) and so the command palette and a key of 「キーの一覧」 (F2); the right-click menus of a clip, a note and a track head. Not the right-click of an insert slot: right-clicking a slot does not select it; the panel's selection is shown from 「編集」. | the developers' decision (to ask) |
| The note | A one-field box (the look of the template name box) where the menu was opened; may be empty; at most 200 characters, the spaces at the ends taken off; it starts with the note shown last. | the developers' decision (to ask) |
| Off while the link is off | Both rows are disabled while 「AI とつなぐ」 is off: nothing could read it. | the developers' decision (to ask) |
| Privacy | The note and what is shown stay in meloet's memory on this PC. Only an AI app connected to the AI link's socket (inside the PC, the same user, architecture 24-11) reads them, with `get_pointed`; meloet sends them nowhere else. What the AI app does with them is the app's. | the developers' decision |
| Wording from the card | 「AI に見せる」, with 「…」 for the box it opens (`menu.pointForAi`). | the proposal card AI4 (builder; to ask) |
| Wording (to ask) | 「AI に見せるのをやめる」 (`menu.clearAiPoint`), 「くわしい設定の「AI とつなぐ」をオンにすると使えます」 (`aiPoint.needsLink`), 「ひとことメモ（なくてもよい）・ Enter で見せる」 (`aiPoint.noteLabel`, the empty field and its name), 「AI に見せました。AI のアプリで「ここ」と書けば伝わります」 (`msg.pointedForAi`). | builder |
| Looks | The box is the template name box with a gray.7 placeholder (as the palette's search field). No new color or size. | the developers' decision |
| Not done | No mark on the screen of what is shown (only the status line, once); control points, automation points and markers; a list of earlier points. | — |


### AI3 The AI's proposal branch

| What | The reading | Source |
|---|---|---|
| A part | One kind of thing of one strip or of the song. Of a track: notes (its clips; 「クリップ」 on a vocal track), mix (fader, pan, sends, where they are taken, mute, where the sound goes), effects (the inserts and 「声の音」), automation, the instrument (with its knobs and arpeggio), name and color. Of a return: mix (with its mute), effects. Of the master: mix, effects, automation. Of the song: tempo and meter, markers, and the rest (the order of the tracks, folders, the loop's range, lyrics, chords …). A track only the proposal has, and a track it took out, are one part each. | the developers' decision |
| Parts that go together | A clip moved between two tracks: both tracks' notes (or the new track). A lane of an effect only the proposal has: that track's effects. A lane of a parameter of the sound, where the proposal has another sound on the track: that track's instrument. Choosing one chooses what it needs; taking one out takes out what needs it. | the developers' decision |
| A send to a return that did not come | After the parts are taken, a send to a return the song does not have (the proposal's new return was not taken, or the proposal took the return away and the track's mix was not taken) is −∞ in the same step, taken after the fader, and its lane goes. It is not left pointing at nothing, and not pointed at another return; a return the person adds later starts with nothing sent to it. | user |
| Chosen parts that change nothing | A part can bring nothing when it is taken without another one (a mix whose only change is a send to a return the proposal adds, without the part that has the return). While the chosen parts together would change nothing, 「曲に入れる」 is shown "disabled", the same look as with nothing chosen: no new wording, no new color, and the rows look as they do. Choosing the part with the return too makes it usable again. | user |
| Lanes of what did not come | Taking the instrument without the automation lets the lanes of the old sound's parameters go (kept for the same plugin), and taking the effects lets the lanes of an effect that went away go: as 「音色を変える」 and 「エフェクトを外す」 do, in the same step. | the developers' decision |
| What can be heard | Notes and clips, automation, tempo and meter, and of the mixer what a mix heard (M10) can: faders, pans, sends, the values and 「とばす」 of effects the song has; an effect the proposal took out is passed by. Not heard: a new track, a track taken out, another instrument, an effect the song does not have, mute, where the sound goes, names, markers, the rest. | the developers' decision (M10's limits) |
| The song changed while proposals wait | Kept and marked; usable again when undo or redo brings the song back to where they were made. A new proposal made from the changed song drops the old ones. | the developers' decision (to ask) |
| After 「曲に入れる」 | Every proposal is closed, also the ones not chosen. Undo takes the step back; the proposals do not come back. | the developers' decision (to ask) |
| Who made what was taken (N7) | The parts taken are the AI link's in the record of the AI's help: a note the proposal wrote is 「AI が書いた」, not 「AI が書いて人が直した」 (the person chose it, and did not change it); a person's note the proposal moved is 「自分が作って AI が直した」. A proposal that waits, is heard or is dropped marks nothing. The marks are not a part of their own in the list. | the developers' decision |
| Recording | R ends the hearing and records into the song. | the developers' decision |
| The count in the row | The numbers of things more, fewer and changed: notes for a keys track; clips, effects, lanes, markers by their ids; values for a mix. | the developers' decision |
| Wording from the card | 「AI の案が届いています」 (`proposal.title`), 「今の曲」 (`proposal.song`), 「AI の案 {number}」 (`proposal.name`), 「再生しながら切りかえられます」 (`proposal.hint`), 「もらう」 (`proposal.take`), 「いらない」 (`proposal.leave`), 「えらんだ {count} つを曲に入れる」 (`proposal.accept`), 「ぜんぶやめる」 (`proposal.dropAll`), 「{of} ・ {kind}」 (`proposal.part`), 「ノート」「ミックス」「エフェクト」 (`proposal.kindNotes`, `kindMix`, `kindEffects`). | user (the proposal card AI3 and its mock) |
| Wording (to ask) | 「クリップ」 (`proposal.kindClips`), 「音源」 (`proposal.kindSound`), 「名前と色」 (`proposal.kindName`), 「そのほかの設定」 (`proposal.kindRest`), 「新しいトラック」 (`proposal.kindNewTrack`), 「トラックを消す」 (`proposal.kindRemovedTrack`), 「テンポと拍子」 (`proposal.kindTempo`), 「マーカー」 (`proposal.kindMarkers`), 「そのほか（並び順など）」 (`proposal.kindOther`), 「曲」 (`proposal.ofSong`), 「{count} 個ふえる」 (`proposal.added`), 「{count} 個へる」 (`proposal.removed`), 「{count} か所変わる」 (`proposal.changed`), 「聞きくらべでは鳴りません」 (`proposal.notHeard`), 「曲が変わったので、今は使えません。取り消して元に戻すと、また使えます」 (`proposal.stale`), 「案のエフェクト {count} 個は、今の曲にないので鳴りません」 (`proposal.lost`), 「AI の案だと」 (`proposal.ifThen`), 「AI の案でも、大きさは変わりませんでした」 (`proposal.levelSame`), 「この案をやめる」 (`proposal.dropOne`); the step 「AI の案をもらう（{count} 個）」 (`acceptProposal`). Automation uses 「オートメーション」 (`mixer.automation`); the level lines use M10's and M11's words. | builder |
| Looks | The look of the box of a mix heard (M10), fixed at the right above the row of bands; more than eight parts scroll inside it. Nothing new. | the developers' decision |
| Not done | Hearing a new track, another instrument or a new effect; a name or a note of the AI for a proposal; the card's sentence for each part (「サビの 8 小節に 24 個書いた」: the counts stand in). | — |


### N7 The AI help record

The card: 「AI リンクから入った変更に、曲のデータの中で印を付けて残す：どのノート・クリップ・ミキサーやエフェクトの値・オートメーション・歌詞の行を AI が書いたか、人が作ったか（録音・手書き）、AI が書いて人が直したか。ピアノロールでは AI が書いたノートに小さな印を出し（切りかえ）、トラックごとに「ノートの 92 % は自分で弾いた・書いた」のような割合を見せる。あとから直しても記録は続く。書き出しの時に、人が読める「AI の使い方の申告」をテキストで一緒に書ける（作詞・歌・演奏・制作などの区分ごと。配信の側の分け方に合わせる）。AI リンクからも同じ記録を読める。」 Nothing of it is in the mocks; the card has a picture ("not true to the screen").

| What | Reading | Source |
|---|---|---|
| A fourth mark | The card names three (the AI wrote it, a person made it, the AI wrote it and a person changed it). A note the person played and the AI link then moved fits none of them: called the person's it would hide the AI's hand, called the AI's it would take the playing away from the person. So there is a fourth, 「自分が作って AI が直した」 (in the note: 「人が作って AI が直した」). | the developers' decision (to ask) |
| Recorded or written by hand | The card's picture splits the person's notes into 「録音 380、手書き 32」. Not done: the songs made so far do not say which of their notes were recorded, so the split would be wrong for them. | the developers' decision (to ask) |
| What "changed" is for a note | Its place in the song (or in its clip), its key, its length or its velocity is another one after the step. Moving, trimming, splitting, joining or duplicating clips keeps the marks of the notes; the clip itself is marked as changed. A note the AI link copies (`copy_notes`) is a note the AI link wrote. A note the person pastes into a clip that was there is "changed" when it carries the AI's mark (it is in a place the AI link did not put it). | the developers' decision |
| Single values | A fader, a pan, a send, a value of a built-in effect, the sound of a track, a tempo, a meter: whoever sets it last has decided it, so the AI link's set makes it the AI's whatever it was; the person's change of an AI value makes it both's (the card: 「AI が書いた物は、人が直しても…残る」). The values a new track or effect starts with carry no mark, or every new effect of the AI link would count as a dozen decisions. | the developers' decision (to ask) |
| Not marked | Control points of a take (pedal, pitch bend, CC); markers; chords and key changes; sections; mute and solo; the bypass and key of an effect are part of the effect's own mark; values of plugins (a plugin's state is one thing: its effect's or its track's sound's mark); folders; mix snapshots; templates and macros. | the developers' decision (to ask) |
| Where the box is | 「ファイル」, under 「ほかのソフトへ渡す…」: the record is about the song as a whole and is needed when it is published. The box only shows; its frame is the dialog's. | the developers' decision (to ask) |
| The share | The bar and 「自分で作った割合」 are the part the person made alone. It never says 100 % while the AI link had a hand in one thing, nor 0 % while the person made one alone. | the developers' decision |
| The mark of the piano roll | A square twice the note's edge wide, inside the frame at the upper right; left out on a note too narrow or too low for it. Colors of the spec only (gray.10, gray.7, accent.ink). The switch is in the box (the card's picture has it there) and is kept by the screen while it runs. | the developers' decision (to ask) |
| The note at export | A switch under 「くわしく」 (the card: 「書き出しの時に…一緒に書ける」), a text file beside the export rather than a tag in the audio file: the places that ask (the card names DistroKid, Spotify, YouTube, DDEX) take the answer in a form, and a text can be read and pasted. The roles are the card's four. A role with nothing in the song says so (「歌詞はありません。」). Vocals count the clips of the vocal tracks: a recording is the person's, an audio file the AI link brought in is the AI's. The note is written by the core, in the language of the screen, as the hand-off package's files are. | the developers' decision (to ask) |
| Wording of the menu and the box (to ask) | 「AI の手伝いの記録…」 (`menu.aiRecord`) and 「AI の手伝いの記録」 (`aiRecord.title`) are the card's name (user). Made by the developers: 「ピアノロールに印を出す」 (`aiRecord.marks`, the card's picture), 「ノート {count} 個：{who}」 (`aiRecord.notes`), 「クリップ {count} 個：{who}」 (`aiRecord.clips`), 「歌詞 {count} 行：{who}」 (`aiRecord.lyrics`), 「ノートはありません」 (`aiRecord.notesNone`), 「クリップはありません」 (`aiRecord.clipsNone`), 「歌詞はありません」 (`aiRecord.lyricsNone`), 「歌詞」 (`aiRecord.lyricsName`), 「ぜんぶ自分」 (`aiRecord.allMine`), 「自分 {count}」 (`aiRecord.mine`), 「AI が書いた {count}」 (`aiRecord.ai`), 「AI が書いて自分が直した {count}」 (`aiRecord.aiEdited`), 「自分が作って AI が直した {count}」 (`aiRecord.personAiEdited`), 「AI が入れた {count}」 (`aiRecord.clipAi`), 「AI が入れて自分が直した {count}」 (`aiRecord.clipAiEdited`), 「自分が録って AI が直した {count}」 (`aiRecord.clipPersonAiEdited`), 「自分で作った割合 {percent} %」 (`aiRecord.share`), 「ミキサーと設定」 (`aiRecord.settings`), 「AI が決めた値 {count} 個（{what}）」 (`aiRecord.values`), 「{name} {count}」 (`aiRecord.valueOf`), 「AI が決めた値はありません」 (`aiRecord.valuesNone`), 「そのうち、自分が直した値 {count} 個」 (`aiRecord.valuesEdited`), 「音量」「パン」「センド」「音色」「テンポ」「拍子」 (`aiRecord.value.*`), 「AI が入れたエフェクト {count} 個」 (`aiRecord.effects`), 「AI が書いたオートメーション {count} 本」 (`aiRecord.lanes`), 「申告の文（書き出しと一緒に置けるテキスト）」 (`aiRecord.noteHead`), 「棒は「自分で作った割合」です。AI が書いた物は、自分が直しても「AI が書いて自分が直した」として残ります。」 (`aiRecord.foot`), 「AI の使い方の申告も書く」 (`export.aiNote`). | builder |
| Words of the note (to ask; made in Rust, `crates/meloet-core/src/aihelp.rs`, English when the screen is) | 「AI の使い方（「{曲}」）」; 「meloet が、曲の中の記録から書きました。」; the roles 「作詞」「歌」「演奏」「制作」 with 「：」; 「AI は使っていません。」; 「歌詞はありません。」「歌はありません。」「ノートはありません。」; 「AI の助けを使いました（…）。」 with, joined by 「、」: 「歌詞 {n} 行のうち」「歌のクリップ {n} 個のうち」「ノート {n} 個のうち」, 「AI が書いた行 {n}」「AI が書いて人が直した行 {n}」「人が書いて AI が直した行 {n}」, 「AI が入れたクリップ {n}」「AI が入れて人が直したクリップ {n}」「人が録って AI が直したクリップ {n}」, 「AI が書いた音 {n}」「AI が書いて人が直した音 {n}」「人が作って AI が直した音 {n}」, 「AI が決めた値 {n}」「AI が決めて人が直した値 {n}」「AI が入れたエフェクト {n}」「AI が書いたオートメーション {n}」; 「「AI」は AI リンクから入った変更、「人」は画面と鍵盤からの変更です。」. The files: 「{書き出したファイルの名前}（AI の使い方）.txt」 / "{name} (AI use).txt", 「AI の使い方.txt」 / "AI use.txt". | builder |
| Looks | The frame, the rows and the choice mark are the dialogs'; the bar is space.1 high, gray.5 with the person's share in accent; the note is a gray.2 box with a gray.6 line. Nothing new. | the developers' decision |
| Not done | The split into recorded and hand-written notes; marks on control points, markers, chords and plugin values; a row for each mark in the history band (the history knows who made each step, the band does not show it); keeping 「ピアノロールに印を出す」 and 「AI の使い方の申告も書く」 across starts; a tag in the audio file (C2PA, ID3); the DDEX or Spotify field names; the status line does not name the box as a dialog in front. | — |



### X7 The pack and the sounding insurance

The card: 「曲、音のファイル、SF2、プラグインの状態を 1 つのフォルダ（または 1 つのファイル）にまとめる。その時、プラグインのトラックはそれぞれ音にした物も一緒に入れる。別の PC や 5 年後に開いて、プラグインがない・版が違って音が変わった時は、「入っていた音で鳴らす」を選べる。」 Nothing of it is in the mocks.

| What | Reading | Source |
|---|---|---|
| A folder or a file | A folder: the song opens from it as any song, and nothing new reads or writes an archive (no new dependency). | the developers' decision (to ask) |
| Where it lives | A fifth choice of 「範囲」 in the export dialog, as 「ほかのソフトへ渡す」 (X4): the check renders the audio of the plugin tracks, and the place, the question, the room and the run are the export's. | the developers' decision (to ask) |
| 「プラグインのトラックはそれぞれ音にした物」 | The baked sound of M7 (the notes through the sound and the slots, not the strip, the sends or the master), of every keys track that has a plugin as its sound or in a slot and a clip; wav of 32-bit floats at the rate the sound runs at, from the first clip of those tracks, until silent. Vocal tracks, plugins on the returns and on the master, and tracks with an effect that listens to another track get none. | the developers' decision (to ask) |
| The plugins' settings | As they are now (asked of the plugins when the dialog opens, as a save asks them), in the song file and in the audio alike. The song in meloet is not changed by it. | the developers' decision |
| 「プラグインがない」 | The track sounds from the audio of the folder by itself, in the place of the sine wave, and its ❄ shows it as M7's stand-in does; a press freezes it with that audio. | the lead's request; the developers' decision |
| 「版が違って音が変わった時は、「入っていた音で鳴らす」を選べる」 | The ❄ of such a track freezes it with the audio of the folder without asking the plugin (its tip says so). meloet cannot tell that a plugin sounds otherwise, so the choice is the person's. | the developers' decision (to ask) |
| When the audio stops being the track's | When anything it was made of changes (as for M7's baked sounds): the track then sounds as one whose plugin is missing. | the developers' decision |
| SF2 and SFZ files | Added to this PC's meloet when the song is opened, as if the person added them, when this PC has none of that name. | the developers' decision (to ask) |
| Saves | A save keeps the audio that came in the folder, so the song stays packed after it is changed elsewhere; a new pack makes it again. | the developers' decision |
| Wording (to ask) | 「箱に詰める…」 (`menu.pack`), 「箱に詰める」 (`export.rangePack`), 「曲と、音のファイル {audio} つ、SF2 と SFZ {sounds} つ、プラグインのトラック {baked} 本を音にしたものを、1 つの新しいフォルダにまとめます。プラグインのない PC では、そのトラックはこの音で鳴ります。」 (`export.packWhat`), 「{count} 本のトラックは音にできないので、プラグインがない PC では鳴りません（ほかのトラックの音で動くエフェクトがあるか、プラグインが止まっています）。」 (`export.packUnbaked`), 「プラグインが見つからないので、入っていた音で鳴らしています ・ 押すとこの音でフリーズします」 (`freeze.tip.standInMissing`), 「フリーズ ・ 入っていた音で鳴らして、プラグインを止めます」 (`freeze.tip.offPacked`), 「プラグインが見つからないので、{count} 本を入っていた音で鳴らしています」 (`msg.stoodInMissing`). | builder |
| Names and words in the folder (to ask; made in Rust, `crates/meloet-core/src/exporting/pack.rs`, English when the screen is) | The folder 「{曲}（箱詰め）」 / "{song} (packed)"; the song file as a first save names it; 「音」 (the song's audio folder, as always); 「{トラック}（箱詰め）.wav」 / "{track} (packed).wav"; 「SF2」, 「SFZ/{file}/…」; 「はじめに読んでください.txt」 / "Read me first.txt" (what is where, and that the SF2 and SFZ files are added when the song is opened). | builder |
| Looks | The lines under the range are wrapping gray.8 lines, as X4's; the ❄ uses M7's stand-in outline. No new color or size. | the developers' decision |
| Not done | An archive file; the export of a song whose plugin is missing still renders the sine wave (it does not use the audio of the folder); returns, the master and vocal tracks have no audio of their own in the pack; the reference track is not in it; an AI tool. | — |

### Rendering tracks on several CPU cores (B-105)

The owner's answers (user). Nothing of it is on the screen or in the mocks. How it is built: architecture 27-41.

| What | Reading | Source |
|---|---|---|
| On or off | On by default ("auto"): the workers take part only while the tracks' work is over 25 % of a block, and stop after 1 s under 15 %. | user |
| How many threads | Auto: physical cores − 2, at least 1, at most 8, the audio thread among them. | user |
| Where it is set | Only in the settings file (`render_threads`: auto, `off`, or a number); no part on the screen yet. | user |
| The settings file of 「設定を書き出す…」 | `render_threads` is left out: it belongs to this PC's CPU, as the output and the input do. | the developers' decision |
| On the screen | No display of its own; the engine load is shown as usual. When rtkit refuses a worker, it is only logged and fewer workers are used. | user |
| The sound | Changes once, very slightly: each track is cut at its own points, so lane steps and once-per-call changes fall on other frames (event times do not move). After that, the sound is the same bit for bit with any number of workers. | user |
| Export | Uses workers too (the same sound, faster). | user |

### meloet's own title bar (B-106)

The owner's answers (user): meloet draws its own title bar, in the menu bar's row. Nothing of it is in the spec or the mocks. How it is built: architecture 7, "Own title bar".

| What | Reading | Source |
|---|---|---|
| The row | The menu bar's row is also the window's title bar: the names at the left (space.1 before them), the window's title in the middle of the empty part, the three buttons at the right end with no space after them. The row stays `size.menubar` high; the window has no other frame. | user |
| The title | 「<song name> — meloet」, with 「● 」 first while the song has unsaved changes (the same as 「変更あり」 in the transport); a song never saved and not changed has no mark. The name is the one the transport shows (「はじめての曲」 for a new song). A long name is cut with 「…」 before the buttons. The window's own title (task bar, Alt+Tab) is the same text. The song's name also stays in the transport. | user |
| Looks | Only the menu bar's colours and sizes: the title in gray.9; each button 2 × `size.menubar` wide and the row high, with a 10 px line icon (`part.button.icon`; one hair line in the text colour, as the window mark) — a line, a square, two squares while maximized, a cross; hover and press: background gray.4 and icon gray.10, as an open name. 「閉じる」 has no red. | the developers' reading of user |
| Words | 「最小化」「最大化」「閉じる」, and 「元に戻す」 in place of 「最大化」 while maximized: each button's name for screen readers and its tip (shown after 0.6 s, as other tips). | user |
| Moving | A press on the empty part moves the window (the desktop moves it while the button is held); the second press of a double press maximizes it or puts it back. The names, the buttons, other mouse buttons and a third press do not. A press there closes an open menu, as a press outside does. | user; the developers' reading |
| Resizing | At the window's own edges, 5 px inside, as Tauri gives every window without a frame; not while maximized. Nothing on the page. | the developers' decision |
| Keys | The three buttons are not in the Tab order, so F10, the arrows, Esc and Tab work as on the menu bar; the desktop's own window keys stay as they are. | the developers' reading |
| Closing | 「閉じる」 is the desktop's close: unsaved changes are asked about. | user |
| Cannot connect | The screen shown when the page cannot reach the core has the same row at its top: the title 「meloet」 (no song), no menu names, the three buttons. Its 「閉じる」 ends meloet at once (there is no song on the screen to ask about). | user; the developers' reading |
| Not done | The desktop's double-press setting (always maximize); right press for the window menu. | — |

### AIFF files

Nothing of it is in the spec or the mocks.

| What | Reading | Source |
|---|---|---|
| Which files | The endings `.aif`, `.aiff` and `.aifc` (user), in either case: AIFF, and AIFF-C of the kinds symphonia 0.6.1 reads (uncompressed: `NONE`, `twos`, `sowt`, `in24`, `in32`, `23ni`, `fl32`, `fl64`, `raw `; also `alaw`, `ulaw`). A compressed kind (`ima4`, `MAC3` …) is a broken file, as any file of an ending meloet reads that does not read. | the developers' decision |
| Where | Everywhere a wav is read: audio files brought in (the window, let go of over the window, the AI link), the reference, the materials of the shelf, the samples of an SFZ file. An aiff is decoded and made ready as a flac is; only a wav is ever played from where it is. | the developers' decision |
| The file row | The bits the file says (16, 24, 32); a float AIFF-C says 32, as a float wav. A wav that holds 24 bits in 32-bit containers says 24 (user). | the developers' decision |
| Words on the screen | 「aiff」 comes after 「ogg」 in the lists of kinds: 「読めるのは wav ・ mp3 ・ flac ・ ogg ・ aiff」 (`msg.audioUnreadable`, spec 6) and 「できるのはモノとステレオの wav ・ flac ・ mp3 ・ ogg ・ aiff」 (`msg.referenceUnreadable`), and in spec 3's lists. | user |

## A-34 Fitting in 1280×720 (layout A)

The owner chose to keep the stacked bands and fit them by rules (layout A), with the smallest window 1280×720 (user). The rules are in spec 1 “Rules for the scale” and spec 3 “Fitting in the smallest window”. The places below are the ones that did not fit at 1280×720 at 100 % before these rules, with the rule that answers each.

### What did not fit, and the rule for it

| # | What did not fit | Rule | Where |
|---|---|---|---|
| 1 | With the piano roll open the arrange was the overview of 40: no track head, ruler, marker or tempo rows | The arrange keeps its track rows (136) while one lower band is open; the piano roll is 440 | spec 3, split order (3b) |
| 2 | With the mixer open the arrange was the overview, and dragging did not bring it back | The arrange takes what the mixer's smallest leaves (60 at 720); at 1280×720 the mixer opens alone. Folding the mixer (Esc, A, M) gives the arrange the room | spec 3, split order (3b); “Fitting …”, Heights |
| 3 | Only one lower band can be open at 720 | Kept on purpose: at 1280×720 a lower band opens one at a time (the two smallest, 540, are more than 536) | spec 3, “Fitting …”, Heights |
| 4 | The mixer's name row is cut at the top | As the Mixer row of spec 3 says: at the smallest height the strips start at the bottom and scrolling up shows the names | spec 3, “Fitting …”, the mixer's name row at 720 |
| 5 | Dragging the border down left the notes only 120 high | The piano roll keeps 440 without a drag; a drag is still the person's choice (the band never goes under its smallest) | spec 3, split order (3b) and dragged borders |
| 6 | 「いいとこ取り」 is not seen while a lower band is open | It stays a band of the arrange; the arrange now shows one track row with a lower band open, and folding the lower band gives it the room | spec 3, “Fitting …”, 「いいとこ取り」 |
| 7 | The lyrics strip is not shown with the mixer at 720 | With the mixer open alone the strip takes its 24 from the mixer | spec 3, “Fitting …”, the lyrics strip and the mixer |
| 8 | 125 % did not fit in 1280×720 | The smallest window at 125 % is 1600×900 (a page of 1280×720) | spec 1, Rules for the scale |
| 9 | The piano roll tool row ran over by about 129 with the take tag; 「スケール固定」 was cut | Parts leave from the right end into the overflow part | spec 3, “Fitting …”, Piano roll tool row |
| 10 | 「そのほかの CC」 and the CC counts went away | Counts hide; then tabs leave from the right into the overflow part, 「そのほかの CC」 first | spec 3, “Fitting …”, CC tab row |
| 11 | 「選んだノート」 and the right panel were side by side (note area 376) | They use one place; the one opened later is in front, the other a heading 24 wide (note area 592) | spec 3 table (Shelf, Params panel); “Fitting …”, Right panel in the piano roll |
| 12 | The finishing meters were 10 % seen with the params panel open | The master and 「仕上げのメーター」 stay at the right; only the strips scroll sideways | spec 3, “Fitting …”, Mixer |
| 13 | With 16 tracks the master and the finishing meters were out at the right | The same | spec 3, “Fitting …”, Mixer |
| 14 | 「残したミックス ▾」 went away from the mixer head | It goes into the overflow part | spec 3, “Fitting …”, Head of the mixer band |
| 15 | 「▸ ノートを加工する」 at the bottom of 「選んだノート」 needed scrolling | Kept: the panel scrolls (scroll bar of spec 2); with the arrange at 136 the panel is lower still, so the scroll stays | spec 2 Scroll bar; spec 3 table (Note list, selected notes) |
| 16 | 「処理の負荷」 went away and was nowhere else | A reading row in the transport's overflow part | spec 3, “Fitting …”, Transport |
| 17 | The song name and 「保存済み ・ 取り消し n / m」 were not seen | The name and the unsaved mark are in the window title, the counts in the undo history's band tab, the name list in the song ▾ | spec 3, “Fitting …”, Transport; spec 7 B-106 |
| 18 | 「カウントイン 1 小節」 and its squares went away | The setting stays in the metronome's ▾ (spec 2); during the count-in the status line says how many beats are left (spec 6) | spec 2 Metronome ▾; spec 3, “Fitting …”, Transport |
| 19 | 「さっきのを残す」 went away | It goes into the transport's overflow part | spec 3, “Fitting …”, Transport |
| 20 | The arpeggio ▾ was not shown in the thick input meter (its settings open only there) | It goes into the input meter's overflow part when it has no room | spec 3, “Fitting …”, Input meter |
| 21 | 「キーで弾く」 was not shown in the slim input meter | The same | spec 3, “Fitting …”, Input meter |
| 22 | A long 「弾くと鳴る先」 pushed out 「キーで弾く」 | The same | spec 3, “Fitting …”, Input meter |
| 23 | Modulation was not shown in the thick input meter | A reading row in the overflow part | spec 3, “Fitting …”, Input meter |
| 24 | On a vocal track 「効果 ▾」 (the monitor's effects; its window opens only there) went away | It goes into the overflow part | spec 3, “Fitting …”, Input meter |
| 25 | 「オクターブ C3」 was not shown while 「キーで弾く」 is on | A reading row in the overflow part | spec 3, “Fitting …”, Input meter |
| 26 | A long text on the status line hid 「入口: …」 | Kept: the status line's order (入口 → 出口 → バッファ); the keyboard's name is always in the input meter | spec 3 (status line width); “Fitting …”, Dialogs, lists and the status line |
| 27 | The export dialog with 「くわしく」 open scrolls | Kept: a dialog lower than its content scrolls between its heading and its bottom row | spec 2 Dialog; spec 3 “Fitting …” |
| 28 | The track head's right-click list just fits; one more row would not | Kept: a list taller than the window scrolls | spec 7 A-30 Long lists |

### Readings of the rules

| Where | Reading | Basis |
|---|---|---|
| The arrange's 136 | Written as a step of the split order that gives the arrange, with one band open, up to its track rows from what the band's smallest leaves; between 40 and that height it is the stretched overview. “136 when the band can have its smallest, else 40” would make the band 96 smaller when the window grows past that point, against “making the window taller never makes anything smaller”. So the mixer at 1280×720 is 516 under an overview of 60. With two bands open the arrange stays 40 until both are at their largest, as before (at 1920×1080 two bands keep today's heights) | the developers' reading of the owner's choice |
| The track-row height with lanes | The step stops at the height at which a track row shows, so it is more than 136 while lanes above the tracks are open (tempo 48, 「歌詞」, 「コード」, section 24 each) | the developers' reading |
| A dragged height | A band open alone with a chosen height grows to it before the arrange's step, so the border under the arrange can still be dragged up | the developers' reading |
| The right panel's widest | Kept at “the arrange keeps 680” (the panel can still be widened at 1280) | the developers' decision |
| The lyrics strip with the mixer | Takes its 24 from the mixer below the mixer's smallest (the strips scroll by 4 more) | the developers' reading |
| The lyrics strip with the mixer alone | Shown at every height. Where fewer than 24 are left above the arrange's track rows, the arrange becomes the overview and the strip takes its 24 (spec 3: nothing disappears when the window gets higher) | user |
| The order of the piano roll tool row | Parts leave from the right end, in the order of the row | the developers' reading of “the order stays” |
| The bars of the master's sound | Only in room left with everything else in the row, and never while the transport's overflow part holds anything, even with room left beside it | spec 3 E7 (room left); user (not while the overflow part holds anything) |
| 「選んだノート」 behind the right panel | Its 24 heading stays at the right end of the piano roll; selecting notes does not bring it to the front | spec 3 “a folded panel stays as a vertical heading”; the developers' reading |
| The input meter's overflow rows | In the row's order: 「キーで弾く」, 「オクターブ」, 「アルペジオ」, 「アルペジオの設定」, sustain, pitch bend, modulation (「キーで弾く」 is left of 「アルペジオ ▾」 in the row). The arpeggio is the two rows spec 3 names, not one row with ▸: its ▾ opens a small window, not a list | the developers' reading |
| The input meter's live readings | The held notes, velocity (in the slim and the split meter), sustain, pitch bend, modulation and the octave of 「キーで弾く」 each keep a room of their own whatever they show, as wide as their widest value; the held notes the room of three keys at their widest (「C#4 D#4 F#4」, the mocks hold three, 「C4 E4 G4」). More keys, and drum names longer than that, are cut with 「…」. So a key never moves the parts beside them nor what the row folds | user (the room of the held notes, three keys at their widest, and more cut with 「…」); the developers' reading (the rooms of the other readings) |
| The readings in the input meter's overflow part | The value as the row writes it (sustain 「OFF 000」 in the thick meter, 「OFF」 in the slim one), changed as often as the row would change it | the developers' reading |
| The split input meter's overflow part | One, at the right end of the mic half (the right end of the whole row). It holds only 「モニターの効果」: the left half has no 「アルペジオ ▾」, 「キーで弾く」 or pedals to move (spec 3, the split form) | the developers' reading |
| 「にごり n」 in the CC tab row | It leaves in the order of the row, between pitch bend and sustain; its row in the overflow part is on while its box is open and opens or closes the box, as the tab does | the developers' reading |
| The current value of 「そのほかの CC」 | 「CC 7」 after the open tab is a current value: it hides with the counts | the developers' reading |
| A button with its own ▾ in the overflow part | One row with ▸, in the menu bar's form: its list starts with what the button itself does, then the rows of its ▾ | user |
| 「スケール固定」 with its ▾ in the overflow part | One row with ▸ and a check while the lock is on; its list is the menu bar's 「スケール固定 ▸」 (「オン」, 「オフ」, then the kinds and the roots), so the lock can also be turned off from there | user |
| Rows that cannot be used in the overflow part's list | Shown 「使えない」, with no reason text | user |
| A small window started from a row of the overflow part (「アルペジオの設定」, the monitor's effects) | Opens under the overflow button, right edges lined up | user |
| The piano roll tool row's own hiding | Before any part goes into the overflow part, in this order: the label of 「パターン ▾」 (its ▾ stays), the label of 「ほかのトラックも見る」 (its ▾ stays), the tool keys, the track name | the developers' reading (spec 3 names them without an order) |
| Which is in front when the piano roll opens | The right panel, while one is open: it is in front exactly while it is open, so opening the piano roll (or closing and opening it) beside an open shelf or params panel shows 「選んだノート」 as its heading | the developers' reading of “the one opened later” |
| The 4 bars (640) of the note list and 「選んだノート」 | Counted with 「選んだノート」 in front, without the right panel: at 1280 both start open (1256 − 104 − 216 − 240 = 696) also when the piano roll first opens beside the right panel | the developers' reading |
| The line left of the mixer's pinned part | Counted in the 596 of the strips that scroll: at 1280 with the params panel open the strips show 595, the line 1, the master 124 and 「仕上げのメーター」 216 | spec 3 “Fitting …”, Mixer; the developers' reading |
| The count in 「選んだノート」's vertical heading | In the accent color while notes are chosen, gray with none, as the open heading shows it (mocks LA-*) | user |
| The heading of the right panel in front | The right rail keeps both vertical headings, 「棚」 then 「パラメータ」, in their places; the one in front has ▾ and is in the accent color (its key stays gray), and pressing it folds that panel as the panel's own ▾ does (mock LA-ComposeShelf720) | user |
| The mixer's vertical scroll bar | At the right edge of the strips that scroll, just left of the pinned part's line, so it covers the right 8 of the last strip seen and nothing of the master or 「仕上げのメーター」. While the horizontal bar is shown, the vertical one stops above it | user; the developers' reading for the corner |

## A-35 Outputs and inputs on Windows

What Windows says of an output or input (an endpoint of its sound system) is not what PipeWire says, so the rows of the output chooser and the sound settings are filled by these readings there. On Linux they stay as above (A-2, A-3).

| Where | Reading | Basis |
|---|---|---|
| The order of the rows | The output and the input the PC uses by default come first; the rest keep the order Windows lists them in | the developers' reading; the owner agreed |
| The name and the device name | The name is the endpoint's own name (「ヘッドホン」, 「マイク」); the device name is the name of the sound device it is on (「High Definition Audio Device」) | the developers' reading; the owner agreed |
| Plain names | Only when Windows says what the endpoint is: 「ヘッドホンの穴」 for headphones, on any sound device; 「うしろのスピーカーの穴」 for a line out, only on the PC's own sound device (HD Audio); 「画面のスピーカー」 for a display (HDMI, DisplayPort). Never 「うしろのマイクの穴」: Windows does not say whether a jack is at the front or the back | the developers' reading; the owner agreed |
| Jack or plug (「ささっています」 or 「つながっています」) | A jack for an analog hole (headphones, line, microphone, headset) on the PC's own sound device (HD Audio); a plug for everything else, USB and Bluetooth included | the developers' reading; the owner agreed |
| The PC's own speakers | A plug with no plain name: Windows calls them speakers, which is no hole a person plugs into | the developers' reading; the owner agreed |
| Two outputs, or two inputs, of one name (two microphones 「マイク」 on one sound device) | The device name does not tell them apart, so the second and later get a number after the name: 「マイク」, 「マイク#2」, 「マイク#3」 (the form of a second keyboard's id), in the order of Windows' endpoint ids, so each keeps its number from one listing to the next. A number that would give a name already there is passed over. Outputs and inputs are counted apart | the owner |
| The sound system's name in the sound settings (「PipeWire ・ 48000 Hz ・ バッファ 256」) | 「WASAPI」 | the owner |
| 「PC の音のしくみ（PipeWire）が止まりました。…」 and the one while recording (spec 6) | The same texts with （Windows Audio） for （PipeWire）: 「PC の音のしくみ（Windows Audio）が止まりました。曲はそのままです。動きだしたら、自動でつなぎなおします。」, 「PC の音のしくみ（Windows Audio）が止まったので、録音を止めました。そこまでの演奏は テイク {take} に残っています。」 | the owner |

### The inputs of the sound settings' front page

On every OS.

| Where | Reading | Basis |
|---|---|---|
| Pressing a row of 「歌の入口」 | Chooses that input at the press, as the advanced page does; it is no draft waiting for 「適用」 (an output is, because changing it interrupts the sound) | the lead's proposal chosen by the owner |
| 「いまの大きさ」 under the inputs | While the dialog is open (either page) the chosen input is open, and the row shows one bar (`part.meter.horizontal`, `mock.settings.meter` wide, the label in gray.8 as the mock) of the loudest of the input's channels, on the meters' scale (−3 dB at 70 %), rising at once, falling and with the clip mark as every meter (spec 2 "Meter"); not the 38-B input meter's scale. 「使わない」, no input, no output open, or an input that cannot be opened or went: the disabled look (the label in gray.7, an empty bar). The input closes with the dialog unless a vocal track wants it. Reaching 0 dB here does not say 「マイクの音が大きすぎます」 | the developers' reading (the lead to confirm) |
| An input that is there but cannot be opened | Says the text of "no input"; no text of its own | the lead's proposal chosen by the owner |
| 「使わない」 | A choice that stays: no input is used when a microphone is plugged in later and after meloet starts again. While nothing was ever chosen, the first input that is plugged in is taken | the developers' reading (spec 3: inputs are handled the same as outputs) |
| After 「使わない」 | Nothing on the screen goes back to "meloet chooses by itself"; an input is chosen again by pressing its row | the lead's proposal chosen by the owner |
| An input with nothing plugged in | Can be pressed, as such an output can (spec 2, the output and input row: "it can still be chosen") | spec 2 |

## A-36 Kontakt instruments

| Where | Reading | Basis |
|---|---|---|
| A Kontakt instrument (.nki, whatever the case of its ending) let go of over the window, or picked in the window of 「SF2 を足す…」 or 「SFZ を足す…」 | Not read. The status line says, as for an SF2 file that does not read: 「Kontakt の音色（.nki）は、meloet では読めません。Kontakt Player をプラグインとして使うか、同じ音色の SF2 版か SFZ 版をさがしてください。」 (`sf2.kontakt`). Both windows show `.nki` files beside their own, so one can be picked. Let go of with files that are added, those are added, and what is said of them comes after it. While it is held over the window, the box says what it says of any file that is not SF2 | the owner (the wording); the developers' reading (where it shows) |
| Kontakt's other files (.nkm, .nkc, .nkx, .nkr, .nicnt) | Not named: files of a kind meloet does not know | the owner |


## A-37 Why a keyboard is not heard, on Windows

When a keyboard is plugged in and meloet does not hear it, Windows can say a part of the reason (architecture chapter 5). These readings say where and how it is said. On Linux nothing is said, as before.

| Where | Reading | Basis |
|---|---|---|
| The status line with no keyboard heard | The first reason meloet sees, in place of 「鍵盤をさがしています…」 (`keyboardTrouble.*` in `ui/src/text/ja.ts`). In this order: a keyboard whose port cannot be opened (with 「ほかのアプリが使っているかもしれません」 only when one program at a time can open a port, that is without Windows MIDI Services), a device the PC cannot run (with its driver's name and maker when Windows gives them). A keyboard that was pulled out and the keyboard input that stopped are still said first | the owner |
| An old MIDI driver | Listed in the sound settings only; it never takes the status line, which then says 「鍵盤をさがしています…」 as before. Any third-party MIDI driver of the old kind (a virtual MIDI cable, a soft synth) is one, so a PC with one would otherwise never say it is looking for a keyboard | the owner |
| The status line with a keyboard heard | Says nothing of the reasons: the keyboard heard is what the line speaks of | the owner |
| The sound settings, 「鍵盤」 | Every reason, one line each, under the keyboards (or under 「鍵盤なし」), in the color of the labels, wrapping when longer than the row; nothing when there is none | the owner |
| The input meter | Keeps 「鍵盤を USB でつなぐと、ここに出ます。…」 of spec 6: it is the spec's text | the owner |
| What is never said | Which program holds a keyboard (Windows does not say it without administrator rights), and a device that works but gives no MIDI port (a working audio interface looks the same) | the owner |
| A device the person disabled in Device Manager (problem code 22) | Not said: it is off by the person's choice, and what is said of a device the PC cannot run (plug it in again, restart the PC) would not help | the lead |

## A-38 The file type of the PC's file windows on Windows

Windows' file window has a 「ファイルの種類」 box; GTK's shows none where no type is given. Neither the spec nor the mocks give words for it.

| Where | Reading | Basis |
|---|---|---|
| The name of a type | The pattern itself (`*.meloet`, `*.wav`, `*.mid *.midi`): no new words | the lead's proposal chosen by the owner |
| A save window | Names its one type, and a name typed without the ending gets it | the lead's proposal chosen by the owner |
| An export whose name is a folder's name (for another app, packed) | `*.*`, and no ending is added. It is the one row of that window, so the box is not empty; a row for "all files" beside other types is still not made | the lead's proposal chosen by the owner |

## A-39 Where songs go, and a save window that walked into a folder

| Where | Reading | Basis |
|---|---|---|
| The songs folder | The folder 「meloet」 inside the PC's Music folder, on every OS, made at the first save: songs no longer pile up in the Music folder itself. Paths the spec gives as examples (spec 6, 「~/ミュージック/はじめての曲/…」) are read with 「meloet/」 in them | the owner |
| The first place of the open window | The song's folder; else 「meloet」 when it holds anything; else the Music folder, so songs of earlier versions are not hidden while 「meloet」 is empty | the developers' decision |
| Songs saved straight into the Music folder by earlier versions | Stay where they are and open from there | the developers' decision |
| A save window that answers a place inside a folder of the typed name, or inside a song's folder | The PC's save window walks into a folder whose name is typed and then answers a place inside it. The place is read one folder up, never inside another song's folder; then the rules below for a place picked apply (a song of the name there is asked about, any other folder of the name gives 「名前 2」) | the developers' reading of spec 3 (a song is one folder) |
| An export named by a folder (for another app, packed), the same walk | The folder walked into is the folder chosen, so the question for a folder that already holds files is asked (spec 3) | the developers' reading |
| The first place of an export of a song never saved | The folder 「meloet」 in the PC's Music folder (made when the export's save window is asked for, if it is not there), in place of the Music folder spec 3 (94-79) names; its example 「~/ミュージック/はじめての曲.wav」 reads 「~/ミュージック/meloet/はじめての曲.wav」. A saved song's export still starts in the song's folder | the owner |
| The name 「名前をつけて保存」 fills in | The name the song will get in the folder the window starts in, by the rule for a name already used: 「はじめての曲 2」 beside a saved 「はじめての曲」, 「はじめての曲 3」 beside a saved 「はじめての曲 2」 (a name that ends in a number counts up: the owner). One press of Save saves it; in another folder chosen in the window, a name taken there is numbered again | the owner |
| A 「meloet」 folder made for a save window that was cancelled | Stays, empty; the next save uses it | the lead's proposal chosen by the owner |
| 「名前をつけて保存」 to the place of a song that is there (「名前/名前.meloet」 in the folder picked) | Asked first, in meloet's own song dialog; the PC's window does not ask, so the person is asked once. 「上書きする」 writes this song into that folder: its song file is replaced (the one there becomes the copy before, 「.prev」), the audio goes into its 「音/」, nothing there is removed, and the song takes that name and place. Choosing the song's own place again is a plain save, asked about by nobody. The first name filled in stays the next free name | the owner |
| The words of that question | Heading: the song's name. 「「{song}」はもうあります。上書きします。」 (the words of the export's question), buttons 「やめる」 and 「上書きする」 (Enter); Esc is 「やめる」. The status line names the dialog 「名前をつけて保存」 | the lead's proposal |
| 「やめる」 of that question | Nothing is written; the save window comes again in that folder with that name typed | the lead's proposal |
| A folder of the name picked that holds no song of it | Not asked about: the new song gets 「名前 2」, as before. The folder window of 「保存できない」 → 「場所をえらぶ」 also keeps the numbering | the lead's proposal |
| A song there whose 「音/」 holds other sound under names this song plays (recordings are named by track and number) | Not written over: the song is saved beside it as 「名前 2」, so neither song plays the other's sound | the developers' decision (to ask) |
| 「保存する」 of a song that has no file yet | The same as 「名前をつけて保存」: the key, the menu row, and 「保存する」 of the question before close, open or new song. Once saved there, what was waiting goes on; the window put away saves nothing and what was waiting is dropped (meloet stays open, the song stays) | the owner |
| The texts inside an exported wav (title, artist) on Windows | In the PC's code page when that holds the text exactly, else UTF-8: File Explorer reads these texts in the PC's code page. On Linux UTF-8. A tool that expects UTF-8 shows such a title wrong, and the same song gives different bytes on PCs of different code pages | the owner |
