use serde::{Deserialize, Serialize};

/// Screen → Rust: the intents of `Command::Ai`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AiCommand {
    /// 「AI とつなぐ」 in the advanced settings (`AiLinkView::on`): while on, meloet keeps a
    /// socket open inside the PC, usable only by the same user, through which an AI app reads
    /// the song and writes when asked (each write one step). Turning it off closes the socket
    /// and cuts the AI apps connected. A meloet setting (settings.json), not part of the song,
    /// and not a step.
    SetAiLink {
        on: bool,
    },
    /// 「AI に見せる」: core keeps what is selected now, with `note` (the spaces at the ends
    /// taken off, cut at `AI_NOTE_MAX` characters), for the AI link to read
    /// (`crate::ai_point`), in place of what it kept before; the status line says
    /// `StatusMessage::PointedForAi`. Not while the AI link is off. No step.
    PointForAi {
        note: String,
    },
    /// 「AI に見せるのをやめる」: what `PointForAi` kept goes. No step.
    ClearAiPoint,
    // The proposals of an AI (`crate::proposals`).
    /// The song is heard with `parts` (indexes of `ProposalView::parts`; the parts they
    /// need come along) of `proposal` in place of the song's (`ProposalsView::heard`), in
    /// place of what was heard before. Listening only: no step. Nothing for a proposal that
    /// is not there, while the proposals are stale, while counting in or recording.
    HearProposal {
        proposal: u32,
        parts: Vec<u32>,
    },
    /// 「今の曲」: the song as it is is heard, with the proposal still the one compared
    /// (`ProposalHeardView::then` false). Nothing when none is heard.
    HearProposalSong,
    /// The song is heard again, and no proposal is compared.
    EndHearProposal,
    /// 「えらんだ分を曲に入れる」: `parts` of `proposal` (with the parts they need) go into the
    /// song as one step (`StepName::AcceptProposal`); every proposal that waits is dropped
    /// then. Nothing with no part, for a proposal that is not there, while the proposals are
    /// stale, while counting in or recording; a frozen track's part refuses as its edits do.
    AcceptProposal {
        proposal: u32,
        parts: Vec<u32>,
    },
    /// 「ぜんぶやめる」 (`None`), or one proposal dropped. The song is as it was.
    DropProposals {
        proposal: Option<u32>,
    },
    // The AI help record (`crate::ai_help`). None is a step.
    /// 「AI の手伝いの記録…」: its box opens (`AiHelpView::record`).
    OpenAiRecord,
    CloseAiRecord,
    /// 「AI の使い方の申告も書く」 of the export dialog.
    SetAiNoteOnExport {
        on: bool,
    },
}
