use super::super::parse::{Includes, Parser};
use super::*;

struct NoFiles;
impl Includes for NoFiles {
    fn read(&mut self, _name: &str) -> Option<String> {
        None
    }
}

fn read_text(text: &str) -> Read {
    let mut none = NoFiles;
    let mut p = Parser::new(&mut none);
    p.text(text);
    read(&p.items)
}

fn skipped(r: &Read) -> Vec<(&str, u32)> {
    r.skipped.iter().map(|(n, c)| (n.as_str(), *c)).collect()
}

#[test]
fn defaults_of_a_bare_region() {
    let r = read_text("<region> sample=a.wav");
    assert_eq!(r.rules.len(), 1);
    let rule = &r.rules[0];
    assert_eq!(rule.sample, "a.wav");
    assert_eq!(rule.keys, (0, 127));
    assert_eq!(rule.velocities, (1, 127));
    assert_eq!(rule.root, Root::Key(60));
    assert_eq!(rule.keytrack_cents, 100.0);
    assert_eq!(rule.veltrack, 1.0);
    assert_eq!(rule.env, ENV);
    assert_eq!(rule.loop_mode, None);
    assert!(!rule.release_trigger);
    assert!(r.skipped.is_empty());
}

#[test]
fn values_come_down_from_global_master_and_group() {
    let text = "<global> volume=-6 pan=50\n<master> tune=10\n<group> lovel=64 transpose=-12\n\
                <region> sample=a.wav volume=-3\n<group> hivel=63\n<region> sample=b.wav\n\
                <master>\n<region> sample=c.wav\n<global>\n<region> sample=d.wav";
    let r = read_text(text);
    let rules: Vec<_> = r
        .rules
        .iter()
        .map(|x| {
            (
                x.sample.as_str(),
                x.volume_db,
                x.pan,
                x.tune_cents,
                x.velocities,
            )
        })
        .collect();
    assert_eq!(
        rules,
        vec![
            ("a.wav", -3.0, 0.5, 10.0 - 1200.0, (64, 127)),
            // A new group takes the place of the one before.
            ("b.wav", -6.0, 0.5, 10.0, (1, 63)),
            // A new master clears the group.
            ("c.wav", -6.0, 0.5, 0.0, (1, 127)),
            // A new global clears everything.
            ("d.wav", 0.0, 0.0, 0.0, (1, 127)),
        ]
    );
}

#[test]
fn keys_by_number_by_name_and_by_key() {
    let text = "<region> sample=a.wav lokey=c4 hikey=e4 pitch_keycenter=d4\n\
                <region> sample=b.wav key=36\n<region> sample=c.wav key=36 pitch_keycenter=sample\n\
                <region> sample=never.wav key=-1";
    let r = read_text(text);
    assert_eq!(r.rules[0].keys, (60, 64));
    assert_eq!(r.rules[0].root, Root::Key(62));
    assert_eq!(r.rules[1].keys, (36, 36));
    assert_eq!(r.rules[1].root, Root::Key(36));
    assert_eq!(r.rules[2].root, Root::FromSample);
    assert_eq!(r.rules.len(), 3);
    assert_eq!(r.left_out, 1);
}

#[test]
fn keys_far_out_of_range_leave_the_region_out_or_stop_at_the_ends() {
    let text = "<region> sample=a.wav key=c2147483647\n<region> sample=b.wav key=c-2147483648\n\
                <control> note_offset=1\n<region> sample=c.wav key=2147483647\n\
                <region> sample=d.wav hikey=2147483647\n\
                <region> sample=e.wav pitch_keycenter=2147483647";
    let r = read_text(text);
    let kept: Vec<_> = r
        .rules
        .iter()
        .map(|x| (x.sample.as_str(), x.keys))
        .collect();
    assert_eq!(kept, [("d.wav", (0, 127)), ("e.wav", (0, 127))]);
    assert_eq!(r.rules[1].root, Root::Key(i32::MAX));
    assert_eq!(r.left_out, 3);
}

#[test]
fn control_gives_the_path_and_moves_the_keys() {
    let text = "<control> default_path=Samples\\Piano\\ octave_offset=1 note_offset=-2\n\
                <region> sample=Soft C4.wav key=60\n\
                <control> default_path=../Other/\n<region> sample=x.wav lokey=10 hikey=20";
    let r = read_text(text);
    assert_eq!(r.rules[0].sample, "Samples/Piano/Soft C4.wav");
    assert_eq!(r.rules[0].keys, (70, 70));
    assert_eq!(r.rules[0].root, Root::Key(70));
    assert_eq!(r.rules[1].sample, "../Other/x.wav");
    assert_eq!(r.rules[1].keys, (20, 30));
}

#[test]
fn loops_envelopes_and_triggers() {
    let text = "<region> sample=a.wav loop_mode=loop_sustain loop_start=100 loop_end=999 \
                ampeg_attack=0.01 ampeg_hold=0.02 ampeg_decay=0.5 ampeg_sustain=40 ampeg_release=0.3 \
                ampeg_delay=0.1\n\
                <region> sample=b.wav trigger=release rt_decay=6 loopmode=one_shot\n\
                <region> sample=c.wav count=1 offset=20 end=4000";
    let r = read_text(text);
    let a = &r.rules[0];
    assert_eq!(a.loop_mode, Some(LoopMode::Sustain));
    assert_eq!((a.loop_start, a.loop_end), (Some(100), Some(999)));
    assert_eq!(
        a.env,
        Env {
            delay: 0.1,
            attack: 0.01,
            hold: 0.02,
            decay: 0.5,
            sustain: 40.0,
            release: 0.3
        }
    );
    assert!(r.rules[1].release_trigger);
    assert_eq!(r.rules[1].rt_decay, 6.0);
    assert_eq!(r.rules[1].loop_mode, Some(LoopMode::OneShot));
    assert_eq!(r.rules[2].loop_mode, Some(LoopMode::OneShot));
    assert_eq!((r.rules[2].offset, r.rules[2].end), (20, Some(4000)));
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
}

#[test]
fn what_is_not_followed_is_counted_with_numbers_as_n() {
    let text = "<global> amp_velcurve_1=0.1 amp_velcurve_127=1 sw_label=x region_label=y\n\
                <region> sample=a.wav cutoff=800 fil_type=lpf_2p lfo01_freq=5 lokey=abc\n\
                <effect> type=reverb\n<curve> curve_index=7 v000=0\n<region> sample=*sine\n\
                <region> sample=b.wav trigger=first\n<region> sample=c.wav trigger=legato";
    let r = read_text(text);
    assert_eq!(
        skipped(&r),
        vec![
            ("<curve>", 1),
            ("<effect>", 1),
            // Four regions inherit the curve from <global>.
            ("amp_velcurve_N", 8),
            ("cutoff", 1),
            ("fil_type", 1),
            ("lfoN_freq", 1),
            ("lokey", 1),
            ("sample=*sine", 1),
            ("trigger", 2),
        ]
    );
    let samples: Vec<_> = r.rules.iter().map(|x| x.sample.as_str()).collect();
    assert_eq!(samples, vec!["a.wav", "b.wav"]);
    assert_eq!(r.left_out, 2);
}

#[test]
fn key_switches_and_controllers_are_taken_at_rest() {
    let text = "<control> set_cc64=127\n<global> sw_lokey=24 sw_hikey=26 sw_default=25\n\
                <group> sw_last=24 <region> sample=legato.wav\n\
                <group> sw_last=25 <region> sample=sustain.wav\n\
                <group> locc64=0 hicc64=63 <region> sample=pedal_up.wav\n\
                <group> locc64=64 <region> sample=pedal_down.wav\n\
                <group> sw_down=30 <region> sample=held.wav\n\
                <group> lochan=2 <region> sample=channel2.wav";
    let r = read_text(text);
    let samples: Vec<_> = r.rules.iter().map(|x| x.sample.as_str()).collect();
    assert_eq!(samples, vec!["sustain.wav", "pedal_down.wav"]);
    assert_eq!(r.left_out, 4);
    // Without sw_default, the lowest switch counts as pressed.
    let r = read_text("<region> sw_last=26 sample=b.wav <region> sw_last=24 sample=a.wav");
    assert_eq!(r.rules.len(), 1);
    assert_eq!(r.rules[0].sample, "a.wav");
}

#[test]
fn turns_chance_and_groups() {
    let text = "<group> seq_length=3 <region> seq_position=1 sample=1.wav \
                <region> seq_position=2 sample=2.wav\n\
                <region> lorand=0.5 hirand=1 sample=r2.wav <region> hirand=0.5 sample=r1.wav\n\
                <region> group=2 off_by=1 sample=open.wav <region> group=1 sample=closed.wav";
    let r = read_text(text);
    assert_eq!(r.rules[0].seq, (1, 3));
    assert_eq!(r.rules[1].seq, (2, 3));
    assert_eq!(r.rules[2].rand, (0.5, 1.0));
    assert_eq!(r.rules[3].rand, (0.0, 0.5));
    assert_eq!((r.rules[4].group, r.rules[4].off_by), (2, Some(1)));
    assert_eq!((r.rules[5].group, r.rules[5].off_by), (1, None));
}
