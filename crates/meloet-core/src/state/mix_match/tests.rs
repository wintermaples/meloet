//! The whole-mix level match with real renderings: the jobs the rules ask for
//! are run by the export's thread, and what they measure comes back to the rules.

use meloet_model::{Doc, Gain, Song, StripId, mixer};
use meloet_protocol::{
    Command, MixFrom, MixLevelState, MixMatchOver, MixerCommand, StripRef, TransportCommand,
};

use crate::export::fixture::{self, Place};
use crate::exporting::{ExportAsk, ExportJob, ExportNews};
use crate::play::tests::{open_song, ready};
use crate::state::{Effect, Input, Model};

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn jobs(effects: &[Effect]) -> Vec<ExportJob> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Render(job)) => Some(*job.clone()),
            _ => None,
        })
        .collect()
}

fn one_job(effects: &[Effect]) -> ExportJob {
    let mut jobs = jobs(effects);
    assert_eq!(jobs.len(), 1, "{effects:?}");
    jobs.pop().unwrap()
}

/// Runs the job as the export's worker does; its last word.
fn render(place: &Place, job: ExportJob) -> ExportNews {
    let run = place.start(place.setup(job));
    let seen = run.until("measured", |n| {
        matches!(n, ExportNews::Measured { .. } | ExportNews::Failed { .. })
    });
    seen.into_iter().last().unwrap()
}

fn lufs(news: &ExportNews) -> Option<f32> {
    match news {
        ExportNews::Measured { passes, .. } => passes.first().and_then(|p| p.lufs),
        other => panic!("not measured: {other:?}"),
    }
}

/// The export's song with nothing on the master (so that a fader of the master is a plain
/// gain), opened; a mix kept as 「前」; then the master's fader 4.4 dB down.
fn rig(place: &Place) -> (Model, Doc) {
    let (doc, _) = fixture::song();
    let doc = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let mut m = ready();
    let mut song = Song::new_default();
    song.doc = doc;
    open_song(&mut m, song);
    place.files_of(&m.play().song().doc);
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SaveMixSnapshot {
            name: "前".into(),
            overwrite: false,
        }),
    );
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetGain {
            strip: StripRef::Master,
            db: Some(-4.4),
            commit: true,
        }),
    );
    let doc = m.play().song().doc.clone();
    (m, doc)
}

#[test]
fn two_mixes_apart_by_a_known_gain_are_heard_within_0_1_db() {
    let place = Place::new("r14snapmatch-known");
    let (mut m, before) = rig(&place);
    let undo = m.view().song.undo_count;
    let from = MixFrom::Snapshot { name: "前".into() };
    let first = one_job(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ListenMix { from }),
    ));
    let own = render(&place, first);
    let second = one_job(&m.handle(Input::Export(own.clone())));
    let then = render(&place, second);
    m.handle(Input::Export(then.clone()));

    let (own, then) = (lufs(&own).expect("sound"), lufs(&then).expect("sound"));
    let level = m.view().workspace.mix_listen.expect("heard").level;
    assert_eq!(level.state, MixLevelState::Measured);
    let louder = level.louder_db.expect("a number");
    assert!((louder - 4.4).abs() < 0.051, "{louder}: {then} − {own}");
    assert!((then - own - 4.4).abs() < 0.05, "{then} − {own}");
    // What is heard of 「この時」 comes down by the trim: as loud as the song's own mix.
    let trim = m
        .play()
        .listen_now()
        .trim
        .and_then(Gain::db)
        .expect("a trim");
    let heard = f64::from(then) + trim;
    assert!((heard - f64::from(own)).abs() < 0.1, "{heard} {own}");
    // 「今」 is the quieter: as it is.
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::SetListenMixThen { then: false }),
    );
    assert_eq!(m.play().listen_now().trim, None);

    // Nothing of the song changed, and leaving takes the trim away.
    cmd(&mut m, Command::Mixer(MixerCommand::EndListenMix));
    assert_eq!(m.play().listen_now().trim, None);
    assert_eq!(m.play().song().doc, before);
    assert_eq!(m.view().song.undo_count, undo);
}

#[test]
fn a_stretch_with_no_sound_brings_nothing_down() {
    let place = Place::new("r14snapmatch-silent");
    let (mut m, _) = rig(&place);
    let m = &mut m;
    let from = MixFrom::Snapshot { name: "前".into() };
    cmd(m, Command::Mixer(MixerCommand::ListenMix { from }));
    // Bars 9 to 11: after the last clip of the song.
    cmd(
        m,
        Command::Transport(TransportCommand::SetLoop {
            from_bar: 9,
            to_bar: 11,
        }),
    );
    let job = one_job(&cmd(
        m,
        Command::Mixer(MixerCommand::MeasureListenMix {
            over: MixMatchOver::Loop,
        }),
    ));
    let news = render(&place, job);
    assert_eq!(lufs(&news), None);
    assert!(jobs(&m.handle(Input::Export(news))).is_empty());
    let level = m.view().workspace.mix_listen.expect("heard").level;
    assert_eq!(
        (level.state, level.louder_db),
        (MixLevelState::Silent, None)
    );
    assert_eq!(m.play().listen_now().trim, None);
}
