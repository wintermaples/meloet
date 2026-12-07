//! Standard MIDI files a plugin dragged out of its window and the person let go of outside its
//! plugin host, over meloet it may be (a plugin under Wine: docs/architecture.md 20-17).
//! Where their notes go is not decided yet: the drop only waits here for a while.

use std::path::{Path, PathBuf};

use meloet_model::{PluginPlace, StripId, TrackId};

use super::super::Play;

/// How long a drop waits.
pub const PLUGIN_DROP_KEEP_US: u64 = 2_000_000;

/// The MIDI files a plugin dragged out, as they came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginDrop {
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
    pub(in crate::play) fn plug_files_dragged_out(&mut self, ticket: u64, paths: Vec<PathBuf>) {
        let given = paths.len();
        let place = self.plugs.of(ticket).and_then(|p| self.place_of(p.spot));
        let files = midi_files(paths);
        match place {
            Some(place) if !files.is_empty() => self.plugin_files_dragged_out(place, files),
            Some(_) => eprintln!("meloet: a plugin dragged out {given} file(s), none of MIDI"),
            None => eprintln!("meloet: a plugin that is in no place of the song dragged files"),
        }
    }

    /// MIDI files the plugin at `place` dragged out: kept as the drop that waits
    /// ([`Play::plugin_drop`]), in place of any before.
    pub fn plugin_files_dragged_out(&mut self, place: PluginPlace, paths: Vec<PathBuf>) {
        let track = match place {
            PluginPlace::Instrument(track) | PluginPlace::Insert(StripId::Track(track), _) => {
                Some(track)
            }
            PluginPlace::Insert(..) => None,
        };
        eprintln!("meloet: the plugin at {place:?} dragged out {paths:?}");
        self.plugs.dropped = Some(PluginDrop {
            place,
            track,
            paths,
            at_us: self.now_us,
        });
    }

    /// The drop that waits: the MIDI files a plugin dragged out no longer than
    /// [`PLUGIN_DROP_KEEP_US`] ago.
    pub fn plugin_drop(&self) -> Option<&PluginDrop> {
        let drop = self.plugs.dropped.as_ref()?;
        (self.now_us.saturating_sub(drop.at_us) <= PLUGIN_DROP_KEEP_US).then_some(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::COMP_LV2;
    use crate::play::windows::tests::Rig;
    use crate::state::PluginSaid;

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
        r.said(surge, PluginSaid::FilesDraggedOut(paths));
        let track = meloet_model::TrackId(track);
        let waiting = PluginDrop {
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
        r.said(comp, PluginSaid::FilesDraggedOut(vec![other.clone()]));
        let effect = PluginDrop {
            place: PluginPlace::Insert(StripId::Track(track), 0),
            track: Some(track),
            paths: vec![other],
            at_us: r.host.now_us,
        };
        assert_eq!(r.m.play().plugin_drop(), Some(&effect));
        r.said(surge, PluginSaid::FilesDraggedOut(vec![dir.join("e.wav")]));
        assert_eq!(r.m.play().plugin_drop(), Some(&effect));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
