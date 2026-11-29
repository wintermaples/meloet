//! 「効果 ▾」 of a vocal track (spec 3, round 13 V2): 「リバーブ」 and 「明るさ」 of what is heard
//! through its 「モニター」. Kept in the song's `Session`, so it is no step; a drag's values only
//! reach the sound (`Play::monitor_preview`), and the song takes the value on its release.

use meloet_model::{MonitorFx, TrackId};
use meloet_protocol::MonitorEffects;

use super::Play;

impl Play {
    /// `Command::SetMonitorEffects`. Nothing for a track that is not a vocal one or whose
    /// 「モニター」 is off, also while counting in and recording (it is taken then).
    pub fn set_monitor_effects(&mut self, track: u32, effects: MonitorEffects, commit: bool) {
        let id = TrackId(track);
        if commit && self.monitor_preview.is_some_and(|(t, _)| t == id) {
            self.monitor_preview = None;
        }
        let vocal = self.doc().track(id).is_some_and(|t| t.kind.is_vocal());
        if !vocal || !self.song.session.monitored.contains(&id) {
            return;
        }
        let fx = MonitorFx::new(f32::from(effects.reverb), effects.brightness_db);
        if !commit {
            self.monitor_preview = Some((id, fx));
            return;
        }
        if fx == self.monitor_fx(id) {
            return;
        }
        let kept = &mut self.song.session.monitor_fx;
        if fx.is_off() {
            kept.remove(&id);
        } else {
            kept.insert(id, fx);
        }
        // The song keeps it, though no step does: its file needs writing again.
        self.unsaved_anyway = true;
        self.changes += 1;
    }

    /// What the song keeps for the track.
    pub(super) fn monitor_fx(&self, id: TrackId) -> MonitorFx {
        (self.song.session.monitor_fx.get(&id).copied()).unwrap_or_default()
    }

    /// What the track's voice goes through now: a drag's values, or what the song keeps.
    pub(super) fn monitor_fx_heard(&self, id: TrackId) -> MonitorFx {
        match self.monitor_preview {
            Some((t, fx)) if t == id => fx,
            _ => self.monitor_fx(id),
        }
    }

    /// `TrackView::monitor_effects`.
    pub fn monitor_effects_view(&self, id: TrackId) -> Option<MonitorEffects> {
        let track = self.doc().track(id)?;
        track.kind.is_vocal().then(|| {
            let fx = self.monitor_fx(id);
            MonitorEffects {
                reverb: fx.reverb_percent(),
                brightness_db: fx.brightness_db(),
            }
        })
    }
}
