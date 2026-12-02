use std::path::PathBuf;

use meloet_model::effects::{EffectKind as ModelEffect, eq4};
use meloet_model::voice::{self, VoicePreset};
use meloet_model::{Language, Song, StepKind, StripId, TrackId, edit, mixer};
use meloet_protocol::{
    Command, EffectKind, EffectsCommand, InsertEffectView, InsertRef, MixerCommand, SongCommand,
    StatusMessage, StepName, StepWhat, StripRef, TransportCommand, VoicePresetId, VoicePresetView,
};

use crate::feed::EngineOp;
use crate::play::tests::{cmd, ready, status};
use crate::state::{Effect, Input, Model};

/// The first song with a vocal track below the piano, with `limiters` in those of its slots,
/// opened; the vocal track's id.
fn open_with_vocal(m: &mut Model, limiters: &[usize]) -> u32 {
    let mut song = Song::new_default();
    let (e, id) = edit::add_vocal_track(&song.doc, None, Language::Ja).unwrap();
    song.doc = e.doc;
    for &slot in limiters {
        let strip = StripId::Track(id);
        song.doc = (mixer::add_effect(&song.doc, strip, slot, ModelEffect::Limiter).unwrap()).doc;
    }
    cmd(m, Command::Song(SongCommand::OpenSong));
    let path = PathBuf::from("/nowhere/曲/曲.meloet");
    m.handle(Input::SongFilePicked(Some(path.clone())));
    m.handle(Input::SongRead {
        path,
        song: Box::new(song),
        from_previous: false,
    });
    let track = m.view().song.tracks.pop().unwrap();
    assert_eq!(track.id, id.0);
    assert!(track.voice.is_some(), "a vocal track");
    track.id
}

fn with_vocal(m: &mut Model) -> u32 {
    open_with_vocal(m, &[])
}

fn last_row(m: &Model) -> meloet_protocol::HistoryRow {
    let rows = m.history_rows(1, m.play().undo_count());
    rows.into_iter().last().unwrap()
}

fn voice_of(m: &Model, track: u32) -> VoicePresetView {
    let t = m.view().song.tracks.into_iter().find(|t| t.id == track);
    t.unwrap().voice.unwrap()
}

fn effects_of(m: &Model, track: u32) -> Vec<Option<EffectKind>> {
    let t = m.view().song.tracks.into_iter().find(|t| t.id == track);
    (t.unwrap().slots.iter())
        .map(|s| match s.as_ref().map(|i| &i.effect) {
            Some(InsertEffectView::Builtin { effect }) => Some(*effect),
            _ => None,
        })
        .collect()
}

fn choose(m: &mut Model, track: u32, preset: Option<VoicePresetId>) -> Vec<Effect> {
    cmd(
        m,
        Command::Mixer(MixerCommand::SetVoicePreset { track, preset }),
    )
}

fn strength(m: &mut Model, track: u32, strength: u8, commit: bool) -> Vec<Effect> {
    cmd(
        m,
        Command::Mixer(MixerCommand::SetVoiceStrength {
            track,
            strength,
            commit,
        }),
    )
}

/// The parameters the engine was told, by slot of the track's strip.
fn params(effects: &[Effect]) -> Vec<(usize, u32, f32)> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(EngineOp::Param {
                slot, param, value, ..
            }) => Some((*slot, *param, *value)),
            _ => None,
        })
        .collect()
}

fn song_value(m: &Model, track: u32, slot: usize, param: u32) -> f32 {
    let doc = &m.play().song().doc;
    let insert = doc.insert(StripId::Track(TrackId(track)), slot).unwrap();
    insert.value(param).unwrap()
}

#[test]
fn a_keys_track_has_no_voice_and_a_vocal_track_starts_with_none() {
    let m = &mut ready();
    assert_eq!(m.view().song.tracks[0].voice, None);
    let v = with_vocal(m);
    assert_eq!(
        voice_of(m, v),
        VoicePresetView {
            preset: None,
            strength: 60,
            changed: false
        }
    );
    let keys = m.view().song.tracks[0].id;
    let steps = m.play().undo_count();
    choose(m, keys, Some(VoicePresetId::Clear));
    assert_eq!(m.play().undo_count(), steps);
}

#[test]
fn choosing_is_one_step_and_undo_takes_it_back() {
    let m = &mut ready();
    let v = with_vocal(m);
    let steps = m.play().undo_count();
    choose(m, v, Some(VoicePresetId::Clear));
    assert_eq!(m.play().undo_count(), steps + 1);
    assert_eq!(
        m.play().steps().last(),
        Some(&StepKind::SetVoicePreset { track: TrackId(v) })
    );
    assert_eq!(
        effects_of(m, v),
        [
            Some(EffectKind::Eq4),
            Some(EffectKind::Compressor),
            Some(EffectKind::DeEsser),
            None
        ]
    );
    assert_eq!(
        voice_of(m, v),
        VoicePresetView {
            preset: Some(VoicePresetId::Clear),
            strength: 60,
            changed: false
        }
    );
    let row = last_row(m);
    assert_eq!(row.name, StepName::SetVoicePreset);
    assert!(matches!(
        row.what,
        StepWhat::Voice {
            preset: Some(VoicePresetId::Clear),
            ..
        }
    ));

    // The same again: no step. Another preset, then 「なし」: a step each.
    choose(m, v, Some(VoicePresetId::Clear));
    assert_eq!(m.play().undo_count(), steps + 1);
    choose(m, v, Some(VoicePresetId::Rap));
    assert_eq!(effects_of(m, v)[0], Some(EffectKind::Gate));
    choose(m, v, None);
    assert_eq!(effects_of(m, v), [None, None, None, None]);
    assert_eq!(voice_of(m, v).preset, None);
    assert_eq!(m.play().undo_count(), steps + 3);

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(voice_of(m, v).preset, Some(VoicePresetId::Rap));
    cmd(m, Command::Song(SongCommand::Undo));
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(effects_of(m, v), [None, None, None, None]);
    assert_eq!(voice_of(m, v).preset, None);
}

#[test]
fn a_hand_change_is_shown() {
    let m = &mut ready();
    let v = with_vocal(m);
    choose(m, v, Some(VoicePresetId::Gentle));
    let insert = InsertRef {
        strip: StripRef::Track { id: v },
        slot: 0,
    };
    cmd(
        m,
        Command::Effects(EffectsCommand::SetParam {
            insert,
            effect: EffectKind::Eq4,
            param: eq4::HIGH_GAIN,
            value: 6.0,
            commit: true,
        }),
    );
    assert!(voice_of(m, v).changed);
    cmd(m, Command::Song(SongCommand::Undo));
    assert!(!voice_of(m, v).changed);
}

#[test]
fn a_drag_of_the_strength_is_heard_and_one_step_on_release() {
    let m = &mut ready();
    let v = with_vocal(m);
    choose(m, v, Some(VoicePresetId::Hall));
    let steps = m.play().undo_count();
    let before = song_value(m, v, 0, eq4::LOW_GAIN);
    let hall = VoicePreset::Hall.chain();

    let heard = params(&strength(m, v, 100, false));
    let low_at_100 = hall[0].values_at(100)[eq4::LOW_GAIN as usize];
    assert!(heard.contains(&(0, eq4::LOW_GAIN, low_at_100)), "{heard:?}");
    assert_eq!(m.play().undo_count(), steps, "a drag is no step");
    assert_eq!(song_value(m, v, 0, eq4::LOW_GAIN), before);
    assert_eq!(voice_of(m, v).strength, 60);

    // Esc: the engine hears the song's values again.
    let back = params(&cmd(m, Command::Mixer(MixerCommand::CancelMixPreview)));
    assert!(back.contains(&(0, eq4::LOW_GAIN, before)), "{back:?}");

    strength(m, v, 20, false);
    strength(m, v, 90, false);
    strength(m, v, 90, true);
    assert_eq!(m.play().undo_count(), steps + 1);
    assert_eq!(
        m.play().steps().last(),
        Some(&StepKind::SetVoiceStrength { track: TrackId(v) })
    );
    assert_eq!(voice_of(m, v).strength, 90);
    let want = hall[0].values_at(90)[eq4::LOW_GAIN as usize];
    assert_eq!(song_value(m, v, 0, eq4::LOW_GAIN), want);
    let row = last_row(m);
    assert_eq!(row.name, StepName::SetVoiceStrength);
    assert!(matches!(
        row.what,
        StepWhat::VoiceStrength {
            from: 60,
            to: 90,
            ..
        }
    ));
    assert!(!voice_of(m, v).changed);

    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(voice_of(m, v).strength, 60);
    assert_eq!(song_value(m, v, 0, eq4::LOW_GAIN), before);
}

#[test]
fn with_no_room_the_status_line_says_how_many_to_empty() {
    let m = &mut ready();
    let v = open_with_vocal(m, &[1, 3]);
    let steps = m.play().undo_count();
    choose(m, v, Some(VoicePresetId::Radio));
    assert_eq!(m.play().undo_count(), steps);
    assert_eq!(status(m), Some(StatusMessage::VoiceNoRoom { free: 1 }));
    assert!(voice::strength_moves(m.play().song().doc.track(TrackId(v)).unwrap(), 0).is_empty());
}

#[test]
fn not_while_counting_in() {
    let m = &mut ready();
    let v = with_vocal(m);
    choose(m, v, Some(VoicePresetId::Clear));
    // A drag going on when the count-in starts: its sound goes back to the song's.
    let low = song_value(m, v, 0, eq4::LOW_GAIN);
    assert!(!params(&strength(m, v, 100, false)).is_empty());
    cmd(m, Command::Transport(TransportCommand::Record));
    let steps = m.play().undo_count();
    choose(m, v, Some(VoicePresetId::Rap));
    let back = params(&strength(m, v, 100, false));
    assert!(back.contains(&(0, eq4::LOW_GAIN, low)), "{back:?}");
    assert!(params(&strength(m, v, 90, false)).is_empty());
    strength(m, v, 100, true);
    assert_eq!(m.play().undo_count(), steps);
    assert_eq!(voice_of(m, v).preset, Some(VoicePresetId::Clear));
}
