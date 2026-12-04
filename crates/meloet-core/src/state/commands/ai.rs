use meloet_protocol::AiCommand;

use super::*;

impl Model {
    pub(super) fn ai_command(&mut self, command: AiCommand, effects: &mut Vec<Effect>) {
        match command {
            AiCommand::SetAiLink { on } => {
                if self.ai.set(on) {
                    effects.push(Effect::SaveSettings(self.settings()));
                    effects.push(Effect::AiLink(on));
                }
            }
            AiCommand::HearProposal { proposal, parts } => {
                self.play.hear_proposal(proposal, &parts, effects);
            }
            AiCommand::HearProposalSong => self.play.hear_proposal_song(),
            AiCommand::EndHearProposal => {
                self.play.end_hear_proposal();
            }
            AiCommand::AcceptProposal { proposal, parts } => {
                // The one place where parts of an AI's proposal become a step (made as the
                // AI link's, inside). What comes back names the proposal, the parts and the
                // song before the step.
                let _taken = self.play.accept_proposal(proposal, &parts, effects);
            }
            AiCommand::DropProposals { proposal } => self.play.drop_proposals(proposal),
            AiCommand::OpenAiRecord => self.open_ai_record(),
            AiCommand::CloseAiRecord => self.close_ai_record(),
            AiCommand::SetAiNoteOnExport { on } => self.set_ai_note_on_export(on),
            AiCommand::PointForAi { note } => self.point_for_ai(&note),
            AiCommand::ClearAiPoint => self.clear_ai_point(),
        }
    }
}
