use serde::{Deserialize, Serialize};

use crate::{Band, BandSize, Language, RecordFormat, Theme, ValueField};

/// Screen → Rust: the intents of `Command::Workspace`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WorkspaceCommand {
    /// CSS px inside the WebView.
    SetViewport {
        width: f32,
        height: f32,
    },
    /// 100 | 125
    SetScale {
        percent: u16,
    },
    /// Opening `Band::PianoRoll` while a vocal track is selected shows one of its clips
    /// (`ArrangeView::piano_roll_clip`; spec 3).
    ToggleBand {
        band: Band,
    },
    GoArrange,
    Back,
    /// Mod+, opens the front; "くわしく" in the status line opens it with the advanced part.
    OpenSettings {
        advanced: bool,
    },
    SettingsSelectOutput {
        output: String,
    },
    SettingsToggleAdvanced,
    SettingsApply,
    SettingsCancel,
    ChooserMove {
        delta: i32,
    },
    ChooserSelect {
        output: String,
    },
    ChooserConfirm,
    TestTone {
        output: String,
    },
    DismissHint,
    /// Enter on a number field that holds what does not read as a number ("あ", nothing).
    /// `kept` is the value it still has, as shown. Rust only says so in the status line; the
    /// field stays "broken". `range`, as shown, for the fields whose range depends on the clip
    /// or the meter (`Position`, `Length`, `PlayPosition`); `None` for the fixed ones, whose
    /// range is a sentence of the screen.
    RejectValue {
        field: ValueField,
        kept: String,
        #[serde(default)]
        range: Option<String>,
    },
    /// A number out of range was typed. The screen puts it at the nearest end (decimals
    /// rounded; the meter's lower number to the nearest of 2 4 8 16, the larger one on a tie; a
    /// position's bar, beat and tick each by itself), sends the command that sets that value,
    /// and then this one, so that the status line says "ベロシティは 1〜127 なので、127 にしま
    /// した。". `value` is the value set, as shown; `range` as in `RejectValue`. Rust only says
    /// so; it is not a step.
    ClampValue {
        field: ValueField,
        value: String,
        #[serde(default)]
        range: Option<String>,
    },
    /// 「表示 ▸ テーマ ▸」. A meloet setting (settings.json), not part of the song, and not a
    /// step. The theme already chosen does nothing.
    SetTheme {
        theme: Theme,
    },
    /// Esc while files are held over the window: `WorkspaceView::file_drop` is `None` again,
    /// and letting go of them adds nothing.
    CancelFileDrop,
    // The advanced sound settings (mock F7-SettingsAdv). Each takes effect at once and is
    // kept with the PC's settings, not with the song; none is a step. What runs is in
    // `AudioView`. Nothing while counting in or recording.
    /// 「入口」: the PC's input the vocal tracks record from, by `EndpointView::id`. `None`:
    /// 「使わない」, no input even when one is plugged in.
    SettingsSelectInput {
        input: Option<String>,
    },
    /// 「バッファ」: the frames meloet asks for (one of `AudioView::buffer_choices`).
    SettingsSetBuffer {
        frames: u32,
    },
    /// 「サンプルレート」: the rate meloet asks for (one of `AudioView::sample_rate_choices`).
    SettingsSetSampleRate {
        hz: u32,
    },
    /// 「録る形」.
    SettingsSetRecordFormat {
        format: RecordFormat,
    },
    /// 「手で決める…」: the round trip typed in ms (`LatencyView::manual_ms`), 0.0..=500.0;
    /// a number outside is put at the nearer end. `None`: no typed number any more.
    SettingsSetManualLatency {
        ms: Option<f32>,
    },
    /// 「遅れを測る…」: the dialog opens over the sound settings
    /// (`WorkspaceView::latency_dialog`). Not while playing, counting in or recording.
    OpenLatencyMeasure,
    /// 「測る」 and 「もう一度」: plays the clicks and listens for them. The keys stay
    /// playable; play and record are unusable until it is done.
    StartLatencyMeasure,
    /// 「やめる（Esc）」 while measuring: stops, back to `LatencyMeasure::Idle`. The dialog
    /// stays.
    StopLatencyMeasure,
    /// 「この数を使う」: the measured number becomes `LatencyView::measured_ms` for this
    /// output, input and sample rate, and the dialog closes. Only with
    /// `LatencyMeasure::Done`.
    UseMeasuredLatency,
    /// 「閉じる」 and Esc while not measuring: the dialog closes; a measuring going on stops.
    CloseLatencyMeasure,
    /// 「使い方をひらく」 of 「ヘルプ」: the PC's browser opens the user guide. Rust holds
    /// the address.
    OpenUserGuide,
    /// The switch 「新しい版をたしかめる」 (`UpdatesView::check`). A meloet setting
    /// (settings.json), not part of the song, and not a step.
    SetCheckUpdates {
        on: bool,
    },
    /// 「ページをひらく」: the PC's browser opens the page of the new version
    /// (`UpdatesView::new_version`).
    OpenReleasePage,
    /// 「あとで」: the status line no longer says `StatusMessage::NewVersion`.
    DismissNewVersion,
    /// 「表示 ▸ 鳴っている音を光らせる」 (`WorkspaceView::note_glow`). A meloet setting
    /// (settings.json), not part of the song, and not a step.
    SetNoteGlow {
        on: bool,
    },
    /// 「表示 ▸ 音の動きを見せる」 (`WorkspaceView::spectrum`). A meloet setting
    /// (settings.json), not part of the song, and not a step.
    SetSpectrum {
        on: bool,
    },
    /// 「モノで聞く」 (`WorkspaceView::mono_listen`): the output is left and right mixed
    /// (over 20 ms), only for listening: not in the song, not kept in the settings, not in an
    /// export, and off at start. Not a step.
    SetMonoListen {
        on: bool,
    },
    /// 「ことば / Language」 of the settings: kept in the settings (settings.json), and
    /// `WorkspaceView::language` follows; the screen then loads itself again. Not while
    /// counting in or recording (the row is disabled then). Not a step.
    SetLanguage {
        language: Language,
    },
    /// 「表示 ▸ 歌詞の帯」 (`WorkspaceView::lyrics_lane`). A meloet setting, not a step.
    SetLyricsLane {
        on: bool,
    },
    /// 「表示 ▸ 再生中に歌詞を大きく出す」 (`WorkspaceView::lyrics_big`). A meloet setting, not a
    /// step.
    SetLyricsBig {
        on: bool,
    },
    /// 「チューナー」 in the right part of the input meter (`WorkspaceView::tuner`): while on,
    /// the telemetry's mic meter of the vocal track the input meter shows carries the pitch of
    /// its input (`MicMeter::pitch`). A meloet setting (settings.json), not part of the song,
    /// and not a step; also while counting in and recording.
    SetTuner {
        on: bool,
    },
    /// 「設定を書き出す…」 at the bottom of the settings window: the PC's save window, then
    /// the PC's settings go into that JSON file: all of them but the output and the input
    /// chosen, the latencies measured with them and the sound pack's fetch, with the plugin
    /// favorites and the person's effect presets. Recent songs are not in it.
    /// `StatusMessage::SettingsExported` or `SettingsNotExported`. Not a step.
    ExportSettings,
    /// 「設定を読み込む…」: the PC's open window; the settings of the file chosen take the
    /// place of those `ExportSettings` writes (the others stay) and are kept, places to look
    /// for plugins in that are new are scanned. `StatusMessage::SettingsImported`; a file
    /// that does not read as one: `SettingsUnreadable`, and nothing changes. Not a step.
    /// Nothing while counting in or recording.
    ImportSettings,
    /// The release of a drag of a border (the one under the arrange, the one between two lower
    /// bands, the left one of the right panel), or a double click on it (`size: None`): the
    /// sizes are kept in the settings, for every song, and the layout takes them as wishes
    /// (`LayoutView`; spec 3). A height is for an open lower band and a width for the right
    /// panel while one is open; each is brought up to the smallest of spec 3 and down to what
    /// fits the window now. Not a step; also while counting in and recording.
    SetBandSizes {
        sizes: Vec<BandSize>,
    },
    /// 「表示 ▸ コードの帯」 (`WorkspaceView::chords_lane`). A meloet setting, not a step.
    SetChordsLane {
        on: bool,
    },
    /// 「キーの一覧」: `key` in place of the default key of the operation `id`; `None` gives
    /// it back its default. Nothing when another id has `key` already, or past the limits
    /// (`SHORTCUTS_MAX`, `SHORTCUT_ID_MAX`, `SHORTCUT_KEY_MAX`). A meloet setting, not a step.
    SetShortcut {
        id: String,
        key: Option<String>,
    },
    /// 「すべてはじめに戻す」: every operation back to its default key.
    ResetShortcuts,
    /// 「スペクトル」 of the drawn view (`WorkspaceView::eq_spectrum`). Not a step; kept in the
    /// settings.
    SetEqSpectrum {
        on: bool,
    },
    /// 「選んだノート」 pressed in the piano roll while a right panel is in front of it (spec 3
    /// "Right panel in the piano roll"): every right panel folds to its rail heading at once,
    /// with the same closing work as folding each one. Nothing when none is open. Not a step.
    FoldRightPanels,
}
