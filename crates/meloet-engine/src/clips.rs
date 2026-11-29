//! The clips of a vocal track as the audio thread needs them (docs/architecture.md 22-8,
//! 22-17): where each starts and ends, how long its fades are, and its volume.
//!
//! The read-ahead thread puts the plain audio of the clips, and silence between them, into
//! the track's ring ([`crate::StreamReader`]); the engine multiplies each frame by what the
//! table says for it. So a fade or a volume that changes while the song plays needs no new
//! read-ahead.
//!
//! Everything is counted in **song frames**: frame 0 is the song's tick 0, and a tick is at
//! [`song_frame`], the nearest frame at the engine's sample rate. The core makes the table
//! again when the tempo map, the clips or the sample rate change. The engine's own place in
//! song frames is [`song_frame_at`] of its anchor.

use meloet_model::{TempoMap, clip_fade_gain};

/// The frame of the song at `tick`: the nearest one. The table, the read-ahead thread and
/// the engine all place audio with this one function.
pub fn song_frame(map: &TempoMap, tick: f64, sample_rate: f64) -> u64 {
    (map.seconds_at(tick) * sample_rate).round().max(0.0) as u64
}

/// The song frame of the engine's position: `frames` after an anchor at `anchor_sec` on the
/// map. Notes and clicks are placed from the anchor itself (`TempoMap::frame_of`), so audio
/// may sit up to a frame from a note of the same tick.
pub fn song_frame_at(anchor_sec: f64, frames: u64, sample_rate: f64) -> u64 {
    (anchor_sec * sample_rate).round().max(0.0) as u64 + frames
}

/// One vocal clip. `[start, end)` in song frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipRegion {
    pub start: u64,
    pub end: u64,
    /// Frames from `start`, and before `end`.
    pub fade_in: u64,
    pub fade_out: u64,
    /// The clip's volume, linear (1.0 for 0 dB).
    pub gain: f32,
}

impl ClipRegion {
    /// From the clip as the song has it: ticks, and the volume in dB.
    pub fn of(
        map: &TempoMap,
        sample_rate: f64,
        start: u64,
        end: u64,
        fade_in: u64,
        fade_out: u64,
        gain_db: f64,
    ) -> ClipRegion {
        let frame = |tick: u64| song_frame(map, tick as f64, sample_rate);
        let (first, last) = (frame(start), frame(end));
        ClipRegion {
            start: first,
            end: last,
            fade_in: frame(start.saturating_add(fade_in)).min(last) - first,
            fade_out: last - frame(end.saturating_sub(fade_out)).max(first),
            gain: 10f64.powf(gain_db / 20.0) as f32,
        }
    }

    /// What a sample of the clip at song frame `frame` is multiplied by: the fades and the
    /// volume. 0 outside the clip.
    pub fn gain_at(&self, frame: u64) -> f32 {
        if frame < self.start || frame >= self.end {
            return 0.0;
        }
        let fades = clip_fade_gain(
            (frame - self.start) as f64,
            (self.end - self.start) as f64,
            self.fade_in as f64,
            self.fade_out as f64,
        );
        fades as f32 * self.gain
    }
}

/// One point of the volume line inside a clip (round 14, R5) as the engine has it: a song
/// frame and the line's gain there in dB. Between two points the line goes straight in dB;
/// before the first and after the last it keeps their values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelFrame {
    pub frame: u64,
    pub db: f32,
}

/// The line's gain is worked out as a factor every this many song frames, on a grid that
/// starts at the song's frame 0, and goes straight between: the same factor for a frame
/// whatever block it is in, so the export hears what the playing does.
pub const LEVEL_STEP: u64 = 64;

/// The grid cell of a line whose two factors were worked out last, so a stretch works them
/// out once per cell and not for every frame. Its own for each table.
#[derive(Clone, Copy, Debug)]
pub struct LineCursor {
    region: usize,
    cell: u64,
    from: f32,
    to: f32,
}

impl Default for LineCursor {
    fn default() -> LineCursor {
        LineCursor {
            region: usize::MAX,
            cell: 0,
            from: 1.0,
            to: 1.0,
        }
    }
}

/// The line's gain in dB at `frame`.
fn line_db(points: &[LevelFrame], frame: u64) -> f64 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 0.0;
    };
    if frame <= first.frame {
        return f64::from(first.db);
    }
    if frame >= last.frame {
        return f64::from(last.db);
    }
    let i = points.partition_point(|p| p.frame <= frame);
    let (a, b) = (points[i - 1], points[i]);
    let share = (frame - a.frame) as f64 / (b.frame - a.frame) as f64;
    f64::from(a.db) + (f64::from(b.db) - f64::from(a.db)) * share
}

fn line_factor(points: &[LevelFrame], frame: u64) -> f32 {
    10f64.powf(line_db(points, frame) / 20.0) as f32
}

/// The clips of one vocal track, in the order they play. Made off the audio thread; the
/// engine gets it boxed and hands the old one back on a retired ring, as a `Sequence`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ClipTable {
    regions: Box<[ClipRegion]>,
    /// For each region, the range of `points` that is its line; empty for no line.
    lines: Box<[(u32, u32)]>,
    points: Box<[LevelFrame]>,
}

impl ClipTable {
    /// `None` when the regions are not in order, overlap, or one ends before it starts
    /// (clips of a track never overlap; spec 3, 82). Regions with no frames are left out.
    pub fn new(regions: Vec<ClipRegion>) -> Option<ClipTable> {
        ClipTable::with_lines(regions.into_iter().map(|r| (r, Vec::new())).collect())
    }

    /// As [`ClipTable::new`], each region with its volume line: points in the order of
    /// their frames (none for no line). `None` also for a line whose frames go back.
    pub fn with_lines(regions: Vec<(ClipRegion, Vec<LevelFrame>)>) -> Option<ClipTable> {
        let regions: Vec<(ClipRegion, Vec<LevelFrame>)> = (regions.into_iter())
            .filter(|(r, _)| r.end != r.start)
            .collect();
        let in_order = regions.windows(2).all(|w| w[0].0.end <= w[1].0.start);
        let whole = regions.iter().all(|(r, _)| r.start < r.end);
        let lines_in_order =
            (regions.iter()).all(|(_, line)| line.windows(2).all(|w| w[0].frame <= w[1].frame));
        let count: usize = regions.iter().map(|(_, line)| line.len()).sum();
        if !(in_order && whole && lines_in_order) || count > u32::MAX as usize {
            return None;
        }
        let mut lines = Vec::with_capacity(regions.len());
        let mut points = Vec::with_capacity(count);
        let mut kept = Vec::with_capacity(regions.len());
        for (region, line) in regions {
            let first = points.len() as u32;
            points.extend(line.iter().map(|p| LevelFrame {
                db: if p.db.is_finite() { p.db } else { 0.0 },
                ..*p
            }));
            lines.push((first, points.len() as u32));
            kept.push(region);
        }
        Some(ClipTable {
            regions: kept.into_boxed_slice(),
            lines: lines.into_boxed_slice(),
            points: points.into_boxed_slice(),
        })
    }

    pub fn regions(&self) -> &[ClipRegion] {
        &self.regions
    }

    /// The volume line of region `index`; none when it has no line.
    pub fn line(&self, index: usize) -> &[LevelFrame] {
        match self.lines.get(index) {
            Some(&(from, to)) => &self.points[from as usize..to as usize],
            None => &[],
        }
    }

    /// The index of the first region that ends after `frame`: the one `frame` is in, or the
    /// next one. Takes no memory.
    pub fn from(&self, frame: u64) -> usize {
        self.regions.partition_point(|r| r.end <= frame)
    }

    /// What a sample at song frame `frame` is multiplied by; 0 between the clips.
    pub fn gain_at(&self, frame: u64) -> f32 {
        self.gain_in(self.from(frame), frame, &mut LineCursor::default())
    }

    /// What a sample of region `index` at song frame `frame` is multiplied by: its fades,
    /// its volume and its line. 0 outside the region. `cursor` keeps the line's grid cell
    /// for the next frame; it takes no memory.
    pub fn gain_in(&self, index: usize, frame: u64, cursor: &mut LineCursor) -> f32 {
        let Some(region) = self.regions.get(index) else {
            return 0.0;
        };
        let gain = region.gain_at(frame);
        let line = self.line(index);
        if line.is_empty() || gain == 0.0 {
            return gain;
        }
        let cell = frame / LEVEL_STEP;
        if cursor.region != index || cursor.cell != cell {
            cursor.region = index;
            cursor.cell = cell;
            cursor.from = line_factor(line, cell * LEVEL_STEP);
            cursor.to = line_factor(line, (cell + 1) * LEVEL_STEP);
        }
        let share = (frame - cell * LEVEL_STEP) as f32 / LEVEL_STEP as f32;
        gain * (cursor.from + (cursor.to - cursor.from) * share)
    }
}

#[cfg(test)]
mod tests {
    use meloet_model::{Meter, Tempo, Timeline, fade_gain};

    use super::*;

    fn map(bpm_centi: u32) -> TempoMap {
        let tempo = Tempo::from_centi(bpm_centi).unwrap();
        TempoMap::new(&Timeline::new(tempo, Meter::FOUR_FOUR))
    }

    #[test]
    fn ticks_become_song_frames() {
        // 120 a minute: a quarter note is half a second.
        let map = map(12_000);
        assert_eq!(song_frame(&map, 0.0, 48_000.0), 0);
        assert_eq!(song_frame(&map, 1_920.0, 48_000.0), 24_000);
        assert_eq!(song_frame(&map, 1_920.0, 44_100.0), 22_050);
        assert_eq!(song_frame_at(0.5, 10, 48_000.0), 24_010);
        let r = ClipRegion::of(&map, 48_000.0, 7_680, 15_360, 1_920, 960, -6.0);
        assert_eq!((r.start, r.end), (96_000, 192_000));
        assert_eq!((r.fade_in, r.fade_out), (24_000, 12_000));
        assert!((r.gain - 0.501_187).abs() < 1e-5);
        // Fades longer than the clip stop at its ends.
        let r = ClipRegion::of(&map, 48_000.0, 0, 1_920, 5_000, 5_000, 0.0);
        assert_eq!((r.fade_in, r.fade_out, r.gain), (24_000, 24_000, 1.0));
    }

    #[test]
    fn the_gain_of_a_frame_is_the_fades_and_the_volume() {
        let r = ClipRegion {
            start: 1_000,
            end: 2_000,
            fade_in: 100,
            fade_out: 200,
            gain: 0.5,
        };
        assert_eq!(r.gain_at(999), 0.0);
        assert_eq!(r.gain_at(1_000), 0.0);
        assert_eq!(r.gain_at(1_050), (fade_gain(0.5) * 0.5) as f32);
        assert_eq!(r.gain_at(1_100), 0.5);
        assert_eq!(r.gain_at(1_800), 0.5);
        assert_eq!(r.gain_at(1_900), (fade_gain(0.5) * 0.5) as f32);
        assert_eq!(r.gain_at(2_000), 0.0);
    }

    #[test]
    fn a_table_finds_the_clip_of_a_frame() {
        let region = |start, end, gain| ClipRegion {
            start,
            end,
            fade_in: 0,
            fade_out: 0,
            gain,
        };
        let table = ClipTable::new(vec![
            region(100, 200, 1.0),
            region(200, 300, 0.5),
            region(400, 400, 9.0),
            region(1_000, 2_000, 2.0),
        ])
        .unwrap();
        assert_eq!(table.regions().len(), 3);
        assert_eq!(
            [0, 100, 199, 200, 299, 300, 999, 1_000, 1_999, 2_000].map(|f| table.gain_at(f)),
            [0.0, 1.0, 1.0, 0.5, 0.5, 0.0, 0.0, 2.0, 2.0, 0.0]
        );
        assert_eq!(
            [0, 150, 200, 300, 2_000].map(|f| table.from(f)),
            [0, 0, 1, 2, 3]
        );
        assert_eq!(ClipTable::default().gain_at(5), 0.0);
        assert_eq!(ClipTable::new(vec![region(5, 3, 1.0)]), None);
        assert_eq!(
            ClipTable::new(vec![region(0, 10, 1.0), region(9, 20, 1.0)]),
            None
        );
    }
}
