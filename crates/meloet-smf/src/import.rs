//! Bringing a standard MIDI file into the song (docs/architecture.md 27-5).
//! The screen's 「MIDI を読みこむ」 makes a keys track for each part of the file, or puts a
//! file a plugin dragged out into one keys track ([`import_into`], 20-17); the AI link's
//! `import_midi` puts notes into a track it names. All read the file with [`read_path`] and
//! place its notes with [`placed`].

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

use meloet_model::song::Note;
use meloet_model::{
    BuiltinInstrument, Doc, Edit, EditError, InstrumentRef, Language, MAX_TICK, Meter, MeterChange,
    StepKind, Tempo, TempoMap, TempoPoint, Timeline, TrackId, WriteAt, edit, notes,
};

use super::DRUM_CHANNEL;
use super::smf::{self, Smf, SmfNote};

/// The largest MIDI file read.
pub(crate) const MAX_FILE: u64 = 8 << 20;
/// Notes one import brings in (one step).
pub const MAX_IMPORT_NOTES: usize = 50_000;
/// Notes a file read may hold. More than one import takes, as the AI link brings in a part
/// of a file; a file of more is not read on.
pub const MAX_READ_NOTES: usize = 4 * MAX_IMPORT_NOTES;
/// What a file with no tempo event plays at (the standard's default).
const FILE_TEMPO_US: u32 = 500_000;

/// Why [`read_path`] did not read a file. Its text says why in English, naming the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The file holds more notes than a read takes (`max`, [`MAX_READ_NOTES`]).
    TooManyNotes { path: PathBuf, max: usize },
    /// Any other reason, as its text.
    Other(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::TooManyNotes { path, max } => {
                let why = smf::SmfError::TooManyNotes { max: *max };
                write!(f, "{} cannot be read: {why}", path.display())
            }
            ReadError::Other(text) => f.write_str(text),
        }
    }
}

/// Reads the file at `path`.
pub fn read_path(path: &Path) -> Result<Smf, ReadError> {
    let cannot =
        |e: &dyn fmt::Display| ReadError::Other(format!("{} cannot be read ({e})", path.display()));
    let meta = std::fs::metadata(path).map_err(|e| cannot(&e))?;
    if !meta.is_file() {
        return Err(ReadError::Other(format!(
            "{} is not a file",
            path.display()
        )));
    }
    let too_large = || {
        ReadError::Other(format!(
            "{} is larger than {} MiB; that is no MIDI file meloet reads",
            path.display(),
            MAX_FILE >> 20
        ))
    };
    if meta.len() > MAX_FILE {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(|e| cannot(&e))?;
    (file.take(MAX_FILE + 1).read_to_end(&mut bytes)).map_err(|e| cannot(&e))?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(too_large());
    }
    smf::read_at_most(&bytes, MAX_READ_NOTES).map_err(|e| match e {
        smf::SmfError::TooManyNotes { max } => ReadError::TooManyNotes {
            path: path.to_path_buf(),
            max,
        },
        e => ReadError::Other(format!("{} cannot be read: {e}", path.display())),
    })
}

/// The file's name without its folder.
pub fn file_name(path: &Path) -> String {
    (path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether the name ends in .mid or .midi.
pub fn looks_like_midi(path: &Path) -> bool {
    (path.extension().and_then(|e| e.to_str()))
        .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
}

/// A note of a file of `division` ticks a quarter note whose start is at `origin` in the
/// song: its start and length in meloet's ticks (at least 1 long).
pub fn placed(note: &SmfNote, division: u16, origin: u64) -> (u64, u64) {
    let in_song = |tick: u64| origin.saturating_add(smf::scaled(tick, division));
    let start = in_song(note.start);
    (start, in_song(note.end).saturating_sub(start).max(1))
}

/// The notes of one channel of one track of the file: what becomes one keys track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MidiPart {
    /// The file's track, from 0.
    pub track: usize,
    /// 0 to 15.
    pub channel: u8,
    /// The file track's name, when it has one.
    pub name: Option<String>,
    /// The program in effect at the first note, when the file says one.
    pub program: Option<u8>,
    pub notes: Vec<SmfNote>,
}

/// The parts of the file, in the order of its tracks, and inside a track by channel in the
/// order of their first note. Tracks with no notes give none.
pub(crate) fn parts(file: &Smf) -> Vec<MidiPart> {
    let mut parts = Vec::new();
    let mut anywhere = [None; 16];
    for track in &file.tracks {
        for &(_, channel, program) in &track.programs {
            if let Some(first) = anywhere.get_mut(usize::from(channel)) {
                first.get_or_insert(program);
            }
        }
    }
    for (index, track) in file.tracks.iter().enumerate() {
        let mut channels: Vec<u8> = Vec::new();
        for n in &track.notes {
            if !channels.contains(&n.channel) {
                channels.push(n.channel);
            }
        }
        for channel in channels {
            let notes: Vec<SmfNote> = (track.notes.iter())
                .filter(|n| n.channel == channel)
                .copied()
                .collect();
            let first = notes.first().map_or(0, |n| n.start);
            parts.push(MidiPart {
                track: index,
                channel,
                name: track.name.clone().filter(|n| !n.is_empty()),
                program: program_of(file, index, channel, first)
                    .or_else(|| anywhere.get(usize::from(channel)).copied().flatten()),
                notes,
            });
        }
    }
    parts
}

/// The last program change of `channel` at or before `first` in track `index`; else its
/// first one there. ([`parts`] then takes the first one of the channel in any track: a
/// conductor track.)
fn program_of(file: &Smf, index: usize, channel: u8, first: u64) -> Option<u8> {
    let of = || (file.tracks[index].programs.iter()).filter(move |&&(_, ch, _)| ch == channel);
    of().rfind(|&&(tick, _, _)| tick <= first)
        .or_else(|| of().next())
        .map(|&(_, _, program)| program)
}

/// The built-in sound nearest to a General MIDI program (0 to 127); `None` when none is
/// near (the track gets the grand piano).
pub(crate) fn gm_instrument(program: u8) -> Option<BuiltinInstrument> {
    use BuiltinInstrument as I;
    Some(match program {
        0..=3 | 6 => I::GrandPiano,
        4 | 5 | 7 => I::ElectricPiano,
        8..=11 | 14 | 112 => I::Vibraphone,
        12 | 13 | 15 | 108 | 114 => I::Marimba,
        16 => I::OrganDrawbar,
        17 => I::OrganPercussive,
        18 => I::OrganRock,
        19 => I::OrganChurch,
        20..=23 | 109 => I::OrganReed,
        24 | 107 => I::GuitarNylon,
        25 | 104..=106 => I::GuitarSteel,
        26..=28 | 31 => I::GuitarElectric,
        29 | 30 => I::GuitarDistortion,
        32 => I::WoodBass,
        33 | 35..=37 => I::FingerBass,
        34 => I::PickBass,
        38 | 39 => I::SynthBass,
        40..=44 | 48 | 49 | 110 => I::Strings,
        45 | 46 => I::Pizzicato,
        50..=54 | 88..=103 => I::WarmPad,
        56 | 59 => I::Trumpet,
        55 | 57 | 58 | 60..=63 => I::BrassSection,
        64..=67 | 70 | 71 => I::AltoSax,
        68 | 69 | 72..=79 | 111 => I::Flute,
        80..=87 => I::SynthLead,
        _ => return None,
    })
}

/// The kit of channel 10 by its General MIDI 2 kit program: electronic and 808 kits are the
/// electro kit, the brush kit is the brush kit, the others the studio kit.
pub(crate) fn gm_kit(program: Option<u8>) -> BuiltinInstrument {
    match program {
        Some(24 | 25) => BuiltinInstrument::ElectroKit,
        Some(40) => BuiltinInstrument::BrushKit,
        _ => BuiltinInstrument::StudioKit,
    }
}

/// The sound of a part's track.
pub(crate) fn instrument_of(part: &MidiPart) -> InstrumentRef {
    InstrumentRef::Builtin(if part.channel == DRUM_CHANNEL {
        gm_kit(part.program)
    } else {
        (part.program.and_then(gm_instrument)).unwrap_or(BuiltinInstrument::GrandPiano)
    })
}

/// The tempos and the meters of the file, in its own ticks, by tick, the last of one tick
/// kept; with the standard's 120 and 4/4 at 0 when the file says nothing there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTimeline {
    /// Tick and microseconds a quarter note; the first is at 0.
    pub tempos: Vec<(u64, u32)>,
    /// Tick, numerator and denominator (not a power); the first is at 0.
    pub meters: Vec<(u64, u8, u8)>,
}

pub fn file_timeline(file: &Smf) -> FileTimeline {
    let mut tempos: Vec<(u64, u32)> = (file.tracks.iter())
        .flat_map(|t| t.tempos.iter().copied())
        .collect();
    tempos.sort_by_key(|t| t.0);
    let mut meters: Vec<(u64, u8, u8)> = (file.tracks.iter())
        .flat_map(|t| t.meters.iter())
        .map(|&(tick, num, power)| (tick, num, 1u8.checked_shl(u32::from(power)).unwrap_or(0)))
        .collect();
    meters.sort_by_key(|m| m.0);
    last_of_each_tick(&mut tempos, |t| t.0);
    last_of_each_tick(&mut meters, |m| m.0);
    if tempos.first().is_none_or(|t| t.0 > 0) {
        tempos.insert(0, (0, FILE_TEMPO_US));
    }
    if meters.first().is_none_or(|m| m.0 > 0) {
        meters.insert(0, (0, 4, 4));
    }
    FileTimeline { tempos, meters }
}

/// Of the entries of one tick (they are in order of tick), only the last one is kept.
fn last_of_each_tick<T: Copy>(list: &mut Vec<T>, tick: impl Fn(&T) -> u64) {
    list.dedup_by(|later, kept| {
        let same = tick(later) == tick(kept);
        if same {
            *kept = *later;
        }
        same
    });
}

fn tempo_of(us: u32) -> Tempo {
    let bpm = 60_000_000.0 / f64::from(us.max(1));
    let centi = ((bpm * 100.0).round() as u32).clamp(Tempo::MIN_CENTI, Tempo::MAX_CENTI);
    Tempo::from_centi(centi).expect("in range")
}

impl FileTimeline {
    /// The tempo the file starts at, as the song would take it.
    pub fn first_tempo(&self) -> Tempo {
        tempo_of(self.tempos[0].1)
    }

    /// The meter the file starts at; 4/4 when meloet has no such meter.
    pub fn first_meter(&self) -> Meter {
        let (_, num, den) = self.meters[0];
        Meter::new(num, den).unwrap_or(Meter::FOUR_FOUR)
    }

    /// Tempo and meter changes after the start.
    pub fn changes(&self) -> u32 {
        (self.tempos.len() + self.meters.len()).saturating_sub(2) as u32
    }
}

/// `timeline` with the file's tempos and meters from `origin` (the head of a bar) on, in
/// place of the song's own there: the song before `origin` keeps its own, but a ramp that
/// ran into `origin` stops. A meter meloet has no such meter of is passed by, and a meter
/// change in the file that is not on a bar of the file goes to the next bar. A value equal
/// to the one in effect is not added, so a file like the song gives the same timeline.
pub fn timeline_taken(
    timeline: &Timeline,
    file: &FileTimeline,
    origin: u64,
    division: u16,
) -> Timeline {
    let map = TempoMap::new(timeline);
    let origin_bar = map.meter_at(origin).bar;
    let mut t = timeline.clone();
    t.tempo_points.retain(|p| p.tick < origin);
    t.meter_changes.retain(|c| u64::from(c.bar) < origin_bar);
    if origin == 0 {
        t.head_ramp = false;
    } else {
        match t.tempo_points.last_mut() {
            Some(last) => last.ramp = false,
            None => t.head_ramp = false,
        }
    }
    // Tempos: a step at each change.
    for &(tick, us) in &file.tempos {
        let at = origin.saturating_add(smf::scaled(tick, division));
        if at >= MAX_TICK {
            break;
        }
        let tempo = tempo_of(us);
        let now = t.tempo_points.last().map_or(t.tempo, |p| p.tempo);
        if at == 0 {
            t.tempo = tempo;
        } else if t.tempo_points.last().is_some_and(|p| p.tick == at) {
            if let Some(last) = t.tempo_points.last_mut() {
                last.tempo = tempo;
            }
        } else if tempo != now {
            t.tempo_points.push(TempoPoint {
                tick: at,
                tempo,
                ramp: false,
            });
        }
    }
    // Meters: each change at the bar of the file it falls on (or the next one).
    let mut bar = 0u64;
    let mut from = 0u64;
    let mut per_bar = u64::from(division) * 4;
    for &(tick, num, den) in &file.meters {
        if tick > from && per_bar > 0 {
            bar += (tick - from).div_ceil(per_bar);
            from = tick;
        }
        let Some(meter) = Meter::new(num, den) else {
            continue;
        };
        per_bar = u64::from(division) * 4 * u64::from(num) / u64::from(den);
        let Ok(song_bar) = u32::try_from(origin_bar + bar) else {
            break;
        };
        let now = t.meter_changes.last().map_or(t.meter, |c| c.meter);
        if song_bar == 0 {
            t.meter = meter;
        } else if meter != now {
            match t.meter_changes.last_mut() {
                Some(last) if last.bar == song_bar => last.meter = meter,
                _ => t.meter_changes.push(MeterChange {
                    bar: song_bar,
                    meter,
                }),
            }
        }
    }
    t
}

/// Why nothing was brought in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportRefused {
    /// The file has no notes that can be in the song.
    NoNotes,
    /// More than [`MAX_IMPORT_NOTES`].
    TooManyNotes,
    /// More than `max_tracks` tracks would be in the song.
    TooManyTracks,
    Edit(EditError),
}

/// What [`import_edit`] or [`import_into`] made.
#[derive(Debug, Clone)]
pub struct Imported {
    pub edit: Edit,
    /// The tracks made (none for [`import_into`]).
    pub tracks: Vec<TrackId>,
    pub clips: Vec<meloet_model::ClipId>,
    pub notes: usize,
}

/// The file in `doc` as one step: at the end of the tracks, a keys track for each of its
/// [`parts`] with the nearest built-in sound ([`instrument_of`]) and the part's track name
/// when it has one, holding one clip from `origin` to the end of the bar of its last note's
/// end. With `take_timeline` the file's tempos and meters go in as [`timeline_taken`].
pub fn import_edit(
    doc: &Doc,
    file: &Smf,
    origin: u64,
    take_timeline: bool,
    language: Language,
    max_tracks: usize,
) -> Result<Imported, ImportRefused> {
    let count: usize = file.tracks.iter().map(|t| t.notes.len()).sum();
    if count > MAX_IMPORT_NOTES {
        return Err(ImportRefused::TooManyNotes);
    }
    let parts = parts(file);
    let mut new = doc.clone();
    if take_timeline {
        let timeline = timeline_taken(&doc.timeline, &file_timeline(file), origin, file.division);
        new.timeline = std::sync::Arc::new(timeline);
    }
    let map = TempoMap::new(&new.timeline);
    let mut made = Vec::new();
    let mut clips = Vec::new();
    let mut written = 0;
    for part in &parts {
        let notes = song_notes(&part.notes, file.division, origin);
        let Some(end) = notes.iter().map(|n| n.start + n.length).max() else {
            continue;
        };
        if doc.tracks.len() + made.len() >= max_tracks {
            return Err(ImportRefused::TooManyTracks);
        }
        let (e, track) = edit::add_track(&new, None, instrument_of(part), language)
            .map_err(ImportRefused::Edit)?;
        new = e.doc;
        if let Some(name) = &part.name {
            let name = free_name(&new, track, name);
            if let Ok(e) = edit::rename_track(&new, track, &name) {
                new = e.doc;
            }
        }
        let end = map.bar_at_or_after(end).clamp(origin + 1, MAX_TICK);
        let (e, clip) =
            notes::create_clip_to(&new, track, origin, end).map_err(ImportRefused::Edit)?;
        let (edited, _) = notes::write_notes_told(&e.doc, WriteAt::Clip(clip), &notes)
            .map_err(ImportRefused::Edit)?;
        new = edited.edit.doc;
        written += notes.len();
        made.push(track);
        clips.push(clip);
    }
    if made.is_empty() {
        return Err(ImportRefused::NoNotes);
    }
    Ok(Imported {
        edit: Edit {
            doc: new,
            step: StepKind::ImportMidi {
                tracks: made.len(),
                notes: written,
            },
        },
        tracks: made,
        clips,
        notes: written,
    })
}

/// Every note of the file, of all its tracks and channels, into the keys track `track` as one
/// step: one new clip from `origin` (the head of a bar) to the end of the bar of the last
/// note's end. The song's tempo and meter stay as they are; the file's are not looked at.
/// `Edit(Overlap)` when a clip of the track is in the way, `Edit(NotKeys)` on a vocal track.
pub fn import_into(
    doc: &Doc,
    file: &Smf,
    track: TrackId,
    origin: u64,
) -> Result<Imported, ImportRefused> {
    let count: usize = file.tracks.iter().map(|t| t.notes.len()).sum();
    if count > MAX_IMPORT_NOTES {
        return Err(ImportRefused::TooManyNotes);
    }
    let mut all: Vec<SmfNote> = (file.tracks.iter())
        .flat_map(|t| t.notes.iter().copied())
        .collect();
    all.sort_by_key(|n| (n.start, n.key));
    let notes = song_notes(&all, file.division, origin);
    let Some(end) = notes.iter().map(|n| n.start + n.length).max() else {
        return Err(ImportRefused::NoNotes);
    };
    let end = (TempoMap::new(&doc.timeline).bar_at_or_after(end)).clamp(origin + 1, MAX_TICK);
    let (e, clip) = notes::create_clip_to(doc, track, origin, end).map_err(ImportRefused::Edit)?;
    let (edited, _) = notes::write_notes_told(&e.doc, WriteAt::Clip(clip), &notes)
        .map_err(ImportRefused::Edit)?;
    Ok(Imported {
        edit: Edit {
            doc: edited.edit.doc,
            step: StepKind::ImportMidi {
                tracks: 0,
                notes: notes.len(),
            },
        },
        tracks: Vec::new(),
        clips: vec![clip],
        notes: notes.len(),
    })
}

/// The notes of the file that start inside the song, as notes of the song from `origin`.
fn song_notes(notes: &[SmfNote], division: u16, origin: u64) -> Vec<Note> {
    (notes.iter())
        .map(|n| (placed(n, division, origin), n))
        .filter(|((start, _), _)| *start < MAX_TICK)
        .map(|((start, length), n)| Note {
            start,
            length: length.min(MAX_TICK - start),
            key: n.key.min(127),
            velocity: n.velocity.clamp(1, 127),
            from: None,
            made: meloet_model::Made::New,
        })
        .collect()
}

/// `name`, or with the smallest number from 2 that no other track has ("Piano 2").
fn free_name(doc: &Doc, track: TrackId, name: &str) -> String {
    let taken = |n: &str| doc.tracks.iter().any(|t| t.id != track && t.name == n);
    if !taken(name) {
        return name.to_owned();
    }
    (2u32..)
        .map(|n| format!("{name} {n}"))
        .find(|n| !taken(n))
        .expect("fewer tracks than numbers")
}

#[cfg(test)]
mod tests;
