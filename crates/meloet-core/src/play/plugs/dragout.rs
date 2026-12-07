//! Standard MIDI files a plugin dragged out of its window and the person let go of outside its
//! plugin host, over meloet it may be (a plugin under Wine: docs/architecture.md 20-17).
//! The drop waits here for a while, until the screen says where the pointer was
//! (`PluginsCommand::PlacePluginDrop`, `state/midi_import.rs`).

use std::path::{Path, PathBuf};

use meloet_model::{PluginPlace, StripId, TrackId};
use meloet_protocol::Event;

use super::super::Play;
use crate::state::Effect;

/// How long a drop waits.
pub const PLUGIN_DROP_KEEP_US: u64 = 2_000_000;

/// The MIDI files a plugin dragged out, as they came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginDrop {
    /// `Event::PluginDrop::drop`.
    pub id: u32,
    /// Where the plugin is in the song.
    pub place: PluginPlace,
    /// The track of that place: the one the plugin is the instrument of, or the one whose
    /// strip holds it; `None` for an effect of a return, a folder or the master.
    pub track: Option<TrackId>,
    /// Files that were there when they came.
    pub paths: Vec<PathBuf>,
    /// When they came (`Play::set_now`).
    pub at_us: u64,
}

fn is_midi(path: &Path) -> bool {
    let extension = path.extension().and_then(|e| e.to_str());
    extension.is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
}

/// Of `paths`, the standard MIDI files (by their names) that are there.
fn midi_files(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    (paths.into_iter())
        .filter(|path| is_midi(path) && path.is_file())
        .collect()
}

impl Play {
    /// `PluginSaid::FilesDraggedOut` of the plugin loaded under `ticket`: its MIDI files, for
    /// the place of the song it is at.
    pub(in crate::play) fn plug_files_dragged_out(
        &mut self,
        ticket: u64,
        paths: Vec<PathBuf>,
        effects: &mut Vec<Effect>,
    ) {
        let given = paths.len();
        let place = self.plugs.of(ticket).and_then(|p| self.place_of(p.spot));
        let files = midi_files(paths);
        match place {
            Some(place) if !files.is_empty() => {
                self.plugin_files_dragged_out(place, files, effects);
            }
            Some(_) => eprintln!("meloet: a plugin dragged out {given} file(s), none of MIDI"),
            None => eprintln!("meloet: a plugin that is in no place of the song dragged files"),
        }
    }

    /// MIDI files the plugin at `place` dragged out: kept as the drop that waits
    /// ([`Play::plugin_drop`]), in place of any before, and told to the screen at once.
    pub fn plugin_files_dragged_out(
        &mut self,
        place: PluginPlace,
        paths: Vec<PathBuf>,
        effects: &mut Vec<Effect>,
    ) {
        let track = match place {
            PluginPlace::Instrument(track) | PluginPlace::Insert(StripId::Track(track), _) => {
                Some(track)
            }
            PluginPlace::Insert(..) => None,
        };
        eprintln!("meloet: the plugin at {place:?} dragged out {paths:?}");
        self.plugs.drops = self.plugs.drops.wrapping_add(1);
        let id = self.plugs.drops;
        self.plugs.dropped = Some(PluginDrop {
            id,
            place,
            track,
            paths,
            at_us: self.now_us,
        });
        effects.push(Effect::FileEvent(Event::PluginDrop { drop: id }));
    }

    /// The drop that waits: the MIDI files a plugin dragged out no longer than
    /// [`PLUGIN_DROP_KEEP_US`] ago.
    pub fn plugin_drop(&self) -> Option<&PluginDrop> {
        let drop = self.plugs.dropped.as_ref()?;
        (self.now_us.saturating_sub(drop.at_us) <= PLUGIN_DROP_KEEP_US).then_some(drop)
    }

    /// The drop `id` when it still waits, which then waits no more.
    pub fn take_plugin_drop(&mut self, id: u32) -> Option<PluginDrop> {
        if self.plugin_drop()?.id != id {
            return None;
        }
        self.plugs.dropped.take()
    }
}

#[cfg(test)]
mod tests {
    use meloet_protocol::{
        ArrangeCommand, PluginsCommand, SongCommand, StatusMessage, StepName, StepWhat,
        TracksCommand,
    };

    use super::*;
    use crate::catalog::tests::COMP_LV2;
    use crate::play::windows::tests::Rig;
    use crate::state::{Input, MidiGoes, PluginSaid};

    #[test]
    fn only_the_names_of_standard_midi_files_count() {
        for name in ["a.mid", "b.MIDI", "c.Mid", "/x/VP-VOGUE - 125 bpm.mid"] {
            assert!(is_midi(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "mid", "a.mid.wav", "a.smf", "a"] {
            assert!(!is_midi(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn midi_files_a_plugin_drags_out_wait_two_seconds_for_its_track() {
        let dir = meloet_testkit::temp_dir("k-dragout");
        let file = |name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0").unwrap();
            path
        };
        let (a, b, text) = (file("VOGUE 125 bpm.mid"), file("b.MIDI"), file("c.txt"));
        let gone = dir.join("gone.mid");
        let folder = dir.join("folder.mid");
        std::fs::create_dir(&folder).unwrap();

        let mut r = Rig::new();
        let (surge, track, _) = r.surge();
        r.host.now_us = 5_000_000;
        let paths = vec![a.clone(), text, gone, b.clone(), folder];
        let effects = r.said(surge, PluginSaid::FilesDraggedOut(paths));
        let told = |effects: &[Effect]| {
            (effects.iter())
                .filter_map(|e| match e {
                    Effect::FileEvent(Event::PluginDrop { drop }) => Some(*drop),
                    _ => None,
                })
                .collect::<Vec<u32>>()
        };
        assert_eq!(told(&effects), [1], "the screen is told at once");
        let track = meloet_model::TrackId(track);
        let waiting = PluginDrop {
            id: 1,
            place: PluginPlace::Instrument(track),
            track: Some(track),
            paths: vec![a, b],
            at_us: 5_000_000,
        };
        assert_eq!(r.m.play().plugin_drop(), Some(&waiting));

        r.pass(PLUGIN_DROP_KEEP_US);
        r.go(crate::state::Input::Tick);
        assert_eq!(r.m.play().plugin_drop(), Some(&waiting));
        r.pass(1);
        r.go(crate::state::Input::Tick);
        assert_eq!(r.m.play().plugin_drop(), None);

        // An effect on the track's strip; nothing that is MIDI keeps the drop as it was.
        let comp = r.effect(track.0, 0, COMP_LV2);
        let other = file("d.mid");
        let effects = r.said(comp, PluginSaid::FilesDraggedOut(vec![other.clone()]));
        assert_eq!(told(&effects), [2]);
        let effect = PluginDrop {
            id: 2,
            place: PluginPlace::Insert(StripId::Track(track), 0),
            track: Some(track),
            paths: vec![other],
            at_us: r.host.now_us,
        };
        assert_eq!(r.m.play().plugin_drop(), Some(&effect));
        let effects = r.said(surge, PluginSaid::FilesDraggedOut(vec![dir.join("e.wav")]));
        assert!(told(&effects).is_empty());
        assert_eq!(r.m.play().plugin_drop(), Some(&effect));
        let _ = std::fs::remove_dir_all(&dir);
    }

    const BAR: u64 = 7_680;

    /// A phrase as UJAM VOGUE drags one out: format 0, 960 a quarter note, channel 1, a key
    /// switch at key 1; and 125 bpm in 3/4, which the song never takes. In the file's ticks:
    /// key 1 and key 60 a quarter from 0, key 62 a quarter from 960, key 64 a quarter from
    /// 3840 (the second bar).
    fn phrase(path: &Path) {
        fn delta(out: &mut Vec<u8>, ticks: u32) {
            if ticks >= 0x80 {
                out.push(0x80 | (ticks >> 7) as u8);
            }
            out.push(ticks as u8 & 0x7F);
        }
        let mut track = vec![0, 0xFF, 0x51, 3, 0x07, 0x53, 0x00];
        track.extend([0, 0xFF, 0x58, 4, 3, 2, 24, 8]);
        let events: [(u32, [u8; 3]); 8] = [
            (0, [0x90, 1, 100]),
            (0, [0x90, 60, 80]),
            (960, [0x80, 1, 0]),
            (0, [0x80, 60, 0]),
            (0, [0x90, 62, 81]),
            (960, [0x80, 62, 0]),
            (1920, [0x90, 64, 82]),
            (960, [0x80, 64, 0]),
        ];
        for (ticks, bytes) in events {
            delta(&mut track, ticks);
            track.extend(bytes);
        }
        track.extend([0, 0xFF, 0x2F, 0]);
        let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x03\xc0MTrk".to_vec();
        file.extend((track.len() as u32).to_be_bytes());
        file.extend(track);
        std::fs::write(path, file).unwrap();
    }

    /// The drop told by `effects`.
    fn drop_of(effects: &[Effect]) -> u32 {
        (effects.iter())
            .find_map(|e| match e {
                Effect::FileEvent(Event::PluginDrop { drop }) => Some(*drop),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no drop: {effects:?}"))
    }

    /// The screen says where the pointer was; the file to read and where it goes.
    fn place(r: &mut Rig, drop: u32, track: Option<u32>, tick: u64) -> Vec<Effect> {
        r.cmd(PluginsCommand::PlacePluginDrop { drop, track, tick })
    }

    /// What `effects` asks to be read is read as the core thread reads it, and the answer
    /// handed in. Returns where it was to go.
    fn read(r: &mut Rig, effects: &[Effect]) -> (u64, MidiGoes) {
        let (path, origin, goes, serial) = (effects.iter())
            .find_map(|e| match e {
                Effect::ReadMidi {
                    path,
                    origin,
                    goes,
                    serial,
                } => Some((path.clone(), *origin, *goes, *serial)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("nothing is read: {effects:?}"));
        let (file, too_many) = crate::service::read_midi(&path);
        r.go(Input::MidiRead {
            name: meloet_smf::import::file_name(&path),
            origin,
            goes,
            file,
            too_many,
            serial,
        });
        (origin, goes)
    }

    /// A plugin on the first track, and a folder for files.
    struct Dragging {
        r: Rig,
        plugin: u64,
        track: u32,
        dir: PathBuf,
    }

    impl Dragging {
        fn new(mark: &str) -> Dragging {
            let mut r = Rig::new();
            let (plugin, track, _) = r.surge();
            r.host.now_us = 5_000_000;
            let dir = meloet_testkit::temp_dir(mark);
            Dragging {
                r,
                plugin,
                track,
                dir,
            }
        }

        /// The plugin drags out the phrase as files of these names; the screen is told at
        /// once, and finds the pointer 0.3 s later. Returns the drop.
        fn drag(&mut self, names: &[&str]) -> u32 {
            let paths: Vec<PathBuf> = (names.iter()).map(|n| self.dir.join(n)).collect();
            paths.iter().for_each(|p| phrase(p));
            let effects = (self.r).said(self.plugin, PluginSaid::FilesDraggedOut(paths));
            self.r.pass(300_000);
            drop_of(&effects)
        }
    }

    impl Drop for Dragging {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const VOGUE: &str = "VP-VOGUE - 125 bpm.mid";

    fn timeline(r: &Rig) -> meloet_model::Timeline {
        (*r.m.play().song().doc.timeline).clone()
    }

    #[test]
    fn a_drop_let_go_of_over_a_keys_track_is_one_clip_there_from_the_bar_with_no_question() {
        let mut d = Dragging::new("k-dragout-into");
        let drop = d.drag(&[VOGUE]);
        let (r, track) = (&mut d.r, d.track);
        let (file, _) = crate::service::read_midi(&d.dir.join(VOGUE));
        let asks = r.m.play().midi_timelines(&file.expect("read"), BAR);
        assert!(
            asks.is_some(),
            "a MIDI file dropped on the window would ask"
        );
        let before = timeline(r);
        let tracks = r.m.view().song.tracks.len();
        let undo = r.undo_count();

        let effects = place(r, drop, Some(track), BAR + 1_000);
        assert_eq!(read(r, &effects), (BAR, MidiGoes::Into(TrackId(track))));

        let view = r.m.view();
        assert_eq!(view.workspace.midi_ask, None, "never asked");
        assert_eq!(view.song.tracks.len(), tracks);
        assert_eq!(timeline(r), before, "the file's tempo and meter stay out");
        assert_eq!(
            view.status.message,
            Some(StatusMessage::MidiImported {
                file: VOGUE.into(),
                tracks: 1,
                notes: 4
            })
        );
        let doc = &r.m.play().song().doc;
        let t = doc.track(TrackId(track)).unwrap();
        assert_eq!(t.clips.len(), 1);
        let clip = &t.clips[0];
        // The last note ends in the second bar from the place.
        assert_eq!((clip.start, clip.end), (BAR, 3 * BAR));
        assert_eq!(view.arrange.selected_clips, [clip.id.0]);
        let mut notes: Vec<(u64, u64, u8, u8)> = (clip.active_take().take.notes.iter())
            .map(|n| (n.start, n.length, n.key, n.velocity))
            .collect();
        notes.sort_unstable();
        // 960 a quarter note made 1920.
        let q = 1_920;
        assert_eq!(
            notes,
            [
                (0, q, 1, 100),
                (0, q, 60, 80),
                (q, q, 62, 81),
                (4 * q, q, 64, 82)
            ]
        );

        // One step, which one undo takes back.
        assert_eq!(r.undo_count(), undo + 1);
        let rows = r.m.history_rows(0, u32::MAX);
        let last = rows.last().expect("a row");
        assert_eq!(last.name, StepName::ImportMidi);
        assert_eq!(last.what, StepWhat::Notes { count: 4 });
        r.cmd(SongCommand::Undo);
        let doc = &r.m.play().song().doc;
        assert!(doc.track(TrackId(track)).unwrap().clips.is_empty());
    }

    #[test]
    fn a_drop_let_go_of_elsewhere_on_a_vocal_track_or_over_a_clip_makes_new_tracks() {
        let mut d = Dragging::new("k-dragout-new");
        let drop = d.drag(&[VOGUE]);
        let r = &mut d.r;
        let before = timeline(r);
        let tracks = r.m.view().song.tracks.len();
        let effects = place(r, drop, None, 0);
        assert_eq!(read(r, &effects), (0, MidiGoes::NewTracks));
        let view = r.m.view();
        assert_eq!(view.workspace.midi_ask, None, "never asked");
        assert_eq!(view.song.tracks.len(), tracks + 1);
        assert_eq!(timeline(r), before);
        let made = view.song.tracks.last().unwrap();
        assert_eq!(view.arrange.selected_clips, [made.clips[0].id]);
        assert_eq!((made.clips[0].start, made.clips[0].end), (0, 2 * BAR));

        // Over a vocal track.
        d.r.cmd(TracksCommand::AddVocalTrack);
        let vocal = d.r.m.view().song.tracks.last().unwrap().id;
        let drop = d.drag(&["again.mid"]);
        let effects = place(&mut d.r, drop, Some(vocal), 2 * BAR + 5);
        assert_eq!(read(&mut d.r, &effects), (2 * BAR, MidiGoes::NewTracks));
        assert_eq!(d.r.m.view().song.tracks.len(), tracks + 3);

        // Over a keys track with a clip in the way: as elsewhere, and the clip stays.
        let track = d.track;
        d.r.cmd(ArrangeCommand::CreateClip { track, tick: 0 });
        let clips = |d: &Dragging| d.r.m.view().song.tracks[0].clips.clone();
        let there = clips(&d);
        assert_eq!(there.len(), 1);
        let drop = d.drag(&["third.mid"]);
        let effects = place(&mut d.r, drop, Some(track), BAR);
        assert_eq!(
            read(&mut d.r, &effects),
            (BAR, MidiGoes::Into(TrackId(track)))
        );
        assert_eq!(d.r.m.view().song.tracks.len(), tracks + 4);
        assert_eq!(clips(&d), there);
        assert!(matches!(
            d.r.m.view().status.message,
            Some(StatusMessage::MidiImported {
                tracks: 1,
                notes: 4,
                ..
            })
        ));
    }

    #[test]
    fn a_drop_answered_late_twice_or_for_another_one_does_nothing() {
        let mut d = Dragging::new("k-dragout-late");
        let track = Some(d.track);
        let undo = d.r.undo_count();

        // Another drop's number; then the drop is placed once only.
        let drop = d.drag(&[VOGUE]);
        assert!(place(&mut d.r, drop + 1, track, 0).is_empty());
        assert!(!place(&mut d.r, drop, track, 0).is_empty());
        assert!(place(&mut d.r, drop, track, 0).is_empty());

        // Too late: 2 s after the plugin said it (0.3 s went by in `drag`).
        let drop = d.drag(&[VOGUE]);
        d.r.pass(PLUGIN_DROP_KEEP_US - 300_000 + 1);
        assert!(place(&mut d.r, drop, track, 0).is_empty());

        // Two files at once go nowhere, as when they are dropped on the window.
        let drop = d.drag(&["a.mid", "b.mid"]);
        assert!(place(&mut d.r, drop, track, 0).is_empty());

        // A track that is gone.
        let drop = d.drag(&[VOGUE]);
        assert!(place(&mut d.r, drop, Some(9_999), 0).is_empty());
        assert_eq!(d.r.undo_count(), undo);
    }
}
