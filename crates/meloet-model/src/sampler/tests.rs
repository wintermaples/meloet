use super::*;
use crate::audio::clips::ImportedAudio;
use crate::audio::record::NewAudio;
use crate::history::History;

const RATE: u32 = 48_000;

fn file(frames: u64) -> ImportedAudio {
    ImportedAudio {
        audio: NewAudio {
            uid: [7; 16],
            file: "ループ.wav".to_owned(),
            frames,
            sample_rate: RATE,
            channels: 2,
            bits: Some(24),
        },
        sha256: [1; 32],
        name: "ループ".to_owned(),
    }
}

/// The default song with a file of two seconds in its audio table.
fn with_file() -> (Doc, Arc<AudioSource>) {
    add_audio_source(&Doc::new_default(), file(2 * u64::from(RATE))).unwrap()
}

fn sound(audio: &Arc<AudioSource>, form: SamplerForm) -> SamplerRef {
    SamplerRef {
        id: SamplerId(0),
        name: "ループ".into(),
        audio: audio.clone(),
        first_frame: 0,
        frames: audio.frames,
        form,
        kept: Kept::NONE,
    }
}

fn sampler_of(doc: &Doc, track: TrackId) -> Arc<SamplerRef> {
    match &doc.track(track).unwrap().instrument {
        InstrumentRef::Sampler(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_keys_form_is_brought_into_its_piece() {
    let frames = 10_000;
    let k = KeysForm::new(frames);
    assert_eq!(k.tidied(frames), k);
    let wild = KeysForm {
        start: 20_000,
        end: 3,
        looped: Some((0, 9_999_999)),
        root: 200,
        attack_ms: 99_999,
        decay_ms: 5,
        sustain: 250,
        release_ms: 10_001,
    };
    let t = wild.tidied(frames);
    assert_eq!((t.start, t.end), (frames - MIN_FRAMES, frames));
    assert_eq!(t.looped, Some((frames - MIN_FRAMES, frames)));
    assert_eq!((t.root, t.sustain), (127, 100));
    assert_eq!(
        (t.attack_ms, t.release_ms),
        (MAX_ENVELOPE_MS, MAX_ENVELOPE_MS)
    );
    assert_eq!(t.tidied(frames), t, "tidied twice is tidied once");
    let short_loop = KeysForm {
        looped: Some((5_000, 5_010)),
        ..k
    };
    assert_eq!(
        short_loop.tidied(frames).looped,
        Some((5_000, 5_000 + MIN_FRAMES))
    );
}

#[test]
fn what_a_sound_must_be() {
    let (_, audio) = with_file();
    let frames = audio.frames;
    let keys = sound(&audio, SamplerForm::Keys(KeysForm::new(frames)));
    assert!(keys.is_valid());
    assert_eq!(keys.group(), InstrumentGroup::Synth);
    assert_eq!(keys.drum_rows(), None);
    let past = SamplerRef {
        first_frame: 1,
        ..keys.clone()
    };
    assert!(!past.is_valid(), "the piece goes past the file");
    let untidy = keys.with_form(SamplerForm::Keys(KeysForm {
        end: frames + 1,
        ..KeysForm::new(frames)
    }));
    assert!(!untidy.is_valid());
    let slices = |cuts: &[u64]| {
        sound(
            &audio,
            SamplerForm::Slices(SlicesForm {
                by: SliceBy::Onsets,
                cuts: cuts.into(),
            }),
        )
    };
    assert!(slices(&[0, 100, 2_000]).is_valid());
    assert_eq!(slices(&[0, 100, 2_000]).group(), InstrumentGroup::Drums);
    assert_eq!(slices(&[0, 100, 2_000]).drum_rows(), Some(vec![38, 37, 36]));
    assert!(!slices(&[]).is_valid());
    assert!(!slices(&[0, 0]).is_valid());
    assert!(!slices(&[5, 3]).is_valid());
    assert!(!slices(&[frames]).is_valid());
    let many: Vec<u64> = (0..=MAX_SLICES as u64).map(|i| i * 100).collect();
    assert!(!slices(&many).is_valid());
    assert!(slices(&many[..MAX_SLICES]).is_valid());
    // A minute at most.
    let long = add_audio_source(&Doc::new_default(), file(61 * u64::from(RATE)))
        .unwrap()
        .1;
    let whole = sound(&long, SamplerForm::Keys(KeysForm::new(long.frames)));
    assert!(!whole.is_valid());
    let minute = SamplerRef::most_frames(RATE);
    let cut = SamplerRef {
        frames: minute,
        form: SamplerForm::Keys(KeysForm::new(minute)),
        ..whole
    };
    assert!(cut.is_valid());
}

#[test]
fn cuts_at_onsets() {
    let ms = |n: u64| n * u64::from(RATE) / 1000;
    let frames = ms(2_000);
    assert_eq!(super::cuts_at_onsets(&[], frames, RATE), [0]);
    // An onset right at the head is the head; one later leaves the silence before it out.
    assert_eq!(
        super::cuts_at_onsets(&[(ms(10), 1.0), (ms(500), 0.5)], frames, RATE),
        [0, ms(500)]
    );
    assert_eq!(
        super::cuts_at_onsets(&[(ms(100), 1.0), (ms(500), 0.5)], frames, RATE),
        [ms(100), ms(500)]
    );
    // Too near the one before, or past the end.
    assert_eq!(
        super::cuts_at_onsets(
            &[
                (ms(100), 1.0),
                (ms(110), 0.9),
                (ms(200), 0.3),
                (frames, 1.0)
            ],
            frames,
            RATE
        ),
        [ms(100), ms(200)]
    );
    // Of more than 64, the first and the 63 strongest, in order.
    let onsets: Vec<(u64, f32)> = (0..100u64)
        .map(|i| (ms(100) + i * ms(40), if i % 3 == 0 { 0.2 } else { 0.9 }))
        .collect();
    let cuts = super::cuts_at_onsets(&onsets, ms(10_000), RATE);
    assert_eq!(cuts.len(), MAX_SLICES);
    assert_eq!(cuts[0], ms(100));
    assert!(cuts.windows(2).all(|w| w[0] < w[1]));
    let weak = |at: u64| onsets.iter().any(|&(o, s)| o == at && s < 0.5);
    assert_eq!(cuts[1..].iter().filter(|&&c| weak(c)).count(), 0);
}

#[test]
fn cuts_at_beats() {
    let frames = 4 * u64::from(RATE);
    // 120 a minute: a beat is half a second.
    let beat = f64::from(RATE) / 2.0;
    let cuts = super::cuts_at_beats(1_000, beat, frames, RATE);
    assert_eq!(cuts.len(), 8);
    assert_eq!(cuts[..3], [1_000, 25_000, 49_000]);
    assert_eq!(super::cuts_at_beats(0, 0.0, frames, RATE), [0]);
    let tiny = super::cuts_at_beats(0, 10.0, frames, RATE);
    assert_eq!(tiny.len(), MAX_SLICES);
}

#[test]
fn making_a_sound_is_one_step_with_a_track() {
    let (doc, audio) = with_file();
    let mut history = History::new();
    let mut now = doc.clone();
    let first = doc.tracks[0].id;
    let made = sound(&audio, SamplerForm::Keys(KeysForm::new(audio.frames)));
    let (edit, track) = make_sampler(&doc, Some(first), made.clone(), Language::Ja).unwrap();
    assert_eq!(edit.step, StepKind::MakeSampler { track });
    assert_eq!(edit.doc.tracks.len(), 2);
    assert_eq!(edit.doc.tracks[1].id, track);
    assert_eq!(edit.doc.tracks[1].name, "ループ");
    let s = sampler_of(&edit.doc, track);
    assert_eq!(s.id, SamplerId(doc.next_id));
    assert_eq!(s.form, made.form);
    assert!(edit.doc.next_id > s.id.0 && edit.doc.next_id > track.0);
    assert_ne!(track.0, s.id.0);
    history.apply(&mut now, edit.clone());
    assert_eq!(samplers(&now).len(), 1);
    assert_eq!(
        history.undo(&mut now),
        Some(StepKind::MakeSampler { track })
    );
    assert_eq!(now.tracks.len(), 1);
    // A second one gets a name of its own.
    let (again, _) = make_sampler(&edit.doc, None, made, Language::Ja).unwrap();
    assert_eq!(again.doc.tracks[2].name, "ループ 2");
    assert_eq!(samplers(&again.doc).len(), 2);
}

#[test]
fn a_sound_that_cannot_be_is_not_made() {
    let (doc, audio) = with_file();
    let bad = SamplerRef {
        frames: audio.frames + 1,
        ..sound(&audio, SamplerForm::Keys(KeysForm::new(audio.frames)))
    };
    assert_eq!(
        make_sampler(&doc, None, bad, Language::Ja).unwrap_err(),
        EditError::BadSampler
    );
    let elsewhere = add_audio_source(&Doc::new_default(), file(500)).unwrap().1;
    let not_in_song = sound(&elsewhere, SamplerForm::Keys(KeysForm::new(500)));
    let not_in_song = SamplerRef {
        audio: Arc::new(AudioSource {
            id: crate::AudioId(9_999),
            ..(*elsewhere).clone()
        }),
        ..not_in_song
    };
    assert_eq!(
        make_sampler(&doc, None, not_in_song, Language::Ja).unwrap_err(),
        EditError::BadSampler
    );
    let mut empty = file(0);
    empty.audio.file = "x.wav".into();
    assert_eq!(
        add_audio_source(&doc, empty).unwrap_err(),
        EditError::BadSampler
    );
}

#[test]
fn a_change_reaches_every_track_of_the_sound() {
    let (doc, audio) = with_file();
    let made = sound(&audio, SamplerForm::Keys(KeysForm::new(audio.frames)));
    let (e, a) = make_sampler(&doc, None, made.clone(), Language::Ja).unwrap();
    let (e2, other) = make_sampler(&e.doc, None, made, Language::Ja).unwrap();
    // A third track plays the first sound too.
    let shared = sampler_of(&e2.doc, a);
    let mut doc = e2.doc.clone();
    let mut t = Track::clone(&doc.tracks[0]);
    t.instrument = InstrumentRef::Sampler(shared.clone());
    doc.tracks[0] = Arc::new(t);
    let first = doc.tracks[0].id;
    let form = SamplerForm::Keys(KeysForm {
        root: 48,
        looped: Some((1_000, 20_000)),
        ..KeysForm::new(audio.frames)
    });
    let edit = set_sampler(&doc, a, form.clone()).unwrap();
    assert_eq!(edit.step, StepKind::SetSampler { track: a });
    assert_eq!(sampler_of(&edit.doc, a).form, form);
    assert_eq!(sampler_of(&edit.doc, first).form, form);
    assert_eq!(sampler_of(&edit.doc, first).id, shared.id);
    assert_ne!(sampler_of(&edit.doc, other).form, form, "another sound");
    assert_eq!(samplers(&edit.doc).len(), 2);
    assert_eq!(
        set_sampler(&edit.doc, a, form).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        set_sampler(
            &edit.doc,
            a,
            SamplerForm::Slices(SlicesForm {
                by: SliceBy::Beats,
                cuts: Arc::from([]),
            })
        )
        .unwrap_err(),
        EditError::BadSampler
    );
    // Into slices, and back.
    let sliced = SamplerForm::Slices(SlicesForm {
        by: SliceBy::Beats,
        cuts: Arc::from([0, 24_000, 48_000]),
    });
    let e = set_sampler(&edit.doc, first, sliced).unwrap();
    assert_eq!(
        e.doc.track(a).unwrap().instrument.group(),
        InstrumentGroup::Drums
    );
    assert_eq!(
        set_sampler(&e.doc, TrackId(9_999), SamplerForm::Keys(KeysForm::new(10))).unwrap_err(),
        EditError::NoSuchTrack(TrackId(9_999))
    );
}
