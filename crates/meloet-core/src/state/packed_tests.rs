//! In the rules: 「箱に詰める」 in the export dialog, and a song that brought its
//! baked sounds in a pack, on a PC that has its plugin and on one that has not.

use std::path::PathBuf;
use std::sync::Arc;

use meloet_model::freeze::baked_audio_id;
use meloet_model::{AudioSource, Baked, Song, TrackId};
use meloet_protocol::{
    ArrangeCommand, Command, ExportCommand, ExportFormat, ExportRange, ExportRunView, FreezeState,
    RecordFormat, ShelfCommand, ShelfMode, SongCommand, StandIn, StandInWhy, StepName,
    TracksCommand, TransportCommand,
};

use crate::audiofiles::keeper::{AudioNews, SourceState};
use crate::bakekey::bake_key;
use crate::catalog::tests::SURGE_VST3;
use crate::exporting::{ExportAsk, ExportDirs, ExportJob, ExportNews};
use crate::feed::EngineOp;
use crate::plugins::shown_here;
use crate::state::PluginAsk;
use crate::state::added_tests::{loads, plugin, rigged};
use crate::state::{Effect, Input, Model};

const BAR: u64 = 7_680;
const SECOND: u64 = 1_000_000;

fn cmd(m: &mut Model, command: impl Into<Command>) -> Vec<Effect> {
    m.handle(Input::Command(command.into()))
}

fn asks(effects: &[Effect]) -> Vec<&ExportAsk> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ask) => Some(ask),
            _ => None,
        })
        .collect()
}

fn the_job(effects: &[Effect]) -> &ExportJob {
    match asks(effects)[..] {
        [ExportAsk::Render(job)] => job,
        ref other => panic!("not one job: {other:?}"),
    }
}

fn steps(m: &Model) -> u32 {
    m.view().history.current
}

/// Track 1 with the built-in sound and no clip; track 2 「Surge XT」, loaded, with a clip in
/// bars 2 to 5. Returns the id of track 2.
fn with_surge() -> (Model, TrackId) {
    let mut m = rigged().with_export_dirs(ExportDirs {
        home: Some(PathBuf::from("/home/me")),
        usual: Some(PathBuf::from("/home/me/音楽")),
    });
    cmd(
        &mut m,
        Command::Transport(TransportCommand::SetCountIn { bars: 0 }),
    );
    let mode = ShelfMode::NewTrack;
    cmd(&mut m, Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let select = Command::Shelf(ShelfCommand::ShelfSelectSound {
        sound: Some(plugin(SURGE_VST3)),
    });
    let ticket = loads(&cmd(&mut m, select))[0].0;
    m.handle(Input::PluginLoaded { ticket });
    cmd(&mut m, Command::Shelf(ShelfCommand::ShelfConfirm));
    let track = m.view().song.tracks[1].id;
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip { track, tick: BAR }),
    );
    (m, TrackId(track))
}

/// The song of `m` as a pack brings it: with the baked sound of `track`, made at 44.1 kHz.
fn as_packed(m: &Model, track: TrackId) -> Song {
    let mut song = m.play().song().clone();
    let key = bake_key(&song.doc, track).unwrap();
    song.session.baked = vec![Baked {
        track,
        key,
        source: Arc::new(AudioSource {
            id: baked_audio_id(track),
            uid: [9; 16],
            file: "Surge XT（箱詰め）.wav".to_owned(),
            frames: 4 * 44_100,
            sample_rate: 44_100,
            channels: 2,
            bits: Some(32),
            sha256: None,
        }),
        start: BAR,
        insured: true,
    }];
    song
}

fn open(m: &mut Model, song: Song) -> Vec<Effect> {
    cmd(m, Command::Song(SongCommand::OpenSong));
    let path = PathBuf::from("/nowhere/曲（箱詰め）/曲.meloet");
    m.handle(Input::SongFilePicked(Some(path.clone())));
    m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    })
}

fn freeze_of(m: &Model, at: usize) -> meloet_protocol::FreezeView {
    m.view().song.tracks[at].freeze.expect("a keys track")
}

fn asked_states(effects: &[Effect]) -> bool {
    effects.iter().any(|e| {
        matches!(
            e,
            Effect::AskPlugin {
                ask: PluginAsk::State(_),
                ..
            }
        )
    })
}

fn bakes(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Bounce(_)))
}

#[test]
fn the_menu_opens_the_dialog_and_the_pack_renders_the_sound_of_each_track_with_a_plugin() {
    let (mut m, surge) = with_surge();
    let before = steps(&m);
    let effects = cmd(&mut m, Command::Export(ExportCommand::OpenPack));
    let job = the_job(&effects);
    // The plugin track alone, as its baked sound is made; the track with no clip is not in it.
    assert!(job.per_track);
    assert_eq!(job.doc.tracks.len(), 1);
    assert_eq!(job.doc.tracks[0].id, surge);
    assert!(job.doc.tracks[0].name.is_empty(), "nothing of the strip");
    assert!(job.doc.master.inserts.iter().all(Option::is_none));
    assert_eq!((job.span.start(), job.span.end()), (BAR, 5 * BAR));
    assert_eq!(job.tail, meloet_protocol::ExportTail::UntilSilent);
    let id = job.id;
    assert!(
        !crate::state::is_bake_job(id),
        "asks the plugins what they are now"
    );
    let dialog = m.view().export.dialog.unwrap();
    assert_eq!(dialog.range, ExportRange::Pack);
    assert_eq!(dialog.format, ExportFormat::Wav);
    assert_eq!(dialog.place, shown_here("~/音楽/はじめての曲（箱詰め）/"));
    // The whole song is packed; only the baked sounds start at the first clip of their tracks.
    assert_eq!(dialog.span.start, 0);
    let pack = dialog.pack.unwrap();
    assert_eq!(
        (pack.audio, pack.sounds, pack.baked, pack.unbaked),
        (0, 0, 1, 0)
    );

    m.handle(Input::Export(ExportNews::Counted {
        job: id,
        percent: 100,
        peak_db: Some(-6.0),
        over: 0,
        length_s: 3,
        remaining_s: Some(0),
        lufs: None,
        true_peak_db: None,
        done: true,
    }));
    let effects = cmd(&mut m, Command::Export(ExportCommand::StartExport));
    let [ExportAsk::FinishPack { job, target, pack }] = asks(&effects)[..] else {
        panic!("{effects:?}");
    };
    assert_eq!(*job, id);
    assert_eq!(
        target.path,
        PathBuf::from("/home/me/音楽/はじめての曲（箱詰め）")
    );
    assert_eq!(
        (target.format, target.bits),
        (ExportFormat::Wav, RecordFormat::Bits32)
    );
    assert_eq!(target.sample_rate, 48_000);
    assert_eq!(pack.start, BAR);
    assert_eq!(pack.renders.len(), 1);
    assert_eq!(pack.renders[0].track, surge);
    assert_eq!(pack.renders[0].file, "Surge XT（箱詰め）.wav");
    assert_eq!(pack.song.doc, m.play().song().doc);

    let folder = target.path.clone();
    let files = vec![
        folder.join("はじめての曲.meloet"),
        folder.join("音/Surge XT（箱詰め）.wav"),
    ];
    m.handle(Input::Export(ExportNews::Finished {
        job: id,
        files,
        wave: Vec::new(),
    }));
    let Some(ExportRunView::Done { file, files, .. }) = m.view().export.run else {
        panic!("{:?}", m.view().export.run);
    };
    assert_eq!((file.as_str(), files), ("はじめての曲（箱詰め）", 2));
    // Packing is not a step, and the song keeps no baked sound of it.
    assert_eq!(steps(&m), before);
    assert!(m.play().song().session.baked.is_empty());
}

#[test]
fn a_packed_sound_of_a_plugin_this_pc_has_is_kept_and_the_freeze_takes_it_as_it_is() {
    let (m, surge) = with_surge();
    let song = as_packed(&m, surge);
    // Another start of meloet on a PC with the plugin.
    let mut m = rigged();
    let effects = open(&mut m, song);
    let ticket = loads(&effects)[0].0;
    m.handle(Input::PluginLoaded { ticket });
    // The plugin sounds; the baked sound is there to be chosen, at another rate too.
    let view = freeze_of(&m, 1);
    assert_eq!(view.state, FreezeState::Off);
    assert!(view.packed);
    assert!(!freeze_of(&m, 0).packed);
    // The baker never makes another one in its place, also while its file is being brought
    // to the rate the engine runs at.
    let serial = m.view().song.serial;
    m.handle(Input::Audio(AudioNews::States {
        serial,
        states: vec![([9; 16], SourceState::Loading)],
    }));
    for at in [100, 130, 160] {
        m.set_now(at * SECOND, None);
        assert!(!bakes(&m.handle(Input::Tick)), "{at}");
    }
    m.handle(Input::Audio(AudioNews::States {
        serial,
        states: vec![([9; 16], SourceState::Ready)],
    }));
    m.set_now(200 * SECOND, None);
    assert!(!bakes(&m.handle(Input::Tick)));

    // 「入っていた音で鳴らす」: the ❄ freezes the track with it, one step, without asking the
    // plugin what it is set to now.
    let before = steps(&m);
    let effects = cmd(
        &mut m,
        Command::Tracks(TracksCommand::SetFrozen {
            track: surge.0,
            on: true,
        }),
    );
    assert!(!asked_states(&effects), "{effects:?}");
    assert_eq!(steps(&m), before + 1);
    assert_eq!(
        m.history_rows(steps(&m), steps(&m))[0].name,
        StepName::Freeze
    );
    assert_eq!(freeze_of(&m, 1).state, FreezeState::Frozen);
    assert!(!freeze_of(&m, 1).packed);
    let told = effects
        .iter()
        .any(|e| matches!(e, Effect::Engine(EngineOp::Frozen { on: true, .. })));
    assert!(told, "{effects:?}");
    assert!(!bakes(&effects));
    assert!(m.play().song().session.baked[0].insured);
}

#[test]
fn without_its_plugin_a_track_sounds_from_the_packed_sound_until_its_notes_change() {
    let (m, surge) = with_surge();
    let song = as_packed(&m, surge);
    // A PC with no plugin at all.
    let mut m = crate::play::tests::ready();
    let effects = open(&mut m, song);
    assert!(loads(&effects).is_empty());
    let view = freeze_of(&m, 1);
    assert_eq!(view.state, FreezeState::StandIn);
    assert_eq!(view.stand_in, Some(StandInWhy::PluginMissing));
    assert_eq!(m.view().song.tracks[1].stand_in, None);
    // The ❄ makes it frozen with that sound: the screen sends `setFrozen` for it.
    let before = steps(&m);

    // Another note: the packed sound is not this track's sound any more, and the sine wave
    // stands in again, as for any song without the plugin.
    cmd(
        &mut m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: surge.0,
            tick: 8 * BAR,
        }),
    );
    assert_eq!(steps(&m), before + 1);
    assert_eq!(freeze_of(&m, 1).state, FreezeState::Off);
    assert_eq!(
        m.view().song.tracks[1].stand_in,
        Some(StandIn::PluginMissing)
    );
    // Back: the packed sound stands in again.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert_eq!(freeze_of(&m, 1).state, FreezeState::StandIn);
    assert_eq!(m.view().song.tracks[1].stand_in, None);
}
