//! The job's half of 「箱に詰める」 (docs/architecture.md 27-36): the files the service
//! finds for the folder ([`folder_out`]) and the song file the job's thread writes last
//! ([`song_bytes`]). The plan is [`crate::exporting::pack`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_model::freeze::baked_audio_id;
use meloet_model::{AudioSource, Baked, Language, PluginPlace};

use crate::audiofiles::SONG_AUDIO;
use crate::bakekey::bake_key;
use crate::exporting::FolderOut;
use crate::exporting::folder::FolderFile;
use crate::exporting::pack::{PackAsk, PackSong, SF2_DIR, SFZ_DIR, sound_files};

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
    for audio in meloet_songfile::saved_audio(&ask.song) {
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
    let song_file = meloet_songfile::file_name_for(&ask.song.doc.name);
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
        meloet_model::mixer::with_plugin_state(&mut song, *place, state.clone());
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
    meloet_songfile::encode(&song)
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
