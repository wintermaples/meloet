use super::*;
use crate::song::Song;
use crate::time::TICKS_PER_QUARTER;

const Q: u64 = TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;
const B: f64 = BAR as f64;

/// The default song is at 96: a quarter note is 0.625 s, so 1 ms is 3.072 ticks.
fn map() -> TempoMap {
    TempoMap::new(&Song::new_default().doc.timeline)
}

fn ticks(ms: f64) -> f64 {
    ms * Q as f64 / 625.0
}

fn lines(starts: &[u64], end: u64) -> Vec<LineSpan> {
    (starts.iter().enumerate())
        .map(|(i, &start)| LineSpan {
            line: LyricId(10 + i as u32),
            start,
            end: starts.get(i + 1).copied().unwrap_or(end),
        })
        .collect()
}

fn spans(rows: &[TableRow]) -> Vec<(u64, u64)> {
    rows.iter().map(|r| (r.from, r.to)).collect()
}

#[test]
fn the_rows_are_the_lines_and_cover_the_clip() {
    let lines = lines(&[0, BAR, 2 * BAR], 6 * BAR);
    // Nothing is known of what the takes sing: the cuts are where the lines start.
    let rows = table_rows(&lines, (0, 3 * BAR), &[&[], &[]], &map());
    assert_eq!(
        rows,
        [
            TableRow {
                line: Some(LyricId(10)),
                start: 0,
                from: 0,
                to: BAR
            },
            TableRow {
                line: Some(LyricId(11)),
                start: BAR,
                from: BAR,
                to: 2 * BAR
            },
            TableRow {
                line: Some(LyricId(12)),
                start: 2 * BAR,
                from: 2 * BAR,
                to: 3 * BAR
            },
        ]
    );
    // A clip that starts inside the second line and ends inside the third: the first line
    // is no row, and the rows reach the clip's edges.
    let rows = table_rows(&lines, (BAR + Q, 2 * BAR + Q), &[&[]], &map());
    assert_eq!(spans(&rows), [(BAR + Q, 2 * BAR), (2 * BAR, 2 * BAR + Q)]);
    assert_eq!(rows[0].start, BAR + Q);
    assert_eq!(rows[1].line, Some(LyricId(12)));
    // What is before the first line belongs to its row.
    let late = self::lines(&[2 * BAR], 6 * BAR);
    let rows = table_rows(&late, (0, 4 * BAR), &[&[]], &map());
    assert_eq!(spans(&rows), [(0, 4 * BAR)]);
    assert_eq!(rows[0].start, 2 * BAR);
    assert_eq!(table_rows(&lines, (BAR, BAR), &[&[]], &map()), []);
}

#[test]
fn a_cut_stays_at_the_lines_start_when_all_are_silent_there() {
    let lines = lines(&[0, BAR], 5 * BAR);
    let a = [(0.0, B - 1000.0), (B + 200.0, 2.0 * B)];
    let b = [(100.0, B - 500.0), (B + 150.0, 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&a, &b], &map());
    assert_eq!(spans(&rows), [(0, BAR), (BAR, 2 * BAR)]);
}

#[test]
fn a_cut_goes_back_to_the_breath_before_a_word_that_starts_early() {
    let lines = lines(&[0, BAR], 5 * BAR);
    // Both takes start the second line early, the earlier 300 ticks, after a breath.
    let a = [(0.0, B - 900.0), (B - 300.0, 2.0 * B)];
    let b = [(0.0, B - 1000.0), (B - 280.0, 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&a, &b], &map());
    // 30 ms (92.16 ticks) before the earlier of the two words.
    let cut = BAR - 300 - 93;
    assert_eq!(spans(&rows), [(0, cut), (cut, 2 * BAR)]);
    assert_eq!(rows[1].start, BAR, "the line starts where it does");

    // A word that ends late leaves the silence after the line's start: 30 ms after it.
    let a = [(0.0, B + 100.0), (B + 400.0, 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&a], &map());
    assert_eq!(rows[0].to, BAR + 100 + 93);
}

#[test]
fn a_cut_goes_where_the_fewest_takes_sing() {
    let lines = lines(&[0, BAR], 5 * BAR);
    // One take sings through; the other breathes from 600 to 200 ticks before the line.
    let through = [(0.0, 2.0 * B)];
    let breath = [(0.0, B - 600.0), (B - 200.0, 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&through, &breath], &map());
    assert_eq!(rows[0].to, BAR - 200 - 93);
    // Every take sings through: the line's start.
    let rows = table_rows(&lines, (0, 2 * BAR), &[&through, &through], &map());
    assert_eq!(rows[0].to, BAR);
    // A silence shorter than twice the margin is none.
    let short = [(0.0, B - 300.0), (B - 300.0 + ticks(50.0), 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&short], &map());
    assert_eq!(rows[0].to, BAR);
}

#[test]
fn a_cut_is_looked_for_only_near_the_line() {
    let lines = lines(&[0, BAR], 5 * BAR);
    // The only silence is 600 ms before the line (500 ms is as far as a cut goes), or 200 ms
    // after it (150 ms).
    let far = [(0.0, B - ticks(700.0)), (B - ticks(600.0), 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&far], &map());
    assert_eq!(rows[0].to, BAR);
    let after = [(0.0, B + ticks(200.0)), (B + ticks(300.0), 2.0 * B)];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&after], &map());
    assert_eq!(rows[0].to, BAR);
    // Of two silences as near, the earlier.
    let both = [
        (0.0, B - 500.0),
        (B - 300.0, B + 300.0),
        (B + 500.0, 2.0 * B),
    ];
    let rows = table_rows(&lines, (0, 2 * BAR), &[&both], &map());
    assert_eq!(rows[0].to, BAR - 300 - 93);
}

#[test]
fn the_cuts_stay_in_order_whatever_is_sung() {
    // Lines of every length, some a tick long, and words all over: the rows follow one
    // another from the clip's start to its end, none empty.
    let mut seed = 0x2545_f491u64;
    let mut next = |most: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % most
    };
    for _ in 0..500 {
        let mut starts = vec![next(3000)];
        for _ in 0..next(8) {
            starts.push(starts.last().unwrap() + 1 + next(4000) * next(2));
        }
        let end = starts.last().unwrap() + 1 + next(5000);
        let lines = lines(&starts, end);
        let clip = (next(4000), 4000 + 1 + next(end));
        let takes: Vec<Vec<(f64, f64)>> = (0..1 + next(3))
            .map(|_| {
                let mut at = next(2000) as f64;
                (0..next(12))
                    .map(|_| {
                        let from = at + next(900) as f64 / 3.0;
                        at = from + 1.0 + next(3000) as f64 / 7.0;
                        (from, at)
                    })
                    .collect()
            })
            .collect();
        let words: Vec<&[(f64, f64)]> = takes.iter().map(|t| &t[..]).collect();
        let rows = table_rows(&lines, clip, &words, &map());
        assert!(!rows.is_empty());
        assert_eq!(rows[0].from, clip.0);
        assert_eq!(rows.last().unwrap().to, clip.1);
        for (i, row) in rows.iter().enumerate() {
            assert!(row.from < row.to, "{rows:?}");
            assert!((clip.0..clip.1).contains(&row.start), "{rows:?}");
            if let Some(next) = rows.get(i + 1) {
                assert_eq!(row.to, next.from, "{rows:?}");
            }
        }
    }
}

#[test]
fn without_a_line_the_rows_are_the_phrases() {
    let none: Vec<LineSpan> = Vec::new();
    // Take 1 sings three runs, take 2 the first two a little later. The first silence of
    // both is 700 ms, the second 400 ms (take 2 fills a part of the 900 ms of take 1).
    let a = [
        (1000.0, 3000.0),
        (3200.0 + ticks(700.0), 9000.0),
        (9000.0 + ticks(900.0), 14000.0),
    ];
    let b = [
        (1100.0, 3200.0),
        (3300.0 + ticks(700.0), 9000.0 + ticks(500.0)),
    ];
    let rows = table_rows(&none, (0, 4 * BAR), &[&a, &b], &map());
    let cut = (3200.0 + ticks(700.0) / 2.0_f64).round() as u64;
    assert_eq!(
        rows,
        [
            TableRow {
                line: None,
                start: 1000,
                from: 0,
                to: cut
            },
            TableRow {
                line: None,
                start: (3200.0 + ticks(700.0)) as u64,
                from: cut,
                to: 4 * BAR
            },
        ]
    );
    // Lines that do not reach into the clip count as none.
    let before = lines(&[0], BAR);
    let rows = table_rows(
        &before,
        (BAR, 5 * BAR),
        &[&[(B + 100.0, B + 900.0)]],
        &map(),
    );
    assert_eq!(
        rows,
        [TableRow {
            line: None,
            start: BAR + 100,
            from: BAR,
            to: 5 * BAR
        }]
    );
    // Nothing sung: one row over the clip.
    let rows = table_rows(&none, (BAR, 2 * BAR), &[&[], &[]], &map());
    assert_eq!(
        rows,
        [TableRow {
            line: None,
            start: BAR,
            from: BAR,
            to: 2 * BAR
        }]
    );
    // Words outside the clip are not its phrases.
    let rows = table_rows(&none, (BAR, 2 * BAR), &[&[(0.0, 500.0)]], &map());
    assert_eq!(spans(&rows), [(BAR, 2 * BAR)]);
}

#[test]
fn a_take_sings_a_row_when_it_sings_half_as_long_as_the_longest() {
    let long = [(100.0, 1100.0), (5000.0, 6000.0)];
    let half = [(0.0, 300.0), (400.0, 600.0)];
    let blip = [(200.0, 250.0)];
    let none = [(3000.0, 4000.0)];
    assert_eq!(
        sung_there(&[&long, &half, &blip, &none, &[]], 0, 2000),
        [true, true, false, false, false]
    );
    // Only the part inside the row counts.
    assert_eq!(sung_there(&[&long, &half], 500, 2000), [true, false]);
    assert_eq!(sung_there(&[&none, &[]], 0, 2000), [false, false]);
}

#[test]
fn the_take_of_a_row_is_the_one_that_sounds_all_along_it() {
    assert_eq!(take_over(&[], 2, 0, 100), Some(2));
    assert_eq!(take_over(&[], 2, 100, 100), None);
    let comp = [
        CompPiece { from: 0, take: 0 },
        CompPiece { from: 100, take: 1 },
        CompPiece { from: 300, take: 0 },
    ];
    assert_eq!(take_over(&comp, 2, 0, 100), Some(0));
    assert_eq!(take_over(&comp, 2, 100, 300), Some(1));
    assert_eq!(take_over(&comp, 2, 150, 250), Some(1));
    assert_eq!(take_over(&comp, 2, 300, 900), Some(0));
    assert_eq!(take_over(&comp, 2, 50, 101), None);
    assert_eq!(take_over(&comp, 2, 0, 900), None);
}

#[test]
fn a_row_is_filled_with_the_take_with_the_fewest_marks() {
    let cell = |sung, marks, measured, mean_cents| CellScore {
        sung,
        marks,
        measured,
        mean_cents,
    };
    // Fewest marks, among those that sing.
    let cells = [
        cell(true, 2, 4, 5.0),
        cell(true, 1, 4, 30.0),
        cell(false, 0, 0, 0.0),
    ];
    assert_eq!(best_take(&cells, Some(0)), Some(1));
    // As many: the measured one, then the one nearer its notes.
    let cells = [
        cell(true, 0, 0, 0.0),
        cell(true, 0, 3, 12.0),
        cell(true, 0, 3, 8.0),
    ];
    assert_eq!(best_take(&cells, Some(0)), Some(2));
    // As near (whole cents): the one that plays, else the newest.
    let cells = [
        cell(true, 0, 3, 8.2),
        cell(true, 0, 3, 8.4),
        cell(true, 0, 3, 7.9),
    ];
    assert_eq!(best_take(&cells, Some(1)), Some(1));
    assert_eq!(best_take(&cells, None), Some(2));
    // Without a guide nothing is measured: the same order.
    let cells = [cell(true, 0, 0, 0.0), cell(true, 0, 0, 0.0)];
    assert_eq!(best_take(&cells, Some(0)), Some(0));
    assert_eq!(best_take(&cells, None), Some(1));
    assert_eq!(best_take(&[cell(false, 0, 0, 0.0)], Some(0)), None);
    assert_eq!(best_take(&[], None), None);
}

fn pieces(list: &[(u64, usize)]) -> Vec<CompPiece> {
    (list.iter())
        .map(|&(from, take)| CompPiece { from, take })
        .collect()
}

/// The cases of the screen's `chooseTake` (`ui/tests/features/takes/comp.test.ts`).
#[test]
fn a_take_laid_over_a_range_keeps_what_is_around_it() {
    let whole = pieces(&[(0, 2)]);
    let with = |p: &[CompPiece], from, to, take| comp_with(p, 4 * BAR, from, to, take);
    assert_eq!(
        with(&whole, BAR, 2 * BAR, 0),
        pieces(&[(0, 2), (BAR, 0), (2 * BAR, 2)])
    );
    assert_eq!(with(&whole, 0, BAR, 0), pieces(&[(0, 0), (BAR, 2)]));
    assert_eq!(
        with(&whole, 3 * BAR, 4 * BAR, 0),
        pieces(&[(0, 2), (3 * BAR, 0)])
    );
    assert_eq!(with(&whole, 0, 4 * BAR, 0), pieces(&[(0, 0)]));
    assert_eq!(
        with(&whole, 2 * BAR, BAR, 0),
        pieces(&[(0, 2), (BAR, 0), (2 * BAR, 2)])
    );
    assert_eq!(with(&whole, 0, 9 * BAR, 1), pieces(&[(0, 1)]));
    assert_eq!(with(&whole, BAR, BAR, 0), whole);
    assert_eq!(with(&[], 0, BAR, 0), []);

    let three = pieces(&[(0, 0), (BAR, 2), (3 * BAR, 1)]);
    assert_eq!(
        with(&three, BAR, 3 * BAR, 0),
        pieces(&[(0, 0), (3 * BAR, 1)])
    );
    assert_eq!(
        with(&three, BAR / 2, 2 * BAR, 1),
        pieces(&[(0, 0), (BAR / 2, 1), (2 * BAR, 2), (3 * BAR, 1)])
    );
    assert_eq!(with(&three, BAR, 2 * BAR, 2), three);
    for made in [
        with(&three, BAR / 2, 2 * BAR, 1),
        with(&three, 0, 4 * BAR - 1, 2),
    ] {
        assert!(crate::comp_is_valid(&made, 4 * BAR, 3), "{made:?}");
    }
}
