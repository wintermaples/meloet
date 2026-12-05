//! SFZ files and WAV samples made in a folder of their own, read and played.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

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

/// A stereo AIFF file of 24 bits at `RATE`: each 16-bit value at the top of its 24.
fn aiff(left: &[i16], right: &[i16]) -> Vec<u8> {
    let e = 31 - RATE.leading_zeros();
    let mut comm = Vec::new();
    comm.extend(2u16.to_be_bytes());
    comm.extend((left.len() as u32).to_be_bytes());
    comm.extend(24u16.to_be_bytes());
    comm.extend((16_383 + e as u16).to_be_bytes());
    comm.extend((u64::from(RATE) << (63 - e)).to_be_bytes());
    let mut data = vec![0u8; 8];
    for (l, r) in left.iter().zip(right) {
        for v in [l, r] {
            data.extend(&(i32::from(*v) << 8).to_be_bytes()[1..]);
        }
    }
    let mut chunks = Vec::new();
    chunks.extend(b"COMM");
    chunks.extend((comm.len() as u32).to_be_bytes());
    chunks.extend(comm);
    chunks.extend(b"SSND");
    chunks.extend((data.len() as u32).to_be_bytes());
    chunks.extend(data);
    let mut bytes = b"FORM".to_vec();
    bytes.extend((4 + chunks.len() as u32).to_be_bytes());
    bytes.extend(b"AIFF");
    bytes.extend(chunks);
    bytes
}

#[test]
fn an_aiff_sample_reads_and_plays() {
    for name in ["a.aif", "B.AIFF", "d.Aifc", "c.wav"] {
        assert!(has_sample_ending(Path::new(name)), "{name}");
    }
    let f = Folder::new("aiff");
    let tone: Vec<i16> = (sine(500.0, 0.5, 0.4).iter())
        .map(|s| (s * 32767.0).round() as i16)
        .collect();
    let falling: Vec<i16> = (0..tone.len()).map(|i| -(i as i16 % 1000)).collect();
    for name in ["s.aif", "s.aifc"] {
        let path = f.write(name, &aiff(&tone, &falling));
        let file = decode_file(&path, &Budget::new(usize::MAX), Shape::PerChannel).unwrap();
        assert_eq!(
            (file.rate, file.channels, file.frames),
            (RATE as f32, 2, tone.len()),
            "{name}"
        );
        assert_eq!(file.data[0], tone, "{name}");
        assert_eq!(file.data[1], falling, "{name}");
    }

    let quiet = vec![0; tone.len()];
    f.write("q.aiff", &aiff(&tone, &quiet));
    let sfz = f.sfz("s.sfz", "<region> sample=q.aiff");
    let mut s = played(&sfz);
    on(&mut s, 60, 127);
    let (left, right) = render(&mut s, 0.3);
    assert!((hz(&left) - 500.0).abs() < 10.0, "{}", hz(&left));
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

#[test]
fn defines_that_grow_past_their_budget_make_the_file_too_big() {
    let f = Folder::new("defines");
    f.write("x.wav", &mono_sine(262.0, 0.1, 0.5));
    let mut doubling = String::from("#define $A x\n");
    for _ in 0..24 {
        doubling.push_str("#define $A $A$A\n");
    }
    doubling.push_str("<region> sample=$A.wav\n");
    let sfz = f.sfz("doubling.sfz", &doubling);
    assert_eq!(SfzFile::open(&sfz).err(), Some(SfzError::TooBig));
    // One long value named many times on one line.
    let mut many = format!(
        "#define $B {}\n<region> sample=x.wav key=",
        "y".repeat(60_000)
    );
    many.push_str(&"$B".repeat(300));
    let sfz = f.sfz("many.sfz", &many);
    assert_eq!(SfzFile::open(&sfz).err(), Some(SfzError::TooBig));
}

#[test]
fn an_include_read_again_and_again_makes_the_file_too_big() {
    let f = Folder::new("fan");
    f.write("s.wav", &mono_sine(262.0, 0.1, 0.5));
    f.sfz("inc.sfzh", &"#include \"inc.sfzh\"\n".repeat(4));
    let top = f.sfz("top.sfz", "<region> sample=s.wav\n#include \"inc.sfzh\"\n");
    assert_eq!(SfzFile::open(&top).err(), Some(SfzError::TooBig));
    // Every read counts, of the same file again too.
    let dir = std::path::absolute(&f.0).unwrap();
    let mut finder = Finder::new(dir.clone());
    let mut includes = IncludeFiles {
        dir: &dir,
        finder: &mut finder,
        read: Vec::new(),
        reads: 0,
        bytes: 0,
        too_much: false,
    };
    let mut parser = Parser::new(&mut includes);
    parser.text("#include \"inc.sfzh\"");
    assert!(parser.too_big);
    drop(parser);
    assert_eq!(
        (includes.reads, includes.read.len()),
        (MAX_INCLUDE_READS, 1)
    );
}

#[test]
fn a_library_that_includes_one_file_many_times_with_other_defines_still_loads() {
    let f = Folder::new("real");
    for key in 21..=108 {
        f.write(&format!("Samples/n{key}.wav"), &mono_sine(440.0, 0.05, 0.5));
    }
    f.sfz(
        "Programs/note.sfzh",
        "<region> sample=n$KEY.wav key=$KEY lovel=$LO hivel=$HI\n",
    );
    let mut text = String::from("<control> default_path=..\\Samples\\\n");
    for (lo, hi) in [(1, 63), (64, 127)] {
        text.push_str(&format!("#define $LO {lo}\n#define $HI {hi}\n"));
        for key in 21..=108 {
            text.push_str(&format!("#define $KEY {key}\n#include \"note.sfzh\"\n"));
        }
    }
    let file = SfzFile::open(&f.sfz("Programs/piano.sfz", &text)).unwrap();
    assert_eq!(file.regions(), 2 * 88);
    assert!(file.missing().is_empty(), "{:?}", file.missing());
    assert_eq!(
        file.load(2).unwrap().keys(),
        (21..=108).collect::<Vec<u8>>()
    );
}

#[test]
fn names_climb_at_most_three_folders_and_never_into_hidden_ones() {
    let f = Folder::new("climb");
    let tone = mono_sine(262.0, 0.1, 0.5);
    for name in [
        "secret.wav",
        "secret2.wav",
        "secret3.wav",
        "a/near.wav",
        "a/.hidden/x.wav",
        "a/b/c/lib/.dot.wav",
    ] {
        f.write(name, &tone);
    }
    f.sfz("secret.sfzh", "<region> sample=a/near.wav key=9");
    let sfz = f.sfz(
        "a/b/c/lib/x.sfz",
        "<region> sample=../../../near.wav key=1\n\
         <region> sample=../../../../secret.wav key=2\n\
         <region> sample=..\\..\\..\\..\\secret2.wav key=3\n\
         <region> sample=../../../../a/near.wav key=4\n\
         <region> sample=../../../.hidden/x.wav key=5\n\
         <region> sample=.dot.wav key=6\n\
         #include \"../../../../secret.sfzh\"\n\
         <control> default_path=..\\..\\..\\\n<region> sample=near.wav key=7\n\
         <control> default_path=..\\..\\..\\..\\\n<region> sample=secret3.wav key=8\n",
    );
    let file = SfzFile::open(&sfz).unwrap();
    assert_eq!(file.regions(), 2);
    assert_eq!(
        file.missing(),
        [
            "../../../../secret.wav",
            "../../../../secret2.wav",
            "../../../../a/near.wav",
            "../../../.hidden/x.wav",
            ".dot.wav",
            "../../../../secret3.wav",
        ]
    );
    assert_eq!(
        file.skipped(),
        [("#include \"../../../../secret.sfzh\"".to_string(), 1)]
    );
    let top = std::path::absolute(f.0.join("a")).unwrap();
    assert!(
        file.files().iter().all(|p| p.starts_with(&top)),
        "{:?}",
        file.files()
    );
    assert_eq!(file.root(), top);
}

#[test]
fn only_sfz_texts_are_included() {
    let f = Folder::new("includes");
    f.write("a/b/lib/k.wav", &mono_sine(262.0, 0.1, 0.5));
    f.sfz("a/b/notes.txt", "<region> sample=k.wav key=1");
    f.sfz("etc/passwd", "<region> sample=k.wav key=2");
    f.sfz("a/b/lib/Parts.SFZH", "<region> sample=k.wav key=3");
    f.sfz("a/b/lib/more.sfz", "<region> sample=k.wav key=4");
    let sfz = f.sfz(
        "a/b/lib/x.sfz",
        "<region> sample=k.wav key=5\n#include \"../notes.txt\"\n\
         #include \"../../../etc/passwd\"\n#include \"Parts.SFZH\"\n#include \"more.sfz\"\n",
    );
    let file = SfzFile::open(&sfz).unwrap();
    assert_eq!(file.keys(), [3, 4, 5]);
    assert_eq!(
        file.skipped(),
        [
            ("#include \"../../../etc/passwd\"".to_string(), 1),
            ("#include \"../notes.txt\"".to_string(), 1),
        ]
    );
    let lib = std::path::absolute(f.0.join("a/b/lib")).unwrap();
    let texts: Vec<_> = (file.texts().iter())
        .map(|p| p.strip_prefix(&lib).unwrap().to_path_buf())
        .collect();
    assert_eq!(
        texts,
        ["x.sfz", "Parts.SFZH", "more.sfz"].map(PathBuf::from)
    );
    assert!(file.files().iter().all(|p| p.starts_with(&lib)));
}

#[test]
fn names_from_a_root_or_a_drive_are_not_followed() {
    let f = Folder::new("roots");
    f.write("a.wav", &mono_sine(262.0, 0.1, 0.5));
    let sfz = f.sfz(
        "r.sfz",
        "<region> sample=a.wav key=1\n\
         <region> sample=/etc/hostname key=2\n\
         <region> sample=\\etc\\hostname key=3\n\
         <region> sample=C:\\Windows\\a.wav key=4\n\
         <region> sample=\\\\server\\share\\a.wav key=5\n\
         <control> default_path=/etc/\n<region> sample=hostname key=6\n",
    );
    let file = SfzFile::open(&sfz).unwrap();
    assert_eq!(file.regions(), 1);
    assert_eq!(
        file.missing(),
        ["/etc/hostname", "C:/Windows/a.wav", "//server/share/a.wav"]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn links_inside_the_folder_are_not_followed() {
    use std::os::unix::fs::symlink;
    let f = Folder::new("links");
    let tone = mono_sine(262.0, 0.1, 0.5);
    f.write("outside/a.wav", &tone);
    f.write("outside/a.sfzh", b"<region> sample=real.wav key=9");
    f.write("lib/real.wav", &tone);
    let lib = f.0.join("lib");
    let outside = f.0.join("outside");
    symlink(&outside, lib.join("samples")).unwrap();
    symlink(&outside, lib.join("Other")).unwrap();
    symlink(outside.join("a.wav"), lib.join("one.wav")).unwrap();
    symlink(outside.join("a.sfzh"), lib.join("in.sfzh")).unwrap();
    let sfz = f.sfz(
        "lib/l.sfz",
        "<region> sample=samples/a.wav key=1\n<region> sample=other/a.wav key=2\n\
         <region> sample=one.wav key=3\n<region> sample=real.wav key=4\n#include \"in.sfzh\"\n",
    );
    let file = SfzFile::open(&sfz).unwrap();
    assert_eq!(file.regions(), 1);
    assert_eq!(file.missing(), ["samples/a.wav", "other/a.wav", "one.wav"]);
    assert_eq!(file.skipped(), [("#include \"in.sfzh\"".to_string(), 1)]);
    let outside = std::path::absolute(outside).unwrap();
    assert!(file.files().iter().all(|p| !p.starts_with(&outside)));
}

/// Whatever opens a pipe for reading waits for a writer: the work runs on a thread, and when it
/// is not back in time the pipes get a writer, so that it ends, and the test fails.
#[cfg(target_os = "linux")]
#[test]
fn a_pipe_is_never_opened() {
    use std::os::unix::fs::OpenOptionsExt;
    let f = Folder::new("pipe");
    f.write("a.wav", &mono_sine(262.0, 0.1, 0.5));
    let pipes: Vec<PathBuf> = ["pipe.wav", "pipe.sfzh", "pipe.sfz"]
        .iter()
        .map(|n| f.0.join(n))
        .collect();
    for pipe in &pipes {
        let made = std::process::Command::new("mkfifo").arg(pipe).status();
        assert!(made.unwrap().success());
    }
    let sfz = f.sfz(
        "p.sfz",
        "<region> sample=pipe.wav key=1\n#include \"pipe.sfzh\"\n<region> sample=a.wav key=2",
    );
    let itself = pipes[2].clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let named = SfzFile::open(&sfz).map(|s| (s.missing().to_vec(), s.load(1).is_ok()));
        let _ = tx.send((named, SfzFile::open(&itself).err()));
    });
    let Ok((named, itself)) = rx.recv_timeout(std::time::Duration::from_secs(20)) else {
        for pipe in &pipes {
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(pipe);
        }
        panic!("a pipe was opened");
    };
    assert_eq!(named, Ok((vec!["pipe.wav".to_string()], true)));
    assert!(matches!(itself, Some(SfzError::Io(_))), "{itself:?}");
}

/// Frames of each file of the memory test: a prime, so that no other test of this binary
/// makes a block of a whole number of its channels.
const HELD_FRAMES: usize = 1_000_003;
/// One channel of such a file in memory, at 16 bits.
const CHANNEL_BYTES: usize = HELD_FRAMES * 2;

/// Bytes in blocks of a whole number of [`CHANNEL_BYTES`]: now, and the most since it was
/// last set.
static HELD: AtomicUsize = AtomicUsize::new(0);
static MOST_HELD: AtomicUsize = AtomicUsize::new(0);

fn took(bytes: usize) {
    if bytes.is_multiple_of(CHANNEL_BYTES) {
        let now = HELD.fetch_add(bytes, Relaxed) + bytes;
        MOST_HELD.fetch_max(now, Relaxed);
    }
}

fn gave(bytes: usize) {
    if bytes.is_multiple_of(CHANNEL_BYTES) {
        HELD.fetch_sub(bytes, Relaxed);
    }
}

struct Counting;

// SAFETY: every call is passed on to `System` unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            took(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            took(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        gave(layout.size());
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let moved = unsafe { System.realloc(ptr, layout, size) };
        if !moved.is_null() {
            took(size);
            gave(layout.size());
        }
        moved
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

#[test]
fn the_decoding_threads_together_hold_no_more_than_the_budget() {
    let f = Folder::new("held");
    let wave: Vec<f32> = (0..HELD_FRAMES).map(|i| (i % 97) as f32 / 200.0).collect();
    let mut text = String::new();
    for key in 60..64 {
        f.write(&format!("{key}.wav"), &wav(&[&wave, &wave], None));
        text += &format!("<region> sample={key}.wav key={key}\n");
    }
    drop(wave);
    let file = SfzFile::open(&f.sfz("held.sfz", &text)).unwrap();
    // Four stereo files, eight channels: four threads with room for four, then for eight.
    for (room, fits) in [(4, false), (8, true)] {
        let before = HELD.load(Relaxed);
        MOST_HELD.store(before, Relaxed);
        let loaded = file.load_within(4, (room * CHANNEL_BYTES) as u64);
        let most = MOST_HELD.load(Relaxed) - before;
        match fits {
            true => assert!(loaded.is_ok(), "{:?}", loaded.err()),
            false => assert_eq!(loaded.err(), Some(SfzError::TooBig)),
        }
        assert!(
            most <= room * CHANNEL_BYTES,
            "{:.2} channels held at once, with room for {room}",
            most as f64 / CHANNEL_BYTES as f64
        );
    }
}
