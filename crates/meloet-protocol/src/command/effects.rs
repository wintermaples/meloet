use serde::{Deserialize, Serialize};

use crate::{EffectKind, InsertRef, InstrumentKind, ParamRef, PluginSlotRef, PresetRef, SoundKnob};

/// Screen → Rust: the intents of `Command::Effects`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EffectsCommand {
    /// A parameter of an effect that comes with meloet, in an insert slot (a plugin's:
    /// `SetPluginParam`). `effect` is the effect the screen shows
    /// there and `param` the parameter's place in its table (`EFFECT_PARAMS`); when the slot
    /// holds another effect by now, or none, the command is dropped. `value` is in the
    /// parameter's own unit: a step is its number from 0, a switch 0 or 1.
    /// `commit`: as for the mixer's fader (the section above `MixerCommand::SetGain`).
    SetParam {
        insert: InsertRef,
        effect: EffectKind,
        param: u32,
        value: f32,
        commit: bool,
    },
    /// Takes the effect out of its slot, as one step. The slots below stay where they are.
    /// When it was the selected one, nothing is selected afterwards. 「外す」 of the slot's
    /// right-click menu, and Delete on the selected slot. A plugin goes the same way (its
    /// window closes). The status line says `StatusMessage::EffectRemoved`.
    RemoveEffect { insert: InsertRef },
    /// A click on an insert slot that holds an effect or a plugin: it becomes the selected
    /// one (`ParamsView::selected`). `None`, or a slot that is empty: nothing is selected
    /// (the panel stays as it is). Not a step, and it works while recording too. An empty
    /// slot ("空き ＋") opens the shelf instead: `OpenShelf` with `ShelfMode::InsertEffect`.
    ///
    /// What comes with it (spec 3 「パラメータ」): for an effect that comes with meloet, and
    /// for a plugin whose `PluginWindowKind` is `NotYet` or `None`, the parameters panel
    /// (`Band::Params`) opens, in front; for `NotYet` the status line says
    /// `StatusMessage::PluginWindowNotYet`. For a plugin whose window opens, the window opens
    /// as `OpenPluginWindow` does (it comes to the front when it is open already) and the
    /// panel stays as it is. A plugin that is not `PluginState::Ready` is selected and
    /// nothing else happens.
    SelectInsert { insert: Option<InsertRef> },
    /// A click on the instrument slot of a track whose sound is a plugin: the plugin becomes
    /// the selected one (`SelectedParams::Plugin` with `PluginSlotRef::Instrument`), with
    /// its window or the panel as for `SelectInsert`. A click on the sound's name in a track's
    /// header sends it too. For a sound that comes with meloet or a preset of an SF2 file the
    /// panel opens, in front, and says that there are no parameters (`SelectedParams::Sound`),
    /// and so does the status line (`StatusMessage::NoParams`; spec 3, 19-A). Nothing for a
    /// track that is gone and for a vocal track.
    SelectInstrument { track: u32 },
    /// A row of the parameters panel is chosen (a click, ↑ ↓): `SelectedInsert::row` or
    /// `SelectedPlugin::row`. `param` is the parameter's place in the effect's table for an
    /// effect that comes with meloet, `ParamRow::id` for a plugin, and the
    /// knob's place in `SoundKnob::ALL` for a sound that comes with meloet
    /// (`SoundKnobsView::row`). The status line then says `StatusMessage::ParamSelected`,
    /// `StatusMessage::PluginParamSelected` or `StatusMessage::SoundKnobSelected`. `None`, or a
    /// number the effect has no parameter for: no row.
    SelectParam { param: Option<u32> },
    /// A parameter of the selected plugin, moved in the parameters panel. `table` is the
    /// table the screen shows (`SelectedPlugin::table`) and `param` a `ParamRow::id` of it;
    /// when the plugin at `slot` has another table by now, or `slot` holds no plugin that is
    /// `PluginState::Ready`, the command is dropped. `value` is 0.0..=1.0 (`ParamRow::value`;
    /// a step as n / (steps − 1), a switch 0 or 1). `commit` as for `SetParam`: with `false`
    /// only the plugin hears the value, with `true` the song gets it as one step, and
    /// `CancelMixPreview` puts the plugin back at the song's value. Either way the value and
    /// its text come back in a `ParamValues` message.
    ///
    /// While the plugin's window is open, a `commit: true` first makes a step of what was
    /// changed in the window until then (spec 3, Y15), then its own.
    SetPluginParam {
        slot: PluginSlotRef,
        table: u32,
        param: u32,
        value: f64,
        commit: bool,
    },
    /// Enter in the value field of a row of the parameters panel (spec 3, 86-6): `text` as
    /// typed, with or without the unit. For an effect that comes with meloet Rust reads the
    /// number in it ("4" is 4 : 1); for a plugin the plugin reads it. The value is set as one
    /// step. A value past an end of the range is put at that end, and the status line says
    /// `StatusMessage::ParamClamped`. A text that does not read as a value changes nothing,
    /// and the status line says `StatusMessage::ParamRejected`. A stale `param` is dropped as
    /// for `SetParam` and `SetPluginParam`. For a plugin the value is set, and the status
    /// line speaks, once the plugin has read the text: a moment after the command.
    TypeParam { param: ParamRef, text: String },
    /// 「とばす」 and 「もどす」 (spec 3, 13-A, 86-1): the mark at the left of a slot, B on the
    /// selected slot, 「とばす」 in the head of the parameters panel and in the right-click
    /// menu. Flips `InsertView::bypassed`, as one step, saved with the song. Nothing for an
    /// empty slot, and nothing for a plugin that is `PluginState::Stopped`. It works while
    /// counting in or recording too. The status line says `StatusMessage::EffectBypassed`.
    ToggleBypass { insert: InsertRef },
    /// A drag of a slot inside its strip, 「上へ動かす」 and 「下へ動かす」 (spec 3, 86-2), as
    /// one step. `to`: the place of the slot among the four as they are afterwards, from 0;
    /// past the end is the end. The slots between move by one, empty ones too, as tracks do
    /// for `MoveTrack` (「上へ動かす」 is `to: slot − 1`). The selected insert and the open
    /// windows stay with their effects. Nothing for an empty slot, or when `to` is where it
    /// is. The status line says `StatusMessage::InsertsReordered`.
    MoveInsert { insert: InsertRef, to: u8 },
    /// A row of 「プリセット ▾」 of a built-in effect: every parameter of the insert takes
    /// the preset's value, but those a lane moves (not resting), which stay; then
    /// `StatusMessage::PresetLanesKept`. One step (「プリセットを使う」). Nothing for a slot
    /// that holds no built-in effect or a preset it does not have.
    ApplyPreset {
        insert: InsertRef,
        preset: PresetRef,
    },
    /// 「いまの設定を残す…」 and Enter: the insert's values are kept under `name` (at most
    /// `PRESET_NAME_MAX` characters) with the PC, for its kind of effect. The same name is
    /// written over (`StatusMessage::PresetOverwritten`); past `PRESETS_PER_EFFECT`, nothing
    /// (`StatusMessage::TooManyPresets`). Not part of the song, and not a step.
    SavePreset { insert: InsertRef, name: String },
    /// 「消す」 on a row of 「自分で残したもの」. Not a step.
    DeletePreset { effect: EffectKind, name: String },
    /// A knob of a sound that comes with meloet (`SelectedSound::knobs`), as the mixer's
    /// knobs: a drag sends `commit: false` (only the sound changes, at most one a frame) and
    /// `commit: true` when let go (one step, 「音のつまみを変える」); a value typed (a double
    /// click on the number) is sent with `commit: true` and put into 0..=100 by Rust;
    /// `CancelMixPreview` (Esc) ends the preview. `instrument` is the sound the screen shows:
    /// when the track has another sound by now, the command is dropped. Nothing for a knob
    /// the sound does not use (`SoundKnobsView::usable`).
    SetSoundKnob {
        track: u32,
        instrument: InstrumentKind,
        knob: SoundKnob,
        value: f32,
        commit: bool,
    },
    /// 「何の音で下げるか」 of the compressor or the gate in `insert` of a track: the sound of
    /// track `source` (`TrackView::id`) after its fader, or its own (`None`, 「このトラック」),
    /// as one step (「下げる音を変える」). Nothing while counting in or recording, for another
    /// effect, a return or the master, or a track that is not one of
    /// `SelectedInsert::key_choices` that is `usable`.
    SetKey {
        insert: InsertRef,
        source: Option<u32>,
    },
    // 「聞きくらべ」 (spec 3; `WorkspaceView::compare`). Listening
    // only: none of these is a step, changes the song or the export, or is saved. They work
    // while counting in and recording too.
    /// 「聞きくらべる」 of the slot's right-click menu: the box opens for this insert, in place
    /// of one open for another. Nothing for an empty slot, and for a plugin that is stopped or
    /// not on this PC.
    CompareInsert { insert: InsertRef },
    /// 「入れる」 (`true`) or 「切る」 of the box. 「切る」 passes the insert by with its delay
    /// kept, so nothing moves in time; the two go over in 10 ms.
    SetCompareIn { heard_in: bool },
    /// 「音量をそろえる」 of the box (on at first).
    SetCompareMatch { on: bool },
    /// The box closes (its ✕, Esc in the turn of `Back`): the sound is the song's again.
    EndCompare,
    // The drawn view of the built-in EQ (`eq`). Each is dropped when the
    // slot holds no built-in EQ by now.
    /// A band dragged in the drawn view (its 「高さ」 and 「上げ下げ」), or its 「幅」 turned with
    /// the wheel. `commit` as for `SetParam`: `false` only the sound has the values (at most
    /// one a frame), `true` the song gets them as one step 「EQ の帯域を動かす」, and
    /// `CancelMixPreview` puts the sound back. `width` counts for the peaks only, `gain` not
    /// while the band cuts (it keeps its value). Values out of range are brought into range.
    /// Nothing for a band past `EQ_BANDS`, or one of bands 5 to 8 not in use.
    SetEqBand {
        insert: InsertRef,
        band: u8,
        freq: f32,
        gain: f32,
        width: f32,
        commit: bool,
    },
    /// 「＋ 帯域」, or a double click on the drawn view: the first of bands 5 to 8 not in use
    /// is put in use, at `at` (its 「高さ」 in Hz and 「上げ下げ」 in dB) or at its own default
    /// place, its 「幅」 the default; one step 「EQ の帯域を足す」. It becomes the chosen row
    /// (its 「高さ」). Nothing when all eight are in use.
    AddEqBand {
        insert: InsertRef,
        at: Option<[f32; 2]>,
    },
    /// 「帯域を外す」: band 5 to 8 (4 to 7 here) is not used any more; its values stay. One
    /// step 「EQ の帯域を外す」.
    RemoveEqBand { insert: InsertRef, band: u8 },
}
