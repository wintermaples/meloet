//! 「AI に見せる」 (round 14 AI4): what is selected now, for [`crate::ai_point::AiPointed`].

use meloet_protocol::{PluginSlotRef, SelectedParams};

use super::Play;
use super::mixer::strip_id;
use crate::ai_point::{
    AI_POINT_NOTES, AI_POINT_STEPS, AiPointed, AiPointedClip, AiPointedNote, AiPointedNotes,
    AiPointedParams,
};

impl Play {
    /// What is selected, the play line, the loop and the newest steps; `changed_since` and
    /// `seconds_ago` are left at nothing.
    pub fn ai_pointed(&self, note: String) -> AiPointed {
        let doc = self.doc();
        let clips = (doc.tracks.iter())
            .flat_map(|t| t.clips.iter().map(move |c| (t.id, c)))
            .filter(|(_, c)| self.clips_sel.contains(&c.id))
            .map(|(track, c)| AiPointedClip {
                clip: c.id,
                track,
                start: c.start,
                end: c.end,
            })
            .collect();
        let done = self.history_view().current;
        AiPointed {
            note,
            track: self.song.session.play_target,
            clips,
            notes: self.pointed_notes(),
            params: self.pointed_params(),
            position: self.play_line(),
            loop_range: doc.loop_range,
            loop_on: self.song.session.loop_on,
            steps: self.history_rows(done.saturating_sub(AI_POINT_STEPS as u32 - 1), done),
            changed_since: false,
            seconds_ago: 0,
        }
    }

    fn pointed_notes(&self) -> Option<AiPointedNotes> {
        let sel = &self.note_sel.notes;
        if sel.is_empty() {
            return None;
        }
        let clip = self.shown()?;
        let shown = clip.active_take();
        let zero = clip.zero(shown);
        let notes = (sel.iter().take(AI_POINT_NOTES))
            .filter_map(|&index| {
                let n = shown.take.notes.get(index as usize)?;
                Some(AiPointedNote {
                    index,
                    start: zero + n.start as i64,
                    length: n.length,
                    key: n.key,
                    velocity: n.velocity,
                })
            })
            .collect();
        Some(AiPointedNotes {
            clip: clip.id,
            take: shown.take.id,
            total: sel.len(),
            notes,
        })
    }

    fn pointed_params(&self) -> Option<AiPointedParams> {
        match self.params_view().selected? {
            SelectedParams::Builtin(s) => {
                let kind = (self.doc())
                    .insert(strip_id(s.insert.strip), usize::from(s.insert.slot))
                    .and_then(|i| i.kind());
                let param = kind.zip(s.row).and_then(|(kind, row)| {
                    let spec = kind.params().get(row as usize)?;
                    Some(spec.name.to_owned())
                });
                Some(AiPointedParams {
                    slot: PluginSlotRef::Insert { insert: s.insert },
                    effect: kind,
                    row: s.row,
                    param,
                })
            }
            SelectedParams::Plugin(p) => Some(AiPointedParams {
                slot: p.slot,
                effect: None,
                row: p.row,
                param: None,
            }),
            SelectedParams::Sound(s) => Some(AiPointedParams {
                slot: PluginSlotRef::Instrument { track: s.track },
                effect: None,
                row: None,
                param: None,
            }),
            SelectedParams::Clip(_) => None,
        }
    }
}
