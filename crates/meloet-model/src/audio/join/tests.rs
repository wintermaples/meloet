use super::*;
use crate::arrange::{join_clips, move_clips};
use crate::audio::clips::{set_clip_fade, set_clip_gain};
use crate::audio::comp::set_comp;
use crate::audio::record::{NewAudioTake, VocalRecording, add_vocal_recordings};
use crate::audio::stretch::set_clip_semitones;
use crate::audio::{ClipGain, CompPiece};
use crate::edit::{add_vocal_track, delete_clips, rename_track};
use crate::history::History;
use crate::time::{TICKS_PER_QUARTER, Tempo};
use crate::{FadeEnd, Language, timeline};

const BAR: u64 = 4 * TICKS_PER_QUARTER;
/// A bar at 120 a minute, at 48 kHz.
const BAR_FRAMES: u64 = 96_000;

/// `doc` with a recording of `bars` from bar `from + 1` on `track`, its file of its own
/// (`n`), `laps` takes long. Returns the clip.
fn recorded(doc: &Doc, track: TrackId, n: u8, from: u64, bars: u64, laps: u64) -> (Doc, ClipId) {
    let lap = |i: u64| NewAudioTake {
        origin: from * BAR,
        length: bars * BAR,
        first_frame: i * bars * BAR_FRAMES,
        frames: bars * BAR_FRAMES,
    };
    let recording = VocalRecording {
        track,
        audio: NewAudio {
            uid: [n; 16],
            file: format!("歌 {n}.wav"),
            frames: laps * bars * BAR_FRAMES,
            sample_rate: 48_000,
            channels: 1,
            bits: Some(24),
        },
        takes: (0..laps).map(lap).collect(),
    };
    let (e, added) = add_vocal_recordings(doc, vec![recording], None).unwrap();
    (e.doc, added[0].clip)
}

/// At 120 a minute, on a vocal track: 「歌」 bars 1–3 with fades and −4 dB, a gap, then
/// bars 4–5 three semitones up, and bars 6–7. Returns the song, the track and the clips.
fn song() -> (Doc, TrackId, [ClipId; 3]) {
    let doc = Doc::new_default();
    let doc = (timeline::set_tempo(&doc, Tempo::from_centi(12_000).unwrap()).unwrap()).doc;
    let (e, track) = add_vocal_track(&doc, None, Language::Ja).unwrap();
    let (doc, a) = recorded(&e.doc, track, 1, 0, 2, 1);
    let doc = set_clip_fade(&doc, a, FadeEnd::In, 900).unwrap().doc;
    let doc = set_clip_fade(&doc, a, FadeEnd::Out, 1_900).unwrap().doc;
    let doc = (set_clip_gain(&doc, a, ClipGain::from_db(-4.0).unwrap()).unwrap()).doc;
    let (doc, b) = recorded(&doc, track, 2, 3, 1, 1);
    let doc = set_clip_semitones(&doc, b, 3).unwrap().doc;
    let (doc, c) = recorded(&doc, track, 3, 5, 1, 1);
    (doc, track, [a, b, c])
}

fn audio(frames: u64) -> NewAudio {
    NewAudio {
        uid: [40; 16],
        file: "歌 30.wav".to_owned(),
        frames,
        sample_rate: 48_000,
        channels: 2,
        bits: Some(24),
    }
}

fn spans(doc: &Doc, track: TrackId) -> Vec<(ClipId, u64, u64)> {
    let t = doc.track(track).unwrap();
    t.clips.iter().map(|c| (c.id, c.start, c.end)).collect()
}

#[test]
fn two_clips_with_a_gap_become_one_that_plays_the_new_file_as_it_is() {
    let (doc, track, [a, b, c]) = song();
    let join = audio_join(&doc, &[b, a, b]).unwrap();
    assert_eq!(join.track, track);
    assert_eq!(join.first(), a);
    assert_eq!((join.span().start(), join.span().end()), (0, 4 * BAR));
    let ids: Vec<ClipId> = join.clips.iter().map(|c| c.id).collect();
    assert_eq!(ids, [a, b]);
    let files: Vec<String> = join.sources().iter().map(|s| s.file.clone()).collect();
    assert_eq!(files, ["歌 1.wav", "歌 2.wav"]);
    assert_eq!(join.timeline, doc.timeline);

    let next = doc.next_id;
    let (e, joined) = join_audio(&doc, &join, audio(4 * BAR_FRAMES)).unwrap();
    assert_eq!(joined, a);
    assert_eq!(e.step, StepKind::JoinClips { clip: a, count: 2 });
    let new = &e.doc;
    assert_eq!(spans(new, track), [(a, 0, 4 * BAR), (c, 5 * BAR, 6 * BAR)]);
    let (_, clip) = new.clip(a).unwrap();
    assert_eq!(clip.name, doc.clip(a).unwrap().1.name);
    assert_eq!((clip.active, clip.comp.len()), (0, 0));
    assert_eq!(clip.takes.shape(), Some(&AudioShape::RECORDED));
    let [shown] = clip.takes.vocal() else {
        panic!("one take")
    };
    assert_eq!(shown.offset, 0);
    let take = &shown.take;
    assert_eq!(take.id, TakeId(next + 1));
    assert_eq!((take.first_frame, take.frames), (0, 4 * BAR_FRAMES));
    assert!(take.fixes.is_empty());
    let sync = take.sync.as_ref().expect("it follows the song's tempo");
    assert_eq!(*sync, SourceTempo::from_timeline(&doc.timeline, 0));
    assert!(
        sync.is_the_songs(&new.timeline, 0, 4 * BAR),
        "nothing to stretch"
    );
    let source = &take.source;
    assert_eq!(source.id, AudioId(next));
    assert_eq!(
        (source.uid, source.file.as_str(), source.frames),
        ([40; 16], "歌 30.wav", 4 * BAR_FRAMES)
    );
    assert_eq!((source.sample_rate, source.channels), (48_000, 2));
    assert_eq!((source.bits, source.sha256), (Some(24), None));
    assert_eq!(new.audio.len(), doc.audio.len() + 1);
    assert_eq!(new.audio.last(), Some(source));
    assert_eq!(new.next_id, next + 2);
    // The third clip and the table's files are as they were.
    assert!(Arc::ptr_eq(
        &doc.track(track).unwrap().clips[2],
        &new.track(track).unwrap().clips[1]
    ));
    assert_eq!(new.audio[..doc.audio.len()], doc.audio[..]);
}

#[test]
fn a_clip_that_starts_later_than_the_song_follows_the_tempo_from_its_start() {
    let (doc, track, [_, b, c]) = song();
    let doc =
        (timeline::add_tempo_point(&doc, 4 * BAR + BAR / 2, Tempo::from_centi(9_000).unwrap()))
            .unwrap()
            .doc;
    let join = audio_join(&doc, &[b, c]).unwrap();
    let (e, _) = join_audio(&doc, &join, audio(3 * BAR_FRAMES)).unwrap();
    let clip = &e.doc.track(track).unwrap().clips[1];
    assert_eq!((clip.id, clip.start, clip.end), (b, 3 * BAR, 6 * BAR));
    let sync = clip.active_audio().unwrap().take.sync.as_ref().unwrap();
    assert_eq!(*sync, SourceTempo::from_timeline(&doc.timeline, 3 * BAR));
    assert_eq!(sync.tempo, Tempo::from_centi(12_000).unwrap());
    assert_eq!(sync.points.len(), 1, "the change inside it is kept");
    assert!(sync.is_the_songs(&e.doc.timeline, 3 * BAR as i64, 6 * BAR));
}

#[test]
fn the_files_of_a_comp_are_all_the_takes_of_its_pieces() {
    let (doc, track, [_, _, c]) = song();
    let (doc, d) = recorded(&doc, track, 4, 7, 2, 3);
    let pieces = [
        CompPiece { from: 0, take: 0 },
        CompPiece { from: BAR, take: 2 },
    ];
    let doc = set_comp(&doc, d, (7 * BAR, 9 * BAR), &pieces).unwrap().doc;
    let join = audio_join(&doc, &[c, d]).unwrap();
    let files: Vec<String> = join.sources().iter().map(|s| s.file.clone()).collect();
    assert_eq!(files, ["歌 3.wav", "歌 4.wav"], "one file, once");
    // A comp is joined as it sounds; the joined clip has no comp.
    let (e, _) = join_audio(&doc, &join, audio(4 * BAR_FRAMES)).unwrap();
    let joined = e.doc.clip(c).unwrap().1;
    assert!(joined.comp.is_empty());
    assert_eq!(joined.takes.len(), 1);
}

#[test]
fn nothing_is_joined_unless_two_neighbours_of_one_vocal_track() {
    let (doc, _, [a, b, c]) = song();
    assert_eq!(audio_join(&doc, &[a]).unwrap_err(), EditError::Unchanged);
    assert_eq!(audio_join(&doc, &[a, a]).unwrap_err(), EditError::Unchanged);
    assert_eq!(audio_join(&doc, &[]).unwrap_err(), EditError::Unchanged);
    // `b` lies between and is not given.
    assert_eq!(audio_join(&doc, &[a, c]).unwrap_err(), EditError::Unchanged);
    assert_eq!(
        audio_join(&doc, &[a, ClipId(999)]).unwrap_err(),
        EditError::NoSuchClip(ClipId(999))
    );
    // Another vocal track.
    let (e, other) = add_vocal_track(&doc, None, Language::Ja).unwrap();
    let (doc, o) = recorded(&e.doc, other, 9, 0, 1, 1);
    assert_eq!(audio_join(&doc, &[a, o]).unwrap_err(), EditError::Unchanged);
    // Keys clips go the way of `join_clips`, and vocal clips not.
    let keys = doc.tracks[0].id;
    let (e, k1) = crate::notes::create_clip(&doc, keys, 0).unwrap();
    let (e, k2) = crate::notes::create_clip(&e.doc, keys, 8 * BAR).unwrap();
    let doc = e.doc;
    assert_eq!(
        audio_join(&doc, &[k1, k2]).unwrap_err(),
        EditError::WrongKind
    );
    assert_eq!(join_clips(&doc, &[a, b]).unwrap_err(), EditError::NotKeys);
    assert!(join_clips(&doc, &[k1, k2]).is_ok());
    assert!(audio_join(&doc, &[a, b, c]).is_ok());
}

#[test]
fn the_file_is_dropped_when_the_clips_or_the_tempo_changed_meanwhile() {
    let (doc, track, [a, b, c]) = song();
    let join = audio_join(&doc, &[a, b]).unwrap();
    let file = || audio(4 * BAR_FRAMES);
    let refused = |doc: &Doc| join_audio(doc, &join, file()).unwrap_err();

    let louder = (set_clip_gain(&doc, b, ClipGain::from_db(2.0).unwrap()).unwrap()).doc;
    assert_eq!(refused(&louder), EditError::Unchanged);
    let moved = move_clips(&doc, &[b], BAR as i64 / 2, 0, false)
        .unwrap()
        .edit
        .doc;
    assert_eq!(refused(&moved), EditError::Unchanged);
    let gone = delete_clips(&doc, &[b], false).unwrap().doc;
    assert_eq!(refused(&gone), EditError::Unchanged);
    let gone = delete_clips(&doc, &[a], false).unwrap().doc;
    assert_eq!(refused(&gone), EditError::Unchanged);
    let faster = (timeline::set_tempo(&doc, Tempo::from_centi(13_000).unwrap()).unwrap()).doc;
    assert_eq!(refused(&faster), EditError::Unchanged);
    let joined = join_audio(&doc, &join, file()).unwrap().0.doc;
    assert_eq!(refused(&joined), EditError::Unchanged, "once only");

    // What does not touch them does not matter: the step goes onto the song as it is now.
    let renamed = rename_track(&doc, track, "声").unwrap().doc;
    let (e, _) = join_audio(&renamed, &join, file()).unwrap();
    assert_eq!(e.doc.track(track).unwrap().name, "声");
    assert_eq!(
        spans(&e.doc, track),
        [(a, 0, 4 * BAR), (c, 5 * BAR, 6 * BAR)]
    );
    let moved_c = move_clips(&doc, &[c], BAR as i64, 0, false)
        .unwrap()
        .edit
        .doc;
    assert!(join_audio(&moved_c, &join, file()).is_ok());
}

#[test]
fn audio_that_cannot_be_is_not_put_in() {
    let (doc, _, [a, b, _]) = song();
    let join = audio_join(&doc, &[a, b]).unwrap();
    let bad = [
        audio(0),
        NewAudio {
            sample_rate: 0,
            ..audio(10)
        },
        NewAudio {
            channels: 3,
            ..audio(10)
        },
        NewAudio {
            file: String::new(),
            ..audio(10)
        },
    ];
    for audio in bad {
        assert_eq!(
            join_audio(&doc, &join, audio).unwrap_err(),
            EditError::BadTake(0)
        );
    }
}

#[test]
fn undo_and_redo_bring_back_the_clips_and_the_joined_clip_again_and_again() {
    let (doc, _, [a, b, _]) = song();
    let join = audio_join(&doc, &[a, b]).unwrap();
    let e = join_audio(&doc, &join, audio(4 * BAR_FRAMES)).unwrap().0;
    let joined = e.doc.clone();
    let mut history = History::new();
    let mut now = doc.clone();
    history.apply(&mut now, e);
    assert_eq!(now, joined);
    // Ids are never given twice: `next_id` stays where the step took it.
    let same = |a: &Doc, b: &Doc| {
        assert_eq!(
            Doc {
                next_id: 0,
                ..a.clone()
            },
            Doc {
                next_id: 0,
                ..b.clone()
            }
        );
    };
    for _ in 0..2 {
        assert_eq!(
            history.undo(&mut now),
            Some(StepKind::JoinClips { clip: a, count: 2 })
        );
        same(&now, &doc);
        assert!(
            history.redo(&mut now).is_some(),
            "the joined clip comes back"
        );
        same(&now, &joined);
        assert_eq!(now.audio.last(), joined.audio.last(), "the same file");
    }
}
