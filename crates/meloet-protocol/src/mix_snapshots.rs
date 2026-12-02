//! Mix snapshots, and hearing an old mix (spec 3; docs/architecture.md
//! 27-18). A **mix** is what the faders, the pans, the sends and the effects of the strips are
//! set to (the table is in docs/spec/7-readings.md, A-33 M10). A song keeps mixes under a name
//! (`SongView::mix_snapshots`), and every step of the history has the mix the song had after it.
//!
//! 「ミックスだけこの時にして聞く」 (`MixerCommand::ListenMix`) hears the song as it is now with one of
//! those mixes: listening only, no step, nothing saved, the song and the export never see it
//! (`WorkspaceView::mix_listen`). 「この時のミックスにする」 (`MixerCommand::ApplyMix`) makes it the
//! song's, as one step, and what it makes is what was heard.

use serde::{Deserialize, Serialize};

/// A song holds at most this many snapshots.
pub const MIX_SNAPSHOTS_MAX: usize = 32;
/// A snapshot's name has at most this many characters (after the spaces at its ends are taken
/// off).
pub const MIX_SNAPSHOT_NAME_MAX: usize = 64;

/// Which mix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MixFrom {
    /// The mix the song had after row `index` of the history band; `step` is the row's
    /// `HistoryRow::step`: when row `index` is another step by now, it names nothing.
    Step { index: u32, step: u64 },
    /// The snapshot of that name.
    Snapshot { name: String },
}

/// A snapshot as the menu at the head of the mixer band lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MixSnapshotView {
    pub name: String,
    /// Hearing it would change nothing: `MixerCommand::ApplyMix` of it would make no step.
    pub as_now: bool,
}

/// A mix is being heard in place of the song's (`WorkspaceView::mix_listen`). It ends with
/// `MixerCommand::EndListenMix`, `MixerCommand::ApplyMix`, `Back`, another song, when the
/// song's own mix changes (a fader moved, a step undone that had moved one), and when what
/// `from` names is gone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MixListenView {
    pub from: MixFrom,
    /// 「この時」 is heard (`false`: 「今」, the song's own mix, with the box still open).
    pub then: bool,
    /// How many strips sound different with the mix; 0: it is the song's mix as it is now.
    pub strips: u32,
    /// Effects of the song that the mix did not have: they are heard passed by (「とばす」).
    pub passed: u32,
    /// Effects the mix had that the song does not have now: they cannot be heard.
    pub lost: u32,
    /// Its loudness against the song's own mix (`mix_match`).
    pub level: crate::MixLevelView,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Command, MixerCommand, StepName, StripRef};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Mixer(MixerCommand::SaveMixSnapshot {
                name: "サビ前".into(),
                overwrite: false,
            }),
            json!({"type": "saveMixSnapshot", "name": "サビ前", "overwrite": false}),
        );
        both_ways(
            Command::Mixer(MixerCommand::DeleteMixSnapshot { name: "a".into() }),
            json!({"type": "deleteMixSnapshot", "name": "a"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::RenameMixSnapshot {
                name: "a".into(),
                to: "b".into(),
            }),
            json!({"type": "renameMixSnapshot", "name": "a", "to": "b"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::ListenMix {
                from: MixFrom::Step {
                    index: 11,
                    step: 42,
                },
            }),
            json!({"type": "listenMix", "from": {"kind": "step", "index": 11, "step": 42}}),
        );
        both_ways(
            Command::Mixer(MixerCommand::SetListenMixThen { then: false }),
            json!({"type": "setListenMixThen", "then": false}),
        );
        both_ways(
            Command::Mixer(MixerCommand::EndListenMix),
            json!({"type": "endListenMix"}),
        );
        both_ways(
            Command::Mixer(MixerCommand::ApplyMix {
                from: MixFrom::Snapshot { name: "a".into() },
                strip: None,
            }),
            json!({"type": "applyMix", "from": {"kind": "snapshot", "name": "a"}, "strip": null}),
        );
        both_ways(
            Command::Mixer(MixerCommand::ApplyMix {
                from: MixFrom::Step { index: 3, step: 9 },
                strip: Some(StripRef::Track { id: 2 }),
            }),
            json!({
                "type": "applyMix", "from": {"kind": "step", "index": 3, "step": 9},
                "strip": {"kind": "track", "id": 2},
            }),
        );
    }

    #[test]
    fn the_views_and_the_steps() {
        both_ways(
            MixSnapshotView {
                name: "サビ前".into(),
                as_now: true,
            },
            json!({"name": "サビ前", "asNow": true}),
        );
        both_ways(
            MixListenView {
                from: MixFrom::Step {
                    index: 11,
                    step: 42,
                },
                then: true,
                strips: 3,
                passed: 1,
                lost: 2,
                level: crate::MixLevelView {
                    matched: false,
                    over: crate::MixMatchOver::Here,
                    bars: None,
                    louder_db: None,
                    state: crate::MixLevelState::Idle,
                },
            },
            json!({
                "from": {"kind": "step", "index": 11, "step": 42},
                "then": true, "strips": 3, "passed": 1, "lost": 2,
                "level": {
                    "matched": false, "over": {"kind": "here"}, "bars": null, "louderDb": null,
                    "state": {"kind": "idle"},
                },
            }),
        );
        for (name, kind) in [
            (StepName::SaveMixSnapshot, "saveMixSnapshot"),
            (StepName::DeleteMixSnapshot, "deleteMixSnapshot"),
            (StepName::RenameMixSnapshot, "renameMixSnapshot"),
            (StepName::ApplyMix, "applyMix"),
        ] {
            both_ways(name.clone(), json!({ "kind": kind }));
            assert!(StepName::every_kind().contains(&name));
        }
        assert_eq!(
            MIX_SNAPSHOTS_MAX,
            meloet_model::mix_snapshots::MAX_MIX_SNAPSHOTS
        );
        assert_eq!(
            MIX_SNAPSHOT_NAME_MAX,
            meloet_model::mix_snapshots::MAX_NAME_CHARS
        );
    }
}
