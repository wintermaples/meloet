//! 「箱に詰める」 (「箱詰めと「鳴る保険」」; docs/architecture.md 27-36): one new
//! folder with the song file, its audio, the SF2 and SFZ files it uses, and the baked sound
//! of each keys track with a plugin, which the song file names as sounds that
//! came in a pack (`Baked::insured`). On a PC without one of those plugins the track sounds
//! from its baked sound, and the SF2 and SFZ files that PC does not have are added from the
//! folder when the song is opened.
//!
//! The rules make the plan ([`PackPlan`]); a job of the export renders the baked sounds of the
//! tracks whose plugins render here, each alone as 「トラックごと」 renders a track, all from
//! one start; the service finds the files to copy ([`crate::export::pack::folder_out`]); the
//! job's thread puts the renderings in as they are (32-bit floats at the rate the audio runs
//! at, as 「フリーズ」 does) and writes the song file last ([`crate::export::pack::song_bytes`]),
//! with the states the plugins said when the job began, as a save writes them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::freeze::{bake_span, sound_doc, sound_track};
use meloet_model::{Baked, Doc, InstrumentRef, Language, Song, TickRange, TrackId};
use meloet_protocol::ExportPackView;

use super::free_name;

/// The folders of the pack the SF2 and the SFZ files go into.
pub const SF2_DIR: &str = "SF2";
pub const SFZ_DIR: &str = "SFZ";

/// What the rules made of a pack of the song as it is now (`Scene::pack`).
#[derive(Debug, Clone, PartialEq)]
pub struct PackPlan {
    /// The song as the pack writes it, but for the baked sounds rendered for it: its baked
    /// sounds are those of frozen tracks that are not rendered, and the ones copied, marked
    /// as having come in a pack.
    pub song: Song,
    /// The keys tracks with a plugin whose baked sounds are rendered, in the order of the song.
    pub renders: Vec<TrackId>,
    /// Keys tracks with a plugin whose plugins cannot render here, and whose baked sound the
    /// song has: it is copied.
    pub copies: u32,
    /// Keys tracks with a plugin that get no baked sound.
    pub unbaked: u32,
    /// The SF2 and SFZ files the song uses that this PC has.
    pub sounds: u32,
}

impl PackPlan {
    /// `copies`: the baked sounds the song has of the tracks of the plan that cannot render,
    /// copied as they are.
    pub fn new(song: &Song, renders: Vec<TrackId>, copies: Vec<Baked>, unbaked: u32) -> PackPlan {
        let doc = &song.doc;
        let mut out = song.clone();
        let copied: Vec<TrackId> = copies.iter().map(|b| b.track).collect();
        out.session.baked = (song.session.baked.iter())
            .filter(|b| doc.is_frozen(b.track) && !renders.contains(&b.track))
            .filter(|b| !copied.contains(&b.track))
            .cloned()
            .chain(copies.into_iter().map(|b| Baked { insured: true, ..b }))
            .collect();
        PackPlan {
            song: out,
            renders,
            copies: copied.len() as u32,
            unbaked,
            sounds: 0,
        }
    }

    /// From the start of the first clip of the tracks rendered to the end of their last:
    /// what every rendering covers, before its tail. `None`: nothing is rendered.
    pub fn span(&self) -> Option<TickRange> {
        let doc = &self.song.doc;
        let spans = self.renders.iter().filter_map(|t| bake_span(doc, *t));
        let (start, end) = spans.fold(None, |all: Option<(u64, u64)>, s| {
            Some(match all {
                Some((a, b)) => (a.min(s.start()), b.max(s.end())),
                None => (s.start(), s.end()),
            })
        })?;
        TickRange::new(start, end)
    }

    /// `ExportDialogView::pack`.
    pub fn view(&self) -> ExportPackView {
        let audio = meloet_songfile::saved_audio(&self.song).len() as u32;
        ExportPackView {
            audio: audio - self.copies.min(audio),
            sounds: self.sounds,
            baked: self.renders.len() as u32 + self.copies,
            unbaked: self.unbaked,
        }
    }
}

/// The SF2 files, then the SFZ files, the tracks of `doc` play, each once, in the order of
/// the tracks.
pub fn sound_files(doc: &Doc) -> (Vec<String>, Vec<String>) {
    let (mut sf2, mut sfz): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for t in &doc.tracks {
        let (list, file) = match &t.instrument {
            InstrumentRef::Sf2(s) => (&mut sf2, &*s.file),
            InstrumentRef::Sfz(s) => (&mut sfz, &*s.file),
            _ => continue,
        };
        if !list.iter().any(|f| f == file) {
            list.push(file.to_owned());
        }
    }
    (sf2, sfz)
}

/// What the job of a pack renders: the tracks of `renders` as their baked sounds are made of
/// them ([`sound_track`]), with the returns muted and a master that does nothing. `None` for a
/// song with no track.
pub fn render_doc(doc: &Doc, renders: &[TrackId]) -> Option<Doc> {
    let any = (renders.first().copied()).or_else(|| doc.tracks.first().map(|t| t.id))?;
    let mut out = sound_doc(doc, any)?;
    out.tracks = (renders.iter())
        .filter_map(|t| doc.track(*t))
        .map(|t| Arc::new(sound_track(t)))
        .collect();
    Some(out)
}

/// The name of the pack's folder at first: 「はじめての曲（箱詰め）」.
pub fn folder_name(song: &str, language: Language) -> String {
    let name = format!("{song}{}", suffix(language));
    let name = free_name(&name, "x", &[]);
    name.strip_suffix(".x").unwrap_or(&name).to_owned()
}

fn suffix(language: Language) -> &'static str {
    match language {
        Language::Ja => "（箱詰め）",
        Language::En => " (packed)",
    }
}

/// The names of the baked sounds rendered for `renders`, in its order: 「ピアノ（箱詰め）.wav」,
/// none the name of an audio file the song keeps.
pub fn render_names(song: &Song, renders: &[TrackId], language: Language) -> Vec<String> {
    let mut taken: Vec<String> = (meloet_songfile::saved_audio(song).iter())
        .map(|a| a.file.clone())
        .collect();
    let mut names = Vec::new();
    for track in renders {
        let name = song.doc.track(*track).map_or("", |t| t.name.as_str());
        let file = free_name(&format!("{name}{}", suffix(language)), "wav", &taken);
        taken.push(file.clone());
        names.push(file);
    }
    names
}

/// One baked sound rendered for a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRender {
    pub track: TrackId,
    /// Its file in the folder's 「音」.
    pub file: String,
}

/// What 「書き出す」 of a pack asks the service (`ExportAsk::FinishPack`).
#[derive(Debug, Clone, PartialEq)]
pub struct PackAsk {
    /// [`PackPlan::song`].
    pub song: Song,
    /// In the order of the renderings.
    pub renders: Vec<PackRender>,
    /// The tick every rendering starts at.
    pub start: u64,
    pub language: Language,
    /// The folder has files, and the person said to write into it.
    pub into_files: bool,
}

/// The song file of a pack, which the job's thread writes last.
#[derive(Debug, Clone, PartialEq)]
pub struct PackSong {
    pub song: Song,
    /// Its place in the folder: 「はじめての曲.meloet」.
    pub file: String,
    pub renders: Vec<PackRender>,
    pub start: u64,
}

/// Where the SFZ file of a pack's copy is: its folder holds the note of meloet's copy.
pub fn sfz_in(folder: &Path) -> Option<PathBuf> {
    meloet_soundfiles::sfzstore::sfz_of_copy(folder)
}
