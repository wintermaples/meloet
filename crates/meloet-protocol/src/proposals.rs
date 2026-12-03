//! The AI's proposals (spec 3; docs/architecture.md 27-38). A
//! batch an AI sends as a proposal changes nothing: meloet keeps the song it would make, and
//! lists the **parts** it differs from the song in (the notes of one track, the mix of one
//! strip, the effects of one strip, the tempo …; `WorkspaceView::proposals`).
//!
//! The person hears the song with parts of a proposal in place of the song
//! (`AiCommand::HearProposal`; listening only, no step, nothing saved, the song and the export
//! never see it), and takes the parts they want as one step (`AiCommand::AcceptProposal`,
//! `StepName::AcceptProposal`). What is taken is what was heard with those parts, as far as
//! a part can be heard (`ProposalPartView::heard`).

use serde::{Deserialize, Serialize};

use crate::{MixLevelView, StripRef};

/// At most this many proposals wait at once.
pub const PROPOSALS_MAX: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ProposalPartKind {
    /// The clips of a keys track with their notes.
    Notes,
    /// The clips of a vocal track.
    Clips,
    /// The fader, the pan, the sends, the mute.
    Mix,
    /// The inserts and their values.
    Effects,
    /// The automation lanes.
    Automation,
    /// The instrument of a track.
    Sound,
    /// The name and the color of a track.
    Name,
    /// What else a track has.
    Rest,
    /// A track only the proposal has, whole.
    NewTrack,
    /// A track the proposal took out.
    RemovedTrack,
    /// The tempo and the meter.
    Tempo,
    Markers,
    /// What else the song has (the order of the tracks, the folders, the loop's range …).
    Other,
}

/// One part a proposal differs from the song in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProposalPartView {
    /// The strip it is of; `None`: the song. A track only the proposal has is named by the
    /// id it would get.
    pub strip: Option<StripRef>,
    pub kind: ProposalPartKind,
    /// The track's name as the proposal has it; empty for what is not a track.
    pub name: String,
    /// How many things the proposal has more, has not, and has in another form: notes
    /// (`Notes`), clips, inserts, lanes, markers; for `Mix`, `changed` counts the values.
    pub added: u32,
    pub removed: u32,
    pub changed: u32,
    /// The parts (indexes of `ProposalView::parts`) that go with this one: taking or
    /// hearing it takes them too.
    pub needs: Vec<u32>,
    /// `AiCommand::HearProposal` lets it be heard. `false`: it is only seen after it is taken
    /// (a new track, another instrument, a name …).
    pub heard: bool,
    /// Taken alone (with the parts it needs) it leaves the song as it is: all it holds names
    /// a thing of the proposal that another part brings (a send to a return of the proposal).
    /// Parts chosen together change the song unless every one of them is `empty`, and
    /// `AiCommand::AcceptProposal` with only such parts does nothing.
    pub empty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProposalView {
    /// Names it in the commands; never given twice while meloet runs.
    pub id: u32,
    /// Never empty.
    pub parts: Vec<ProposalPartView>,
}

/// A proposal is being heard in place of the song. It ends with `AiCommand::EndHearProposal`,
/// `Back`, `AcceptProposal`, `DropProposals` of it, another listen-only state, a new audio
/// stream, and when the song changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProposalHeardView {
    pub id: u32,
    /// The parts heard (indexes of `ProposalView::parts`): those asked for, with the parts
    /// they need, that can be heard.
    pub parts: Vec<u32>,
    /// The proposal is heard (`false`: 「今の曲」, the song as it is, with the proposal still
    /// the one compared).
    pub then: bool,
    /// Effects of the proposal that the song does not have: they cannot be heard.
    pub lost: u32,
    /// The two at the same loudness, as for a mix heard (`MixListenView::level`;
    /// `MixerCommand::SetListenMixMatch` and `MeasureListenMix` set it here too). `louder_db`: the
    /// proposal against the song.
    pub level: MixLevelView,
}

/// The proposals that wait (`WorkspaceView::proposals`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProposalsView {
    /// In the order they came; never empty, at most `PROPOSALS_MAX`.
    pub list: Vec<ProposalView>,
    /// The song is not the one the proposals were made from any more (a step was made or
    /// undone since): they cannot be heard or taken until it is again (undo or redo back to
    /// it). Another song drops them.
    pub stale: bool,
    pub heard: Option<ProposalHeardView>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AiCommand, BarSpan, Command, MixLevelState, MixMatchOver, StepName};

    fn both_ways<T>(value: T, json: serde_json::Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&value).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), value);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Ai(AiCommand::HearProposal {
                proposal: 2,
                parts: vec![0, 3],
            }),
            json!({"type": "hearProposal", "proposal": 2, "parts": [0, 3]}),
        );
        both_ways(
            Command::Ai(AiCommand::HearProposalSong),
            json!({"type": "hearProposalSong"}),
        );
        both_ways(
            Command::Ai(AiCommand::EndHearProposal),
            json!({"type": "endHearProposal"}),
        );
        both_ways(
            Command::Ai(AiCommand::AcceptProposal {
                proposal: 2,
                parts: vec![1],
            }),
            json!({"type": "acceptProposal", "proposal": 2, "parts": [1]}),
        );
        both_ways(
            Command::Ai(AiCommand::DropProposals { proposal: None }),
            json!({"type": "dropProposals", "proposal": null}),
        );
        both_ways(
            Command::Ai(AiCommand::DropProposals { proposal: Some(1) }),
            json!({"type": "dropProposals", "proposal": 1}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            ProposalsView {
                list: vec![ProposalView {
                    id: 1,
                    parts: vec![
                        ProposalPartView {
                            strip: Some(StripRef::Track { id: 3 }),
                            kind: ProposalPartKind::Notes,
                            name: "ベース".into(),
                            added: 24,
                            removed: 0,
                            changed: 0,
                            needs: vec![],
                            heard: true,
                            empty: false,
                        },
                        ProposalPartView {
                            strip: None,
                            kind: ProposalPartKind::Tempo,
                            name: String::new(),
                            added: 0,
                            removed: 0,
                            changed: 0,
                            needs: vec![0],
                            heard: true,
                            empty: true,
                        },
                    ],
                }],
                stale: false,
                heard: Some(ProposalHeardView {
                    id: 1,
                    parts: vec![0],
                    then: true,
                    lost: 1,
                    level: MixLevelView {
                        matched: true,
                        over: MixMatchOver::Here,
                        bars: Some(BarSpan { from: 9, to: 17 }),
                        louder_db: Some(1.5),
                        state: MixLevelState::Measured,
                    },
                }),
            },
            json!({
                "list": [{"id": 1, "parts": [
                    {"strip": {"kind": "track", "id": 3}, "kind": "notes", "name": "ベース",
                     "added": 24, "removed": 0, "changed": 0, "needs": [], "heard": true,
                     "empty": false},
                    {"strip": null, "kind": "tempo", "name": "",
                     "added": 0, "removed": 0, "changed": 0, "needs": [0], "heard": true,
                     "empty": true},
                ]}],
                "stale": false,
                "heard": {"id": 1, "parts": [0], "then": true, "lost": 1,
                          "level": {"matched": true, "over": {"kind": "here"},
                                    "bars": {"from": 9, "to": 17}, "louderDb": 1.5,
                                    "state": {"kind": "measured"}}},
            }),
        );
    }

    #[test]
    fn the_step_name() {
        both_ways(
            StepName::AcceptProposal { count: 2 },
            json!({"kind": "acceptProposal", "count": 2}),
        );
        assert!(StepName::every_kind().contains(&StepName::AcceptProposal { count: 2 }));
    }

    /// Writes `ui/src/bridge/generated/r14ai3.ts`.
    #[test]
    fn export_proposal_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("r14ai3.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** At most this many proposals of an AI wait at once. */\n\
                 export const PROPOSALS_MAX = {PROPOSALS_MAX};\n",
            ),
        )
        .unwrap();
    }
}
