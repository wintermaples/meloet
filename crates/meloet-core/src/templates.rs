//! Templates (docs/architecture.md 27-24): tracks, effect chains and songs kept
//! under a name in `templates.json` next to the settings. They belong to the PC, not to a
//! song: keeping or deleting one is no step.
//!
//! Each template is a small song, written with the song file's own shape
//! (`meloet_songfile`), so a plugin's state (base64), an SF2 preset and every field of a track
//! come back as they were kept. The file:
//! `{"version": 1, "templates": [{"name": "歌", "kind": "track", "song": {…a song file…}}]}`.
//! A track template is a song with that one track; a chain template a song whose one track
//! has the chain in its slots, from slot 1 on; a song template the song as
//! `meloet_model::templates::song_template` keeps it. A template that does not read (broken,
//! or of a newer song file) is left out, and written back as it was.

use std::path::Path;
use std::sync::Arc;

use meloet_model::mixer::{Insert, InsertId, StripId};
use meloet_model::templates::{chain_of, song_template, track_template};
use meloet_model::{Doc, Language, Song, Track, TrackId};
use meloet_protocol::{TEMPLATE_NAME_MAX, TemplateKind, TemplateView, TemplatesView};
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "templates.json";
pub(crate) const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub id: u32,
    pub name: String,
    pub kind: TemplateKind,
    /// As the module's comment says for each kind.
    pub song: Song,
}

impl Template {
    /// Of a track template, the track.
    pub fn track(&self) -> Option<&Arc<Track>> {
        (self.kind == TemplateKind::Track)
            .then(|| self.song.doc.tracks.first())
            .flatten()
    }

    /// Of a chain template, the effects in their order.
    pub fn chain(&self) -> Option<Vec<Insert>> {
        if self.kind != TemplateKind::Chain {
            return None;
        }
        let track = self.song.doc.tracks.first()?;
        chain_of(&self.song.doc, StripId::Track(track.id))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Templates {
    /// In the order they were kept.
    list: Vec<Template>,
    last_id: u32,
    /// The templates of the file this meloet does not read (of a newer song file …), as they
    /// were.
    other: Vec<serde_json::Value>,
}

/// A name as it is kept: without spaces at its ends, at most `TEMPLATE_NAME_MAX` characters.
/// `None` when nothing is left.
pub fn name_of(text: &str) -> Option<String> {
    let name: String = text.trim().chars().take(TEMPLATE_NAME_MAX).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// A song that is `doc`, its first track selected.
fn song_of(doc: Doc, language: Language) -> Song {
    let mut song = Song::new_in(language);
    song.session.play_target = doc.tracks.first().map(|t| t.id);
    song.doc = doc;
    song
}

/// The song a track template keeps of `track` of `doc`. `None` for a track not there.
pub fn of_track(doc: &Doc, track: TrackId, language: Language) -> Option<Song> {
    let kept = track_template(doc.track(track)?);
    let mut doc = song_template(doc);
    doc.tracks = vec![Arc::new(kept)];
    doc.folders = Vec::new();
    Some(song_of(
        meloet_model::templates::without_lost_marks(doc),
        language,
    ))
}

/// The song a chain template keeps of the effects of `strip` of `doc`. `None` for a strip
/// not there or with no effect.
pub fn of_chain(doc: &Doc, strip: StripId, language: Language) -> Option<Song> {
    let chain = chain_of(doc, strip).filter(|c| !c.is_empty())?;
    let mut doc = song_template(doc);
    let fresh = Doc::new_in(language);
    let mut track = Track::clone(fresh.tracks.first()?);
    track.channel = Default::default();
    // New ids: an effect of the master or a return would share its id with the one still
    // there.
    for (slot, mut insert) in chain.into_iter().enumerate() {
        insert.id = InsertId(doc.next_id);
        doc.next_id = doc.next_id.checked_add(1)?;
        *track.channel.inserts.get_mut(slot)? = Some(insert);
    }
    doc.tracks = vec![Arc::new(track)];
    doc.folders = Vec::new();
    Some(song_of(
        meloet_model::templates::without_lost_marks(doc),
        language,
    ))
}

/// The song a song template keeps of `song`.
pub fn of_song(song: &Song, language: Language) -> Song {
    let mut kept = song_of(song_template(&song.doc), language);
    kept.session.roll = song.session.roll;
    kept.session.monitor_fx = song.session.monitor_fx.clone();
    kept
}

impl Templates {
    pub fn get(&self, id: u32) -> Option<&Template> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn list(&self) -> &[Template] {
        &self.list
    }

    /// Keeps `song` under `name` (already [`name_of`]): at the end, or in the place of the
    /// template of that kind with that name, whose id it takes. Returns its id.
    pub fn keep(&mut self, name: String, kind: TemplateKind, song: Song) -> u32 {
        if let Some(there) = (self.list.iter_mut()).find(|t| t.kind == kind && t.name == name) {
            there.song = song;
            return there.id;
        }
        self.last_id += 1;
        let id = self.last_id;
        self.list.push(Template {
            id,
            name,
            kind,
            song,
        });
        id
    }

    /// Whether there was one of that id.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.list.len();
        self.list.retain(|t| t.id != id);
        self.list.len() != before
    }

    pub fn view(&self) -> TemplatesView {
        TemplatesView {
            list: (self.list.iter())
                .map(|t| TemplateView {
                    id: t.id,
                    name: t.name.clone(),
                    kind: t.kind,
                    effects: t.chain().map_or(0, |c| c.len().min(u8::MAX.into()) as u8),
                })
                .collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    #[serde(default)]
    templates: Vec<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct TemplateFile {
    name: String,
    kind: TemplateKind,
    song: serde_json::Value,
}

/// A missing, unreadable or broken file, or one of another version, has no templates. A file
/// there that does not read is copied beside it first ([`meloet_os::fs::read_or_keep`]).
pub fn load(dir: &Path) -> Templates {
    meloet_os::fs::read_or_keep(&dir.join(FILE_NAME), |text| {
        serde_json::from_str(text).ok().and_then(from_value)
    })
    .unwrap_or_default()
}

/// The file's content, `version` among it, as [`load`] reads it. `None` when it is not an
/// object of this version. A template with no name, or whose song does not read or has no
/// track where its kind needs one, is left out of the list, and written back as it was.
pub(crate) fn from_value(value: serde_json::Value) -> Option<Templates> {
    let disk = match serde_json::from_value::<OnDisk>(value) {
        Ok(disk) if disk.version == VERSION => disk,
        _ => return None,
    };
    let mut templates = Templates::default();
    for one in disk.templates {
        match template_of(&one) {
            Some((name, kind, song)) => {
                templates.keep(name, kind, song);
            }
            None => templates.other.push(one),
        }
    }
    Some(templates)
}

/// The name, the kind and the song of a template of the file, when this meloet reads them.
fn template_of(one: &serde_json::Value) -> Option<(String, TemplateKind, Song)> {
    let file = TemplateFile::deserialize(one).ok()?;
    let name = name_of(&file.name)?;
    let bytes = serde_json::to_vec(&file.song).ok()?;
    let song = meloet_songfile::decode(&bytes).ok()?;
    let fits = file.kind == TemplateKind::Song || song.doc.tracks.len() == 1;
    fits.then_some((name, file.kind, song))
}

/// The file's content, `version` among it.
pub(crate) fn to_value(templates: &Templates) -> std::io::Result<serde_json::Value> {
    let list = (templates.list.iter())
        .map(|t| {
            let song = serde_json::from_slice(&meloet_songfile::encode(&t.song))?;
            let file = TemplateFile {
                name: t.name.clone(),
                kind: t.kind,
                song,
            };
            serde_json::to_value(file)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(std::io::Error::other)?;
    let disk = OnDisk {
        version: VERSION,
        templates: [list, templates.other.clone()].concat(),
    };
    serde_json::to_value(disk).map_err(std::io::Error::other)
}

/// As the settings are written: a whole temporary file, synced, renamed over the old one,
/// and the folder synced.
pub fn save(dir: &Path, templates: &Templates) -> std::io::Result<()> {
    let mut text =
        serde_json::to_string_pretty(&to_value(templates)?).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::create_dir_all(dir)?;
    meloet_os::fs::write_whole(&dir.join(FILE_NAME), text.as_bytes())
}

#[cfg(test)]
mod tests;
