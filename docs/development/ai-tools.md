# The AI link's tools

The MCP tools of `meloet-ai` (145 in all), and the arguments and the answer of most of them. Taken from the code (`crates/meloet-ai/src/tools.rs`, `crates/meloet-ai/src/tools/*.rs`): the argument structs and the `json!` answers. How they are built: [architecture 24-12, 24-14 and 24-16](../architecture.md). The schema each tool sends (`tools/list`) is the full truth; this page is a map.

## How every tool answers

- Every tool: `openWorldHint: false`; read tools `readOnlyHint: true`; tools that delete or put a whole state `destructiveHint: true`. Each description is at most 60 words (`every_tool_says_what_it_is` in `crates/meloet-ai/tests/link.rs`).
- An answer is a `CallToolResult` with a text and `structuredContent`. The text is one or a few lines for a person, then the same JSON as `structuredContent`. A failure is `isError: true` with a text that says why.
- **A write that worked** answers at least `{changed: true, step, undo_steps, clip, take, track}` (`done_value`): `step` is the history row made (null when the step comes later, as for plugin states and imports), `undo_steps` the number of steps that can be undone now, `clip` / `take` / `track` where the tool gives them (else null).
- **"No change"** is a success, not an error: text "No change: the song already is like that.", `{changed: false, step: null, undo_steps}`. Tools that turn a value into a toggle (`set_mute`, `set_solo`, `bypass_effect`, `set_loop_on`, `add_lane` when the lane is there) answer the same when it is so already. For the four switches meloet looks again when the ask reaches it, so two calls at once, or the person's button between the read and the ask, still end in the state asked for.
- **A frozen track** (「フリーズ」) takes no step that would change its sound: its notes, clips, instrument, inserts and their parameters, the lanes of those, a chord it follows, a section it has clips in. Such a write is an error, never "No change": "Could not …: track 2 ("Bass") is frozen, and this would change its sound; no step was made. Only the person can unfreeze it, in meloet". The song and the undo history are as they were; in a `batch`, and in the tools that make several changes one step, everything is taken back with that reason. The fader, pan, sends, mute, solo and the name are not in the baked sound and are set as usual. For the plugins of a frozen track nothing is sent to the plugin (`set_param`, `set_params`, `set_plugin_state` and the tools built on them); when the track is frozen while the plugin still takes a set or a state, the set ends with the same reason and the plugin gets the song's state back. Once a frozen track sounds baked its plugins are not loaded: reading them answers "the plugin is not loaded while its track N ("name") is frozen". There is no tool that freezes or unfreezes.
- **"Still going"** (`import_audio`, `save_song`, `save_song_as`, `open_song`): when meloet has not ended the work after 30 s (it waits while the person records, for one), the answer is a success with `{pending: true, changed: null, step: null, undo_steps}` and a text that starts "Still going": meloet goes on with it, and a file brought in comes in later as a step of its own. Do not call again; `song_overview` shows when it is there.
- **A message longer than 16 MiB** (one line of JSON-RPC) is not read: `meloet-mcp` answers it with the JSON-RPC error -32600 "the message is longer than 16 MiB; give large data as a file", with the request's `id` when the start of the line holds it, else `null`. Large data goes as files (`set_plugin_state` takes `file`). An answer of meloet longer than 16 MiB is not passed on: its request is answered with the JSON-RPC error -32603 "meloet's answer is longer than 16 MiB; ask for less at a time".
- `set_mute` of a track while the song plays with 「● 書く」 on and the mute lane armed does what the person's mute button does then: it writes a point into the mute lane at the play line and leaves the track's own mute as it is. The answer says so: its text says a point was written, and `structuredContent` adds `wrote_mute_lane: true` and `muted` (the track's own mute, unchanged).
- **Tracks**: every track argument (`track`, `tracks`, `to_track`, `alone`, `compare`, 40 in all) takes the number from 1, as `song_overview` lists them, or the stable id as the string `"id:7"`. Ids do not move when tracks are added, moved or deleted. Answers give the id beside each number: `id` in a track object, `track_id` beside `track`, `<key>_ids` beside a list (`tracks` → `track_ids`). Not track arguments: `move_clips` `tracks` (rows to move), `move_track` `to`, `import_midi` `midi_track`.
- Places: "bar.beat.tick" (bar and beat from 1, tick from 0) or ticks from the song's start (1920 a quarter note). Where an argument is a `Place` it takes either.
- Plugin place (the tools of parameters, states, presets and Surge XT): `track` (number or id) or `bus` (`"master"`, `"return_a"`, `"return_b"`, and `"return_c"` to `"return_h"`, refused for a return the song does not have; also a folder's bus as `{"folder": <id or name>}`), and `slot` 1–4 for an insert; leave `slot` out for the track's instrument plugin.
- Sends and buses: `get_mixer` lists every return of the song (`returns[].bus`: `"return_a"`…), and each track has `send_c_db`… for the returns after B, `sends_before_fader` (letters) and `output` (`"master"` or `{folder: name}`). `set_send` takes `send: "a"`…`"h"`. `add_return`, `remove_return`, `set_send_pre` and `set_output` are listed under "Songs, folders and more", and `output` also gives `folder_id`.
- Long lists come in pages: `limit`, `offset`, and `total`, `count`, `next_offset` (null on the last page) in the answer.

## Batches

### `batch` (destructive, not idempotent)

- Arguments: `operations`: 1–200 of `{tool: string (1–64), arguments?: object}`, run in order; each sees what the ones before it did. In `arguments`, a value may be `{"result_of": N, "field": "clip"}`: the field (`clip`, `take`, `track`, `track_id`) of operation N's result (from 1).
- Refused before anything runs: read tools, `batch`, `undo`, `save_song`, `save_song_as`, `open_song`, `new_song`, `import_audio`, `export_song`, `set_plugin_state`, `set_plugin_state_text`, `load_preset`, `save_preset`, `surge_set_modulation`, `surge_remove_modulation`, `surge_set_patch_params` ("Operation 2 (undo) cannot be in a batch: …. Nothing was run."). Plugin parameter changes are refused by meloet when their turn comes, and all is taken back.
- Answer when all worked: text "Done: N operations as one undo step." (or that someone else changed the song, so it is not one step), then `{changed, step (the one row, or null), undo_steps, operations, results: [{tool, result}]}`; each `result` is that tool's answer without `step` and `undo_steps`. The row is `{"kind": "batch", "count": N}` (「まとめて変える（N 個）」), N the operations that made a step; a batch that made one step keeps that step's row.
- Answer when one failed (`isError`): "Batch stopped at operation 5 of 6 (set_volume): …" and whether everything was taken back; `{changed, taken_back, failed: {operation, tool, error}, undo_steps, done_before}`. When meloet itself closed the batch (idle 2 s, too many held intents, quitting): "meloet closed the batch … took all of it back: nothing was changed. Run it again." with `{changed: false, taken_back: true}`.
- While a batch runs, what the person does in meloet waits and is done right after it.

## Notes in bulk, MIDI files

The note writes (`write_notes`, `copy_notes`, `import_midi`) answer the write fields, then:

| Field | What |
|---|---|
| `written` | Notes written |
| `clip_place` | `{start, end, id, track, track_id}` of the clip the notes went into, as it is now |
| `created_clip` | The same when the clip was made by this call, else null |
| `grew_to` | `{start, end}` when an existing clip grew, else null |
| `not_written` | Up to 200 of `{index, start, length, key, reason}`; reasons `past_new_clip_end`, `past_song_end`, `before_song_start`, `key_out_of_range`, `outside_source_clip` |
| `not_written_count`, `not_written_more` | How many in all, how many more than listed |
| `cut` | Up to 200 cut notes `{index, start, key, length_asked, length, reason}` (`cut_at_new_clip_end`, `cut_at_song_end`) |
| `cut_count`, `cut_more` | As for `not_written` |

### `write_notes`

- Arguments: `track` (number or id) **or** `clip` (id); `notes`: 1–2000, each an object `{at | start, length, key, velocity}` **or the array `[start, length, key, velocity]`** (velocity 100 when left out; start in ticks or "bar.beat.tick"); `origin` (a place: starts count from there).
- With `track`: into the clip that holds the first note (it grows by bars), or a new clip from the head of that note's bar, 4 bars or up to the next clip and longer when the notes need it. Another clip in the way: nothing is written and the answer names that clip.
- Answer: the note write fields above.

### `create_clip`

- Arguments: `track`, `at` ("bar.beat.tick"), `bars` (1–9999) or `end` (a place, brought on to a bar head); neither: 4 bars or up to the next clip.
- Answer: the write fields plus `start`, `end`. A clip in the way is named in the error.

### `copy_notes` (not destructive, not idempotent)

- Arguments: `clip` (the source keys clip); `take` (the take id from `get_notes`, needed with `notes`: when the clip shows another take now, nothing is done); `notes` (indexes in the take) or `from` + `to` (places: notes that start in that range), or neither for every note; `to_track` (number or id) or `to_clip`; at most one of `shift_ticks`, `shift_bars` (−9999 to 9999, counted from the first note's bar), `at` (where the source clip's start, or `from`, goes); `transpose` (−127 to 127).
- Copies only notes that sound in the source clip, as long as they sound. Into a track: the clip that holds the first copied note, else a new clip exactly as long as the notes need.
- Answer: the note write fields (`index` is the index in the source take).

### `import_midi` (not destructive, not idempotent)

- Arguments: `path` (absolute, a standard MIDI file of formats 0 or 1, up to 8 MiB and 50 000 notes); `track` (number or id; not needed with `list_only`); `at` or `tick` (where the file's start goes; default the song's start); `midi_track` (from 1); `channel` (1–16); `transpose` (−127 to 127); `list_only`.
- `list_only`: "…: format F, N ticks a quarter note, T tracks, N notes. Nothing was changed." and `{path, format, ticks_per_quarter, scaled_exactly, notes, tracks: [{number, name, channels, notes, lowest_key, highest_key, length_ticks, length_quarters, hanging_notes}], tempo: [{tick, bpm}], tempo_count, meters: [{tick, meter}], meter_count}`.
- Import: one step; into the clip that holds the first note, else a new clip as long as the notes need. Answer: the note write fields plus `file` (the listing above with `tracks: null`), `asked`, `origin`, `hanging_notes`, `tempo_and_meter_applied: false` (the file's tempo and meter are told, not applied).

### `export_midi` (not destructive, idempotent)

- Arguments: `clip` (a keys clip), or `from` / `to` (places) and `tracks` (numbers or ids; default every keys track), or nothing for the whole song; `path` (absolute `.mid` in a folder that is there; default a file in the private temporary folder, deleted after an hour); `overwrite`; `ticks_per_quarter` 480, 960 or 1920 (default 1920, meloet's own ticks, so no note moves).
- Answer: `{file, bytes, format: 1, ticks_per_quarter, origin, end, notes, notes_cut_at_range_end, tracks: [{number, id, name, notes, channel}], tempo_events, meter_events, tempo_ramps_as_steps}`. Drum kits are on channel 10 (built-in and SF2 kits, and a loaded plugin instrument that names its keys), other tracks on 1.

## Measuring

### `measure_mix` (read only)

- Arguments: `from_bar`, `to_bar`; `tracks` (each measured alone; the mix holds only them); `alone` (each measured alone while the mix stays every track; not with `tracks`), `ignore_mute` (a track measured alone sounds even when muted in the song; a mute lane is still followed; the mix keeps the song's mutes).
- Answer: `from_bar`, `to_bar`, `sample_rate`, `master`, `tracks`, `mix` (for example "all tracks, mutes as in the song"), `solo_ignored: true`, `ignore_mute`; each track also `id` and `muted`. Each level (`master` and each track): `peak_dbfs`, `rms_dbfs`, `lufs`, `short_term_max_lufs`, `over_0db_places`, `seconds`. A muted track's text line says it is silent and how to measure it with `ignore_mute`.

### `analyze_bands` (read only)

- Arguments: `from_bar`, `to_bar`, `tracks`, `alone`, `ignore_mute` (as `measure_mix`); `bands`: `"five"` (default: low < 120 Hz, low_mid 120–500, mid 500–2k, high_mid 2k–6k, high 6k and up) or `"octave"` (31.5 Hz to 16 kHz); `compare`: 2–8 of the tracks measured alone (default: those tracks when they are 2 to 8); `sections` (cut at markers); `every_bars` (1–256; cut every N bars).
- Answer: `{from_bar, to_bar, sample_rate, mix, solo_ignored, ignore_mute, bands: [{name, low_hz, high_hz}], method, master, tracks, overlap, sections?}`.
  - `master` and each of `tracks` (with `number`, `id`, `name`, `muted`): the levels of `measure_mix` and `bands: [{band, dbfs, share_percent}]`.
  - `overlap`: null, or `{how_to_read, window_s, top_band, pairs: [{a, a_id, b, b_id, top_band, bands: [{band, shared_dbfs, score}]}]}`; `score` is 0 to 1.
  - `sections` (only when asked): `[{from, to, marker, seconds, master, tracks: [{number, id, …}]}]` with peak, RMS, LUFS and the loudest 3 s of each.
- Text: a head line, a line of bands for the mix and each track, "Tracks a and b share most in …" for each pair, then the JSON.

## Key names

### `get_key_names` (read only)

- Arguments: `track` (a keys track: number or id).
- Answer: `{track, track_id, track_name, sound, kit, source, certain, keys: [{key, note ("C2"), name, source, id? (built-in kits), sounds? (when known)}], range: {low, high, low_note, high_note} | null, notes: [English sentences]}`. `source`: `builtin`, `sf2_sample_name`, `lv2_midnam`, `general_midi_guess` (only the usual layout; `certain: false`) or `none`.
- Errors: no such track; a vocal track; a plugin that is not loaded yet. A plugin's names are those it told meloet last (at its load, and each time they changed since), so the answer comes at once.

## Track ids

Every track argument takes `"id:7"` too, and these answers give ids: `song_overview` (`tracks[].id`, `clips[].track_id`), `get_notes` (`track_id`), `get_mixer` (`tracks[].id`), `get_automation` (`track` is the resolved number, plus `track_id`), `add_track` (`track_id`), `measure_mix` and `analyze_bands` (`id`, `a_id`, `b_id`), `export_midi` (`tracks[].id`), the note writes and `create_clip` (`clip_place.track_id`, `created_clip.track_id`), `get_key_names` (`track_id`), the mute set tools (`*_ids`).

## Finding song files

### `list_songs` (read only)

- Arguments: `folder` (absolute; the song files in it and in the folders right under it); `limit` (1–500, default 100) and `offset` for the songs of a folder.
- A song: `{path, name, modified (ISO 8601 UTC), size, open_now}`. Only `<name>.meloet`, newest first; no `.prev`, temporary or hidden files; symbolic links are not followed.
- Without `folder`: `{song_open_now: song | null, recent: [song] (opened or saved lately, up to 20), songs_folder: {folder, total, offset, songs, complete} | null}` (with `exists: false` when the songs folder is not there). With `folder`: `{folder, total, offset, songs, complete}`; `complete: false` after 500 songs or 20 000 entries.

## Mute sets

| Tool | Arguments | Answer |
|---|---|---|
| `save_mute_set` | `name` (1–64), `overwrite` (default false) | `{changed, set, step, undo_steps}`; the same contents again: `changed: false`, no step |
| `list_mute_sets` (read only) | `name` (only that set) | `{mute_sets: [{name, tracks, track_ids, muted, muted_ids, soloed, soloed_ids, muted_returns: ["return_a" …], deleted_track_ids, not_in_set, not_in_set_ids, as_now}]}` (tracks as numbers now) |
| `recall_mute_set` | `name` | `{changed, set, step, undo_steps, solo_changed, muted, muted_ids, muted_returns, soloed, soloed_ids, deleted_track_ids, not_in_set, not_in_set_ids, rested_lanes, rested_lanes_ids}`; as now: `changed: false` |
| `delete_mute_set` (destructive) | `name` | `{deleted, step, undo_steps}` |
| `rename_mute_set` (idempotent) | `name`, `new_name` (1–64) | `{changed, set, step, undo_steps}`; the name it has: `changed: false`, no step; the name of another set is an error |

One step each. Solo comes with a set but is not part of the step. `deleted_track_ids` are plain integers. The steps are 「ミュートのセットを保存する」 / 「呼び出す」 / 「消す」 / 「ミュートのセットの名前を変える」 (`step.name.kind` `saveMuteSet`, `recallMuteSet`, `deleteMuteSet`, `renameMuteSet`), and the screen has the sets too (architecture 25-37).

## Plugin state

### `get_plugin_state` (read only)

- Arguments: the plugin place; `inline` (also the state as base64 when that is at most 256 KiB of text); `readable_inline` (Surge XT: the patch XML in the answer when at most 256 KiB).
- Answer: `{plugin: {name, vendor, key, format}, bytes, sha256, file (a 0600 file in the private temporary folder, deleted after an hour; null when inline), base64 (with inline), readable: {kind, bytes, file} | {kind, bytes, text} | null}`.

### `set_plugin_state` (destructive, not idempotent)

- Arguments: the plugin place; `base64` or `file` (absolute path), one of them; at most 64 MiB; an empty state is an error. `base64` is at most 15 MiB of text (a state of about 11 MiB), so that the call fits in one message of the link (16 MiB); a larger state is refused with "give a larger state as `file`".
- Answer: the write fields (`step` is null) plus `given: {bytes, sha256}` and `now: {bytes, sha256}` (asked of the plugin again). "No change" only when nothing changed in the plugin: the state is the song's, or the song still has what the plugin made of this very state when it was last put in (neither is sent to the plugin), or the plugin took it and goes on saying the song's state (it is asked again for 2 s before that is believed, because some plugins take a state in late; so this answer can take 2 s). After anything else changed the plugin's state (a parameter, its window, another state, undo) the same state is a change with one step. A state the plugin refuses or that stops it: error, the song keeps its state. Only the same plugin in the same format (`vst3` or `lv2`) takes a state.

### `set_plugin_state_text` (destructive, not idempotent)

- Arguments: the plugin place; `text` or `file` (UTF-8): Surge XT's patch XML as `get_plugin_state` gives it in `readable`, edited. Other plugins are refused.
- Answer: the write fields plus `given: {bytes, sha256}`, `now: {bytes, sha256, readable_bytes}`. A broken patch changes nothing. Do not change effect types (`fxN_type`) here.

## Presets

### `list_presets` (read only)

- Arguments: the plugin place; `name`, `category` (parts, any case); `kind`: `"factory"`, `"user"` or `"all"` (default); `limit` (1–500, default 50), `offset`.
- Answer: `{plugin: {name, vendor, key, format}, total, offset, count, next_offset, categories: [{name, count}], categories_total, presets: [{id, name, category, factory, source}], sources: [{source, found, note}]}`. ids: `surge:factory/…`, `surge:3rdparty/…`, `surge:user/…`, `vstpreset:<absolute path>`, `lv2:<URI>`.

### `load_preset` (destructive)

- Arguments: the plugin place; `id` (from `list_presets`).
- Answer: the write fields plus `now: {bytes, sha256}` and `preset`. The same preset again while the song still has the state the plugin made of it: `{changed: false, step: null, undo_steps, preset}`, and nothing is sent to the plugin. After a parameter was set, the plugin's window changed it, another state or preset went in or an undo took the load back, it is a change again with one step, and undo goes back to what the plugin had before the load. The rules are `set_plugin_state`'s (also for a plugin that takes a state in late).

### `save_preset` (destructive)

- Arguments: the plugin place; `name` (1–64, no `/` or `\` or control characters); `category` (Surge XT and VST3 only); `overwrite` (default false).
- Answer: `{preset, written (path), overwrote, replaced_characters, notes}`. No step. `written` is the file written, for every kind; `overwrote` says whether a preset of that name was there and was written over.
  - VST3: `<vendor>/<plugin>/[<category>/]<name>.vstpreset` in the person's VST3 presets folder: `~/.vst3/presets/` on Linux, `VST3 Presets` of the documents folder on Windows (`Documents\VST3 Presets\`).
  - LV2 (Linux only; LV2 is not read on Windows): the file `<Name>.ttl` of the bundle `~/.lv2/<Plugin>_<Name>.preset.lv2/`, as jalv writes it.
  - Surge XT: `[<category>/]<name>.fxp` in the `Patches` folder of Surge XT's folder for the person (`Documents\Surge XT\Patches\` on Windows; on Linux `Surge XT` in the documents folder, or `~/.Surge XT`), or of the folder Surge XT's own settings name instead.

## Surge XT

All take the plugin place and refuse a plugin that is not Surge XT. Writes read the state now, change the patch XML, put it as one step, and read back; nothing changed → `changed: false`.

| Tool | Arguments | Answer |
|---|---|---|
| `surge_list_modulations` (read only) | `target` (part of a patch name, such as "pitch"), `source` (number, short name "vlfo_1" or name "LFO 1"), `limit` (default 100, at most 500), `offset` | `{plugin: {name, format}, patch: {name, category, revision}, routings: [{target, target_name, source: {id, short, name}, depth, muted, source_index, source_scene}], page: {total, offset, next_offset}}` |
| `surge_get_patch_params` (read only) | `name` (part of a patch name, such as "a_lfo0_"), `limit` (default 50, at most 500), `offset` | `{patch, params: [{name, type (int / float), value, natural: {value, unit}, attributes, routings, param_id, param_name}], page}` |
| `surge_set_modulation` (idempotent) | `target` (patch name, such as "a_pitch"), `source`, `depth` (the target's own units: semitones for `a_pitch`, ×12 with `extend_range`; a number Surge XT keeps as a 32-bit float, else refused), `muted`, `scene` ("a" / "b", for a target of the whole patch), `params` (patch parameter changes in the same step) | the write fields plus `target`, `source`, `routings_now`, `params_now`, and `note` when Surge XT did not keep the routing |
| `surge_remove_modulation` (destructive, idempotent) | `target`, `source` (leave out for every routing of the target) | the write fields plus `routings_now` |
| `surge_set_patch_params` | `params`: 1–64 of `{name, value | hz | seconds, deactivated, temposync, extend_range}` (`fxN_type` is refused: use `set_param` with `text`) | the write fields plus `params_now` |

## Plugin parameters

### `list_effects` (read only)

- Arguments (all optional): `name` (name or vendor), `kind` (eq, dynamics, reverb, delay, modulation, distortion, filter, pitch, spatial, analysis, other), `format` (`vst3` / `lv2`), `effect` (one effect), `brief`, `limit` (default 50, at most 500), `offset`.
- Answer: `{total, offset, count, next_offset, builtin: [...] (first page only), plugins: [...]}`; with `brief` a plugin is `{key, name, vendor, kind}`. A call without arguments gets the first 50.

### `get_plugin_params` (read only)

- Arguments: the plugin place, `name`, `group` ("" for none), `changed_only`, `ids`, `midi_cc` (also the "MIDI CC" parameters; default left out), `brief`, `groups_only`, `choices` (also probe names, at most 20 parameters a call), `limit` (default 50, at most 500), `offset`.
- Answer: `{plugin: {key, name, format}, total, offset, count, next_offset, params: [...]}`. A row: `id, name, group, value, default, text, steps, labels, automatable`, `kind` (`smooth` / `steps` / `switch`), `choices: [{value, text}]`, `likely_choice`, `choices_note`. `brief`: `{id, name, value, text}`. `groups_only`: `{plugin, total, groups: [{name, count}]}`.

### `get_param_choices` (read only)

- Arguments: the plugin place; `param` (a plugin's id or exact name; a built-in effect's name or index); `probes` (2–4001, default 1001); `most` (2–256, default 64).
- Answer: `{id, name, plugin, list, source: "steps" | "scan" | "none", choices: [{value, text}] | null, note?}`. Sets nothing.

### `set_param`

- Arguments: the plugin place; `param` (a plugin's by id **or exact name**; a built-in effect's by name or index); `value` **or** `text` (the name of a value, such as "Sine"; for built-in effects a step, "on" / "off" or a value with its unit such as "2 kHz").
- Answer: the write fields (`step`, `undo_steps`; for built-in effects also `clip`, `take`, `track` as null) plus, for a plugin, `id`, `name`, `asked`, `value`, `text`, `before: {value, text}`, `changed`, `in_song`; for a built-in effect `index`, `param`, `asked`, `value`, `text`, `before`, `changed`, `unit`. No change is a success (`changed: false`). A value the plugin shows but does not keep in its state is an error that says so (not in undo or the file).

### `set_params`

- Arguments: the plugin place; `params`: 1–64 of `{param, value | text}` (as `set_param`). All are checked first; one bad one sets nothing.
- Answer for a plugin: `{plugin, changed, in_song, step, undo_steps, params: [{id, name, asked, value, text, before, changed}], unchanged: [names]}`; for a built-in effect: `{effect, changed, in_song: true, step, undo_steps, params}`. One step.

## Output sets of a plugin instrument (architecture 20-15)

An instrument plugin with more outputs than one stereo pair (a drum kit with an output for each drum) has **output sets**: a mono output or a stereo pair each, with an `id` given by the plugin host. Each set has a volume, a pan and an on/off switch. The song keeps them by the set's id (also for a set the plugin does not have now, so a kit loaded later finds its settings again), each change is one undo step, and they are not automatable. Pans are in the unit of the strips' pan: −100 (all left) to 100 (all right), a position for a mono set and a balance for a stereo pair.

### `get_mixer` (read only)

A track whose instrument is a plugin also has:

| Field | What |
|---|---|
| `outputs` | The loaded plugin's sets in its order: `{id, name, channels (1 or 2), on, volume_db, pan, default: {on, pan}}`, each with the value in force (the song's setting, else the default). `null` while the plugin is not loaded (yet); `[]` is a plugin with no sets. |
| `output_settings_without_output` | Settings the song keeps of sets the loaded plugin does not have (kept, not used): `{id, on, volume_db, pan}`, `null` where the default decides. While `outputs` is `null`, every setting the song keeps. Left out when empty. |

Other tracks get neither field.

### `set_plugin_output` (not destructive, idempotent)

- Arguments: `track` (number or id; its instrument must be a plugin); `output` (the set's id, 1–256 characters); at least one of `volume_db` (−60 to 6; there is no −∞: give `on: false` to silence a set), `pan` (−100 to 100), `on`, `reset` (true: back to the defaults first, then the other fields apply).
- One call is one undo step; it may be inside `batch`. The history row is 「{plugin}の「{set}」を変える」 (`step.name.kind` `setPluginParam`, `param` the set's name when the plugin said its sets, else its id).
- `on: false` takes the set out of the mix; for VST3 it switches the bus off, and the plugin may then send that sound to its main output.
- While the plugin is not loaded any id is taken. Once it is loaded, the id must be one of its sets or one the song keeps a setting of (to change or reset that setting).
- Answer: `{changed, step, undo_steps, track, track_id, track_name, output}`; `output` is the set as one entry of `get_mixer`'s `outputs` (`name`, `channels` and `default` are `null` while the plugin has not said its sets). As it is already: `changed: false`, no step, the values in force.
- Errors: the track's instrument is no plugin ("track 2 "Piano" has no instrument plugin; …"); the loaded plugin has no such set ("the plugin has no output "e"; its outputs are a, b, c, d"); arguments out of range.
- Automation tools cannot name a set (`add_lane` and `write_automation` take no such target).

Example: three drums of a kit as one undo step.

```json
{ "name": "batch", "arguments": { "operations": [
  { "tool": "set_plugin_output", "arguments": { "track": "id:5", "output": "out1", "volume_db": -3 } },
  { "tool": "set_plugin_output", "arguments": { "track": "id:5", "output": "out2", "pan": -30 } },
  { "tool": "set_plugin_output", "arguments": { "track": "id:5", "output": "out6", "on": false } }
] } }
```

### `measure_plugin_outputs` (read only)

- Arguments: `track` (number or id; its instrument must be a plugin), `from_bar`, `to_bar` (as `measure_mix`, at most 600 s).
- Renders that track alone through the export's own engine (its mute and solo ignored), once, while the plugin keeps the sound of each set alone; each is measured as `measure_mix` measures. The values are **before the set's own volume, pan and on/off** (a set that is off is measured too) **and before the track's effects and fader**: each set alone at 0 dB where the plugin's default puts it.
- Answer: `{from_bar, to_bar, sample_rate, track: {number, id, name}, measured: "each output alone at 0 dB in its default position, before its own volume, pan and on/off and before the track's effects and fader", outputs: [...]}`; each output is the `get_mixer` entry (the settings in force now) plus `peak_dbfs`, `rms_dbfs`, `lufs`, `short_term_max_lufs`, `over_0db_places`, `seconds`; these are all `null` for a set the plugin kept nothing of.
- Errors: no instrument plugin; the plugin is not on this PC or stopped; the range is longer than the plugin host can keep for that many sets (256 MiB: about 174 s for 4 sets at 48 kHz) — the error says the longest number of seconds; busy, another measurement running, or cancelled as `measure_mix`.

Example:

```json
{ "name": "measure_plugin_outputs", "arguments": { "track": "id:5", "from_bar": 1, "to_bar": 9 } }
```

```json
{ "from_bar": 1, "to_bar": 9, "sample_rate": 48000,
  "track": { "number": 2, "id": "id:5", "name": "Drums" },
  "measured": "each output alone at 0 dB in its default position, before its own volume, pan and on/off and before the track's effects and fader",
  "outputs": [ { "id": "out1", "name": "Kick", "channels": 1, "on": true, "volume_db": 0.0, "pan": 0,
    "default": { "on": true, "pan": 0 }, "peak_dbfs": -4.1, "rms_dbfs": -19.6, "lufs": -18.2,
    "short_term_max_lufs": -16.9, "over_0db_places": 0, "seconds": 20.0 } ] }
```

## Automation points and the export's range

### `get_automation` (read only)

- Arguments: `track`, and optional `first` (an index in the lane, from 0) and `max` (default and most 2000), as `get_notes` takes them; both apply to the points of every lane.
- Answer: `{track, track_id, lanes: [...]}`; a lane gives what it moves, `resting`, `steps`, `total`, `first`, `next_first` (null when no points are left) and `points` with their indexes in the lane (the indexes `move_automation` and `delete_automation` take).
- Points that `write_automation` or `move_automation` writes or moves in a lane of steps of a plugin's parameter are put on the parameter's steps only while meloet knows them, which is while its parameters panel shows that plugin; otherwise they stay as given, so give values that are on a step (n / (steps − 1), the `steps` of `get_plugin_params`).

### `export_song`

- `range: "loop"` on a song with no loop range is refused: "the song has no loop range; set one with set_loop, or give range \"song\"". Nothing is written.
- Without `name` the file is named by the song as meloet's own export names it (`free_name` in `crates/meloet-core/src/exporting.rs`): what a file name cannot hold becomes `_` (`meloet_os::fs::clean_name`), and a song's name that leaves nothing (such as `..` or an empty name) gives `_`.

## What the person points at

### `get_pointed` (read only)

- No arguments. The person selects something in meloet and chooses 「AI に見せる」 (the 「編集」 menu, the command palette, the right-click menus of clips, notes and tracks), with a short note; this tool reads it, so they can write "fix this" in the AI app. Only the latest point is kept; it goes when they clear it, open or start another song, or turn the AI link off. Pointing and reading are no steps.
- Answer with nothing pointed at: `{pointed: false}`.
- Answer: `{pointed: true, note, seconds_ago, song_changed_since, range: {from, to} | null, track: {track, track_id, name} | null, clips: [{clip, track, track_id, name, start, end, still_there}], notes: {clip, take, take_shown_now, total, cut, notes: [{index, start, at, length, key, name, velocity}]} | null, params: {track, track_id, name | bus | folder, slot (1–4; absent for an instrument), instrument?, effect?, param: {index, name} (built-in) | {id} (plugin)} | null, position, loop: {on, from, to} | null, recent_steps: [history rows, at most 5, oldest first]}`. Places are `{at, tick}` as the tempo map says them now; a note's `start` is song ticks (below 0 before the song's start). `track` is null for a track deleted since.
- Kept as it was when pointed. `song_changed_since`: a step was made or undone after; read again (`get_notes`, `song_overview`) before writing. `take_shown_now: false`: the clip shows another take now, so the note indexes are of an older take. `range` is the span of the notes, else of the clips.

## Other tools

These follow the common rules above (track numbers or ids, `changed: true` on a successful write, "no change" as a success), and the schema says their arguments: `delete_track`, `rename_track`, `move_track`, `set_instrument`, `set_volume`, `set_pan`, `set_send`, `set_mute`, `set_solo`, `insert_effect`, `replace_effect`, `remove_effect`, `move_effect`, `bypass_effect`, `add_lane`, `delete_lane`, `write_automation`, `move_automation`, `delete_automation`, `render_audio`, `render_note`, `import_audio`, `add_track`, `song_overview`, `get_notes`, `get_mixer`, `list_sounds`, `delete_notes`, `rename_clip`, `set_tempo`, `add_marker`, `undo`, `add_vocal_track`, `delete_clips`, `move_clips`, `duplicate_clips`, `split_clip`, `join_clips`, `switch_take`, `set_clip`, `set_clip_stretch`, `move_notes`, `resize_notes`, `set_note_length`, `set_velocity`, `quantize_notes`, `unquantize_notes`, `set_meter`, `delete_meter_change`, `delete_tempo_change`, `set_tempo_ramp`, `move_marker`, `rename_marker`, `delete_marker`, `set_loop`, `set_loop_on`, `save_song`, `save_song_as`, `open_song`, `new_song`, `export_song`, `list_instruments`, `get_clip_audio`.

## The AI help record

| Tool | Arguments | Answer |
|---|---|---|
| `get_ai_record` (read only) | none | `{notes, vocal_clips, lyric_lines, automation_lanes, effects}` each `{person, ai, ai_then_person, person_then_ai}`; `values_set_by_ai: [{kind: "volume" \| "pan" \| "send" \| "effect_value" \| "sound" \| "tempo" \| "meter", effect, ai, ai_then_person}]`; `tracks: [{track, track_id, name, vocal, notes, clips, automation_lanes}]`; `note_en`, `note_ja` (the note an export can write) |

meloet marks every step these tools make as made by AI (`docs/architecture.md` 27-40); the marks cannot be set through the link.

## Proposals

### `propose_changes` (not destructive, not idempotent)

- The arguments of `batch`. The operations run, what they made is kept as a proposal, and all of it is taken back: the song and its undo steps are as before.
- Answer: "Proposed as proposal N: the song is NOT changed. …" and `{changed: false, proposed: true, proposal, parts: [{what}], undo_steps, operations, results}`. `what` reads like `track 2 "Bass": notes (+24 −0 ~0)`; the numbers are what the person would get by taking that part alone (a send to a return the proposal adds is not counted in the track's mix: without the part that brings the return it is no send, and `what` then ends with `(nothing when taken alone)`; the person cannot take such a part alone, 「曲に入れる」 is disabled until a part that changes something is chosen with it, and the proposal stays `waiting`). The `clip`, `take` and `track` values in `results` name things that are not in the song.
- `{changed: false, proposed: false}` when the operations leave the song as it is, and (`isError`) when 3 proposals wait already. A failed operation answers as in `batch`.
- Not inside `batch`. Proposals made from one song state can be compared by the person; a proposal made after the song changed drops the older ones.

### `proposals` (read only)

- `{proposals: [{proposal, state, parts: [{what, taken?}]}]}`: the last 8 that ended, then those that wait. `state`: `waiting`, `waiting_stale` (the person changed the song since; usable again when they undo), `accepted` (`taken` on each part says which went into the song, as one undo step), `dropped_by_person`, `dropped_another_taken`, `dropped_song_changed`.


## Songs, folders and more

The tools of song structure, folders, returns, lyrics, chords, pitch and more (architecture 27-37). Each write is one undo step, through the screen's own intent where there is one (`AiAsk::Screen`), and "no change" is a success as elsewhere. Every write may be inside `batch` but `set_punch`. Positions are places ("bar.beat.tick" or ticks); tracks are numbers or ids as everywhere (`listen_to` too); a folder is its id or its name, a section its marker's id or name. A name that several folders (or markers) have is refused: "several folders are called "Drums"; give the id of one (get_mixer)"; so is a name several folders have only in some case ("several folders are called "DRUMS" in some case; …").

Tools of the other sections take these too:

- Every tool with `bus` also takes a folder's bus: `{"folder": <id or name>}` (`set_volume`, `set_pan`, `set_mute`, the effect tools, the parameter, state, preset and Surge XT tools). A bad bus says what a bus is.
- `set_solo`: `track` or `folder` (all tracks of the folder are soloed, or none; no step, as solo).
- `get_mixer`: `folders` (each: `bus`, `id`, `name`, `muted`, `soloed`, `folded`, `tracks`, `track_ids`, `output`, and the channel as for a return); each track `folder` (`{id, name}` or null), `output.folder_id`, `voice_preset` on vocal tracks (`{preset, strength}` or null), and on a compressor, gate, multiband compressor or dynamic EQ insert `listens_to` (`"this track"` or `{track, track_id}`).
- `song_overview`: each track `folder`; `punch` (`{on, start, end}`), `lyric_lines` and `chords` (counts).
- `get_automation`: a point whose line to the next one bends has `curve: {kind: "bend" | "s", amount}`. Lane targets (`add_lane`, `write_automation` …) take `send_c` to `send_h` too.
- `quantize_notes`: `groove` (a built-in one, `"stored:<id>"`, `"parent"` or `"grid"`, from `list_grooves`) and `groove_velocity`. With `"parent"`, only the notes of a keys parent are heard (not the sounds of a vocal one).

| Tool | Arguments | Answer |
|---|---|---|
| `get_lyrics` (read) | `from`, `to` (places) | `{total, lines: [{id, text, start, until}]}`; `until` is where the next line starts (4 bars for the last) |
| `add_lyric` | `at` (to the head of that bar), `text` (1–80 characters kept) | the write fields plus `id`, `start`; a bar whose head has a line is an error naming it |
| `set_lyric` | `id`, `text` | the write fields |
| `move_lyric` | `id`, `to` (exact) | the write fields; a line there goes |
| `delete_lyric` (destructive) | `id` | the write fields |
| `paste_lyrics` (destructive) | `at`, `text` (lines; empty ones passed over) | the write fields plus `lines` written, one bar apart |
| `get_chords` (read) | `from`, `to` | `{chords: [{id, chord ("Am7"), start, until}], key_changes: [{id, key ("A minor"), start}], following_tracks, following_track_ids}` |
| `write_chords` | `chords`: 1–256 of `{at, chord}` (each to the head of its beat; a beat with a chord gets the new one) | one step; the write fields plus `written`, `chords` (first to last written). Chords: root C–B with `#`/`b`, then nothing, `m`, `7`, `maj7`, `m7`, `sus4`, `sus2`, `dim`, `aug`, `m7b5`, `dim7`, `add9`; slash chords are refused |
| `move_chord` | `id`, `to` | the write fields |
| `delete_chords` (destructive) | `ids`, or `from` and `to` | one step; plus `deleted` |
| `set_key_change` | `at` (to the head of the bar), `key` ("Eb major", "D dorian", "Am") | the write fields plus `id`, `key`, `start`; a bar with a key change gets the new key |
| `delete_key_change` (destructive) | `id` | the write fields |
| `read_chords` (destructive) | `track` (keys, not drums) | the write fields plus `chords` |
| `set_follow_chords` | `track`, `on` | the write fields |
| `group_tracks` | `tracks` (none in a folder) | the write fields plus `folder` (as in `get_mixer`) |
| `ungroup_folder` (destructive) | `folder` | the write fields; the bus goes with its effects |
| `rename_folder` | `folder`, `name` | the write fields |
| `set_track_folder` | `track`, `folder` (null: out) | the write fields plus `folder`, `track`, `track_id`; it goes right below the folder's last track |
| `add_return` | — | the write fields plus `bus` ("return_c" …), `send` ("c" …) |
| `remove_return` (destructive) | `send`: "c"–"h" | the write fields; A and B are refused |
| `set_send_pre` | `track`, `send`, `before_fader` | the write fields |
| `set_output` | `track` or `folder`; `to`: `"master"` or `{"folder": …}` | the write fields; a loop is refused |
| `set_effect_key` | `track`, `slot`, `listen_to` (a track, or null for its own sound) | the write fields |
| `set_voice_preset` | `track` (vocal), `preset`: "clear", "gentle", "radio", "hall", "rap" or null | the write fields |
| `set_voice_strength` | `track`, `percent` 0–100 | the write fields; needs a preset |
| `get_voice` (read) | `clip` (vocal), `from`, `to` | `{clip, take, track, track_id, method, psola_usable, clip_semitones, clip_cents, total, count, blobs: [{from, start, end, sung_note, sung_name, moved_cents, flatten_percent, heard_note, heard_name, heard_cents_off_key}], how_to_read}`. meloet may listen first (up to 60 s; then "call again") |
| `fix_pitch` | `clip`, `take`, `blobs` (their `from`) or `from_place` + `to_place` or neither (all); `change`: `{kind: "move", cents}`, `{kind: "to_key", semitones}`, `{kind: "flatten", percent}`, `{kind: "to_scale"}` | the write fields plus the new `take` and the `blobs` changed. In a batch, give `blobs` read before it. A blob the clip does not have: nothing is done, and the error names it ("clip N has no blob from F; call get_voice") |
| `set_pitch_method` | `clip`, `method`: "psola" or "stretch" | the write fields |
| `make_harmony` | `clip`, `kind`: "third_above", "third_below", "octave_above", "octave_below" | the write fields plus `track`, `track_id`, `track_name` of the new vocal track |
| `set_punch` (not in a batch) | `on`; `start` and `end` (needed the first time) | `{changed, step: null, undo_steps, punch}`; no undo step, but the song is changed |
| `shape_notes` | `take`, `notes` (or all), `shape`: `{kind: "strum", ms 5–200, from: "top" or "bottom"}`, `{kind: "jitter", ms 1–50, seed}`, `{kind: "transpose", semitones}`, `{kind: "mirror"}`, `{kind: "reverse"}` | the write fields plus `clip` and the new `take` |
| `compare_reference` (read) | `from_bar`, `to_bar`, `bands` ("five" or "octave"), `file` (absolute; default the song's 「参考曲」) | `{song: {levels as measure_mix, from_bar, to_bar, bands}, reference: {file, sample_rate, channels, seconds, cut_at_seconds, peak_dbfs, rms_dbfs, lufs, short_term_max_lufs, bands}, lufs_difference, bands: [{band, song_share_percent, reference_share_percent, balance_difference_db}], how_to_read}`. Only the mix is rendered; at most 1200 s of the file are heard |
| `set_automation_curve` | the lane (`track`, `target`, `slot`, `param`), `point`, `curve`: "bend" or "s", `amount` −1–1 (0 straight) | the write fields; not on the last point or a lane of steps |
| `insert_automation_shape` (destructive) | the lane, `shape`: "wave", "saw", "stairs", "ramp"; `start`, `end`, `every` (ticks a turn, ≥30; not for "ramp"), `low`, `high` (0–1) | the write fields plus `points_in_stretch` |
| `get_sections` (read) | — | `{song_end, sections: [{marker, name, start, end, bars, usable}], how_to_read}` |
| `move_section` | `section` (marker id or name), `before` (a section, or null for after the last), `copy` | the write fields plus `sections` |
| `reorder_sections` (destructive) | `order` (sections; one may come twice, one left out goes) | the write fields plus `sections` |
| `duplicate_section` | `section` | the write fields plus `sections` |
| `delete_section` (destructive) | `section` | the write fields plus `sections` |
| `insert_bars` | `section`, `bars` 1–64 | the write fields plus `sections` |
| `list_grooves` (read) | — | `{builtin: [{groove, step_ticks, cells: [{shift_ticks, velocity}]}], stored: [{groove: "stored:<id>", id, name, …}], parent: {track, track_id} or null}` |
| `extract_groove` | `clip` (keys) | the write fields plus `groove`; taken on the quantize panel's grid (a 16th note at first) |
| `delete_groove` (destructive) | `id` | the write fields |
| `set_groove_parent` | `track` or null | the write fields |

