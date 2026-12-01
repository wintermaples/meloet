//! The audio thread's rule for an instrument read from an SFZ file (round 14, X6): stereo
//! files, layers, loops, envelopes, release sounds, turns and off groups never allocate or
//! free. One test only, so nothing else runs in this binary while the counts are taken.

#[path = "../../meloet-engine/tests/common/mod.rs"]
mod common;
mod support;

use std::sync::Arc;

use meloet_engine::{Instrument, InstrumentEvent};
use meloet_sound::sampler::Sampler;
use meloet_sound::sfz::SfzFile;
use support::pack::{Storm, TestPack, tone};

#[test]
fn playing_an_sfz_instrument_does_not_allocate() {
    let pack = TestPack::new("sfz-rt");
    let left = tone(441.0, 44_100, 22_050, 0.4);
    let right = tone(882.0, 44_100, 22_050, 0.3);
    pack.wav("tone", 44_100, &[&left, &right]);
    pack.wav("mono", 48_000, &[&tone(480.0, 48_000, 12_000, 0.4)]);
    pack.wav("click", 48_000, &[&tone(2400.0, 48_000, 2400, 0.3)]);
    let sfz = pack.dir.join("rt.sfz");
    std::fs::write(
        &sfz,
        "<control> default_path=samples/\n\
         <global> ampeg_release=0.2\n\
         <group> hikey=59 pitch_keycenter=48 loop_mode=loop_continuous loop_start=4410 loop_end=17639\n\
         <region> sample=tone.wav hivel=64 tune=7 ampeg_attack=0.01\n\
         <region> sample=tone.wav lovel=65 ampeg_decay=0.3 ampeg_sustain=40 pan=-30\n\
         <group> lokey=60 hikey=95 pitch_keycenter=72\n\
         <region> sample=mono.wav amp_veltrack=60 loop_mode=loop_sustain loop_start=1000 loop_end=8999\n\
         <region> sample=click.wav trigger=release pitch_keytrack=0 rt_decay=6\n\
         <group> key=96 seq_length=2 loop_mode=one_shot\n\
         <region> seq_position=1 sample=click.wav\n<region> seq_position=2 sample=mono.wav offset=100 end=5000\n\
         <group> key=97 loop_mode=one_shot\n\
         <region> hirand=0.5 sample=click.wav group=1 <region> lorand=0.5 sample=mono.wav group=1\n\
         <region> key=98 sample=mono.wav group=2 off_by=1\n",
    )
    .unwrap();
    let bank = SfzFile::open(&sfz).unwrap().load(2).unwrap();
    let mut sampler = Sampler::new(Arc::new(bank));
    sampler.prepare(48_000.0, 256);
    let mut storm = Storm::new(13);
    let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
    assert_eq!(common::audio_block_counts(), (0, 0));

    let (mut most_voices, mut loudest) = (0, 0.0_f32);
    {
        let _block = meloet_engine::rt::enter();
        for block in 0..8000_usize {
            for _ in 0..block % 4 {
                sampler.event(storm.next());
            }
            if block % 40 == 0 {
                let note = [96, 97, 98, 30, 70][block / 40 % 5];
                sampler.event(InstrumentEvent::NoteOn { note, velocity: 90 });
            }
            if block % 40 == 20 {
                let controller = [7, 10, 11][block / 40 % 3];
                let value = 40 + (block % 88) as u8;
                sampler.event(InstrumentEvent::Control { controller, value });
            }
            if block % 2000 == 1999 {
                sampler.reset();
            }
            let frames = [256, 1, 64, 200, 33][block % 5];
            sampler.render(&mut l[..frames], &mut r[..frames]);
            most_voices = most_voices.max(sampler.active_voices());
            loudest = l[..frames].iter().fold(loudest, |m, x| m.max(x.abs()));
        }
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
    assert!(most_voices > 16, "{most_voices}");
    assert!(loudest > 0.1, "{loudest}");
}
