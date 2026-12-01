//! SFZ files and WAV samples made in a folder of their own, read and played.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use meloet_engine::{Instrument, InstrumentEvent};

use super::*;
use crate::sampler::Sampler;

const RATE: u32 = 48_000;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("meloet-sfz-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn sfz(&self, name: &str, text: &str) -> PathBuf {
        self.write(name, text.as_bytes())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A 16-bit WAV file; one slice is mono, two are left and right. `smpl`: the unity key and a
/// loop (first and last frame).
fn wav(channels: &[&[f32]], smpl: Option<(u32, Option<(u32, u32)>)>) -> Vec<u8> {
    let frames = channels[0].len();
    let count = channels.len() as u16;
    let data_bytes = (frames * channels.len() * 2) as u32;
    let mut chunks = Vec::new();
    chunks.extend(b"fmt ");
    chunks.extend(16u32.to_le_bytes());
    chunks.extend(1u16.to_le_bytes());
    chunks.extend(count.to_le_bytes());
    chunks.extend(RATE.to_le_bytes());
    chunks.extend((RATE * u32::from(count) * 2).to_le_bytes());
    chunks.extend((count * 2).to_le_bytes());
    chunks.extend(16u16.to_le_bytes());
    chunks.extend(b"data");
    chunks.extend(data_bytes.to_le_bytes());
    for frame in 0..frames {
        for channel in channels {
            let pcm = (channel[frame].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            chunks.extend(pcm.to_le_bytes());
        }
    }
    if let Some((unity, looped)) = smpl {
        let mut body = vec![0u8; 36];
        body[12..16].copy_from_slice(&unity.to_le_bytes());
        if let Some((start, end)) = looped {
            body[28..32].copy_from_slice(&1u32.to_le_bytes());
            let mut l = vec![0u8; 24];
            l[8..12].copy_from_slice(&start.to_le_bytes());
            l[12..16].copy_from_slice(&end.to_le_bytes());
            body.extend(l);
        }
        chunks.extend(b"smpl");
        chunks.extend((body.len() as u32).to_le_bytes());
        chunks.extend(body);
    }
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((4 + chunks.len() as u32).to_le_bytes());
    bytes.extend(b"WAVE");
    bytes.extend(chunks);
    bytes
}

fn sine(hz: f32, seconds: f32, level: f32) -> Vec<f32> {
    (0..(seconds * RATE as f32) as usize)
        .map(|i| level * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
        .collect()
}

fn mono_sine(hz: f32, seconds: f32, level: f32) -> Vec<u8> {
    wav(&[&sine(hz, seconds, level)], None)
}

fn played(path: &Path) -> Sampler {
    let bank = SfzFile::open(path).unwrap().load(2).unwrap();
    let mut s = Sampler::new(Arc::new(bank));
    s.prepare(RATE as f32, 256);
    s
}

fn render(s: &mut Sampler, seconds: f32) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut l, mut r) = ([0.0_f32; 256], [0.0_f32; 256]);
    for _ in 0..((seconds * RATE as f32) as usize).div_ceil(256) {
        s.render(&mut l, &mut r);
        left.extend_from_slice(&l);
        right.extend_from_slice(&r);
    }
    (left, right)
}

fn on(s: &mut Sampler, note: u8, velocity: u8) {
    s.event(InstrumentEvent::NoteOn { note, velocity });
}

fn off(s: &mut Sampler, note: u8) {
    s.event(InstrumentEvent::NoteOff { note });
}

/// Cycles a second in the middle of `x`.
fn hz(x: &[f32]) -> f32 {
    let part = &x[x.len() / 4..x.len() * 3 / 4];
    let crossings = part
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    crossings as f32 * RATE as f32 / part.len() as f32
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn a_key_plays_its_region_at_its_pitch_and_level() {
    let f = Folder::new("pitch");
    f.write("a.wav", &mono_sine(440.0, 1.0, 0.5));
    let sfz = f.sfz(
        "p.sfz",
        "<region> sample=a.wav lokey=60 hikey=90 pitch_keycenter=69",
    );
    let mut s = played(&sfz);
    on(&mut s, 69, 127);
    let (left, right) = render(&mut s, 0.5);
    assert!((hz(&left) - 440.0).abs() < 3.0, "{}", hz(&left));
    // A mono file in the middle is at its own level on both sides.
    assert!((peak(&left[4800..]) - 0.5).abs() < 0.02, "{}", peak(&left));
    assert!((peak(&right[4800..]) - 0.5).abs() < 0.02);

    let mut s = played(&sfz);
    on(&mut s, 81, 127);
    let (left, _) = render(&mut s, 0.4);
    assert!((hz(&left) - 880.0).abs() < 6.0, "{}", hz(&left));
    // Outside its keys, nothing.
    let mut s = played(&sfz);
    on(&mut s, 50, 127);
    assert_eq!(peak(&render(&mut s, 0.1).0), 0.0);
}

#[test]
fn velocity_volume_tune_and_pan() {
    let f = Folder::new("velocity");
    f.write("soft.wav", &mono_sine(300.0, 1.0, 0.5));
    f.write("loud.wav", &mono_sine(600.0, 1.0, 0.5));
    let sfz = f.sfz(
        "v.sfz",
        "<global> pitch_keycenter=60\n<region> sample=soft.wav hivel=63 amp_veltrack=0\n\
         <region> sample=loud.wav lovel=64 volume=-6 tune=1200 pan=100",
    );
    let mut s = played(&sfz);
    on(&mut s, 60, 40);
    let (left, right) = render(&mut s, 0.4);
    assert!((hz(&left) - 300.0).abs() < 6.0, "{}", hz(&left));
    // amp_veltrack=0: the velocity does not change the level.
    assert!(
        (peak(&right[4800..]) - 0.5).abs() < 0.02,
        "{}",
        peak(&right)
    );

    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (left, right) = render(&mut s, 0.4);
    assert!((hz(&right) - 1200.0).abs() < 8.0, "{}", hz(&right));
    // Panned right: nothing left, the right 3 dB up from the middle; -6 dB.
    assert!(peak(&left) < 1e-3, "{}", peak(&left));
    let want = 0.5 * std::f32::consts::SQRT_2 * 10.0_f32.powf(-6.0 / 20.0);
    assert!(
        (peak(&right[4800..]) - want).abs() < 0.02,
        "{} {want}",
        peak(&right)
    );
}

#[test]
fn a_stereo_file_plays_its_sides() {
    let f = Folder::new("stereo");
    let tone = sine(500.0, 0.5, 0.4);
    let quiet = vec![0.0; tone.len()];
    f.write("s.wav", &wav(&[&tone, &quiet], None));
    let sfz = f.sfz("s.sfz", "<region> sample=s.wav");
    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (left, right) = render(&mut s, 0.3);
    assert!((peak(&left[4800..]) - 0.4).abs() < 0.02, "{}", peak(&left));
    assert!(peak(&right) < 1e-3);
}

#[test]
fn loops_from_the_opcodes_and_from_the_files_smpl_chunk() {
    let f = Folder::new("loops");
    let short = sine(480.0, 0.1, 0.5);
    f.write("plain.wav", &wav(&[&short], None));
    // 480 Hz is 100 frames a cycle: a loop of whole cycles.
    f.write(
        "looped.wav",
        &wav(&[&short], Some((60, Some((1000, 3999))))),
    );
    let sfz = f.sfz(
        "l.sfz",
        "<region> key=60 sample=plain.wav\n\
         <region> key=61 sample=plain.wav loop_mode=loop_continuous loop_start=1000 loop_end=3999\n\
         <region> key=62 sample=looped.wav\n\
         <region> key=63 sample=looped.wav loop_mode=no_loop\n\
         <region> key=64 sample=plain.wav loop_mode=loop_sustain loop_start=1000 loop_end=3999",
    );
    let sounding_after = |key: u8, release: bool| {
        let mut s = played(&sfz);
        on(&mut s, key, 127);
        render(&mut s, 0.3);
        if release {
            off(&mut s, key);
        }
        let (left, _) = render(&mut s, 0.2);
        peak(&left[2400..])
    };
    assert_eq!(sounding_after(60, false), 0.0);
    assert!(sounding_after(61, false) > 0.3);
    assert!(sounding_after(62, false) > 0.3);
    assert_eq!(sounding_after(63, false), 0.0);
    assert!(sounding_after(64, false) > 0.3);
    // loop_sustain leaves its loop when the key goes up, and the file ends.
    assert_eq!(sounding_after(64, true), 0.0);
}

#[test]
fn a_release_region_sounds_when_the_key_goes_up() {
    let f = Folder::new("release");
    f.write("note.wav", &mono_sine(300.0, 2.0, 0.5));
    f.write("up.wav", &mono_sine(1200.0, 0.3, 0.5));
    let sfz = f.sfz(
        "r.sfz",
        "<region> sample=note.wav ampeg_release=0.01\n<region> sample=up.wav trigger=release",
    );
    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (held, _) = render(&mut s, 0.3);
    assert!((hz(&held) - 300.0).abs() < 4.0);
    off(&mut s, 60);
    let (after, _) = render(&mut s, 0.2);
    assert!(
        (hz(&after[480..]) - 1200.0).abs() < 10.0,
        "{}",
        hz(&after[480..])
    );
}

#[test]
fn turns_by_seq_and_by_chance() {
    let f = Folder::new("turns");
    f.write("a.wav", &mono_sine(300.0, 0.3, 0.5));
    f.write("b.wav", &mono_sine(600.0, 0.3, 0.5));
    for text in [
        "<group> seq_length=2 <region> seq_position=1 sample=a.wav <region> seq_position=2 sample=b.wav",
        "<region> hirand=0.5 sample=a.wav <region> lorand=0.5 sample=b.wav",
    ] {
        let sfz = f.sfz("t.sfz", text);
        let mut s = played(&sfz);
        let mut heard = Vec::new();
        for _ in 0..4 {
            on(&mut s, 60, 127);
            let (left, _) = render(&mut s, 0.2);
            heard.push((hz(&left) / 100.0).round() as u32 * 100);
            off(&mut s, 60);
            render(&mut s, 0.2);
        }
        assert_eq!(heard, vec![300, 600, 300, 600], "{text}");
    }
}

#[test]
fn the_envelope_rises_holds_and_falls() {
    let f = Folder::new("envelope");
    f.write("a.wav", &mono_sine(1000.0, 3.0, 0.5));
    let sfz = f.sfz(
        "e.sfz",
        "<region> sample=a.wav ampeg_attack=0.1 ampeg_decay=1 ampeg_sustain=50 ampeg_release=0.5",
    );
    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (rise, _) = render(&mut s, 2.0);
    let at = |x: &[f32], ms: usize| peak(&x[ms * 48..ms * 48 + 480]);
    assert!(at(&rise, 10) < 0.11, "{}", at(&rise, 10));
    assert!((at(&rise, 100) - 0.5).abs() < 0.03, "{}", at(&rise, 100));
    // Sustain at 50 %.
    assert!((at(&rise, 1900) - 0.25).abs() < 0.02, "{}", at(&rise, 1900));
    off(&mut s, 60);
    let (fall, _) = render(&mut s, 0.6);
    // About 78 dB in 0.5 s: 39 dB down at a quarter second.
    let down = 20.0 * (at(&fall, 250) / 0.25).log10();
    assert!((-44.0..-34.0).contains(&down), "{down}");
    assert!(peak(&fall[48 * 560..]) < 1e-4);
}

#[test]
fn offset_and_end_cut_the_file() {
    let f = Folder::new("cut");
    let mut x = sine(300.0, 0.5, 0.5);
    x.extend(sine(900.0, 0.5, 0.5));
    f.write("two.wav", &wav(&[&x], None));
    let sfz = f.sfz(
        "c.sfz",
        "<region> key=60 sample=two.wav end=23999 <region> key=62 sample=two.wav offset=24000",
    );
    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (left, _) = render(&mut s, 0.6);
    assert!((hz(&left[..24000]) - 300.0).abs() < 4.0);
    assert_eq!(peak(&left[24_100..]), 0.0);
    let mut s = played(&sfz);
    on(&mut s, 62, 127);
    let (left, _) = render(&mut s, 0.4);
    assert!(
        (hz(&left[..19200]) - 900.0).abs() < 8.0,
        "{}",
        hz(&left[..19200])
    );
}

#[test]
fn off_by_stops_the_voices_of_another_group() {
    let f = Folder::new("choke");
    f.write("open.wav", &mono_sine(700.0, 1.0, 0.5));
    f.write("closed.wav", &mono_sine(300.0, 0.05, 0.5));
    let sfz = f.sfz(
        "hh.sfz",
        "<region> key=46 group=2 off_by=1 sample=open.wav loop_mode=one_shot\n\
         <region> key=42 group=1 sample=closed.wav loop_mode=one_shot",
    );
    let mut s = played(&sfz);
    on(&mut s, 46, 127);
    render(&mut s, 0.1);
    on(&mut s, 42, 127);
    let (left, _) = render(&mut s, 0.2);
    assert_eq!(peak(&left[4800..]), 0.0);
}

#[test]
fn files_are_found_up_and_in_another_case_and_the_rest_is_told() {
    let f = Folder::new("find");
    f.write("Samples/Piano C4.WAV", &mono_sine(262.0, 0.2, 0.5));
    let sfz = f.sfz(
        "Programs/piano.sfz",
        "<control> default_path=..\\samples\\\n#include \"parts.sfzh\"\n\
         <region> sample=piano c4.wav key=60\n<region> sample=gone.wav key=61",
    );
    f.sfz(
        "Programs/parts.sfzh",
        "<region> sample=Piano C4.wav key=59 cutoff=500",
    );
    let file = SfzFile::open(&sfz).unwrap();
    assert_eq!(file.name(), "piano");
    assert_eq!(file.regions(), 2);
    assert_eq!(file.missing(), ["../samples/gone.wav"]);
    assert_eq!(file.skipped(), [("cutoff".to_string(), 1)]);
    let root = std::path::absolute(&f.0).unwrap();
    assert_eq!(file.root(), root);
    let mut files: Vec<_> = file
        .files()
        .iter()
        .map(|p| p.strip_prefix(&root).unwrap().to_path_buf())
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "Programs/parts.sfzh",
            "Programs/piano.sfz",
            "Samples/Piano C4.WAV"
        ]
        .map(PathBuf::from)
    );
    assert_eq!(file.keys(), vec![59, 60]);
    assert!(file.load(1).is_ok());
    // A name from the root of the PC is not followed.
    let outside = f.sfz("o.sfz", "<region> sample=/etc/hostname");
    assert_eq!(
        SfzFile::open(&outside).unwrap().missing(),
        ["/etc/hostname"]
    );
}

#[test]
fn what_cannot_be_played_and_what_is_too_big() {
    let f = Folder::new("errors");
    f.write("a.wav", &mono_sine(262.0, 1.0, 0.5));
    f.write("broken.wav", b"RIFF this is not a wave file");
    let not = f.sfz("not.sfz", "this has no regions");
    assert!(matches!(SfzFile::open(&not), Err(SfzError::NotSfz(_))));
    assert!(matches!(
        SfzFile::open(&f.0.join("none.sfz")),
        Err(SfzError::Io(_))
    ));
    let broken = f.sfz("b.sfz", "<region> sample=broken.wav");
    assert_eq!(
        SfzFile::open(&broken).unwrap().load(1).err(),
        Some(SfzError::NoSound)
    );
    let fine = f.sfz(
        "f.sfz",
        "<region> sample=a.wav <region> sample=broken.wav key=61",
    );
    let file = SfzFile::open(&fine).unwrap();
    assert_eq!(file.load(2).unwrap().keys(), (0..=127).collect::<Vec<u8>>());
    // 48 000 frames are 96 000 bytes.
    assert_eq!(file.load_within(2, 90_000).err(), Some(SfzError::TooBig));
    assert!(file.load_within(2, 100_000).is_ok());
}

#[test]
fn a_kit_by_its_regions_or_by_its_name() {
    let f = Folder::new("k");
    f.write("k.wav", &mono_sine(100.0, 0.1, 0.5));
    let unpitched = f.sfz("a.sfz", "<region> key=36 pitch_keytrack=0 sample=k.wav <region> key=38 pitch_keytrack=0 sample=k.wav");
    assert!(SfzFile::open(&unpitched).unwrap().kit());
    let named = f.sfz(
        "Drumkit.sfz",
        "<region> key=36 sample=k.wav <region> key=38 sample=k.wav",
    );
    assert!(SfzFile::open(&named).unwrap().kit());
    let keys = f.sfz(
        "piano.sfz",
        "<region> key=36 sample=k.wav <region> key=38 sample=k.wav",
    );
    assert!(!SfzFile::open(&keys).unwrap().kit());
    let wide = f.sfz("drums wide.sfz", "<region> lokey=36 hikey=60 sample=k.wav");
    assert!(!SfzFile::open(&wide).unwrap().kit());
}

#[test]
fn the_envelope_in_the_players_units() {
    let e = envelope(&Env {
        delay: 0.0,
        attack: 0.0,
        hold: 0.0,
        decay: 0.0,
        sustain: 100.0,
        release: 0.001,
    });
    assert_eq!(e.sustain, 0.0);
    assert!((e.release_s - 0.006 * 96.0 / 78.17).abs() < 1e-6);
    let e = envelope(&Env {
        delay: 0.0,
        attack: 0.0,
        hold: 0.0,
        decay: 1.0,
        sustain: 0.0,
        release: 2.0,
    });
    assert_eq!(e.sustain, 1.0);
    assert!((e.decay_s - 96.0 / 78.17).abs() < 1e-4);
}
