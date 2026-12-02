//! The clip rules on a song alone: what they make, what they tell, and what they refuse.

use std::sync::Arc;

use meloet_core::ai::{AiRefusal, RuleView};
use meloet_model::history::StepKind;
use meloet_model::{ClipId, ClipTake, ClipTakes, Doc, Language, Take, TakeId, edit};

use super::*;

/// A bar of the song a person starts from (4/4).
const BAR: u64 = 7_680;

/// Keys tracks 1 and 2 and a vocal track 3; on track 1 an empty clip over bars 3 and 4
/// with two takes, the first shown. Returns the clip.
fn song() -> (Doc, ClipId) {
    let doc = Doc::new_default();
    let t1 = doc.tracks[0].id;
    let piano = doc.tracks[0].instrument.clone();
    let (added, t2) = edit::add_track(&doc, Some(t1), piano, Language::Ja).expect("a track");
    let (added, _) = edit::add_vocal_track(&added.doc, Some(t2), Language::Ja).expect("vocal");
    let (made, clip) = notes::create_clip_to(&added.doc, t1, 2 * BAR, 4 * BAR).expect("a clip");
    let mut doc = made.doc;
    let id = TakeId(doc.next_id);
    doc.next_id += 1;
    let track = Arc::make_mut(&mut doc.tracks[0]);
    let c = Arc::make_mut(&mut track.clips[0]);
    let ClipTakes::Keys(takes) = &mut c.takes else {
        panic!("a keys clip")
    };
    let first = takes[0].clone();
    takes.push(ClipTake {
        take: Arc::new(Take {
            id,
            ..(*first.take).clone()
        }),
        offset: first.offset,
    });
    (doc, clip)
}

fn span(doc: &Doc, clip: u32) -> (u64, u64) {
    let (_, c) = doc.clip(ClipId(clip)).expect("the clip");
    (c.start, c.end)
}

fn take_of(doc: &Doc, clip: ClipId) -> u32 {
    doc.clip(clip).expect("the clip").1.active_take_id().0
}

#[test]
fn a_clip_is_made_from_the_head_of_the_bar_four_bars_long_or_up_to_the_next_clip() {
    let (doc, _) = song();
    let view = RuleView::of(&doc);
    let (edit, wrote) = create_clip(&view, 2, BAR + 480).expect("made");
    assert_eq!(span(&edit.doc, wrote.clip), (BAR, 5 * BAR));
    assert!(
        matches!(edit.step, StepKind::CreateClip { clip } if clip.0 == wrote.clip),
        "{:?}",
        edit.step
    );
    assert_eq!(wrote.take, Some(take_of(&edit.doc, ClipId(wrote.clip))));
    assert!(wrote.notes.is_none());
    assert_eq!(edit.doc.tracks[1].clips.len(), 1);

    let (edit, wrote) = create_clip(&view, 1, 0).expect("made");
    assert_eq!(span(&edit.doc, wrote.clip), (0, 2 * BAR));
}

#[test]
fn a_clip_up_to_a_place_ends_at_the_first_head_of_a_bar_there_or_after_it() {
    let (doc, _) = song();
    let view = RuleView::of(&doc);
    let (edit, wrote) = create_clip_to(&view, 2, BAR + 10, 3 * BAR + 1).expect("made");
    assert_eq!(span(&edit.doc, wrote.clip), (BAR, 4 * BAR));
    assert_eq!(wrote.take, Some(take_of(&edit.doc, ClipId(wrote.clip))));
    let (edit, wrote) = create_clip_to(&view, 2, 0, 9 * BAR).expect("made");
    assert_eq!(span(&edit.doc, wrote.clip), (0, 9 * BAR));
}

#[test]
fn a_clip_is_refused_naming_the_clip_in_its_way() {
    let (doc, clip) = song();
    let view = RuleView::of(&doc);
    let in_the_way = AiRefusal::OverlapsClip {
        clip: clip.0,
        start: 2 * BAR,
        end: 4 * BAR,
    };
    assert_eq!(create_clip(&view, 1, 3 * BAR).unwrap_err(), in_the_way);
    assert_eq!(
        create_clip_to(&view, 1, 0, 2 * BAR + 1).unwrap_err(),
        in_the_way
    );
    assert_eq!(
        create_clip_to(&view, 1, BAR, 9 * BAR).unwrap_err(),
        in_the_way
    );
    // Up to its start only touches it.
    let (edit, wrote) = create_clip_to(&view, 1, 0, 2 * BAR).expect("made");
    assert_eq!(span(&edit.doc, wrote.clip), (0, 2 * BAR));
}

#[test]
fn a_wrong_track_a_vocal_track_or_a_place_off_the_song_is_refused() {
    let (doc, _) = song();
    let view = RuleView::of(&doc);
    for n in [0, 4] {
        assert_eq!(
            create_clip(&view, n, 0).unwrap_err(),
            AiRefusal::NoSuchTrack(n)
        );
        let to = create_clip_to(&view, n, MAX_TICK, 0);
        assert_eq!(to.unwrap_err(), AiRefusal::NoSuchTrack(n), "told first");
    }
    assert_eq!(create_clip(&view, 3, 0).unwrap_err(), AiRefusal::NotKeys);
    assert_eq!(
        create_clip_to(&view, 3, 0, BAR).unwrap_err(),
        AiRefusal::NotKeys
    );
    assert_eq!(
        create_clip(&view, 2, MAX_TICK).unwrap_err(),
        AiRefusal::OffTheSong
    );
    for (tick, end) in [(MAX_TICK, MAX_TICK), (0, MAX_TICK + 1)] {
        let to = create_clip_to(&view, 2, tick, end);
        assert_eq!(to.unwrap_err(), AiRefusal::OffTheSong);
    }
    // An end at the place or before it: nothing to make.
    for end in [BAR + 10, BAR + 5] {
        let to = create_clip_to(&view, 2, BAR + 10, end);
        assert_eq!(to.unwrap_err(), AiRefusal::Unchanged);
    }
}

#[test]
fn a_clip_is_named_and_the_take_it_shows_is_told() {
    let (doc, clip) = song();
    let (edit, wrote) = rename_clip(&RuleView::of(&doc), clip.0, "  サビ ").expect("named");
    assert_eq!(edit.doc.clip(clip).unwrap().1.name, "サビ");
    assert!(matches!(edit.step, StepKind::RenameClip { clip: c } if c == clip));
    assert_eq!(
        (wrote.clip, wrote.take),
        (clip.0, Some(take_of(&doc, clip)))
    );

    let named = RuleView::of(&edit.doc);
    assert_eq!(
        rename_clip(&named, clip.0, "サビ").unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        rename_clip(&named, clip.0, " ").unwrap_err(),
        AiRefusal::Unchanged
    );
    assert_eq!(
        rename_clip(&named, 999, "x").unwrap_err(),
        AiRefusal::NoSuchClip(999)
    );
}

#[test]
fn clips_are_deleted_together_or_none_when_one_is_not_there() {
    let (doc, clip) = song();
    let (made, other) = create_clip(&RuleView::of(&doc), 2, 0).expect("made");
    let view = RuleView::of(&made.doc);
    let edit = delete_clips(&view, &[clip.0, other.clip]).expect("deleted");
    assert!(edit.doc.tracks.iter().all(|t| t.clips.is_empty()));
    assert!(matches!(
        edit.step,
        StepKind::DeleteClips {
            count: 2,
            cut: false
        }
    ));
    let gone = delete_clips(&view, &[clip.0, 999]);
    assert_eq!(gone.unwrap_err(), AiRefusal::NoSuchClip(999));
    assert_eq!(delete_clips(&view, &[]).unwrap_err(), AiRefusal::Unchanged);
}

#[test]
fn another_take_is_shown_by_its_number_from_0_and_told() {
    let (doc, clip) = song();
    let view = RuleView::of(&doc);
    let takes: Vec<u32> = (doc.clip(clip).unwrap().1.keys().iter())
        .map(|t| t.take.id.0)
        .collect();
    let (edit, wrote) = take_shown(&view, clip.0, 1).expect("switched");
    assert_eq!(edit.doc.clip(clip).unwrap().1.active, 1);
    assert_eq!((wrote.clip, wrote.take), (clip.0, Some(takes[1])));

    assert_eq!(
        take_shown(&view, clip.0, 0).unwrap_err(),
        AiRefusal::Unchanged
    );
    // A take the clip does not have is told by the number asked.
    assert_eq!(
        take_shown(&view, clip.0, 2).unwrap_err(),
        AiRefusal::NoSuchTake(2)
    );
    assert_eq!(
        take_shown(&view, 999, 0).unwrap_err(),
        AiRefusal::NoSuchClip(999)
    );
}

#[test]
fn each_ask_is_named_as_the_tools_say_it() {
    assert_eq!(create(1, 0).0.name(), "create a clip");
    assert_eq!(create_to(1, 0, BAR).0.name(), "create a clip");
    assert_eq!(rename(1, "a".into()).0.name(), "rename a clip");
    assert_eq!(delete(vec![1]).name(), "delete clips");
    assert_eq!(switch_take(1, 0).0.name(), "switch the take");
}
