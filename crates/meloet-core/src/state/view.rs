//! What the screen gets: every section of `AppState`, made whole after each input. The
//! builders that belong to no feature are in `view/`, one file per section, group of
//! sections or part of a section; a feature's own are with it (`state/<feature>.rs`, `play/`).

use meloet_protocol::{
    ArrangeView, KeyboardsView, OutputsView, PluginsView, StatusView, WorkspaceView,
};

use super::*;

mod devices;
mod shelf;
mod song;
mod status;
mod workspace;

pub(super) use devices::endpoint_view;
use song::song_view;
use workspace::layout_view;

impl Model {
    pub fn view(&self) -> AppState {
        let audio = self.audio_view();
        let chosen_state = self.chosen_state();
        let status = self.status(chosen_state);
        // Choosing the output comes first; the recovery hint waits behind it, in the same place.
        let recovery = self.recovery_view().filter(|_| !self.chooser_shown());
        let library = self.library_view();
        let timeline = self.play.timeline_view();
        let has_lyrics = !timeline.lyrics.is_empty();
        let layout = self.bands.layout_for(layout::Extras {
            timeline_open: timeline.open,
            lyrics_lane: has_lyrics || self.lyrics.lane,
            lyrics_strip: has_lyrics && self.lyrics.big && !self.play.is_stopped(),
            chords_lane: !timeline.chords.chords.is_empty()
                || !timeline.chords.keys.is_empty()
                || self.chords_lane,
            sections_lane: !timeline.sections.boxes.is_empty(),
        });
        AppState {
            song: self.with_baking(self.with_keyboards(song_view(
                &self.play,
                self.song_file(),
                &library,
                &self.catalog,
                self.input_channels(),
                &self.outside.ports,
            ))),
            timeline,
            automation: self.play.automation_view(),
            history: self.play.history_view(),
            transport: {
                let mut transport = self.play.transport_view(self.open.is_some());
                transport.can_record &= !self.measuring();
                transport.reference = self.reference_view();
                transport
            },
            arrange: ArrangeView {
                tall_track: self.tall_track_view(),
                ..self.play.arrange_view()
            },
            piano_roll: meloet_protocol::PianoRollView {
                ear: self.ear_view(),
                ..self.play.piano_roll_view()
            },
            workspace: WorkspaceView {
                scale: self.scale,
                theme: self.theme,
                viewport_width: self.viewport.0,
                viewport_height: self.viewport.1,
                unfit_scales: SCALES
                    .iter()
                    .copied()
                    .filter(|&s| !self.scale_fits(s))
                    .collect(),
                layout: layout_view(&layout),
                settings: self.dialog.clone(),
                chooser: self.chooser_shown().then(|| ChooserView {
                    highlighted: self.highlighted.clone(),
                }),
                hint: self
                    .hint
                    .or_else(|| self.empty_hint().then_some(Hint::EmptyArrange))
                    .filter(|_| recovery.is_none()),
                song_dialog: self.song_dialog_view(),
                recovery,
                file_drop: self.file_drop.clone(),
                latency_dialog: self.latency_dialog_view(),
                note_glow: self.note_glow,
                spectrum: self.spectrum,
                mono_listen: self.mono_listen,
                language: self.language(),
                lyrics_lane: self.lyrics.lane,
                lyrics_big: self.lyrics.big,
                tuner: self.tuner,
                midi_ask: self.midi.view(),
                chords_lane: self.chords_lane,
                shortcuts: self.shortcuts.view(),
                compare: self.play.compare_view(),
                mix_listen: self.play.mix_listen_view(),
                eq_spectrum: self.eq_spectrum,
                sing_guide: self.play.sing_guide_view(),
                retake: self.play.retake_view(),
                take_table: self.play.take_table_view(),
                ai_point: self.ai_point_view(),
                proposals: (self.play.proposals_view(self.batch_open())).map(Box::new),
            },
            shelf: self.shelf_view(&library),
            library,
            params: self.params_view(),
            plugins: PluginsView {
                startup_commands: self.startup.view(),
                wine_usable: self.startup.wine_usable(),
                startup_wait_until_us: self.startup.wait_until_us(),
                ..self.plugins.view()
            },
            windows: self.play.windows_view(),
            keyboards: KeyboardsView {
                list: self.keyboard_views(),
                active: self.active_keyboard().map(|k| k.id.clone()),
                lost: self.lost.clone(),
                input_stopped: self.midi_restarting.is_some(),
                velocity_fixed: self.velocity_fixed,
                typed_keys: self.typed_keys(),
                knob_learning: self.knob_learning_view(),
                trouble: self.keyboard_trouble_view(),
            },
            outputs: OutputsView {
                list: self.outputs().iter().map(endpoint_view).collect(),
                chosen: self.chosen.clone(),
                chosen_state,
            },
            inputs: self.inputs_view(),
            audio,
            audio_work: meloet_protocol::AudioWorkView {
                bounce: self.bounce_view(),
                joining: self.joining(),
                ..self.play.audio_work_view()
            },
            presets: self.play.presets_view(),
            export: self.export_view(),
            sounds: self.sounds_view(),
            ai_link: self.ai.view(),
            recent: self.recent_view(),
            updates: self.updates_view(),
            status: StatusView { message: status },
            materials: self.materials_view(),
            clash: self.clash_view(),
            ai_help: self.ai_help_view(),
        }
    }

    /// The row that is 160 high, while its track is still a vocal track of this song.
    fn tall_track_view(&self) -> Option<u32> {
        let (serial, id) = self.tall_track?;
        let track = self.play.song().doc.track(meloet_model::TrackId(id))?;
        (serial == self.play.serial() && track.kind.is_vocal()).then_some(id)
    }
}
