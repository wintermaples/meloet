use std::sync::Arc;

use meloet_model::mixer::Pan;
use meloet_model::{ClipGain, set_clip_gain};
use meloet_model::{StripId, TempoMap, TickRange, TrackId, mixer};
use meloet_protocol::{ExportFormat, ExportLoudness, ExportTail};

use super::*;
use crate::audiofiles::bounced::adopt;
use crate::export::fixture::{Place, RATE, Run, read_wav, song};
use crate::exporting::info::SongInfo;
use crate::exporting::{ExportJob, ExportNews, ExportTarget};
use crate::pcm::feed_clip;

fn render(place: &Place, id: u64, doc: &Doc, span: TickRange) -> Run {
    let job = ExportJob {
        id,
        doc: Arc::new(doc.clone()),
        span,
        per_track: false,
        tail: ExportTail::Off,
        realtime: false,
        skip: Vec::new(),
        sample_rate: RATE,
        measure: None,
    };
    let run = place.start(place.setup(job));
    run.rendered();
    run
}

/// The song with `track` alone and every clip of it, through a strip and a master that do
/// nothing: what its clips put into the strip while playing.
fn clips_alone(song: &Doc, track: TrackId) -> Doc {
    let t = song.track(track).unwrap();
    let join = AudioJoin {
        track,
        clips: t.clips.clone(),
        timeline: song.timeline.clone(),
    };
    Doc {
        audio: song.audio.clone(),
        ..join_doc(song, &join).unwrap()
    }
}

/// The song of the export's tests with its vocal track's three clips: bars 2–3 with fades
/// and −4 dB, a bar of nothing, bar 5 three semitones up, and bar 6 stretched by the tempo
/// that changes in its middle. The track has a pan and a fader of its own, which the join
/// leaves out.
fn three_clips() -> (Doc, TrackId, AudioJoin) {
    let (doc, parts) = song();
    let strip = StripId::Track(parts.vocals);
    let doc = mixer::set_pan(&doc, strip, Pan::new(-60)).unwrap().doc;
    let doc = (mixer::set_gain(&doc, strip, meloet_model::Gain::from_db(-9.0)).unwrap()).doc;
    let ids: Vec<u32> = (doc.track(parts.vocals).unwrap().clips.iter())
        .map(|c| c.id.0)
        .collect();
    let ids: Vec<meloet_model::ClipId> = ids.into_iter().map(meloet_model::ClipId).collect();
    let join = audio_join(&doc, &ids).unwrap();
    (doc, parts.vocals, join)
}

#[test]
fn the_song_to_render_has_only_the_clips_and_a_strip_that_does_nothing() {
    let (doc, vocals, join) = three_clips();
    let first_two = AudioJoin {
        clips: join.clips[..2].to_vec(),
        ..join.clone()
    };
    let alone = join_doc(&doc, &first_two).unwrap();
    let [t] = &alone.tracks[..] else {
        panic!("one track")
    };
    assert_eq!(t.id, vocals);
    assert_eq!(t.clips, first_two.clips);
    assert!(!t.muted && t.automation.is_empty() && t.voice.is_none());
    assert_eq!(t.channel, Channel::default());
    assert_eq!(t.sends, meloet_model::NO_SENDS);
    assert_eq!(*alone.master, Channel::default());
    assert!(alone.master_lanes.is_empty() && alone.folders.is_empty());
    assert!(alone.returns.iter().all(|r| r.muted));
    let files: Vec<String> = alone.audio.iter().map(|s| s.file.clone()).collect();
    assert_eq!(files, ["歌 1.wav", "歌 2.wav"]);
    assert_eq!(alone.timeline, doc.timeline);
    assert!(
        join_doc(
            &doc,
            &AudioJoin {
                track: TrackId(999),
                ..join
            }
        )
        .is_none()
    );
}

/// Renders the clips of `join` as the join renders them, writes them as the join writes
/// them ([`JOIN_BITS`]) into the work place, takes the file in under `name` and makes the
/// step. Returns the song after it, what was rendered and what the file holds.
fn joined(place: &Place, doc: &Doc, join: &AudioJoin, name: &str) -> (Doc, Vec<f32>, Vec<f32>) {
    let run = render(place, 1, &join_doc(doc, join).unwrap(), join.span());
    let rendered = run.pass(0);
    let work = place.store.work_dir().unwrap();
    let temp = work.join(".bounce-join.wav");
    run.handle.finish(ExportTarget {
        path: temp.clone(),
        format: ExportFormat::Wav,
        sample_rate: RATE,
        bits: JOIN_BITS,
        loudness: ExportLoudness::AsIs,
        mp3_kbps: meloet_protocol::EXPORT_MP3_DEFAULT_KBPS,
        info: SongInfo::default(),
    });
    run.until("finished", |n| matches!(n, ExportNews::Finished { .. }));
    let audio = adopt(&place.store, &temp, name, &[]).unwrap();
    assert_eq!(audio.frames as usize, rendered.len() / 2);
    assert_eq!(audio.bits, Some(32));
    let file = read_wav(&work.join(&audio.file));
    let (e, clip) = join_audio(doc, join, audio).unwrap();
    assert_eq!(clip, join.first());
    let after = e.doc;
    (place.store).set_sources(
        after
            .audio
            .iter()
            .map(|s| (s.uid, s.file.clone()))
            .collect(),
    );
    (after, rendered, file)
}

/// The clips are rendered as the join renders them and written in 32-bit floats into the
/// work place; the file is taken in and the step is made. The joined clip plays the file as
/// it is, and sounds as the three clips did, to the sample; the file has their fades, their
/// volume, their pitch and their stretch, and nothing between them.
#[test]
fn the_joined_clip_sounds_as_the_clips_did_with_silence_between() {
    let place = Place::new("join-same");
    let (doc, vocals, join) = three_clips();
    place.files_of(&doc);
    let span = join.span();
    let (after, rendered, file) = joined(&place, &doc, &join, "歌 60.wav");
    assert_eq!(file, rendered, "written as rendered");
    let clip = join.first();

    let map = TempoMap::new(&doc.timeline);
    let frame = |tick: u64| (map.seconds_at(tick as f64) * f64::from(RATE)).round() as usize;
    let head = frame(span.start());
    let at = |tick: u64| frame(tick) - head;
    let [plain, pitched, stretched] = &join.clips[..] else {
        panic!("three clips")
    };
    // Between the first and the second: nothing.
    let gap = &rendered[2 * at(plain.end)..2 * at(pitched.start)];
    assert!(!gap.is_empty() && gap.iter().all(|&s| s == 0.0));
    // The first plays its file at −4 dB, from nothing at its head.
    let source = read_wav(&place.store.work_dir().unwrap().join("歌 1.wav"));
    let first_frame = plain.active_audio().unwrap().take.first_frame as usize;
    let lower = 10f32.powf(-4.0 / 20.0);
    let head_peak = rendered[..2 * 40]
        .iter()
        .fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(
        head_peak < 1e-3,
        "the fade comes in from nothing: {head_peak}"
    );
    for j in 20_000..40_000 {
        let want = source[first_frame + j] * lower;
        assert!(
            (rendered[2 * j] - want).abs() < 1e-5 && rendered[2 * j + 1] == rendered[2 * j],
            "frame {j}: {} for {want}",
            rendered[2 * j]
        );
    }
    let fade_out_from = at(plain.end) - 2_000;
    let tail_peak =
        (rendered[2 * fade_out_from..2 * at(plain.end)].iter()).fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(tail_peak < 0.3 * lower, "the fade goes out: {tail_peak}");
    // The second is not its file as it is: it is three semitones up.
    let source = read_wav(&place.store.work_dir().unwrap().join("歌 2.wav"));
    let first_frame = pitched.active_audio().unwrap().take.first_frame as usize;
    let (from, to) = (at(pitched.start), at(pitched.end));
    let off = ((from + 5_000)..(to - 5_000))
        .map(|j| (rendered[2 * j] - source[first_frame + j - from]).abs())
        .fold(0.0f32, f32::max);
    assert!(off > 0.05, "pitched, not as the file is: {off}");
    let sounds = |a: usize, b: usize| rendered[2 * a..2 * b].iter().any(|s| s.abs() > 0.05);
    assert!(sounds(from, to) && sounds(at(stretched.start), at(stretched.end)));

    // The second and the third were made (pitched, stretched) for the file, as for playing;
    // the joined clip needs nothing made: it plays the file as it is.
    let map = Arc::new(TempoMap::new(&doc.timeline));
    let made = |clip: &meloet_model::song::Clip| {
        let feed = feed_clip(&map, RATE, clip).unwrap();
        crate::made::plan(&doc.timeline, &map, RATE, clip, &feed).map(|p| p.key)
    };
    assert!(made(plain).is_none());
    for clip in [pitched, stretched] {
        let key = made(clip).expect("made for playing");
        assert!(place.store.made_path(&key).is_some_and(|p| p.is_file()));
    }
    let joined = after.clip(clip).unwrap().1;
    let map = Arc::new(TempoMap::new(&after.timeline));
    let feed = feed_clip(&map, RATE, joined).unwrap();
    assert!(crate::made::plan(&after.timeline, &map, RATE, joined, &feed).is_none());
    // What the track's clips put into its strip, before and after: the same.
    let was = render(&place, 2, &clips_alone(&doc, vocals), span).pass(0);
    let now = render(&place, 3, &clips_alone(&after, vocals), span).pass(0);
    assert!(was == rendered, "the join renders what the clips play");
    assert!(
        now == was,
        "the joined clip plays what the clips did, to the sample"
    );
}

/// A clip turned up past full scale: the file keeps what goes over 1.0, whatever
/// 「録音の形」 is, and the joined clip sounds as the clips did.
#[test]
fn a_clip_turned_up_past_full_scale_keeps_its_peaks_in_the_file() {
    let place = Place::new("join-loud");
    let (doc, vocals, join) = three_clips();
    let loud = join.clips[0].id;
    let doc = (set_clip_gain(&doc, loud, ClipGain::from_db(12.0).unwrap()).unwrap()).doc;
    let join = audio_join(&doc, &[loud, join.clips[1].id]).unwrap();
    place.files_of(&doc);
    let (after, rendered, file) = joined(&place, &doc, &join, "歌 61.wav");
    let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(
        peak(&rendered) > 1.5,
        "the clip goes over: {}",
        peak(&rendered)
    );
    assert_eq!(file, rendered, "kept over 1.0, not cut");
    let span = join.span();
    let was = render(&place, 2, &clips_alone(&doc, vocals), span).pass(0);
    let now = render(&place, 3, &clips_alone(&after, vocals), span).pass(0);
    assert!(
        now == was,
        "the joined clip sounds as the clips did, to the sample"
    );
    assert!(peak(&now) > 1.5);
}
