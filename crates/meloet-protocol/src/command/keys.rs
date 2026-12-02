use serde::{Deserialize, Serialize};

use crate::{Arp, KnobTarget};

/// Screen → Rust: the intents of `Command::Keys`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum KeysCommand {
    /// "固定" next to the velocity reading of the input meter, and a value typed on that reading
    /// `value` 1..=127. A meloet setting (settings.json), not part of the song. While on,
    /// every key played sounds and is recorded at `value`, and `Event::Note` and the telemetry's
    /// velocity carry `value`, so the input meter reads it.
    SetVelocityFixed { on: bool, value: u8 },
    // Protocol 32. As for protocol 31: each of them that changes the song is
    // one step, and does nothing while counting in or recording.
    /// 「キーで弾く」, Mod K, and Esc while it is on: the PC keyboard plays as one more
    /// keyboard (`KeyboardsView::typed_keys`). Off at start and not kept in the settings;
    /// off lets go of every key it holds. Not a step.
    TypedKeys { on: bool },
    /// A key of the PC keyboard while `KeyboardsView::typed_keys`: as a key of a MIDI
    /// keyboard (the sound, the input meter, recording, 「さっきのを残す」), at
    /// `TYPED_KEY_VELOCITY` or the fixed velocity. `t_us`: when it was pressed or let go,
    /// CLOCK_MONOTONIC µs of Rust
    /// (the screen turns `KeyboardEvent.timeStamp` into it with the offset it measures by
    /// round trips of the shell's `clock` call, `clockOffsetUs` in `ui/src/bridge/`); a
    /// recorded key takes its place from it. Nothing while `typed_keys` is off, nor for a
    /// `note` above 127.
    TypedKey { note: u8, down: bool, t_us: u64 },
    // Protocol 33. As before: each of them that changes the song is
    // one step, and does nothing while counting in or recording.
    /// 「アルペジオ」 of the input band (on the keys target), its small window, and the mark
    /// above 「音源」 on the mixer strip: the track's arpeggio becomes `arp` (`TrackView::arp`),
    /// as one step for each command (「アルペジオを変える」). `octaves` is put into
    /// 1..=`ARP_OCTAVES_MAX`. Nothing for a vocal track, or `arp` the track has already.
    SetArp { track: u32, arp: Arp },
    /// 「鍵盤のつまみで動かす」 of the right-click menu of a fader, a pan, a send knob, a
    /// parameter row or the master's fader: the next control change of a keyboard (channel
    /// and number) is tied to `target` (`KeyboardsView::knob_learning`; the status line says
    /// `StatusMessage::KnobLearning`). The tie is one step (「つまみを割り当てる」); a knob that
    /// moved something else moves `target` now, and a knob that moved `target` lets go of it.
    /// Not while counting in or recording. Nothing for a target the song does not have.
    LearnKnob { target: KnobTarget },
    /// Esc while `KeyboardsView::knob_learning`: nothing is tied.
    CancelKnobLearn,
    /// 「外す」 of a row of 「つまみ：3 つ ▾」: one step (「つまみを外す」). Not while counting in
    /// or recording. Nothing for a knob that moves nothing.
    RemoveKnobTie { channel: u8, cc: u8 },
    /// Sets the ● of a keys track by hand, or takes it away (`KeysInView::by_hand`). The
    /// first one set keeps the ● of the keys target too. Not a step, not saved; not taken
    /// while counting in or recording. `StatusMessage::TooManyArmedKeys` when
    /// `MAX_ARMED_KEYS` tracks have it already.
    ToggleKeysArm { track: u32 },
    /// The keyboard a keys track takes (`KeyboardView::id`; one that is not plugged in is
    /// kept too); `None`: every keyboard. Saved with the song; not a step. Not taken while
    /// counting in or recording.
    SetKeysFrom {
        track: u32,
        keyboard: Option<String>,
    },
    /// The channel and 「早めに出す」 of a track whose sound is an outside device
    /// (`SoundView::Outside`). One step 「外の機械の設定を変える」; nothing when neither changes.
    SetOutside {
        track: u32,
        channel: u8,
        early_ms: u16,
    },
    /// Where the MIDI clock goes (`AudioView::midi_clock`): a port of `AudioView::midi_outs`,
    /// or `None` for none. A setting of this PC, not a step.
    SetMidiClock { port: Option<String> },
    /// 「外の音を録る準備」 of a track whose sound is an outside device: a new vocal track right
    /// below it, named after the device, with its ● lit and the other ● as they were; R then
    /// records the device's sound coming back while the track's notes go out. One step
    /// 「トラックを足す」. Not while counting in or recording.
    PrepareOutsideRecording { track: u32 },
}
