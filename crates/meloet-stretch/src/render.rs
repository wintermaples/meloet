//! Makes the sound of one whole clip: reads the file where [`Follower`] says, writes the clip.

use crate::fix::{Fix, fix_curve};
use crate::pitch::{PitchTrack, track_pitch};
use crate::psola::{VoiceWay, margin, shift_voice_as};
use crate::tune::{Tune, TuneCurve, tune_curve};
use crate::{Error, Follower, Stretcher, TONALITY_LIMIT_HZ};
use std::sync::atomic::{AtomicBool, Ordering};

/// Output frames per `process` call. Fixed, so the result never depends on how the caller's
/// `write` cuts its blocks. Short enough that a bent `p` is followed closely (5 ms at 48 kHz)
/// and that giving up is quick.
pub const RENDER_STEP: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub enum RenderError<E> {
    /// `cancel` was set. What was written so far is not a whole clip.
    Cancelled,
    Stretch(Error),
    /// `read` or `write` failed.
    Io(E),
}

impl<E: std::fmt::Display> std::fmt::Display for RenderError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Cancelled => f.write_str("stretch: cancelled"),
            RenderError::Stretch(e) => e.fmt(f),
            RenderError::Io(e) => e.fmt(f),
        }
    }
}

impl<E: std::fmt::Debug + std::fmt::Display> std::error::Error for RenderError<E> {}

/// Renders `out_frames` frames so that file frame `p(j)` sounds at output frame `j`.
///
/// - `stretcher`: configured, with transpose and formant already set. It is reset first.
/// - `p`: see [`Follower`]. Must not go backwards; called only with `0..=out_frames`.
/// - `read(start, channels)`: fill every channel with file frames from `start` on. `start` may be
///   negative and the range may pass the end of the file: those frames must be filled with zeros.
///   The reads go forward without gaps (the first one starts about `block + interval` frames
///   before the first frame a block uses).
/// - `write(channels)`: the next frames of the clip, in order; at most [`RENDER_STEP`] at a time.
/// - `progress(percent)`: called when the whole percent changes, ending with 100.
/// - `cancel`: looked at before every step.
pub fn render<P, R, W, E>(
    stretcher: &mut Stretcher,
    out_frames: u64,
    p: P,
    read: R,
    write: W,
    progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    P: Fn(u64) -> f64,
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    let still = |_: &mut Stretcher, _: f64| {};
    render_bent(
        stretcher, out_frames, p, still, read, write, progress, cancel,
    )
}

/// [`render`] with a pitch that changes along the clip: `bend(stretcher, frame)` is called
/// before every step and sets the transpose for the spectral blocks made in it, whose middle
/// is heard near clip frame `frame` (negative before the clip, where the run starts). A block
/// is made every `interval_samples()` frames and takes the transpose of that moment, so the
/// pitch moves in steps of that length, each blended into the next.
#[allow(clippy::too_many_arguments)]
pub fn render_bent<P, B, R, W, E>(
    stretcher: &mut Stretcher,
    out_frames: u64,
    p: P,
    mut bend: B,
    mut read: R,
    mut write: W,
    mut progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    P: Fn(u64) -> f64,
    B: FnMut(&mut Stretcher, f64),
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    let channels = stretcher.channels();
    let ahead = stretcher.output_latency() as f64;
    let mut follower = Follower::new(p, out_frames, stretcher.latency(), RENDER_STEP);
    let mut input: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut output: Vec<Vec<f32>> = vec![vec![0.0; RENDER_STEP]; channels];
    let mut fill = |input: &mut Vec<Vec<f32>>, start: i64, frames: usize| {
        for c in input.iter_mut() {
            c.resize(frames, 0.0);
        }
        let mut refs: Vec<&mut [f32]> = input.iter_mut().map(|c| c.as_mut_slice()).collect();
        read(start, &mut refs).map_err(RenderError::Io)
    };

    let mut shown = 0u8;
    progress(0);
    stretcher.reset();
    let seek = follower.seek();
    fill(&mut input, seek.src_start, seek.src_frames)?;
    stretcher
        .seek(&as_refs(&input), seek.rate)
        .map_err(RenderError::Stretch)?;

    while let Some(step) = follower.next_step() {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        fill(&mut input, step.src_start, step.src_frames)?;
        bend(
            stretcher,
            step.out_start as f64 + step.out_frames as f64 / 2.0 + ahead,
        );
        {
            let mut outs: Vec<&mut [f32]> = output
                .iter_mut()
                .map(|c| &mut c[..step.out_frames])
                .collect();
            stretcher
                .process(&as_refs(&input), &mut outs)
                .map_err(RenderError::Stretch)?;
        }
        if step.skip < step.out_frames {
            let kept: Vec<&[f32]> = output
                .iter()
                .map(|c| &c[step.skip..step.out_frames])
                .collect();
            write(&kept).map_err(RenderError::Io)?;
        }
        let percent = ((follower.done() * 100.0) as u8).min(99);
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
    progress(100);
    Ok(())
}

/// How much of the progress of [`render_tuned`] is listening for the pitch, in percent.
const LISTEN_PERCENT: u8 = 20;

/// [`render`] with 「音程を寄せる」: first the pitch of the part of the file the clip plays is
/// looked for ([`track_pitch`]; the channels mixed to one), then the clip is made with the
/// transpose `tune.transpose` plus the curve of [`tune_curve`]. The stretch, the transpose and
/// the tuning are one run of the stretcher; the clip keeps its length and its place.
///
/// - `stretcher`: as for [`render`]; its transpose is set here.
/// - `sample_rate`: of the file as `read` gives it and of the clip.
/// - `read`: as for [`render`], and it is asked for the same frames twice (first for the pitch,
///   from the clip's first frame of the file on, then for the clip).
/// - `progress`: also called at least every 16384 file frames while the pitch is looked for.
#[allow(clippy::too_many_arguments)]
pub fn render_tuned<P, R, W, E>(
    stretcher: &mut Stretcher,
    out_frames: u64,
    p: P,
    sample_rate: u32,
    tune: &Tune,
    read: R,
    write: W,
    progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    P: Fn(u64) -> f64,
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    let range = (p(0).floor() as i64, p(out_frames).ceil() as i64);
    let curve = |track: &PitchTrack| tune_curve(track, tune, sample_rate, out_frames, &p);
    render_curved(
        stretcher,
        out_frames,
        &p,
        sample_rate,
        range,
        tune.transpose,
        curve,
        read,
        write,
        progress,
        cancel,
    )
}

/// [`render`] with 「音程を直す」 (and 「音程を寄せる」 when `tune` is there): as
/// [`render_tuned`], with the curve of [`fix_curve`]. `transpose`: what the stretcher's
/// transpose is without the curve (`tune.transpose` when there is a tune). The pitch is looked
/// for over the part of the file the clip plays and over the whole of every fix that reaches
/// into it, so a note has the same mean wherever the clip is cut.
#[allow(clippy::too_many_arguments)]
pub fn render_fixed<P, R, W, E>(
    stretcher: &mut Stretcher,
    out_frames: u64,
    p: P,
    sample_rate: u32,
    fixes: &[Fix],
    tune: Option<&Tune>,
    transpose: f32,
    read: R,
    write: W,
    progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    P: Fn(u64) -> f64,
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    let (start, end) = (p(0), p(out_frames));
    let mut range = (start.floor() as i64, end.ceil() as i64);
    for f in fixes.iter().filter(|f| f.from < end && f.to > start) {
        range.0 = range.0.min(f.from.floor() as i64);
        range.1 = range.1.max(f.to.ceil() as i64);
    }
    let curve = |track: &PitchTrack| fix_curve(track, fixes, tune, sample_rate, out_frames, &p);
    render_curved(
        stretcher,
        out_frames,
        &p,
        sample_rate,
        range,
        transpose,
        curve,
        read,
        write,
        progress,
        cancel,
    )
}

/// Looks for the pitch of the file frames `range`, makes the curve from it and renders the
/// clip with the transpose `base` plus the curve.
#[allow(clippy::too_many_arguments)]
fn render_curved<P, C, R, W, E>(
    stretcher: &mut Stretcher,
    out_frames: u64,
    p: P,
    sample_rate: u32,
    (from, to): (i64, i64),
    base: f32,
    curve: C,
    mut read: R,
    write: W,
    mut progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    P: Fn(u64) -> f64,
    C: FnOnce(&PitchTrack) -> TuneCurve,
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    progress(0);
    let track = track_pitch(
        sample_rate,
        stretcher.channels(),
        from,
        to,
        &mut read,
        |part| progress((part * f64::from(LISTEN_PERCENT)) as u8),
        cancel,
    )?;
    let curve = curve(&track);
    let rate = sample_rate as f32;
    let bend = |stretcher: &mut Stretcher, frame: f64| {
        stretcher.set_transpose_semitones(base + curve.at(frame), Some(TONALITY_LIMIT_HZ / rate));
        // The formant step is told the pitch the detector heard; where it heard none the
        // stretcher looks for one itself.
        let file = p(frame.clamp(0.0, out_frames as f64) as u64);
        let hz = (track.note_at(file)).map(|n| 440.0 * 2f32.powf((n - 69.0) / 12.0));
        stretcher.set_formant_base(hz.map_or(0.0, |hz| hz / rate));
    };
    let rest = u16::from(100 - LISTEN_PERCENT);
    let progress = |percent: u8| {
        progress(LISTEN_PERCENT + (u16::from(percent) * rest / 100) as u8);
    };
    render_bent(
        stretcher, out_frames, &p, bend, read, write, progress, cancel,
    )
}

/// Frames per read of [`render_voice`].
const VOICE_CHUNK: usize = 16_384;

/// 「音程を直す」 and 「音程を寄せる」 of a clip that plays its file at the file's own speed
/// (frame `j` of the clip is file frame `file_frame + j`), made by the voice's own engine
/// ([`crate::shift_voice`]) and not by the stretcher: only the voiced parts whose pitch moves
/// are made again, everything else is the file's samples.
///
/// The pitch is looked for only where it is needed: with fixes alone, around each fix (a
/// take with one moved note is made in a moment, however long it is); with a tune or a
/// transpose, all along.
///
/// - `transpose`: what the clip as a whole is moved by, in semitones (`tune.transpose` when
///   there is a tune). Every voiced part moves by it and by the curve; what has no pitch
///   (consonants, breath, silence) is the file's samples still.
/// - `read`, `write`, `progress`, `cancel`: as for [`render`]. The frames of the clip, and
///   about 0.06 s before and after, are held in memory at once.
#[allow(clippy::too_many_arguments)]
pub fn render_voice<R, W, E>(
    channels: usize,
    out_frames: u64,
    file_frame: i64,
    sample_rate: u32,
    fixes: &[Fix],
    tune: Option<&Tune>,
    transpose: f32,
    read: R,
    write: W,
    progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    render_voice_as(
        VoiceWay::PRODUCT,
        channels,
        out_frames,
        file_frame,
        sample_rate,
        fixes,
        tune,
        transpose,
        read,
        write,
        progress,
        cancel,
    )
}

/// [`render_voice`] made another way than the product's.
#[allow(clippy::too_many_arguments)]
pub fn render_voice_as<R, W, E>(
    way: VoiceWay,
    channels: usize,
    out_frames: u64,
    file_frame: i64,
    sample_rate: u32,
    fixes: &[Fix],
    tune: Option<&Tune>,
    transpose: f32,
    mut read: R,
    mut write: W,
    mut progress: impl FnMut(u8),
    cancel: &AtomicBool,
) -> Result<(), RenderError<E>>
where
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
    W: FnMut(&[&[f32]]) -> Result<(), E>,
{
    progress(0);
    let transpose = if transpose.is_finite() {
        transpose
    } else {
        0.0
    };
    let p = |j: u64| file_frame as f64 + j as f64;
    let track = voice_pitch(
        channels,
        out_frames,
        file_frame,
        sample_rate,
        fixes,
        tune.is_some() || transpose != 0.0,
        &mut read,
        |part| progress((part * f64::from(LISTEN_PERCENT)) as u8),
        cancel,
    )?;
    let track = &track;
    let curve = match (fixes.is_empty(), tune) {
        (true, Some(tune)) => tune_curve(track, tune, sample_rate, out_frames, p),
        _ => fix_curve(track, fixes, tune, sample_rate, out_frames, p),
    };
    if out_frames == 0 || channels == 0 {
        progress(100);
        return Ok(());
    }

    let margin = margin(sample_rate);
    let first = file_frame - margin as i64;
    let frames = out_frames as usize + 2 * margin;
    let mut audio: Vec<Vec<f32>> = vec![vec![0.0; frames]; channels];
    let mut at = 0;
    while at < frames {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let end = (at + VOICE_CHUNK).min(frames);
        let mut refs: Vec<&mut [f32]> = audio.iter_mut().map(|c| &mut c[at..end]).collect();
        read(first + at as i64, &mut refs).map_err(RenderError::Io)?;
        at = end;
        progress(LISTEN_PERCENT + (at as f64 / frames as f64 * 20.0) as u8);
    }

    let whole = shift_voice_as(
        way,
        &mut audio,
        first,
        sample_rate,
        track,
        |frame| transpose + curve.at(frame - file_frame as f64),
        |part| progress(40 + (part * 40.0) as u8),
        cancel,
    );
    if !whole {
        return Err(RenderError::Cancelled);
    }

    let mut at = margin;
    let end = margin + out_frames as usize;
    while at < end {
        if cancel.load(Ordering::Relaxed) {
            return Err(RenderError::Cancelled);
        }
        let to = (at + RENDER_STEP).min(end);
        let block: Vec<&[f32]> = audio.iter().map(|c| &c[at..to]).collect();
        write(&block).map_err(RenderError::Io)?;
        at = to;
        let part = (at - margin) as f64 / out_frames as f64;
        progress((80 + (part * 20.0) as u8).min(99));
    }
    progress(100);
    Ok(())
}

/// The pitch is looked for this far around a fix, in seconds: the curve of a fix is nothing
/// from 0.31 s outside it on (60 ms where it is held, then the smoothing down to less than
/// half a cent of an octave), and the marks of the voice are followed a little further.
const AROUND_FIX_SECONDS: f64 = 0.5;

/// The pitch [`render_voice`] works from: of what the clip plays and the whole of every fix
/// that reaches into it (a note has the same mean wherever the clip is cut), on one grid of
/// points. With `everywhere` it is looked for all along; else only around the fixes, and the
/// other points have none: there the curve is nothing, with or without a pitch.
#[allow(clippy::too_many_arguments)]
fn voice_pitch<R, E>(
    channels: usize,
    out_frames: u64,
    file_frame: i64,
    sample_rate: u32,
    fixes: &[Fix],
    everywhere: bool,
    mut read: R,
    mut progress: impl FnMut(f64),
    cancel: &AtomicBool,
) -> Result<PitchTrack, RenderError<E>>
where
    R: FnMut(i64, &mut [&mut [f32]]) -> Result<(), E>,
{
    let (start, end) = (file_frame as f64, file_frame as f64 + out_frames as f64);
    let inside: Vec<&Fix> = (fixes.iter())
        .filter(|f| f.from < end && f.to > start)
        .collect();
    let mut range = (file_frame, file_frame + out_frames as i64);
    for f in &inside {
        range.0 = range.0.min(f.from.floor() as i64);
        range.1 = range.1.max(f.to.ceil() as i64);
    }
    if everywhere {
        return track_pitch(
            sample_rate,
            channels,
            range.0,
            range.1,
            read,
            progress,
            cancel,
        );
    }
    // The grid: the hop and how many points the whole range has.
    let grid = track_pitch(
        sample_rate,
        channels,
        range.0,
        range.0,
        &mut read,
        |_| {},
        cancel,
    )?;
    let hop = grid.hop.max(1);
    let count = match range.1 > range.0 {
        true => ((range.1 - range.0) as usize).div_ceil(hop) + 1,
        false => 0,
    };
    let mut track = PitchTrack {
        first: range.0,
        hop,
        notes: vec![f32::NAN; count],
    };
    // The points to look at, as rows `from..to` that do not touch.
    let around = (AROUND_FIX_SECONDS * f64::from(sample_rate) / hop as f64).ceil() as usize;
    let point = |frame: f64| ((frame - range.0 as f64) / hop as f64).max(0.0) as usize;
    let mut rows: Vec<(usize, usize)> = Vec::new();
    for f in &inside {
        let from = point(f.from).saturating_sub(around);
        let to = (point(f.to) + around + 1).min(count);
        match rows.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => rows.push((from, to)),
        }
    }
    let all: usize = rows.iter().map(|(from, to)| to - from).sum();
    let mut done = 0usize;
    for (from, to) in rows {
        let first = range.0 + (from * hop) as i64;
        let part = track_pitch(
            sample_rate,
            channels,
            first,
            first + ((to - from - 1) * hop) as i64,
            &mut read,
            |part| progress((done as f64 + part * (to - from) as f64) / all.max(1) as f64),
            cancel,
        )?;
        for (into, note) in track.notes[from..to].iter_mut().zip(&part.notes) {
            *into = *note;
        }
        done += to - from;
    }
    Ok(track)
}

fn as_refs(channels: &[Vec<f32>]) -> Vec<&[f32]> {
    channels.iter().map(|c| c.as_slice()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    /// Two seconds of a tone that slides a little, then silence to five seconds.
    fn file() -> Vec<f32> {
        (0..240_000)
            .map(|i| {
                let t = i as f64 / 48_000.0;
                let phase = 180.0 * t + 6.0 * t * t;
                let tone = (1..6)
                    .map(|h| (std::f64::consts::TAU * phase * f64::from(h)).sin() / f64::from(h))
                    .sum::<f64>();
                if t < 4.0 { (tone * 0.2) as f32 } else { 0.0 }
            })
            .collect()
    }

    fn pitch(file: &[f32], fixes: &[Fix], everywhere: bool) -> PitchTrack {
        let read = |start: i64, into: &mut [&mut [f32]]| {
            for (i, v) in into[0].iter_mut().enumerate() {
                let at = usize::try_from(start + i as i64).ok();
                *v = at.and_then(|at| file.get(at)).copied().unwrap_or(0.0);
            }
            Ok(())
        };
        let got: Result<_, RenderError<Infallible>> = voice_pitch(
            1,
            200_000,
            10_000,
            48_000,
            fixes,
            everywhere,
            read,
            |_| {},
            &AtomicBool::new(false),
        );
        got.unwrap()
    }

    #[test]
    fn around_the_fixes_the_pitch_is_the_one_found_all_along() {
        let file = file();
        let fix = |from: f64, to: f64| Fix {
            from,
            to,
            semitones: 1.0,
            flatten: 0.0,
        };
        // The second reaches before the clip; the third is outside it and is not looked at.
        let fixes = [
            fix(100_000.0, 120_000.0),
            fix(4_000.0, 20_000.0),
            fix(230_000.0, 239_000.0),
        ];
        let mut fixes = fixes.to_vec();
        fixes.sort_by(|a, b| a.from.total_cmp(&b.from));
        let (all, some) = (pitch(&file, &fixes, true), pitch(&file, &fixes, false));
        assert_eq!(
            (all.first, all.hop, all.notes.len()),
            (4_000, some.hop, some.notes.len())
        );
        assert_eq!(some.first, 4_000);
        let near = |frame: f64| {
            (fixes[..2].iter()).any(|f| frame > f.from - 23_000.0 && frame < f.to + 23_000.0)
        };
        let mut looked = 0;
        for (i, (a, b)) in all.notes.iter().zip(&some.notes).enumerate() {
            let frame = (all.first + (i * all.hop) as i64) as f64;
            if near(frame) {
                assert!(a.to_bits() == b.to_bits(), "point {i}: {a} {b}");
                looked += usize::from(!b.is_nan());
            } else if !b.is_nan() {
                assert!(a.to_bits() == b.to_bits(), "point {i}: {a} {b}");
            }
        }
        assert!(looked > 100, "{looked}");
        // Far from every fix nothing was looked for.
        let far = ((70_000 - 4_000) / all.hop, (180_000 - 4_000) / all.hop);
        assert!(!all.notes[far.0].is_nan() && some.notes[far.0].is_nan());
        assert!(some.notes[far.1].is_nan());
    }
}
