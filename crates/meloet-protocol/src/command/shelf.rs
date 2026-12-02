use serde::{Deserialize, Serialize};

use crate::{
    AddedFileRef, EffectKind, EffectRef, InstrumentKind, MaterialPlace, SamplerKeysView,
    SamplerLayout, ShelfMode, SoundRef,
};

/// Screen → Rust: the intents of `Command::Shelf`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ShelfCommand {
    // The shelf. Closing it stays `ToggleBand` and `Back`; closing it while it
    // auditions is `ShelfCancel` first.
    /// Opens the shelf (the right panel `Band::Shelf`, brought to the front) in `mode`.
    /// `NewTrack`: "＋ トラックを追加", "トラックを足す" of the menus, P. `Replace`: a click
    /// on the instrument's name in a track's header, or on the instrument slot of the mixer.
    /// `InsertEffect`: a click on an empty insert slot ("空き ＋"); the shelf then lists the
    /// effects. `ReplaceEffect`: 「入れかえる…」 of the right-click menu of a slot that holds
    /// an effect (spec 3, 86-3); the shelf lists the effects, and the row of the effect the
    /// slot holds is `ShelfView::current_effect`.
    /// When the shelf is open already, the mode changes and whatever was auditioned is put
    /// away as `ShelfCancel` does. `Replace` of a track that is gone does nothing, and so
    /// does `InsertEffect` for a strip that is gone or a slot that is not empty, and
    /// `ReplaceEffect` for a strip that is gone or a slot that is empty. Not while counting
    /// in or recording, but for `InsertEffect` and `ReplaceEffect`.
    OpenShelf {
        mode: ShelfMode,
    },
    /// A click on a row, ↑ ↓: the row becomes `ShelfView::selected_sound` and is auditioned.
    /// While a row is auditioned, the keys sound with that instrument and nothing can be
    /// recorded (`TransportView::can_record` is false). In `Replace` mode the clips of that
    /// track play with it too; the song itself is not changed. `None`, or an instrument that is
    /// not in `ShelfView::available`: as `ShelfCancel`.
    ShelfSelect {
        instrument: Option<InstrumentKind>,
    },
    /// Enter, "トラック N を作る", "入れかえる". Nothing without a selected row.
    ///
    /// `NewTrack`: a new track with the selected instrument right below the selected track
    /// (at the end when there is none), as one step, and that track becomes the selected one.
    /// Its name is the short name of the instrument's group (ピアノ, ベース, ドラム, パッド,
    /// シンセ); when a track has that name already, "ベース 2", with the smallest number from
    /// 2 that is free. Its color is the one of its place: colors 1 to 5 in the order of the
    /// tracks, again from 1 at the sixth. The status line says `StatusMessage::TrackAdded`.
    ///
    /// `Replace`: the track gets the selected instrument, as one step; its notes and its
    /// name stay. The status line says `StatusMessage::InstrumentReplaced`. Selecting the
    /// instrument the track has already is no step.
    ///
    /// `InsertEffect`: `ShelfView::chosen_effect` goes into the slot, with the parameters
    /// of a new one, as one step. It becomes the selected insert (as `SelectInsert`), so the
    /// parameters panel comes to the front, and the shelf's mode goes back to `NewTrack`.
    /// The status line says `StatusMessage::EffectInserted`.
    ///
    /// `ReplaceEffect`: `ShelfView::chosen_effect` takes the place of what the slot holds,
    /// with the parameters of a new one, as one step; undo brings the old effect back with
    /// its settings. What follows is as for `InsertEffect`, and the status line says
    /// `StatusMessage::InsertReplaced`. Choosing the effect the slot holds already
    /// (`ShelfView::current_effect`) is no step.
    ///
    /// Afterwards nothing is selected in the shelf, and the shelf stays open.
    ShelfConfirm,
    /// "やめる", and Esc while a row is auditioned: the audition ends and nothing is selected.
    /// In `Replace` mode the track sounds with its own instrument again. The shelf stays
    /// open; the next Esc closes it (`Back`).
    ShelfCancel,
    /// The star of a row, and F on the selected row. A meloet setting (settings.json), not
    /// part of the song.
    ToggleFavorite {
        instrument: InstrumentKind,
    },
    /// The ▶ of a row, and Space on a row of the shelf: plays the fixed phrase of that
    /// instrument's group (spec 3 「サンプル」), from its start. Another sample that is playing
    /// stops first. The sample is not recorded and is no part of the song; it goes through
    /// the master fader, whatever is muted or soloed. It does not select the row.
    PlaySample {
        instrument: InstrumentKind,
    },
    StopSample,
    /// `ShelfMode::InsertEffect`: a click on a row of the shelf's effects, ↑ ↓. The row
    /// becomes `ShelfView::chosen_effect`. There is nothing to audition: the effect is in
    /// the song only after `ShelfConfirm`. `None`: no row.
    ShelfSelectEffect {
        effect: Option<EffectKind>,
    },
    // 「あとから入れたもの」: SF2 presets and plugins in the shelf. The four below
    // do for any sound or effect what `ShelfSelect`, `PlaySample`, `ToggleFavorite` and
    // `ShelfSelectEffect` do for the ones that come with meloet; with a `Builtin` they are
    // the same command.
    /// A click on a row, ↑ ↓: as `ShelfSelect`, the row becomes `ShelfView::selected_sound`
    /// and is auditioned. A plugin, and an SF2 preset, is read first: until then it is
    /// `ShelfView::loading_sound` and the keys are silent. A plugin that does not load
    /// becomes `ShelfView::unreadable` and nothing is selected; its window is not opened.
    /// `None`, or a sound the shelf does not have: as `ShelfCancel`.
    ShelfSelectSound {
        sound: Option<SoundRef>,
    },
    /// The ▶ of a row: as `PlaySample`, with the phrase of the sound's group. An SF2 preset
    /// plays the phrase of the nearest group; a plugin the drum phrase when it says it is a
    /// drum, the piano phrase when it says piano or keys, else the synth phrase, with the
    /// sound it has when loaded (spec 3 Y14). While the sound is read, `ShelfView::sound_sample`
    /// has no `playing`.
    PlaySampleOf {
        sound: SoundRef,
    },
    /// The star of a row, and F on the selected row: `ShelfView::favorite_sounds`. A meloet
    /// setting.
    ToggleFavoriteSound {
        sound: SoundRef,
    },
    /// The star of a row of the shelf's effects, and F (spec 3, 86-4):
    /// `ShelfView::favorite_effects`. A meloet setting; it starts with the reverb and the
    /// delay.
    ToggleFavoriteEffect {
        effect: EffectRef,
    },
    /// `ShelfMode::InsertEffect`: as `ShelfSelectEffect`, the row becomes
    /// `ShelfView::chosen_effect`. `ShelfConfirm` then puts it into the slot as one step: a
    /// plugin with the state it starts with. `None`, or an effect the shelf does not have: no
    /// row.
    ShelfChooseEffect {
        effect: Option<EffectRef>,
    },
    /// 「SF2 を足す…」 (the heading 「あとから入れたもの」, and the notice of an SF2 file that is
    /// not found): Rust shows the PC's window for choosing a file. The file is copied into
    /// meloet, joins `LibraryView::sf2` as `opened_sf2`, and the shelf opens on its
    /// instruments; the status line says `StatusMessage::Sf2Added`. A file of a name that is
    /// there already takes that one's place. A file that does not read is not added
    /// (`StatusMessage::Sf2Unreadable`). Dropping a file on the window does the same with no
    /// command. Not while counting in or recording. The window offers SFZ files too: one
    /// chosen goes as with `AddSfz`.
    AddSf2,
    /// 「取りにいく」 (the band's question, the row 「音の素材」 of the advanced settings, the
    /// shelf's notice, `StatusMessage::NewPack`), 「もう一度」 and 「続きから」: the answer is
    /// kept in the settings, and what of the pack is missing or newer is fetched, going on
    /// from what is on the disk (`SoundsView::fetch`). Nothing while fetching or with
    /// nothing to fetch. Not a step.
    FetchPack,
    /// 「あとで」 of the band, asking or after a failure: the band goes (`ask` false, `fetch`
    /// `Idle`) and nothing is fetched; the next start asks again. Not a step.
    PackLater,
    /// 「やめる」 while fetching: the fetch stops (`Idle`); what came is kept and the next
    /// `FetchPack` goes on from there. Not a step.
    StopPackFetch,
    // The materials of the shelf (`AppState::materials`, `ShelfView::material`).
    // The folders and the stars are settings of the PC: none of these is a step but
    // `PlaceMaterial`.
    /// 「フォルダを足す…」: the PC's folder window; the folder chosen is added after the others
    /// and looked through. One the shelf has is not added twice;
    /// `StatusMessage::TooManyMaterialFolders` at `MATERIAL_FOLDERS_MAX`.
    AddMaterialFolder,
    /// 「棚から外す」 of a folder's heading: its materials leave the shelf (the files stay).
    RemoveMaterialFolder {
        folder: u32,
    },
    /// 「さがしなおす」: every folder is looked through again.
    RescanMaterials,
    /// A row chosen (a press, ↑ ↓): it sounds at the song's tempo, at once while the song
    /// stands still, from the next beat while it plays; the one chosen already sounds again
    /// from its start. `None`: nothing is chosen and nothing sounds. Not while counting in or
    /// recording.
    SelectMaterial {
        material: Option<u32>,
    },
    /// ■, or Space while it sounds: the trial stops; the row stays chosen.
    StopMaterial,
    /// Enter (`at` `None`: at the play line, on the selected vocal track or else a new one) or
    /// a drop on the arrange: an audio clip of the file, which follows the song's tempo when
    /// the material has a tempo; one step (「音のファイルを入れる」). The file is copied into
    /// the song as a file brought in is. Not while counting in or recording.
    PlaceMaterial {
        material: u32,
        at: Option<MaterialPlace>,
    },
    /// The star of a row.
    ToggleMaterialStar {
        material: u32,
    },
    // Sounds of the song's own audio (`SamplerView`). Not while counting in or
    // recording.
    /// 「音色にする ▸」 of a vocal clip: what the clip sounds (its first 60 seconds) becomes
    /// a sound, the instrument of a new keys track right below the clip's track, which is
    /// selected and played by the keys. One step 「音色にする」, made once the audio is read
    /// (`StatusMessage::SamplerUnreadable` when it does not read).
    MakeSampler {
        clip: u32,
        layout: SamplerLayout,
    },
    /// 「音のファイルから作る…」 of the shelf: the PC's window for one audio file, which is
    /// brought in (as 「音のファイルを入れる…」 copies it) and becomes a sound as
    /// `MakeSampler` makes one, on a new keys track below the last.
    MakeSamplerFromFile {
        layout: SamplerLayout,
    },
    /// 「並べ方」 of the panel: the sound of `track` laid out anew (the cuts worked out
    /// again from its audio), for every track that plays it; one step 「音色を変える」.
    SetSamplerLayout {
        track: u32,
        layout: SamplerLayout,
    },
    /// A value of a sound on every key (the panel's rows); one step 「音色を変える」. Nothing
    /// for a sound in slices.
    SetSamplerKeys {
        track: u32,
        keys: SamplerKeysView,
    },
    // Removing sounds added later (`unadd`). None is a step: the files are
    // the PC's, not the song's.
    /// 「（名前）を外す」 of the right-click menu of an added file's heading in the shelf, or of
    /// a row under it. When the open song uses the file, `UnaddView::ask` is put up first;
    /// else it is removed at once: meloet's copy is deleted (never the file it was copied
    /// from), it leaves the shelf and the stars, and the status line says
    /// `StatusMessage::AddedFileRemoved`. Tracks that use it go on as a song whose file is
    /// not found (`MissingView`, `StandIn`); the song is not changed. Nothing for a file in
    /// `UnaddView::not_now`, or one the shelf does not have.
    RemoveAddedFile {
        file: AddedFileRef,
    },
    /// 「外す」 (Enter) of the dialog: removes `file` as above. Nothing when the dialog is not
    /// up for that file, or the file is in `UnaddView::not_now` by now (the dialog stays).
    ConfirmRemoveAddedFile {
        file: AddedFileRef,
    },
    /// 「やめる」 of the dialog, and Esc (`Back` puts it away first).
    CancelRemoveAddedFile,
    /// 「SFZ を足す…」 (the heading 「あとから入れたもの」, and the notice of an SFZ file that is
    /// not found): Rust shows the PC's window for choosing an SFZ file. The file, the files it
    /// includes and the sample files it names are copied into meloet, the file joins
    /// `LibraryView::sfz` as `opened_sfz`, and the status line says `StatusMessage::SfzAdded`
    /// (or `SfzNotAdded`). A file of a name that is there already takes that one's place.
    /// Dropping SFZ files on the window does the same with no command. Not while counting in
    /// or recording.
    AddSfz,
}
