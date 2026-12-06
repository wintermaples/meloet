//! The section `status`: the one notice the status line shows.

use meloet_protocol::KeyboardTroubleView;

use super::*;

impl Model {
    /// The first line of the table that applies. A notice comes after the lines that ask the
    /// user to do something about a device, and before the rest.
    pub(in crate::state) fn status(
        &self,
        chosen_state: Option<ChosenState>,
    ) -> Option<StatusMessage> {
        let output = || self.output_name();
        if self.latency.is_some() {
            return Some(StatusMessage::LatencyMeasureOpen);
        }
        if self.dialog.is_some() {
            return Some(StatusMessage::SettingsOpen);
        }
        if self.export.dialog_open() {
            // A picture chosen for 「絵」 that cannot be used is said over the open dialog.
            return match &self.notice {
                Some(
                    m @ (StatusMessage::ExportPictureTooLarge { .. }
                    | StatusMessage::ExportPictureUnreadable { .. }),
                ) => Some(m.clone()),
                _ => Some(StatusMessage::ExportDialogOpen),
            };
        }
        if self.plugins.stopped_open() {
            // What "もう一度ためす" came to is said over the open dialog.
            return match &self.notice {
                Some(
                    m @ (StatusMessage::ScanRetryAdded { .. }
                    | StatusMessage::ScanRetryStopped { .. }),
                ) => Some(m.clone()),
                _ => Some(StatusMessage::ScanStoppedOpen),
            };
        }
        if let Some(
            m @ (StatusMessage::RecordingStoppedAudioSystem { .. }
            | StatusMessage::RecordingStoppedOutputMissing { .. }),
        ) = &self.notice
        {
            return Some(m.clone());
        }
        if self.audio_system_down {
            return Some(StatusMessage::AudioSystemStopped);
        }
        let gave_up = self.audio_gave_up && self.failed.is_some() && self.preview.is_none();
        match chosen_state {
            Some(ChosenState::Missing) => {
                return Some(StatusMessage::OutputMissing { output: output() });
            }
            Some(ChosenState::Ready) if gave_up => {
                return Some(StatusMessage::OutputMissing { output: output() });
            }
            Some(ChosenState::NotPlugged) => {
                return Some(StatusMessage::OutputNotPlugged { output: output() });
            }
            Some(ChosenState::Ready) | None => {}
        }
        if self.midi_restarting.is_some() {
            return Some(StatusMessage::KeyboardInputStopped);
        }
        let active = self.active_keyboard();
        if let (None, Some(keyboard)) = (active, &self.lost) {
            return Some(StatusMessage::KeyboardLost {
                keyboard: keyboard.clone(),
            });
        }
        // Said until the plugin is loaded again or removed, also over a recording: it goes
        // on, and the person should know why the track is silent. What the person just
        // asked to see is said once over it; the next operation brings it back.
        if !self.notice.as_ref().is_some_and(asked_to_see)
            && let Some((slot, name)) = self.play.stopped_plugin()
        {
            return Some(StatusMessage::PluginStopped { name, slot });
        }
        if let Some(drop) = &self.file_drop {
            return Some(match drop {
                FileDropView {
                    audio: 1.., sf2, ..
                } => StatusMessage::AudioDragging {
                    audio: drop.audio,
                    sf2: *sf2,
                },
                FileDropView {
                    audio: 0, midi: 1, ..
                } => StatusMessage::MidiDragging,
                FileDropView {
                    audio: 0,
                    midi: 2..,
                    sf2: 0,
                    ..
                } => StatusMessage::MidiManyDragging,
                FileDropView {
                    sf2: 0, sfz: 1.., ..
                } => StatusMessage::SfzDragging,
                FileDropView { addable: true, .. } => StatusMessage::Sf2Dragging,
                _ => StatusMessage::NotSf2Dragging,
            });
        }
        // Over the recording, which goes on without the vocals.
        if let Some(m @ (StatusMessage::VocalsNotRecorded { .. } | StatusMessage::NoInput)) =
            &self.notice
        {
            return Some(m.clone());
        }
        if let Some(m) = self.play.moving_status() {
            return Some(m);
        }
        if let Some(m) = self.play.writing_status() {
            return Some(m);
        }
        if let Some(m) = &self.saving_audio {
            return Some(m.clone());
        }
        // Before a notice: it answers the key just played, and no command puts it away.
        if let Some(instrument) = &self.loading_said {
            return Some(match instrument {
                InstrumentRef::Builtin(b) => StatusMessage::InstrumentLoading {
                    instrument: instruments::kind_of(*b),
                },
                other => StatusMessage::SoundLoading {
                    sound: added::sound_name(other),
                },
            });
        }
        if self.knob_learning_view().is_some() {
            return Some(StatusMessage::KnobLearning);
        }
        if let Some(m) = self.play.window_status() {
            return Some(m);
        }
        if self.notice.is_some() {
            return self.notice.clone();
        }
        if let Some(m) = self.play.audition_status() {
            return Some(m);
        }
        if let Some(m) = self.play.sample_status() {
            return Some(m);
        }
        if let Some((serial, m)) = &self.too_loud
            && *serial == self.play.serial()
        {
            return Some(m.clone());
        }
        // Before the lasting keyboard lines: 「あとで」 puts it away.
        if let Some(m) = self.new_version_status() {
            return Some(m);
        }
        let Some(active) = active else {
            // An old MIDI driver alone does not take the line: a PC with any third-party WinMM
            // driver (a virtual cable, a soft synth) would never say it is looking for one.
            let said = self
                .keyboard_trouble_view()
                .into_iter()
                .find(|t| !matches!(t, KeyboardTroubleView::OldDriver { .. }));
            return Some(match said {
                Some(trouble) => StatusMessage::KeyboardTrouble { trouble },
                None => StatusMessage::SearchingKeyboard,
            });
        };
        if self.chosen.is_none() {
            return Some(StatusMessage::KeyboardFound {
                keyboard: active.name.clone(),
            });
        }
        if self.pack_asking() {
            return Some(StatusMessage::PackAsking);
        }
        if self.new_song_unsaid {
            let song = &self.play.song().doc;
            return Some(StatusMessage::NewSong {
                tempo_bpm: song.timeline.tempo.bpm(),
                meter_num: song.timeline.meter.num(),
                meter_den: song.timeline.meter.den(),
                track: self.play.record_target(),
            });
        }
        // While on: why the one-letter keys do nothing.
        if self.typed_keys() {
            return Some(StatusMessage::TypedKeysOn);
        }
        let redo = self.play.redo_count();
        if redo > 0 && !self.play.busy() {
            return Some(StatusMessage::UndoPending { count: redo });
        }
        if self.bands.side_is_open(SidePanel::Params)
            && let Some(m) = self.play.param_status()
        {
            return Some(m);
        }
        if let Some(m) = self.reference_status() {
            return Some(m);
        }
        if self.mono_listen {
            return Some(StatusMessage::MonoListening);
        }
        self.play.summary()
    }
}
