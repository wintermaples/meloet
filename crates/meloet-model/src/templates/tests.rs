use std::collections::HashSet;
use std::sync::Arc;

use super::*;
use crate::effects::EffectKind;
use crate::mixer::{self, Pan, PluginPlace};
use crate::{NewTake, Note, PluginRef, TICKS_PER_QUARTER, TrackColor, edit};

const T1: TrackId = TrackId(1);
const Q: u64 = TICKS_PER_QUARTER;

fn ok(e: Result<Edit, EditError>) -> Doc {
    e.unwrap().doc
}

fn plugin(key: &str, state: &[u8]) -> Arc<PluginRef> {
    Arc::new(PluginRef::new(key, "Plug", "Maker", "/p").with_state(Arc::from(state)))
}

/// Track 1 with a plugin instrument, a clip, a lane, its fader, pan, color and sends moved, a
/// reverb in slot 0 and a plugin effect in slot 2, muted, its output set and return C added
/// with a send to it.
fn set_up() -> Doc {
    let strip = StripId::Track(T1);
    let mut doc = Doc::new_default();
    let synth = InstrumentRef::Plugin(plugin("vst3:synth", b"S0"));
    doc = ok(edit::set_instrument(&doc, T1, synth));
    let take = NewTake {
        origin: 0,
        length: 2 * Q,
        notes: vec![Note {
            start: 0,
            length: 1,
            key: 60,
            velocity: 100,
            from: None,
            made: crate::Made::Person,
        }],
        controls: Vec::new(),
    };
    doc = edit::add_recording(&doc, T1, vec![take], 0).unwrap().0.doc;
    doc = ok(mixer::set_gain(&doc, strip, Gain::from_db(-6.0)));
    doc = ok(mixer::set_pan(&doc, strip, Pan::new(-30)));
    doc = ok(edit::set_track_color(&doc, T1, TrackColor::new(4).unwrap()));
    doc = ok(mixer::add_effect(&doc, strip, 0, EffectKind::Reverb));
    doc = ok(mixer::set_param(&doc, strip, 0, EffectKind::Reverb, 0, 2.5));
    doc = ok(mixer::add_plugin_effect(
        &doc,
        strip,
        2,
        plugin("lv2:comp", b"C0"),
    ));
    doc = ok(mixer::toggle_bypass(&doc, strip, 2));
    let (e, _) = crate::automation::add_lane(&doc, T1, crate::AutoTarget::Volume, false).unwrap();
    doc = e.doc;
    let (e, bus) = mixer::add_return(&doc).unwrap();
    doc = e.doc;
    doc = ok(mixer::set_send(&doc, T1, bus, Gain::from_db(-12.0)));
    doc = ok(edit::toggle_mute(&doc, T1));
    doc
}

fn insert_ids(doc: &Doc) -> Vec<u32> {
    let channels = (doc.tracks.iter().map(|t| &t.channel))
        .chain(doc.returns.iter().map(|r| &r.channel))
        .chain([&*doc.master])
        .chain(doc.folders.iter().map(|f| &f.channel));
    channels
        .flat_map(|c| c.inserts.iter().flatten().map(|i| i.id.0))
        .collect()
}

fn ids_once(doc: &Doc) {
    let mut seen = HashSet::new();
    for id in insert_ids(doc) {
        assert!(id < doc.next_id, "{id} is not below {}", doc.next_id);
        assert!(seen.insert(id), "{id} is given twice");
    }
}

#[test]
fn a_track_template_keeps_the_set_up_but_not_the_clips_lanes_mute_or_output() {
    let doc = set_up();
    let t = track_template(&doc.tracks[0]);
    assert!(t.clips.is_empty() && t.automation.is_empty());
    assert!(!t.muted);
    assert_eq!(t.output, None);
    assert_eq!(t.channel.gain, Gain::from_db(-6.0));
    assert_eq!(t.color, TrackColor::new(4).unwrap());
    assert_eq!(t.channel.inserts[0].as_ref().unwrap().values()[0], 2.5);
    let comp = t.channel.inserts[2].as_ref().unwrap();
    assert!(comp.bypassed);
    assert_eq!(&*comp.plugin_ref().unwrap().state, b"C0");
    assert!(matches!(&t.instrument, InstrumentRef::Plugin(p) if &*p.state == b"S0"));
}

#[test]
fn adding_from_a_track_template_is_one_step_at_the_end_with_new_ids() {
    let doc = set_up();
    let template = track_template(&doc.tracks[0]);
    let (e, id) = add_track_from_template(&doc, &template).unwrap();
    assert_eq!(e.step, StepKind::AddTrackFromTemplate { track: id });
    let new = &e.doc;
    let made = new.tracks.last().unwrap();
    assert_eq!(made.id, id);
    assert_ne!(id, T1);
    // The name is taken: numbered.
    assert_eq!(made.name, format!("{} 2", doc.tracks[0].name));
    assert_eq!(made.channel.gain, Gain::from_db(-6.0));
    assert_eq!(made.color, TrackColor::new(4).unwrap());
    assert_eq!(made.sends, doc.tracks[0].sends);
    assert!(made.clips.is_empty());
    ids_once(new);
    // The kept state goes to the new plugins.
    let place = PluginPlace::Insert(StripId::Track(id), 2);
    assert_eq!(&*new.plugin(place).unwrap().state, b"C0");
    // The song it came from is as it was.
    assert_eq!(new.tracks[0], doc.tracks[0]);
}

#[test]
fn a_send_to_a_return_the_song_does_not_have_is_off() {
    let doc = set_up();
    let template = track_template(&doc.tracks[0]);
    let fresh = Doc::new_default();
    let (e, _) = add_track_from_template(&fresh, &template).unwrap();
    let made = e.doc.tracks.last().unwrap();
    assert_eq!(made.sends[Bus::C.index()], Gain::SILENT);
    assert_eq!(
        made.sends[Bus::A.index()],
        doc.tracks[0].sends[Bus::A.index()]
    );
    ids_once(&e.doc);
}

#[test]
fn a_chain_goes_into_the_free_slots_in_its_order() {
    let doc = set_up();
    let chain = chain_of(&doc, StripId::Track(T1)).unwrap();
    assert_eq!(chain.len(), 2);
    // The master has its limiter in slot 0.
    let e = put_chain(&doc, StripId::Master, &chain).unwrap();
    assert_eq!(
        e.step,
        StepKind::PutEffectChain {
            strip: StripId::Master
        }
    );
    let master = &e.doc.master;
    assert_eq!(master.inserts[0], doc.master.inserts[0]);
    assert_eq!(
        master.inserts[1].as_ref().unwrap().kind(),
        Some(EffectKind::Reverb)
    );
    assert_eq!(master.inserts[1].as_ref().unwrap().values()[0], 2.5);
    assert!(master.inserts[2].as_ref().unwrap().plugin_ref().is_some());
    ids_once(&e.doc);
}

#[test]
fn a_chain_that_does_not_fit_or_is_empty_changes_nothing() {
    let doc = set_up();
    let chain = chain_of(&doc, StripId::Track(T1)).unwrap();
    let mut full = chain.clone();
    full.extend(chain.iter().cloned());
    full.extend(chain.iter().cloned());
    assert_eq!(
        put_chain(&doc, StripId::Master, &full).unwrap_err(),
        EditError::SlotTaken
    );
    assert_eq!(
        put_chain(&doc, StripId::Master, &[]).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn a_song_template_keeps_the_mixer_and_time_but_no_clips() {
    let mut doc = set_up();
    doc.loop_range = crate::TickRange::new(0, Q);
    let t = song_template(&doc);
    assert_eq!(t.tracks.len(), doc.tracks.len());
    assert!(
        t.tracks
            .iter()
            .all(|t| t.clips.is_empty() && t.automation.is_empty())
    );
    assert_eq!(t.returns, doc.returns);
    assert_eq!(t.master, doc.master);
    assert_eq!(t.timeline, doc.timeline);
    assert_eq!(t.loop_range, None);
    // The mute stays with the song's mixer.
    assert!(t.tracks[0].muted);
}

#[test]
fn a_sound_of_the_songs_audio_becomes_the_sine_wave() {
    let doc = set_up();
    let mut track = Track::clone(&doc.tracks[0]);
    let audio = Arc::new(crate::AudioSource {
        id: crate::AudioId(9),
        uid: [7; 16],
        file: "ループ.wav".to_owned(),
        frames: 48_000,
        sample_rate: 48_000,
        channels: 2,
        bits: Some(24),
        sha256: None,
    });
    let sampler = crate::sampler::SamplerRef {
        id: crate::sampler::SamplerId(0),
        name: "ループ".into(),
        audio,
        first_frame: 0,
        frames: 48_000,
        form: crate::sampler::SamplerForm::Keys(crate::sampler::KeysForm::new(48_000)),
        kept: crate::Kept::NONE,
    };
    track.instrument = InstrumentRef::Sampler(Arc::new(sampler));
    assert_eq!(track_template(&track).instrument, InstrumentRef::SINE);
}

/// A vocal track with 「くっきり」 (its effects marked as the preset's), kept as a template.
fn voiced() -> (Doc, Track) {
    let (e, vocal) = edit::add_vocal_track(&Doc::new_default(), None, crate::Language::Ja).unwrap();
    let doc = ok(crate::voice::set_voice_preset(
        &e.doc,
        vocal,
        Some(crate::VoicePreset::Clear),
    ));
    let original = Track::clone(doc.track(vocal).unwrap());
    assert!(!crate::voice::changed(&original));
    (doc, original)
}

#[test]
fn a_track_from_a_template_with_a_voice_preset_has_the_preset_as_it_was() {
    let (doc, original) = voiced();
    let (e, copy) = add_track_from_template(&doc, &original).unwrap();
    let t = e.doc.track(copy).unwrap();
    assert_eq!(t.voice, original.voice);
    assert!(!crate::voice::changed(t), "shown as changed by hand");
    // Choosing the preset again fits; 「なし」 takes its effects away.
    let again = crate::voice::set_voice_preset(&e.doc, copy, Some(crate::VoicePreset::Clear));
    assert!(!matches!(again, Err(EditError::SlotTaken)));
    let none = ok(crate::voice::set_voice_preset(&e.doc, copy, None));
    let left = none
        .track(copy)
        .unwrap()
        .channel
        .inserts
        .iter()
        .flatten()
        .count();
    assert_eq!(left, 0);
}

#[test]
fn a_template_kept_with_no_marked_effects_brings_them_back_as_plain_effects() {
    let (doc, mut original) = voiced();
    for insert in original.channel.inserts.iter_mut().flatten() {
        insert.voice = false;
    }
    let (e, copy) = add_track_from_template(&doc, &original).unwrap();
    let t = e.doc.track(copy).unwrap();
    assert_eq!(t.voice, None);
    assert!(!crate::voice::changed(t));
    let count = |t: &Track| t.channel.inserts.iter().flatten().count();
    assert_eq!(count(t), count(&original));
}

#[test]
fn a_chain_kept_of_a_voice_preset_is_owned_by_no_preset() {
    let (doc, original) = voiced();
    let chain = chain_of(&doc, StripId::Track(original.id)).unwrap();
    assert!(!chain.is_empty());
    assert!(chain.iter().all(|i| !i.voice));
}

#[test]
fn a_song_template_keeps_no_mark_of_what_it_left_out() {
    let mut doc = Doc::new_default();
    let mut steps = crate::History::new();
    let w = crate::notes::write_notes(
        &doc,
        crate::notes::WriteAt::Track(T1),
        &[Note {
            start: 0,
            length: 240,
            key: 60,
            velocity: 90,
            from: None,
            made: crate::Made::New,
        }],
    )
    .unwrap();
    steps.set_author(crate::Author::Ai);
    steps.apply(&mut doc, w.edit);
    assert_eq!(doc.made.of(crate::Thing::Clip(w.clip)), crate::Made::Ai);
    let kept = song_template(&doc);
    assert!(kept.tracks.iter().all(|t| t.clips.is_empty()));
    assert!(
        kept.made.is_empty(),
        "{:?}",
        kept.made.iter().collect::<Vec<_>>()
    );
}
