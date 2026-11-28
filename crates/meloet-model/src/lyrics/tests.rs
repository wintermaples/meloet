use super::*;
use crate::history::History;
use crate::sections;
use crate::tempo_map::MeterChange;
use crate::time::{Meter, TICKS_PER_QUARTER};

const BAR: u64 = 4 * TICKS_PER_QUARTER;
const BAR34: u64 = 3 * TICKS_PER_QUARTER;

fn lines(doc: &Doc) -> Vec<(u64, &str)> {
    (doc.lyrics.iter())
        .map(|l| (l.tick, l.text.as_str()))
        .collect()
}

#[test]
fn a_text_is_kept_trimmed_and_cut() {
    assert_eq!(
        lyric_text("  きみの こえが\t"),
        Some("きみの こえが".to_owned())
    );
    assert_eq!(lyric_text("a\tb"), Some("a b".to_owned()));
    assert_eq!(lyric_text(" 　 "), None);
    assert_eq!(lyric_text(""), None);
    let long: String = "あ".repeat(LYRIC_CHARS_MAX + 5);
    let kept = lyric_text(&long).unwrap();
    assert_eq!(kept.chars().count(), LYRIC_CHARS_MAX);
    // A space where the cut falls does not stay at the end.
    let spaced = format!("{} b", "a".repeat(LYRIC_CHARS_MAX - 1));
    assert_eq!(
        lyric_text(&spaced).unwrap(),
        "a".repeat(LYRIC_CHARS_MAX - 1)
    );
}

#[test]
fn lines_are_written_edited_moved_and_deleted() {
    let doc = Doc::new_default();
    let (e, a) = add_lyric(&doc, 2 * BAR, " あしたのそらへ ").unwrap();
    assert_eq!(e.step, StepKind::WriteLyric { lyric: a });
    assert_eq!(e.doc.next_id, doc.next_id + 1);
    let (e, b) = add_lyric(&e.doc, 0, "きみのこえが").unwrap();
    let doc = e.doc;
    assert_eq!(
        lines(&doc),
        [(0, "きみのこえが"), (2 * BAR, "あしたのそらへ")]
    );
    assert_eq!(add_lyric(&doc, BAR, "  "), Err(EditError::Unchanged));
    assert_eq!(add_lyric(&doc, 0, "x"), Err(EditError::Unchanged));
    assert_eq!(
        add_lyric(&doc, MAX_TICK + 1, "x"),
        Err(EditError::OffTheSong)
    );

    let e = set_lyric(&doc, b, "きみのこえがとどくまで").unwrap();
    assert_eq!(e.step, StepKind::EditLyric { lyric: b });
    assert_eq!(e.doc.lyric(b).unwrap().text, "きみのこえがとどくまで");
    assert_eq!(set_lyric(&doc, b, ""), Err(EditError::Unchanged));
    assert_eq!(
        set_lyric(&doc, b, "きみのこえが "),
        Err(EditError::Unchanged)
    );
    assert_eq!(
        set_lyric(&doc, LyricId(999), "x"),
        Err(EditError::NoSuchPoint)
    );

    let e = move_lyric(&doc, b, 3 * BAR).unwrap();
    assert_eq!(e.step, StepKind::MoveLyric { lyric: b });
    assert_eq!(
        lines(&e.doc),
        [(2 * BAR, "あしたのそらへ"), (3 * BAR, "きみのこえが")]
    );
    assert_eq!(move_lyric(&doc, b, 0), Err(EditError::Unchanged));
    assert_eq!(
        move_lyric(&doc, b, MAX_TICK + 1),
        Err(EditError::OffTheSong)
    );
    // Onto the other line: that one goes.
    let e = move_lyric(&doc, b, 2 * BAR).unwrap();
    assert_eq!(lines(&e.doc), [(2 * BAR, "きみのこえが")]);
    assert_eq!(e.doc.lyric(a), None);

    let e = delete_lyric(&doc, a).unwrap();
    assert_eq!(e.step, StepKind::DeleteLyric { lyric: a });
    assert_eq!(lines(&e.doc), [(0, "きみのこえが")]);
    assert_eq!(
        delete_lyric(&doc, LyricId(999)),
        Err(EditError::NoSuchPoint)
    );
}

#[test]
fn a_paste_puts_each_line_a_bar_apart() {
    let mut doc = Doc::new_default();
    let mut t = crate::tempo_map::Timeline::clone(&doc.timeline);
    t.meter_changes.push(MeterChange {
        bar: 2,
        meter: Meter::new(3, 4).unwrap(),
    });
    doc.timeline = Arc::new(t);
    let (e, kept) = add_lyric(&doc, 2 * BAR, "まえから").unwrap();
    let (e, _) = add_lyric(&e.doc, 2 * BAR + 10, "あいだ").unwrap();
    let doc = e.doc;

    // From inside bar 2 (shown as 2): its head, then bars 3 and 4 (the last two of 3/4).
    let (e, ids) = paste_lyrics(&doc, BAR + 100, "一行目\n\n  \r\n二行目\r\n三行目  \n").unwrap();
    assert_eq!(e.step, StepKind::PasteLyrics { count: 3 });
    assert_eq!(ids.len(), 3);
    assert_eq!(e.doc.next_id, doc.next_id + 3);
    assert_eq!(
        lines(&e.doc),
        [
            (BAR, "一行目"),
            (2 * BAR, "二行目"),
            (2 * BAR + 10, "あいだ"),
            (2 * BAR + BAR34, "三行目"),
        ]
    );
    assert_eq!(e.doc.lyric(kept), None);
    assert_eq!(paste_lyrics(&doc, 0, "\n \n"), Err(EditError::Unchanged));
    assert_eq!(
        paste_lyrics(&doc, MAX_TICK, "a\nb"),
        Err(EditError::OffTheSong)
    );
}

#[test]
fn undo_brings_lines_back() {
    let mut doc = Doc::new_default();
    let mut h = History::default();
    let (e, a) = add_lyric(&doc, 0, "ひとつ").unwrap();
    h.apply(&mut doc, e);
    let e = delete_lyric(&doc, a).unwrap();
    h.apply(&mut doc, e);
    assert!(doc.lyrics.is_empty());
    assert_eq!(h.undo(&mut doc), Some(StepKind::DeleteLyric { lyric: a }));
    assert_eq!(lines(&doc), [(0, "ひとつ")]);
    assert_eq!(h.undo(&mut doc), Some(StepKind::WriteLyric { lyric: a }));
    assert!(doc.lyrics.is_empty());
}

#[test]
fn sections_move_and_copy_lines() {
    let doc = Doc::new_default();
    let (e, a) = add_lyric(&doc, 0, "いち").unwrap();
    let (e, b) = add_lyric(&e.doc, BAR, "に").unwrap();
    let (e, c) = add_lyric(&e.doc, 2 * BAR, "さん").unwrap();
    let doc = e.doc;

    let put = sections::insert_time(&doc, BAR, 2).unwrap();
    assert_eq!(
        lines(&put),
        [(0, "いち"), (3 * BAR, "に"), (4 * BAR, "さん")]
    );
    assert_eq!(put.lyric(b).unwrap().tick, 3 * BAR);

    let taken = sections::remove_time(&doc, BAR, 2 * BAR).unwrap();
    assert_eq!(lines(&taken), [(0, "いち"), (BAR, "さん")]);
    assert_eq!(taken.lyric(c).unwrap().tick, BAR);

    let copied = sections::duplicate_range(&doc, 0, 2 * BAR).unwrap();
    assert_eq!(
        lines(&copied),
        [
            (0, "いち"),
            (BAR, "に"),
            (2 * BAR, "いち"),
            (3 * BAR, "に"),
            (4 * BAR, "さん"),
        ]
    );
    assert_eq!(copied.lyric(a).unwrap().tick, 0);
    assert_eq!(copied.lyric(c).unwrap().tick, 4 * BAR);
    let fresh: Vec<_> = (copied.lyrics.iter())
        .filter(|l| doc.lyric(l.id).is_none())
        .map(|l| l.id.0)
        .collect();
    assert_eq!(fresh.len(), 2);
    assert!(
        fresh
            .iter()
            .all(|&id| id >= doc.next_id && id < copied.next_id)
    );
}
