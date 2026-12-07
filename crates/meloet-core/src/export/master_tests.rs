//! 「マスター」 of 「トラックごと」. 「通さない」 renders each track with a
//! master that does nothing; 「通す」 renders it through the master, as before.

use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::automation::{self, LaneHome};
use meloet_model::{
    AutoTarget, Channel, ClipGain, Doc, Gain, PluginPlace, PluginRef, StripId, mixer, set_clip_gain,
};
use meloet_protocol::{
    AutomationCommand, Command, ExportChange, ExportCommand, ExportFailure, ExportFormat,
    ExportMaster, ExportRange, ExportTail, MixerCommand, NotesCommand, PluginWindowKind, StripRef,
};

use super::fixture::{BAR, Place, Run, loud, song as fixture_song};
use super::told::Told;
use crate::exporting::{
    ExportAsk, ExportDirs, ExportJob, ExportNews, KnownPlugins, without_master,
};
use crate::plugins::hosts::{DEFAULT_GEOMETRY, HostOptions};
use crate::settings::Settings;
use crate::state::{Effect, Input, Model};

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<ExportAsk> {
    (m.handle(Input::Command(command.into())).into_iter())
        .filter_map(|e| match e {
            Effect::Export(ask) => Some(ask),
            _ => None,
        })
        .collect()
}

fn master(m: &mut Model, master: ExportMaster) -> Vec<ExportAsk> {
    let change = ExportChange::Master { master };
    cmd(m, Command::Export(ExportCommand::SetExport { change }))
}

/// The job that replaces the one before.
fn next_job(asks: &[ExportAsk], before: u64) -> ExportJob {
    match asks {
        [ExportAsk::Drop { job }, ExportAsk::Render(next)] if *job == before => (**next).clone(),
        other => panic!("not the job after {before}: {other:?}"),
    }
}

fn shown_master(m: &Model) -> ExportMaster {
    m.view().export.dialog.expect("the dialog is open").master
}

#[test]
fn each_tracks_file_leaves_the_master_out_at_first_and_the_choice_stays() {
    let mut m = Model::new(Settings::default()).with_export_dirs(ExportDirs {
        home: Some(PathBuf::from("/home/me")),
        usual: Some(PathBuf::from("/home/me/音楽")),
    });
    m.handle(Input::Command(Command::Notes(NotesCommand::AddNote {
        take: None,
        start: 0,
        length: 480,
        key: 60,
        velocity: 100,
    })));
    m.handle(Input::Command(Command::Mixer(MixerCommand::SetGain {
        strip: StripRef::Master,
        db: Some(-6.0),
        commit: true,
    })));
    m.handle(Input::Command(Command::Automation(
        AutomationCommand::AddFadeOut { bars: 1 },
    )));

    let opened = cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let [ExportAsk::Render(song)] = &opened[..] else {
        panic!("not one job: {opened:?}");
    };
    // The whole song goes through the master, whatever 「マスター」 says.
    assert_eq!(shown_master(&m), ExportMaster::Without);
    assert!(song.doc.master.inserts.iter().any(Option::is_some));
    assert_eq!(song.doc.master.gain, Gain::from_db(-6.0));
    assert_eq!(song.doc.master_lanes.len(), 1);
    assert!(master(&mut m, ExportMaster::Through).is_empty());
    assert!(master(&mut m, ExportMaster::Without).is_empty());

    let tracks = cmd(
        &mut m,
        Command::Export(ExportCommand::SetExport {
            change: ExportChange::Range {
                range: ExportRange::Tracks,
            },
        }),
    );
    let without = next_job(&tracks, song.id);
    assert!(without.per_track);
    assert_eq!(*without.doc.master, Channel::default());
    assert!(without.doc.master_lanes.is_empty());
    assert_eq!(*without.doc, without_master(&song.doc));
    assert_eq!(without.doc.tracks, song.doc.tracks);
    assert_eq!(without.doc.returns, song.doc.returns);

    // 「通す」: the song as it is, as before.
    let through = next_job(&master(&mut m, ExportMaster::Through), without.id);
    assert!(through.per_track);
    assert_eq!(through.doc, song.doc);
    assert_eq!(shown_master(&m), ExportMaster::Through);
    assert!(master(&mut m, ExportMaster::Through).is_empty());

    // Not a step, and kept while meloet runs.
    assert_eq!(m.view().song.undo_count, 3);
    cmd(&mut m, Command::Export(ExportCommand::CloseExport));
    let again = cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let [ExportAsk::Render(again)] = &again[..] else {
        panic!("not one job: {again:?}");
    };
    assert!(again.per_track);
    assert_eq!(again.doc, song.doc);
    assert_eq!(shown_master(&m), ExportMaster::Through);

    // Under MIDI nothing is rendered, and the choice stays for the audio formats.
    let midi = cmd(
        &mut m,
        Command::Export(ExportCommand::SetExport {
            change: ExportChange::Format {
                format: ExportFormat::Midi,
            },
        }),
    );
    assert_eq!(midi, [ExportAsk::Drop { job: again.id }]);
    assert!(master(&mut m, ExportMaster::Without).is_empty());
    let wav = cmd(
        &mut m,
        Command::Export(ExportCommand::SetExport {
            change: ExportChange::Format {
                format: ExportFormat::Wav,
            },
        }),
    );
    let [ExportAsk::Render(wav)] = &wav[..] else {
        panic!("not one job: {wav:?}");
    };
    assert_eq!(*wav.doc, without_master(&song.doc));
}

/// The last word of a job that renders: the peak and the places over 0 dB.
fn checked(run: &Run) -> (Option<f32>, u32) {
    let seen = run.until("rendered", |n| {
        matches!(
            n,
            ExportNews::Counted { done: true, .. } | ExportNews::Failed { .. }
        )
    });
    match seen.last() {
        Some(ExportNews::Counted { peak_db, over, .. }) => (*peak_db, *over),
        other => panic!("the job failed: {other:?}"),
    }
}

fn largest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// One file for each track of `doc` over its first two bars, as the work place holds them,
/// and what the check said.
fn each_track(place: &Place, id: u64, doc: &Doc) -> (Vec<Vec<f32>>, (Option<f32>, u32)) {
    let mut job = place.job(id, doc, (0, 2 * BAR), ExportTail::Off);
    job.per_track = true;
    let run = place.start(place.setup(job));
    let check = checked(&run);
    let files = (0..doc.tracks.len()).map(|n| run.pass(n)).collect();
    (files, check)
}

#[test]
fn without_the_master_each_file_is_the_tracks_own_sound() {
    let place = Place::new("export-master");
    let (doc, _) = fixture_song();
    // The limiter a new song has, the fader at −6 dB, and a fade-out from the head.
    assert!(doc.master.inserts[0].is_some());
    let doc = (mixer::set_gain(&doc, StripId::Master, Gain::from_db(-6.0)).unwrap()).doc;
    let doc = automation::add_fade_out(&doc, 6).unwrap().doc;
    assert_eq!(doc.master_lanes.len(), 1);
    // The same song with nothing on the master, made by hand.
    let own = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let own = (mixer::set_gain(&own, StripId::Master, Gain::UNITY).unwrap()).doc;
    let own = (automation::delete_lane(&own, LaneHome::Master, AutoTarget::Volume).unwrap()).doc;
    place.files_of(&doc);

    let (own, _) = each_track(&place, 1, &own);
    let (without, _) = each_track(&place, 2, &without_master(&doc));
    let (through, _) = each_track(&place, 3, &doc);
    for (n, ((own, without), through)) in own.iter().zip(&without).zip(&through).enumerate() {
        assert!(largest(own) > 0.01, "track {n} is silent");
        assert!(without == own, "track {n} is not its own sound");
        // Through the master its fader, its fade and its limiter make it quieter.
        assert!(
            largest(through) < 0.55 * largest(without),
            "track {n}: {} through the master, {} without",
            largest(through),
            largest(without)
        );
    }

    // With only the master's fader, 「通す」 is 「通さない」 at −6 dB.
    let faded = mixer::remove_effect(&doc, StripId::Master, 0).unwrap().doc;
    let faded =
        (automation::delete_lane(&faded, LaneHome::Master, AutoTarget::Volume).unwrap()).doc;
    let gain = Gain::from_db(-6.0).linear();
    let (through, _) = each_track(&place, 4, &faded);
    let (without, _) = each_track(&place, 5, &without_master(&faded));
    for (n, (through, without)) in through.iter().zip(&without).enumerate() {
        assert_eq!(through.len(), without.len());
        let off = (through.iter().zip(without))
            .map(|(t, w)| (t - w * gain).abs())
            .fold(0.0f32, f32::max);
        assert!(off < 1e-6, "track {n}: off by {off}");
    }
}

#[test]
fn the_check_counts_what_each_track_alone_puts_over_0_db() {
    let place = Place::new("export-master-loud");
    let (doc, parts) = fixture_song();
    // Every fader and the master at +6 dB, the master's limiter on, and the sung clip at
    // +12 dB: alone, the vocal track goes over.
    let doc = loud(&doc, true);
    let clip = doc.track(parts.vocals).unwrap().clips[0].id;
    let doc =
        (set_clip_gain(&doc, clip, ClipGain::from_db(ClipGain::MAX_DB).unwrap()).unwrap()).doc;
    place.files_of(&doc);

    // The limiter holds every file under 0 dB.
    let (files, (peak, over)) = each_track(&place, 1, &doc);
    assert_eq!(over, 0);
    assert!(files.iter().all(|f| largest(f) <= 1.0));
    assert!(peak.unwrap() <= 0.0, "{peak:?} dB");

    // Without it, the check is of the files as they are: their largest sample, and their
    // places over 0 dB together.
    let (files, (peak, over)) = each_track(&place, 2, &without_master(&doc));
    let top = files.iter().map(|f| largest(f)).fold(0.0f32, f32::max);
    assert!(top > 1.0, "no track goes over 0 dB: {top}");
    assert_eq!(peak, Some(20.0 * top.log10()));
    let over_files = files.iter().filter(|f| largest(f) > 1.0).count() as u32;
    assert!(over >= over_files && over_files > 0, "{over} places");
}

#[test]
fn no_plugin_on_the_master_runs_without_it() {
    let key = "lv2:urn:zamaudio:ZamComp";
    let comp = Arc::new(PluginRef::new(key, "ZamComp", "Damien Zammit", ""));
    let (doc, _) = fixture_song();
    let doc = (mixer::add_plugin_effect(&doc, StripId::Master, 1, comp).unwrap()).doc;
    let known: KnownPlugins = vec![(
        Arc::from(key),
        PathBuf::from("/usr/lib/lv2/ZamComp.lv2"),
        PluginWindowKind::Opens,
        meloet_plugin::HostKind::Native,
    )];
    let on_master = |told: &Told| {
        (told.plugins.iter())
            .filter(|p| p.place == PluginPlace::Insert(StripId::Master, 1))
            .count()
    };
    assert_eq!(on_master(&Told::of(&doc, None, &known, &[])), 1);
    let without = without_master(&doc);
    assert!(Told::of(&without, None, &known, &[]).plugins.is_empty());

    // A plugin host that cannot start: through the master the export cannot load the
    // plugin; without it, the plugin is not asked for.
    let place = Place::new("export-master-plugin");
    place.files_of(&doc);
    let hosts = HostOptions {
        exe: PathBuf::from("/nowhere/meloet-plughost"),
        env: Vec::new(),
        geometry: DEFAULT_GEOMETRY,
        wine: None,
    };
    let run = |id: u64, doc: &Doc| {
        let mut job = place.job(id, doc, (0, BAR), ExportTail::Off);
        job.per_track = true;
        let mut setup = place.setup(job);
        setup.known = known.clone();
        setup.hosts = Some(hosts.clone());
        place.start(setup)
    };
    let through = run(1, &doc);
    let seen = through.until("failed", |n| {
        matches!(
            n,
            ExportNews::Failed { .. } | ExportNews::Counted { done: true, .. }
        )
    });
    assert_eq!(
        seen.last(),
        Some(&ExportNews::Failed {
            job: 1,
            reason: ExportFailure::Plugin {
                name: "ZamComp".to_owned()
            }
        })
    );
    let without = run(2, &without);
    let (peak, _) = checked(&without);
    assert!(peak.is_some());
    assert_eq!(without.pass(0).len(), without.pass(1).len());
}
