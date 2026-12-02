use serde::{Deserialize, Serialize};

use crate::{ClickSound, ClickWhen};

/// Screen → Rust: the intents of `Command::Transport`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TransportCommand {
    /// Space: play when stopped, stop otherwise.
    PlayStop,
    /// R and the record button: stopped → count-in then record; playing → record from here;
    /// counting in or recording → stop. The recording goes to the selected track
    /// (`SongView::play_target`); a song with no tracks says `StatusMessage::NoArmedTrack`.
    /// Nothing happens while the shelf auditions (`ShelfView::selected_sound`).
    Record,
    /// Home.
    GoToStart,
    /// A click on the ruler, and the position typed into "1. 1. 000" of the transport. Rust
    /// goes to `tick` as it is. The screen snaps first: in the arrange view to the lines the
    /// ruler shows, in the piano roll to its grid, not at all with Shift.
    Locate { tick: u64 },
    /// 0, 1 or 2.
    SetCountIn { bars: u8 },
    /// C.
    ToggleMetronome,
    /// L and the loop button. The range stays.
    ToggleLoop,
    /// A drag on the ruler. Bar lines, counting from 1, in either order: 5 and 9 are the heads
    /// of bars 5 and 9 ("ループ 5–9").
    SetLoop { from_bar: u32, to_bar: u32 },
    /// 「重ねる」 of the transport band (`TransportView::overdub`). While on, recording on a keys
    /// track adds the notes to the shown take of the clip it overlaps, one step for each pass
    /// of the loop, instead of making new takes; vocal tracks record takes all the same. A
    /// meloet setting (settings.json), not part of the song, and not a step.
    SetOverdub { on: bool },
    // Protocol 31. Each of them that changes the song is one step, and does nothing while
    // counting in or recording.
    /// The small window of 「メトロノーム ▾」: the values given change, the others stay.
    /// `volume_db` is put into `CLICK_VOLUME_MIN_DB..=CLICK_VOLUME_MAX_DB`. With
    /// `commit: false` (a drag of the volume, at most one a frame) only the click heard
    /// changes; with `commit: true` the values are kept with the PC's settings and
    /// `TransportView` shows them. Not part of the song, not a step, and not in an export.
    SetClick {
        volume_db: Option<f32>,
        sound: Option<ClickSound>,
        when: Option<ClickWhen>,
        commit: bool,
    },
    // Protocol 32. As for protocol 31: each of them that changes the song is
    // one step, and does nothing while counting in or recording.
    /// 「さっきのを残す」, Shift R and 「再生 ▸ さっきの演奏を残す」: what was played on the
    /// keys target track while not recording (`TransportView::can_keep_played`) becomes a
    /// clip there, put in as a recording is (with 「重ねる」 as an overdub), and selected; the
    /// play does not start. One step (「さっきの演奏を残す」). With no note to keep:
    /// `StatusMessage::NothingToKeep`.
    KeepPlayed,
    /// 「パンチ」 (spec 3): a recording keeps only what is played or sung inside
    /// 「録音の範囲」 (`SongView::punch_range`). Turned on with no range, it makes one: the
    /// span of the selected clips, else 2 bars from the bar of the play line. Kept in the
    /// song; not a step. Nothing while counting in or recording.
    TogglePunch,
    /// 「録音の範囲」 is `[start, end)` in ticks, as they are (the screen snaps to the grid).
    /// 「パンチ」 is turned on. Kept in the song; not a step. Nothing for an empty range,
    /// and nothing while counting in or recording.
    SetPunchRange { start: u64, end: u64 },
    // 「弾き直し」 (`crate::replay`).
    /// 「弾き直し」 of the transport band (`TransportView::replay`), next to 「重ねる」:
    /// while on, a recording on a keys track goes into the shown take of the clip there as
    /// with 「重ねる」, and the old notes it replays go. Turning it on turns 「重ねる」 off,
    /// and `SetOverdub` on turns it off. Not a step and not saved; taken while recording
    /// too, for the next pass of a loop.
    SetReplay { on: bool },
    /// 「さっきのを、弾き直しとして入れる」: as `KeepPlayed`, for what was played along with
    /// the song, and into the clip there in place of the old notes it replays
    /// (`PianoRollView::replay` says them ahead). One step (`StepName::Replay`; with no
    /// clip there, `KeepPlayed`'s). Nothing while busy.
    ReplayPlayed,
}
