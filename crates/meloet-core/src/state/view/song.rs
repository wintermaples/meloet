//! The section `song`: the tracks with their strips, and what the song itself holds.

use meloet_model::drums::gm_kit_rows;
use meloet_protocol::PluginKeyName;

use crate::play::mixer::gain_view;

use super::*;

pub(super) fn song_view(
    play: &Play,
    file: SongFile,
    library: &LibraryView,
    catalog: &Catalog,
    input_channels: Option<u16>,
    ports: &[meloet_midi::OutPort],
) -> SongView {
    let song = play.song();
    let doc = &song.doc;
    let sounds = play.available_sounds();
    SongView {
        folders: play.folder_views(),
        serial: play.serial(),
        name: doc.name.clone(),
        undo_count: play.undo_count(),
        redo_count: play.redo_count(),
        note_count: play.piano_roll_notes(),
        tracks: doc
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let key_names = play.instrument_key_names(t.id);
                TrackView {
                    id: t.id.0,
                    number: i as u32 + 1,
                    name: t.name.clone(),
                    color: t.color.get(),
                    kind: match t.kind {
                        TrackKind::Keys => TrackKindView::Keys,
                        TrackKind::Vocal { input } => TrackKindView::Vocal {
                            input: vocal_input_view(input),
                            input_ready: input_channels.is_some_and(|n| input.fits(n)),
                            armed: song.session.armed_vocals.contains(&t.id),
                            monitor: song.session.monitored.contains(&t.id),
                        },
                    },
                    sound: added::sound_view(
                        &t.instrument,
                        play.plugin_state(PluginPlace::Instrument(t.id)),
                        ports,
                    ),
                    stand_in: added::stand_in(&t.instrument, library, &sounds)
                        .or_else(|| {
                            (play.plugin_failed(PluginPlace::Instrument(t.id)))
                                .then_some(StandIn::PluginUnreadable)
                        })
                        // Its baked sound sounds, not the sine wave.
                        .filter(|_| !play.sounds_baked(t.id)),
                    drum_keys: match &t.instrument {
                        InstrumentRef::Sf2(s) if s.family() == GmFamily::DrumKit => catalog
                            .sf2_preset(&s.file, s.bank, s.program)
                            .map(|(_, preset)| gm_kit_rows(&preset.keys)),
                        InstrumentRef::Plugin(_) => key_names.as_deref().map(keys::drum_rows),
                        InstrumentRef::Sampler(s) => s.drum_rows(),
                        InstrumentRef::Sfz(s) if s.kit => {
                            catalog.sfz(&s.file).map(|info| gm_kit_rows(&info.keys))
                        }
                        _ => None,
                    },
                    key_names: key_names.map(|names| {
                        (names.iter())
                            .map(|n| PluginKeyName {
                                key: n.key,
                                name: n.name.clone(),
                            })
                            .collect()
                    }),
                    gain_db: gain_view(t.channel.gain),
                    pan: t.channel.pan.get(),
                    sends: t.sends.map(gain_view),
                    send_defaults: meloet_model::mixer::new_track_sends(&t.instrument)
                        .map(gain_view),
                    sends_pre: t.sends_pre,
                    output: play.track_output_view(t.id),
                    slots: play.slots_of(StripId::Track(t.id), &t.channel.inserts),
                    muted: t.muted,
                    soloed: play.is_soloed(t.id),
                    lanes: play.lanes_of(t.id),
                    clips: play.clips_of(t.id),
                    arp: crate::play::arp::arp_view(&t.arp),
                    monitor_effects: play.monitor_effects_view(t.id),
                    voice: crate::play::voice_preset::voice_view(t),
                    keys_in: play.keys_in_view(t.id),
                    freeze: play.freeze_view(t),
                }
            })
            .collect(),
        returns: play.returns_view(),
        master: play.master_view(),
        play_target: song.session.play_target.map(|t| t.0),
        keys_target: song.keys_target().map(|t| t.0),
        loop_range: play.loop_span(),
        loop_on: song.session.loop_on,
        file,
        mute_sets: play.mute_sets_view(),
        punch_range: play.punch_span(),
        punch_on: song.session.punch_on,
        knob_ties: play.knob_ties_view(),
        mix_snapshots: play.mix_snapshots_view(),
    }
}
