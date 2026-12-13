use serde::{Deserialize, Serialize};

use crate::PluginSlotRef;

/// Screen → Rust: the intents of `Command::Plugins`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PluginsCommand {
    /// "もう一度スキャン" (right of the shelf's heading 「あとから入れたもの」, and under the plugin
    /// places): every bundle of every place is looked at again, the plugins that stopped a
    /// scan before included (user); the scan at start passes those over.
    /// `RetryStoppedPlugin` tries one of them again.
    /// While it runs, `PluginsView::scan` counts; does nothing while a counted scan runs.
    RescanPlugins,
    /// "もう一度ためす" on a row of the dialog 「スキャンで止まったプラグイン」: that one plugin
    /// (or that whole bundle) is scanned again. `path` and `id` are `StoppedPluginView::path`
    /// and `StoppedPluginView::id`. The row is `retrying` until it is done; then it is gone
    /// (the plugin is in the shelf) or back as it was, and the status line says
    /// `ScanRetryAdded` or `ScanRetryStopped`.
    RetryStoppedPlugin { path: String, id: Option<String> },
    /// "場所を足す…": Rust shows the PC's window for choosing a folder. The folder joins
    /// `PluginsView::places` and it alone is scanned. Cancelling the window, or choosing a
    /// folder that is in the list already, changes nothing.
    AddPluginPlace,
    /// "外す" on a place the person added (`PluginPlaceView::added`); `path` is
    /// `PluginPlaceView::path`. Its plugins leave the shelf. A usual place stays.
    RemovePluginPlace { path: String },
    /// "止まった 4 個を見る": puts up the dialog 「スキャンで止まったプラグイン」
    /// (`PluginsView::stopped_open`).
    OpenScanStopped,
    /// "閉じる" and Esc on that dialog.
    CloseScanStopped,
    /// "プラグインの場所…" on that dialog: closes it and opens the sound settings with the
    /// advanced part and 「プラグインの場所」 unfolded.
    OpenPluginPlaces,
    /// The ▾ of 「プラグインの場所」 in the advanced part of the sound settings.
    TogglePluginPlaces,
    /// "もう一度読みこむ" for a plugin that stopped (spec 6 「プラグインが止まった」): its host
    /// process is started again and the plugin gets back the state it had. Not used before
    /// plugins can be put on a track.
    ReloadPlugin { slot: PluginSlotRef },
    /// "外す" for a plugin that stopped: takes it out of its slot, as one step. Not used before
    /// plugins can be put on a track.
    RemovePlugin { slot: PluginSlotRef },
    /// "＋1" on a plugin's row, then one of its formats: the row uses `key`
    /// (`PluginFormatView::key`) from now on. A meloet setting. What the song already holds
    /// stays in the format it was put in with. A key no row has does nothing.
    UsePluginFormat { key: String },
    /// 「窓をひらく」, 「窓を前に出す」, and a row of the list above 「窓 N」: the plugin's own
    /// window opens, or comes to the front when it is open already (`WindowsView::list`).
    /// `None`: of the plugin the shelf auditions (`ShelfView::selected_sound`), which sits in
    /// no slot of the song yet; nothing while it is still read or when the row is no plugin.
    /// `Some`: of a plugin of the song; nothing for a slot that holds no plugin, one that is
    /// not `PluginState::Ready`, or one whose `PluginWindowKind` is not `Opens`.
    ///
    /// When the window is not up 0.2 s later, the status line says
    /// `StatusMessage::PluginWindowOpening` until it is; when it is up and does not fit the
    /// screen, `StatusMessage::PluginWindowLarge`.
    ///
    /// What was changed in the window becomes one step when the person comes back to meloet
    /// (the window closed, or another window got the keys), if the plugin's state differs
    /// from the one it had when the window got the keys (spec 3, Y15). Nothing of that is
    /// in the contract: `SongView::undo_count` goes up by one.
    OpenPluginWindow { slot: Option<PluginSlotRef> },
    /// Closes the window of the plugin at `slot` (`PluginWindowView::slot`), as its own close
    /// button does: what was changed in it becomes a step first. Nothing when it has no
    /// window open. No part of the screen sends this (user: a window is closed
    /// with its own button, and when its plugin leaves the song).
    ClosePluginWindow { slot: Option<PluginSlotRef> },
    /// 「ぜんぶ前に出す」 at the bottom of the list above 「窓 N」: every window of
    /// `WindowsView::list` comes in front of meloet's window, in the order of the list.
    RaisePluginWindows,
    // Plugins kept with their settings as favorites (`LibraryView::favorites`).
    // They belong to the PC, not to the song: none of these is a step, and each works while
    // counting in and recording.
    /// 「残す」 of 「設定ごとお気に入りに…」 (the right-click menu of a plugin in an insert
    /// slot or an instrument slot): the plugin is asked for its whole state, which is kept
    /// as a favorite of the role of the slot with `name` (the spaces at its ends taken off,
    /// at most `PLUGIN_FAVORITE_NAME_MAX` characters) under `category` (`None`:
    /// 「カテゴリなし」; a name not made yet makes it), then
    /// `StatusMessage::PluginFavoriteKept`. A plugin that cannot say (not loaded, stopped)
    /// is kept with the state the song has for it. Nothing for a slot that holds no plugin
    /// or a name that is no name.
    KeepPluginFavorite {
        slot: PluginSlotRef,
        name: String,
        category: Option<String>,
    },
    /// A favorite's row of the shelf, as `ShelfSelectSound` (the instruments) or
    /// `ShelfChooseEffect` (the effects) does with its plugin: the plugin is loaded and has
    /// the kept state before it sounds; `ShelfView::picked_favorite` names the row while it
    /// is the chosen one. Enter then makes the track, replaces the instrument or fills the
    /// slot as for a plugin. Nothing for one this PC does not have
    /// (`PluginFavoriteView::there`) or of the list the shelf does not choose from now.
    ShelfChooseFavorite { id: u32 },
    /// 「名前を変える」 of a favorite's row, `name` as for `KeepPluginFavorite`.
    RenamePluginFavorite { id: u32, name: String },
    /// 「カテゴリを変える ▸」 of a favorite's row: `None` is 「カテゴリなし」, a name not made
    /// yet makes it. A category left with no favorite is gone.
    SetPluginFavoriteCategory { id: u32, category: Option<String> },
    /// 「消す」 of a favorite's row.
    DeletePluginFavorite { id: u32 },
    /// 「カテゴリの名前を変える」 of a category heading of the shelf's 「お気に入り」 (not
    /// 「カテゴリなし」): `to` as a category of `KeepPluginFavorite`. A name another category
    /// has joins the two, the favorites of `from` going to the end of that one. Nothing for
    /// a name that is no name, the name it has, or a category that is not there. Not a
    /// step; works while counting in and recording.
    RenamePluginFavoriteCategory { from: String, to: String },
    /// The screen's answer to `Event::PluginDrop`: where the pointer was over the window
    /// right after the MIDI file was let go of. `drop` is that event's; an answer to another
    /// drop, or one that comes after the drop is let go (`PLUGIN_DROP_KEEP_US` after the
    /// plugin said it), does nothing, and a drop is answered once. `track`: the keys track
    /// under the pointer, `None` elsewhere. `tick`: under the pointer (0 when not over the
    /// arrange); the notes go from the head of its bar. On a keys track they go in as one
    /// new clip, every note of the file in it; elsewhere, on a vocal track, or where a clip of
    /// that track is in the way, as a MIDI file dropped on the window (`SongCommand::ImportMidi`:
    /// new keys tracks). Never with the file's tempo and meter, and never asking about them.
    /// One step 「MIDI を読みこむ」, the clips made selected, `StatusMessage::MidiImported`
    /// (or why nothing went in). Nothing for a track that is gone, for two or more MIDI files
    /// at once, or while counting in or recording.
    PlacePluginDrop {
        drop: u32,
        track: Option<u32>,
        tick: u64,
    },
    // The startup commands (`PluginsView::startup_commands`). They are settings of the PC,
    // not of the song: none of these is a step. `line`, `wine` and `wait_s` are those of
    // `StartupCommandView`.
    /// A startup command joins the end of the list with an id of its own.
    AddStartupCommand {
        line: String,
        wine: bool,
        wait_s: u32,
    },
    /// The startup command `id` takes these values. Nothing for an id the list does not have.
    SetStartupCommand {
        id: u32,
        line: String,
        wine: bool,
        wait_s: u32,
    },
    /// The startup command `id` leaves the list. Nothing for an id the list does not have.
    RemoveStartupCommand { id: u32 },
    /// Starts the startup command `id` now when it is not running, so that a command can be
    /// tried without starting meloet again. Nothing for an id the list does not have.
    RunStartupCommand { id: u32 },
}
