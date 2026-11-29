# Open questions

This is the list of things for the owner to decide. Each item says what is asked, what the screen does now (the developers' provisional form), and where it comes from. When an item is decided, put the answer into the body of the spec (chapters 1–7) and remove the item from here.

The numbers are the B numbers of [`docs/history/design-notes.ja.md`](../history/design-notes.ja.md) (B-95 = round 8, B-94 = round 7). Code comments point to them, so keep them. Questions that already have an answer are not listed; their record is in that file (part C).

## Round 13: the notices of the settings file (2026-11-29)

「設定を書き出す…」 and 「設定を読み込む…」 (spec 3, "The settings file", user:2026-11-29) say what happened in the status line. The words are the lead's, not in the spec or the mocks (ui/src/text/ja.ts, marked "lead:2026-11-29 (to ask)"): 「設定を書き出しました」, 「設定を書き出せませんでした」, 「設定を読み込みました」, 「設定のファイルを読めませんでした」. Are these right?

## B-98: round 12 (the owner's request of 2026-11-23)

The readings behind these are in [chapter 7](7-readings.md), A-29; how each is built is architecture chapter 25. The owner answered every item on 2026-11-24 (the listening questions after hearing the files); what was decided is in the spec body. Below are only the parts not decided yet or not yet built.

## B-99: round 13, later requests (2026-11-29)

- **The reading while dragging blobs without Shift (V5).** A plain drag now puts each blob on a key and then moves it by rows, so blobs move by different cents. The reading still says the rows × 100 (「+200 セント」, the wording `voice.moveReading`). Should it say semitones instead (for example 「+2 半音」), and with what wording?
