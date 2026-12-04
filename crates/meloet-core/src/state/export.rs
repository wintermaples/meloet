//! The export as the rest of the rules see it: what [`crate::exporting::Exporting`] is told of
//! the song, and where its asks go.

use meloet_protocol::{ExportCommand, ExportStoppedPlugin, ExportView, TrackRef};

use super::{Effect, Model};
use crate::exporting::{ExportDirs, ExportNews, Scene};

impl Model {
    pub fn with_export_dirs(mut self, dirs: ExportDirs) -> Model {
        let artist = self.export.artist().to_owned();
        self.export = crate::exporting::Exporting::new(dirs).with_artist(artist);
        self
    }

    pub(super) fn export_scene(&self) -> Scene<'_> {
        let doc = &self.play.song().doc;
        let soloed = &self.play.song().session.soloed;
        Scene {
            doc,
            serial: self.play.serial(),
            changes: self.play.changes(),
            song_path: self.files.path.as_deref(),
            sample_rate: (self.open.as_ref()).map_or(self.sound.sample_rate, |o| o.sample_rate),
            busy: self.play.busy(),
            stopped_plugins: (self.play.stopped_plugins().into_iter())
                .map(|(slot, name)| ExportStoppedPlugin { name, slot })
                .collect(),
            soloed: (doc.tracks.iter().enumerate())
                .filter(|(_, t)| soloed.contains(&t.id))
                .map(|(i, t)| TrackRef {
                    number: i as u32 + 1,
                    name: t.name.clone(),
                })
                .collect(),
            selected: self.play.song().session.play_target,
            plugin_kits: self.play.plugin_kits(),
            names: crate::language::names(self.language()),
            pack: self.pack_plan.as_ref(),
        }
    }

    /// What 「箱に詰める」 makes of the song now, while the dialog is at it or is
    /// opened for it. Each keys track with a plugin and a clip is rendered when its plugins can
    /// render here, or else gets the baked sound the song has of it when that is the track's
    /// sound as it is, or else gets none (as one with an effect that listens to another track).
    fn plan_pack(&mut self, command: Option<&ExportCommand>) {
        let wanted = self.export.packing() || matches!(command, Some(ExportCommand::OpenPack));
        if !wanted {
            self.pack_plan = None;
            return;
        }
        let doc = self.play.song().doc.clone();
        let (mut renders, mut copies, mut unbaked) = (Vec::new(), Vec::new(), 0);
        for t in &doc.tracks {
            if t.kind.is_vocal() || !crate::play::freeze::has_plugin(t) {
                continue;
            }
            match meloet_model::freeze::can_bake(&doc, t.id) {
                Ok(()) => {}
                Err(meloet_model::freeze::FreezeNo::Nothing) => continue,
                Err(_) => {
                    unbaked += 1;
                    continue;
                }
            }
            if self.play.plugins_render(t.id) {
                renders.push(t.id);
                continue;
            }
            let kept = match self.play.fresh_baked(t.id) {
                Some(baked) => Some(baked),
                None if self.play.packed_holds(t.id) => self.play.baked(t.id).cloned(),
                None => None,
            };
            match kept {
                Some(baked) => copies.push(baked),
                None => unbaked += 1,
            }
        }
        let mut plan =
            crate::exporting::pack::PackPlan::new(self.play.song(), renders, copies, unbaked);
        let (sf2, sfz) = crate::exporting::pack::sound_files(&doc);
        let has_sf2 = |f: &String| self.catalog.sf2_files().any(|have| have == f);
        let has_sfz = |f: &String| self.catalog.sfz(f).is_some();
        plan.sounds = (sf2.iter().filter(|f| has_sf2(f)).count()
            + sfz.iter().filter(|f| has_sfz(f)).count()) as u32;
        self.pack_plan = Some(plan);
    }

    /// A song was opened from a pack. The SF2 and SFZ files it uses that this PC
    /// does not have and its folder holds (「SF2」, 「SFZ」) are added as if the person added
    /// them, and its tracks are tied to them once they are. Returns their names.
    pub(super) fn add_packed_sounds(&mut self, effects: &mut Vec<Effect>) -> Vec<String> {
        use crate::exporting::pack;
        let Some(dir) = (self.files.path.as_deref())
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
        else {
            return Vec::new();
        };
        let plain = |f: &str| !f.is_empty() && f != "." && f != ".." && !f.contains(['/', '\\']);
        let (sf2, sfz) = pack::sound_files(&self.play.song().doc);
        let mut adding = Vec::new();
        for file in sf2.into_iter().filter(|f| plain(f)) {
            let path = dir.join(pack::SF2_DIR).join(&file);
            // A link is not followed out of the box.
            let plain_file =
                std::fs::symlink_metadata(&path).is_ok_and(|f| f.file_type().is_file());
            if !self.catalog.sf2_files().any(|have| have == file) && plain_file {
                effects.push(Effect::AddSf2(path));
                adding.push(file);
            }
        }
        for file in sfz.into_iter().filter(|f| plain(f)) {
            let folder = dir.join(pack::SFZ_DIR).join(&file);
            let plain_folder =
                std::fs::symlink_metadata(&folder).is_ok_and(|f| f.file_type().is_dir());
            let plain_file = |path: &std::path::PathBuf| {
                std::fs::symlink_metadata(path).is_ok_and(|f| f.file_type().is_file())
            };
            let found = pack::sfz_in(&folder).filter(|path| plain_folder && plain_file(path));
            if let (None, Some(path)) = (self.catalog.sfz(&file), found) {
                effects.push(Effect::AddSfz(path));
                adding.push(file);
            }
        }
        self.unadd.adding(adding.len());
        adding
    }

    /// The plugins this PC has, as the rules of a song are told them: an export tells
    /// its own copy of the rules the same.
    pub(crate) fn known_plugins(&self) -> crate::exporting::KnownPlugins {
        self.catalog.bundles()
    }

    pub(super) fn export_view(&self) -> ExportView {
        self.export.view(&self.export_scene())
    }

    pub(super) fn export_command(&mut self, command: ExportCommand, effects: &mut Vec<Effect>) {
        if let (ExportCommand::ShowExported, Some(path)) = (&command, self.export.exported()) {
            effects.push(Effect::ShowFile(path.to_path_buf()));
            return;
        }
        if let (ExportCommand::PlayExported, Some(path)) = (&command, self.export.played()) {
            effects.push(Effect::OpenFile(path.to_path_buf()));
            return;
        }
        // One job of the second engine at a time; a baked sound made by itself
        // gives way.
        let opens = matches!(
            command,
            ExportCommand::OpenExport | ExportCommand::OpenHandoff | ExportCommand::OpenPack
        );
        // What is checked and written is the song as it is heard.
        if opens || matches!(command, ExportCommand::StartExport) {
            self.commit_keyboard(effects);
        }
        if opens {
            self.drop_bake();
        }
        if opens && self.bouncing() {
            self.notice = Some(meloet_protocol::StatusMessage::ExportWaitsForBounce);
            return;
        }
        self.plan_pack(Some(&command));
        let mut export = std::mem::take(&mut self.export);
        let mut asks = Vec::new();
        let artist = export.artist().to_owned();
        export.command(&command, &self.export_scene(), &mut asks);
        self.export = export;
        effects.extend(asks.into_iter().map(Effect::Export));
        // 「作者」 is kept with the PC's settings.
        if self.export.artist() != artist {
            effects.push(Effect::SaveSettings(self.settings()));
        }
    }

    pub(super) fn export_news(&mut self, news: ExportNews) {
        if self.bounce_export_news(&news) {
            return;
        }
        if let Some(notice) = self.export.news(news) {
            self.notice = Some(notice);
        }
    }

    /// After every input.
    pub(super) fn settle_export(&mut self, effects: &mut Vec<Effect>) {
        effects.extend(self.export.take_left().map(Effect::Export));
        if !self.export.dialog_open() {
            self.pack_plan = None;
            return;
        }
        self.plan_pack(None);
        let mut export = std::mem::take(&mut self.export);
        let mut asks = Vec::new();
        export.settle(&self.export_scene(), &mut asks);
        self.export = export;
        effects.extend(asks.into_iter().map(Effect::Export));
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests;
