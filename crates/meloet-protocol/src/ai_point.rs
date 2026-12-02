//! 「AI に見せる」 (docs/architecture.md 27-39): the person points at what is
//! selected, so that their AI app can read it (the AI link's `get_pointed`) and they can
//! write "this part" there. `AiCommand::PointForAi` makes core keep, as they are at that moment,
//! the selected track, clips and notes, what the parameters panel shows, the play line, the
//! loop and the newest steps, with a short note the person typed. Only the latest point is
//! kept; it goes when another song takes the place of this one, when meloet ends, and with
//! `AiCommand::ClearAiPoint`. None of it is a step, and none of it is saved.

use serde::{Deserialize, Serialize};

/// The note: at most this many characters.
pub const AI_NOTE_MAX: usize = 200;

/// `WorkspaceView::ai_point`: something is shown to the AI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AiPointView {
    /// As kept: the spaces at the ends taken off; may be empty.
    pub note: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{AiCommand, Command, StatusMessage};

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_shapes() {
        both_ways(
            Command::Ai(AiCommand::PointForAi {
                note: "ここを跳ねさせて".into(),
            }),
            json!({"type": "pointForAi", "note": "ここを跳ねさせて"}),
        );
        both_ways(
            Command::Ai(AiCommand::ClearAiPoint),
            json!({"type": "clearAiPoint"}),
        );
        both_ways(AiPointView { note: "".into() }, json!({"note": ""}));
        both_ways(StatusMessage::PointedForAi, json!({"id": "pointedForAi"}));
    }
}
