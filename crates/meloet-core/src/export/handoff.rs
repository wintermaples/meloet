//! What the hand-off package holds besides the audio of each track (round 14 X4,
//! 「ほかのソフトへ渡す」; docs/architecture.md 27-35): the MIDI of the keys tracks, the tempo
//! map as a MIDI file and as a table, the lyrics, the list of the tracks and a note on what is
//! where. Made from a copy of the song, with no file access; the names and the words are in
//! the language of the screen, as the song's own first names are (`meloet_model::names`).
//! Every position counts from the head of the song: bar 1 is 0 seconds, as in the audio.

use meloet_model::effects::EffectKind;
use meloet_model::{
    Doc, InstrumentRef, Language, TICKS_PER_QUARTER, TempoMap, Track, TrackId, sections,
};
use meloet_protocol::{EXPORT_TAIL_MAX_S, ExportTail, RecordFormat};

use super::job::free_name;
use super::outfolder::FolderFile;
use crate::midi::{self, smf};

/// The colors of the tracks as the dark theme draws them (spec 1, `color.track.1` to `5`).
const TRACK_COLORS: [&str; 5] = ["#09E0DB", "#3CB5FE", "#7584FE", "#BA66E9", "#FFA3CF"];

/// What [`package`] is made from.
#[derive(Debug, Clone)]
pub(crate) struct Ask<'a> {
    pub doc: &'a Doc,
    /// `Play::plugin_kits`: on channel 10 as the MIDI export writes them.
    pub kits: &'a [TrackId],
    pub language: Language,
    /// The audio goes through the master (「マスター」 「通す」).
    pub through_master: bool,
    pub sample_rate: u32,
    pub bits: RecordFormat,
    pub tail: ExportTail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Package {
    /// The folder in the package the audio of the tracks goes into.
    pub audio_dir: String,
    /// The audio file of each track, in the order of the tracks: "01 ピアノ.wav".
    pub audio_names: Vec<String>,
    pub files: Vec<FolderFile>,
}

/// The name of the package's folder at first: 「はじめての曲（渡す用）」.
pub(crate) fn folder_name(song: &str, language: Language) -> String {
    let name = match language {
        Language::Ja => format!("{song}（渡す用）"),
        Language::En => format!("{song} (handoff)"),
    };
    let name = free_name(&name, "x", &[]);
    name.strip_suffix(".x").unwrap_or(&name).to_owned()
}

/// The words of the package, in one language.
struct Words {
    audio_dir: &'static str,
    tempo_mid: &'static str,
    tempo_csv: &'static str,
    lyrics: &'static str,
    tracks: &'static str,
    readme: &'static str,
    tempo_head: [&'static str; 7],
    tempo: &'static str,
    meter: &'static str,
    marker: &'static str,
    step: &'static str,
    ramp: &'static str,
    lyrics_head: [&'static str; 3],
    tracks_head: [&'static str; 11],
    keys: &'static str,
    vocal: &'static str,
    builtin: &'static str,
    sampler: &'static str,
    bypassed: &'static str,
    yes: &'static str,
}

fn words(language: Language) -> Words {
    match language {
        Language::Ja => Words {
            audio_dir: "トラックの音",
            tempo_mid: "テンポマップ.mid",
            tempo_csv: "テンポマップ.csv",
            lyrics: "歌詞.txt",
            tracks: "トラックの一覧.csv",
            readme: "はじめに読んでください.txt",
            tempo_head: [
                "種類",
                "位置",
                "時間",
                "テンポ",
                "変わり方",
                "拍子",
                "マーカー",
            ],
            tempo: "テンポ",
            meter: "拍子",
            marker: "マーカー",
            step: "すぐ",
            ramp: "次のテンポまでだんだん",
            lyrics_head: ["位置", "時間", "歌詞"],
            tracks_head: [
                "番号",
                "名前",
                "種類",
                "音色",
                "エフェクト",
                "音量（dB）",
                "パン",
                "ミュート",
                "色",
                "音のファイル",
                "MIDI のトラック",
            ],
            keys: "鍵盤",
            vocal: "歌",
            builtin: "meloet の音",
            sampler: "サンプラー",
            bypassed: "（とばす）",
            yes: "はい",
        },
        Language::En => Words {
            audio_dir: "Track audio",
            tempo_mid: "Tempo map.mid",
            tempo_csv: "Tempo map.csv",
            lyrics: "Lyrics.txt",
            tracks: "Tracks.csv",
            readme: "Read me first.txt",
            tempo_head: [
                "Kind", "Position", "Time", "Tempo", "Change", "Meter", "Marker",
            ],
            tempo: "Tempo",
            meter: "Meter",
            marker: "Marker",
            step: "Step",
            ramp: "Ramp to the next tempo",
            lyrics_head: ["Position", "Time", "Lyrics"],
            tracks_head: [
                "No.",
                "Name",
                "Kind",
                "Sound",
                "Effects",
                "Volume (dB)",
                "Pan",
                "Mute",
                "Color",
                "Audio file",
                "MIDI track",
            ],
            keys: "Keys",
            vocal: "Vocal",
            builtin: "meloet sound",
            sampler: "Sampler",
            bypassed: " (bypassed)",
            yes: "yes",
        },
    }
}

pub(crate) fn package(ask: &Ask) -> Package {
    let doc = ask.doc;
    let w = words(ask.language);
    let map = TempoMap::new(&doc.timeline);
    let end = sections::last_clip_end(doc);

    let width = doc.tracks.len().to_string().len().max(2);
    let mut audio_names: Vec<String> = Vec::new();
    for (i, track) in doc.tracks.iter().enumerate() {
        let name = format!("{:0width$} {}", i + 1, track.name);
        audio_names.push(free_name(&name, "wav", &audio_names));
    }

    let markers: Vec<(u64, String)> = (doc.markers.iter())
        .map(|m| {
            (
                smf::unscaled(m.tick, TICKS_PER_QUARTER as u16),
                m.name.clone(),
            )
        })
        .collect();
    let keys: Vec<usize> = (0..doc.tracks.len())
        .filter(|&i| !doc.tracks[i].kind.is_vocal())
        .collect();
    let midi_of = |places: &[usize]| {
        let made = midi::midi_file(
            doc,
            places,
            ask.kits,
            None,
            0,
            end,
            TICKS_PER_QUARTER as u16,
        );
        made.ok().map(|m| smf::write_marked(&m.file, &markers))
    };
    let mut taken: Vec<String> = [w.tempo_mid, w.tempo_csv, w.lyrics, w.tracks, w.readme]
        .map(str::to_owned)
        .to_vec();
    let song_mid = free_name(&doc.name, "mid", &taken);
    taken.push(song_mid.clone());

    let mut files = Vec::new();
    let mut put = |path: &str, bytes: Vec<u8>| {
        files.push(FolderFile::Bytes {
            path: path.to_owned(),
            bytes,
        });
    };
    let song_bytes = (!keys.is_empty()).then(|| midi_of(&keys)).flatten();
    let keys_written = song_bytes.is_some();
    if let Some(bytes) = song_bytes {
        put(&song_mid, bytes);
    }
    let tempo_bytes = midi_of(&[]);
    let tempo_written = tempo_bytes.is_some();
    if let Some(bytes) = tempo_bytes {
        put(w.tempo_mid, bytes);
    }
    put(w.tempo_csv, csv(&tempo_rows(doc, &map, &w)));
    let lyrics = !doc.lyrics.is_empty();
    if lyrics {
        put(w.lyrics, lyrics_text(doc, &map, &w).into_bytes());
    }
    let midi_tracks: Vec<Option<usize>> = (0..doc.tracks.len())
        .map(|i| keys.iter().position(|&k| k == i).filter(|_| keys_written))
        .collect();
    put(
        w.tracks,
        csv(&track_rows(
            doc,
            &w,
            ask.language,
            &audio_names,
            &midi_tracks,
        )),
    );
    let shown = Shown {
        song_mid: keys_written.then_some(song_mid.as_str()),
        tempo_mid: tempo_written,
        lyrics,
        end,
    };
    put(
        w.readme,
        readme(ask, &w, &map, &shown, &audio_names).into_bytes(),
    );
    Package {
        audio_dir: w.audio_dir.to_owned(),
        audio_names,
        files,
    }
}

/// 「5. 1. 0000」, as the screen writes a place.
fn position(map: &TempoMap, tick: u64) -> String {
    let b = map.bar_beat_tick(tick);
    format!("{}. {}. {:04}", b.bar, b.beat, b.tick)
}

/// 「00:00:16.562」, as the screen writes a time; below a millisecond is cut off.
fn clock(map: &TempoMap, tick: u64) -> String {
    let ms = (map.seconds_at(tick as f64) * 1000.0 + 1e-6)
        .floor()
        .max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn tempo_text(centi: u32) -> String {
    format!("{}.{:02}", centi / 100, centi % 100)
}

/// The rows of the tempo map: the tempos with how each goes to the next, the meters and the
/// markers, in the order of their places; at one place a meter, then a tempo, then markers.
fn tempo_rows(doc: &Doc, map: &TempoMap, w: &Words) -> Vec<Vec<String>> {
    let timeline = &doc.timeline;
    let mut rows: Vec<(u64, u8, Vec<String>)> = Vec::new();
    let row = |kind: &str, tick: u64, tempo: String, change: &str, meter: String, mark: &str| {
        vec![
            kind.to_owned(),
            position(map, tick),
            clock(map, tick),
            tempo,
            change.to_owned(),
            meter,
            mark.to_owned(),
        ]
    };
    let mut tempos = vec![(0, timeline.tempo, timeline.head_ramp)];
    tempos.extend(
        timeline
            .tempo_points
            .iter()
            .map(|p| (p.tick, p.tempo, p.ramp)),
    );
    for (i, &(tick, tempo, ramp)) in tempos.iter().enumerate() {
        let ramps = ramp && i + 1 < tempos.len();
        let change = if ramps { w.ramp } else { w.step };
        let text = tempo_text(tempo.centi());
        rows.push((tick, 1, row(w.tempo, tick, text, change, String::new(), "")));
    }
    let mut meters = vec![(0, timeline.meter)];
    meters.extend(
        (timeline.meter_changes.iter()).map(|c| (map.tick_of_bar(u64::from(c.bar)), c.meter)),
    );
    for (tick, meter) in meters {
        let text = format!("{}/{}", meter.num(), meter.den());
        rows.push((tick, 0, row(w.meter, tick, String::new(), "", text, "")));
    }
    for m in doc.markers.iter() {
        rows.push((
            m.tick,
            2,
            row(w.marker, m.tick, String::new(), "", String::new(), &m.name),
        ));
    }
    rows.sort_by_key(|(tick, order, _)| (*tick, *order));
    let head = w.tempo_head.map(str::to_owned).to_vec();
    std::iter::once(head)
        .chain(rows.into_iter().map(|r| r.2))
        .collect()
}

/// The lyric lines, one a row: place, time and text, split by tabs.
fn lyrics_text(doc: &Doc, map: &TempoMap, w: &Words) -> String {
    let mut text = w.lyrics_head.join("\t");
    text.push('\n');
    for line in doc.lyrics.iter() {
        let words = line.text.replace(['\t', '\n', '\r'], " ");
        text.push_str(&format!(
            "{}\t{}\t{words}\n",
            position(map, line.tick),
            clock(map, line.tick)
        ));
    }
    text
}

fn sound_of(track: &Track, w: &Words, language: Language) -> String {
    if track.kind.is_vocal() {
        return String::new();
    }
    match &track.instrument {
        InstrumentRef::Builtin(b) => format!("{} ({})", w.builtin, b.name()),
        InstrumentRef::Plugin(p) => plugin_text(&p.name, &p.vendor, &p.key),
        InstrumentRef::Sf2(s) => format!("{}{}{}", s.file, language.pick(" ・ ", " - "), s.name),
        InstrumentRef::Sfz(s) => s.file.to_string(),
        InstrumentRef::Sampler(s) => format!("{} ({})", w.sampler, s.name),
        InstrumentRef::Outside(o) => format!("{} (MIDI ch {})", o.name, o.channel + 1),
    }
}

/// "Surge XT (Surge Synth Team, VST3)".
fn plugin_text(name: &str, vendor: &str, key: &str) -> String {
    let format = match key.split_once(':').map(|(f, _)| f) {
        Some("vst3") => "VST3",
        Some("lv2") => "LV2",
        _ => "",
    };
    let about: Vec<&str> = [vendor, format]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    match about.is_empty() {
        true => name.to_owned(),
        false => format!("{name} ({})", about.join(", ")),
    }
}

fn effects_of(track: &Track, w: &Words) -> String {
    let each = track.channel.inserts.iter().flatten().map(|insert| {
        let name = match (insert.kind(), insert.plugin_ref()) {
            (Some(kind), _) => effect_name(kind),
            (None, Some(p)) => plugin_text(&p.name, &p.vendor, &p.key),
            (None, None) => String::new(),
        };
        match insert.bypassed {
            true => format!("{name}{}", w.bypassed),
            false => name,
        }
    });
    each.collect::<Vec<_>>().join(" / ")
}

fn effect_name(kind: EffectKind) -> String {
    format!("meloet {}", kind.name())
}

fn track_rows(
    doc: &Doc,
    w: &Words,
    language: Language,
    audio: &[String],
    midi_tracks: &[Option<usize>],
) -> Vec<Vec<String>> {
    let mut rows = vec![w.tracks_head.map(str::to_owned).to_vec()];
    for (i, track) in doc.tracks.iter().enumerate() {
        let volume = match track.channel.gain.db() {
            Some(db) => format!("{db:.1}"),
            None => "-inf".to_owned(),
        };
        let pan = match track.channel.pan.get() {
            0 => "C".to_owned(),
            p if p < 0 => format!("L {}", -i32::from(p)),
            p => format!("R {p}"),
        };
        let color = track.color.get();
        let hex = TRACK_COLORS
            .get(usize::from(color).wrapping_sub(1))
            .unwrap_or(&"");
        rows.push(vec![
            (i + 1).to_string(),
            track.name.clone(),
            if track.kind.is_vocal() {
                w.vocal
            } else {
                w.keys
            }
            .to_owned(),
            sound_of(track, w, language),
            effects_of(track, w),
            volume,
            pan,
            if track.muted { w.yes } else { "" }.to_owned(),
            format!("{color} {hex}"),
            format!("{}/{}", w.audio_dir, audio[i]),
            // The first track of the file holds the tempos.
            midi_tracks[i].map_or_else(String::new, |n| (n + 2).to_string()),
        ]);
    }
    rows
}

/// A table as a CSV file (RFC 4180) with a byte order mark, so that spreadsheets on every PC
/// read its letters.
fn csv(rows: &[Vec<String>]) -> Vec<u8> {
    let mut text = String::from("\u{FEFF}");
    for row in rows {
        let cells: Vec<String> = (row.iter())
            .map(|cell| match cell.contains([',', '"', '\n', '\r']) {
                true => format!("\"{}\"", cell.replace('"', "\"\"")),
                false => cell.clone(),
            })
            .collect();
        text.push_str(&cells.join(","));
        text.push_str("\r\n");
    }
    text.into_bytes()
}

/// What the note says is in the package.
struct Shown<'a> {
    song_mid: Option<&'a str>,
    tempo_mid: bool,
    lyrics: bool,
    end: u64,
}

fn readme(ask: &Ask, w: &Words, map: &TempoMap, shown: &Shown, audio: &[String]) -> String {
    let doc = ask.doc;
    let bits = match ask.bits {
        RecordFormat::Bits16 => "16",
        RecordFormat::Bits24 => "24",
        RecordFormat::Bits32 => "32 (float)",
    };
    let tail = ask.tail == ExportTail::UntilSilent;
    let meter = format!("{}/{}", doc.timeline.meter.num(), doc.timeline.meter.den());
    let head_tempo = tempo_text(doc.timeline.tempo.centi());
    let length = clock(map, shown.end);
    let version = env!("CARGO_PKG_VERSION");
    let mut lines: Vec<String> = Vec::new();
    match ask.language {
        Language::Ja => {
            lines.push(format!("{}（meloet {version} で書き出し）", doc.name));
            lines.push(String::new());
            lines.push(format!(
                "曲の頭のテンポ {head_tempo}、拍子 {meter}。曲の長さ {length}（1 小節めの頭が 0 秒）。"
            ));
            lines.push(String::new());
            lines.push("このフォルダの中身".to_owned());
            lines.push(format!(
                "- {}/ : トラックごとの音 {} 本（wav、{} Hz、{bits} ビット、ステレオ）。どれも曲の頭（1 小節め、0 秒）から始まり、長さが同じです。DAW の頭にそろえて置けば合います。",
                w.audio_dir,
                audio.len(),
                ask.sample_rate
            ));
            lines.push(match ask.through_master {
                true => "  マスターのエフェクトと音量を通しています。".to_owned(),
                false => "  マスターのエフェクトと音量は通していません（トラックの音量、パン、エフェクト、センドで送ったリバーブなどは入っています）。".to_owned(),
            });
            if tail {
                lines.push(format!(
                    "  曲の終わりのあと、音が消えるまで（最大 {EXPORT_TAIL_MAX_S} 秒）が入っています。"
                ));
            }
            if let Some(mid) = shown.song_mid {
                lines.push(format!(
                    "- {mid} : 鍵盤のトラックの MIDI（四分音符 1920 ティック）。1 トラックめはテンポ、拍子、マーカーです。"
                ));
            }
            if shown.tempo_mid {
                lines.push(format!(
                    "- {} : テンポ、拍子、マーカーだけの MIDI。",
                    w.tempo_mid
                ));
            }
            lines.push(format!("- {} : テンポ、拍子、マーカーの表。", w.tempo_csv));
            if shown.lyrics {
                lines.push(format!("- {} : 歌詞の行と、その位置。", w.lyrics));
            }
            lines.push(format!(
                "- {} : トラックの名前、種類、音色、エフェクト、音量、パン、色。",
                w.tracks
            ));
        }
        Language::En => {
            lines.push(format!("{} (exported by meloet {version})", doc.name));
            lines.push(String::new());
            lines.push(format!(
                "Tempo at the head {head_tempo}, meter {meter}. Length of the song {length} (bar 1 starts at 0 seconds)."
            ));
            lines.push(String::new());
            lines.push("What is in this folder".to_owned());
            lines.push(format!(
                "- {}/ : the audio of each track, {} files (wav, {} Hz, {bits} bit, stereo). Every file starts at the head of the song (bar 1, 0 seconds) and all have the same length: put them at the start of your project and they line up.",
                w.audio_dir,
                audio.len(),
                ask.sample_rate
            ));
            lines.push(match ask.through_master {
                true => "  They go through the master's effects and volume.".to_owned(),
                false => "  They do not go through the master's effects and volume (the track's volume, pan, effects and what its sends bring back, such as reverb, are in).".to_owned(),
            });
            if tail {
                lines.push(format!(
                    "  After the end of the song, the sound runs on until it dies away (at most {EXPORT_TAIL_MAX_S} seconds)."
                ));
            }
            if let Some(mid) = shown.song_mid {
                lines.push(format!(
                    "- {mid} : MIDI of the keys tracks (1920 ticks a quarter note). Its first track holds the tempos, meters and markers."
                ));
            }
            if shown.tempo_mid {
                lines.push(format!(
                    "- {} : MIDI with only the tempos, meters and markers.",
                    w.tempo_mid
                ));
            }
            lines.push(format!(
                "- {} : a table of the tempos, meters and markers.",
                w.tempo_csv
            ));
            if shown.lyrics {
                lines.push(format!(
                    "- {} : the lyric lines and where they are.",
                    w.lyrics
                ));
            }
            lines.push(format!(
                "- {} : the tracks' names, kinds, sounds, effects, volume, pan and colors.",
                w.tracks
            ));
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
