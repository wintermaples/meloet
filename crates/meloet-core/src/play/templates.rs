//! Templates (docs/architecture.md 27-24), as the song sees them. Keeping and
//! deleting change only the PC's templates; adding a track from one and putting a chain into
//! a strip are one step each. Plugins are kept with the states the song has for them (the
//! state a window changed is the song's once the visit ends).

use meloet_model::mixer::StripId;
use meloet_model::templates::{add_track_from_template, free_slots, put_chain};
use meloet_model::{Song, TrackId};
use meloet_protocol::{StatusMessage, StripRef, TemplateFrom, TemplateKind};

use super::mixer::strip_id;
use super::{MAX_TRACKS, Play};
use crate::state::Effect;
use crate::templates::{Templates, name_of, of_chain, of_song, of_track};

impl Play {
    pub fn set_templates(&mut self, templates: Templates) {
        self.templates = templates;
    }

    pub fn templates(&self) -> &Templates {
        &self.templates
    }

    fn templates_changed(&self, effects: &mut Vec<Effect>) {
        effects.push(Effect::SaveTemplates(Box::new(self.templates.clone())));
    }

    /// `KeepTemplate`. Returns the notice.
    pub fn keep_template(
        &mut self,
        from: TemplateFrom,
        name: &str,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        let name = name_of(name)?;
        let (kind, song) = match from {
            TemplateFrom::Track { track } => (
                TemplateKind::Track,
                of_track(self.doc(), TrackId(track), self.names)?,
            ),
            TemplateFrom::Chain { strip } => (
                TemplateKind::Chain,
                of_chain(self.doc(), strip_id(strip), self.names)?,
            ),
            TemplateFrom::Song => (TemplateKind::Song, of_song(&self.song, self.names)),
        };
        self.templates.keep(name.clone(), kind, song);
        self.templates_changed(effects);
        Some(StatusMessage::TemplateKept { name })
    }

    /// `DeleteTemplate`.
    pub fn delete_template(&mut self, id: u32, effects: &mut Vec<Effect>) {
        if self.templates.remove(id) {
            self.templates_changed(effects);
        }
    }

    /// `AddTrackFromTemplate`: the new track is selected. Returns the notice.
    pub fn add_track_from(&mut self, id: u32, effects: &mut Vec<Effect>) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let track = self.templates.get(id)?.track()?.clone();
        if self.doc().tracks.len() >= MAX_TRACKS {
            return Some(StatusMessage::TooManyTracks);
        }
        let (e, made) = add_track_from_template(self.doc(), &track).ok()?;
        if self.refuses(&e) {
            return None;
        }
        let before = self.song.session.play_target.replace(made);
        let _made = self.apply(e, effects);
        self.selected_track_changed(before);
        None
    }

    /// `PutEffectChain`. Returns the notice.
    pub fn put_effect_chain(
        &mut self,
        id: u32,
        strip: StripRef,
        effects: &mut Vec<Effect>,
    ) -> Option<StatusMessage> {
        if self.busy() {
            return None;
        }
        let chain = self.templates.get(id)?.chain()?;
        let strip: StripId = strip_id(strip);
        let free = free_slots(self.doc(), strip)?;
        if free.len() < chain.len() {
            let effects = u32::try_from(chain.len()).unwrap_or(u32::MAX);
            return Some(StatusMessage::ChainDoesNotFit { effects });
        }
        let e = put_chain(self.doc(), strip, &chain).ok()?;
        let _made = self.apply(e, effects);
        None
    }

    /// The new song of `NewSongFromTemplate`: the template's, named as a new song is.
    /// `None` for no song template of that id.
    pub fn template_song(&self, id: u32) -> Option<Song> {
        let template = self.templates.get(id)?;
        if template.kind != TemplateKind::Song {
            return None;
        }
        let mut song = template.song.clone();
        song.doc.name = self.new_song().doc.name;
        Some(song)
    }
}

#[cfg(test)]
mod tests;
