//! 「箱に詰める」 (round 14 X7, 「箱詰めと「鳴る保険」」; docs/architecture.md 27-36): one new
//! folder with the song file, its audio, the SF2 and SFZ files it uses, and the baked sound
//! (round 14 M7) of each keys track with a plugin, which the song file names as sounds that
//! came in a pack (`Baked::insured`). On a PC without one of those plugins the track sounds
//! from its baked sound, and the SF2 and SFZ files that PC does not have are added from the
//! folder when the song is opened.
//!
//! The rules make the plan ([`PackPlan`]); a job of the export renders the baked sounds of the
//! tracks whose plugins render here, each alone as 「トラックごと」 renders a track, all from
//! one start; the service finds the files to copy ([`folder_out`]); the job's thread puts the
//! renderings in as they are (32-bit floats at the rate the audio runs at, as M7 bakes them)
//! and writes the song file last ([`song_bytes`]), with the states the plugins said when the
//! job began, as a save writes them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::freeze::{bake_span, baked_audio_id, sound_doc, sound_track};
use meloet_model::{
    AudioSource, Baked, Doc, InstrumentRef, Language, PluginPlace, Song, TickRange, TrackId,
};
use meloet_protocol::ExportPackView;

use super::job::{FolderOut, free_name};
use super::outfolder::FolderFile;
use crate::audiofiles::SONG_AUDIO;
use crate::play::freeze::bake_key;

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
        let audio = crate::songfile::saved_audio(&self.song).len() as u32;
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
    let mut taken: Vec<String> = (crate::songfile::saved_audio(song).iter())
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

/// What a rendering put into the folder is, as read back from its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderedFile {
    pub frames: u64,
    pub sample_rate: u32,
    pub channels: u8,
    pub bits: u8,
}

/// Where the service finds the files of a pack.
pub struct Finding<'a> {
    /// An audio file of the song, by its name (`AudioStore::find`).
    pub audio: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// The copy of an SF2 file this PC has.
    pub sf2: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// The folder of the copy of an SFZ file this PC has.
    pub sfz: &'a dyn Fn(&str) -> Option<PathBuf>,
}

/// The folder of a pack, for `Finish::Folder`: every file found, the readme, and the song
/// file to be written last. A file that is not found is passed over, as a save passes it
/// over.
pub fn folder_out(ask: PackAsk, find: &Finding) -> FolderOut {
    let mut files = Vec::new();
    for audio in crate::songfile::saved_audio(&ask.song) {
        if let Some(from) = (find.audio)(&audio.file) {
            let path = format!("{SONG_AUDIO}/{}", audio.file);
            if !files.iter().any(|f: &FolderFile| f.path() == path) {
                files.push(FolderFile::Copy { path, from });
            }
        }
    }
    let (sf2, sfz) = sound_files(&ask.song.doc);
    for file in &sf2 {
        if let Some(from) = (find.sf2)(file) {
            let path = format!("{SF2_DIR}/{file}");
            files.push(FolderFile::Copy { path, from });
        }
    }
    for file in &sfz {
        if let Some(folder) = (find.sfz)(file) {
            for (place, from) in files_under(&folder) {
                let path = format!("{SFZ_DIR}/{file}/{place}");
                files.push(FolderFile::Copy { path, from });
            }
        }
    }
    let song_file = crate::songfile::file_name_for(&ask.song.doc.name);
    let audio_dir = format!("{SONG_AUDIO}/");
    let shown = Shown {
        song: &ask.song.doc.name,
        file: &song_file,
        audio: !ask.renders.is_empty() || files.iter().any(|f| f.path().starts_with(&audio_dir)),
        baked: !ask.renders.is_empty() || ask.song.session.baked.iter().any(|b| b.insured),
        sf2: files.iter().any(|f| f.path().starts_with(SF2_DIR)),
        sfz: files.iter().any(|f| f.path().starts_with(SFZ_DIR)),
    };
    files.push(FolderFile::Bytes {
        path: readme_name(ask.language).to_owned(),
        bytes: readme(&shown, ask.language).into_bytes(),
    });
    FolderOut {
        rendered_dir: SONG_AUDIO.to_owned(),
        rendered_names: ask.renders.iter().map(|r| r.file.clone()).collect(),
        same_length: false,
        files,
        into_files: ask.into_files,
        pack: Some(Box::new(PackSong {
            song: ask.song,
            file: song_file,
            renders: ask.renders,
            start: ask.start,
        })),
    }
}

/// The files under `folder`, as places in it with `/`, in order. Links are not followed.
fn files_under(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(at) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder.join(&at)) else {
            continue;
        };
        for entry in entries.flatten() {
            let place = at.join(entry.file_name());
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(place),
                Ok(t) if t.is_file() => {
                    let parts: Vec<String> = (place.components())
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    found.push((parts.join("/"), entry.path()));
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// The song file of a pack: the song with the states the plugins said (`live`), and the baked
/// sound of each rendering, as it is in the folder (`rendered`, in the order of the
/// renderings), named as one that came in a pack.
pub fn song_bytes(
    pack: &PackSong,
    rendered: &[RenderedFile],
    live: &[(PluginPlace, Vec<u8>)],
) -> Vec<u8> {
    let mut song = pack.song.clone();
    for (place, state) in live {
        crate::service::with_plugin_state(&mut song, *place, state.clone());
    }
    for (render, file) in pack.renders.iter().zip(rendered) {
        let Some(key) = bake_key(&song.doc, render.track) else {
            continue;
        };
        song.session.baked.retain(|b| b.track != render.track);
        song.session.baked.push(Baked {
            track: render.track,
            key,
            source: Arc::new(AudioSource {
                id: baked_audio_id(render.track),
                uid: crate::audiofiles::bounced::fresh_uid(&render.file),
                file: render.file.clone(),
                frames: file.frames,
                sample_rate: file.sample_rate,
                channels: file.channels,
                bits: Some(file.bits),
                sha256: None,
            }),
            start: pack.start,
            insured: true,
        });
    }
    crate::songfile::encode(&song)
}

/// Where the SFZ file of a pack's copy is: its folder holds the note of meloet's copy.
pub fn sfz_in(folder: &Path) -> Option<PathBuf> {
    crate::sfzstore::sfz_of_copy(folder)
}

fn readme_name(language: Language) -> &'static str {
    match language {
        Language::Ja => "はじめに読んでください.txt",
        Language::En => "Read me first.txt",
    }
}

/// What the readme tells of.
struct Shown<'a> {
    song: &'a str,
    file: &'a str,
    audio: bool,
    baked: bool,
    sf2: bool,
    sfz: bool,
}

fn readme(shown: &Shown, language: Language) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let Shown { song, file, .. } = shown;
    let mut lines: Vec<String> = Vec::new();
    match language {
        Language::Ja => {
            lines.push(format!("{song}（meloet {version} で箱詰め）"));
            lines.push(String::new());
            lines.push(format!(
                "「{file}」を meloet でひらくと、この曲になります。"
            ));
            lines.push(String::new());
            lines.push("このフォルダの中身".to_owned());
            lines.push(format!("- {file} : 曲のファイル。"));
            if shown.audio {
                lines.push(format!("- {SONG_AUDIO}/ : 曲の音のファイル。"));
            }
            if shown.audio && shown.baked {
                lines.push("  プラグインを使うトラックを音にしたもの（「…（箱詰め）.wav」）も入っています。プラグインがない PC では、そのトラックはこの音で鳴ります。".to_owned());
            }
            if shown.sf2 {
                lines.push(format!(
                    "- {SF2_DIR}/ : 曲で使っている SF2。ひらいた PC の meloet にないものは、曲をひらいた時に足されます。"
                ));
            }
            if shown.sfz {
                lines.push(format!(
                    "- {SFZ_DIR}/ : 曲で使っている SFZ と、その音のファイル。ひらいた PC の meloet にないものは、曲をひらいた時に足されます。"
                ));
            }
        }
        Language::En => {
            lines.push(format!("{song} (packed by meloet {version})"));
            lines.push(String::new());
            lines.push(format!("Open \"{file}\" in meloet to get this song."));
            lines.push(String::new());
            lines.push("What is in this folder".to_owned());
            lines.push(format!("- {file} : the song file."));
            if shown.audio {
                lines.push(format!("- {SONG_AUDIO}/ : the song's audio files."));
            }
            if shown.audio && shown.baked {
                lines.push("  Each track that uses a plugin is in it as audio too (\"... (packed).wav\"). On a PC without the plugin, the track plays this audio.".to_owned());
            }
            if shown.sf2 {
                lines.push(format!(
                    "- {SF2_DIR}/ : the SF2 files the song uses. Those the meloet of the PC does not have are added when the song is opened."
                ));
            }
            if shown.sfz {
                lines.push(format!(
                    "- {SFZ_DIR}/ : the SFZ files the song uses, with their sound files. Those the meloet of the PC does not have are added when the song is opened."
                ));
            }
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod tests;
