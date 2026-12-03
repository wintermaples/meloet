//! The sections `shelf` and `library`: what the shelf lists, and the files and plugins
//! added later.

use super::*;

impl Model {
    pub(in crate::state) fn shelf_view(&self, library: &LibraryView) -> ShelfView {
        let used = added::plugin_keys(&self.play.song().doc);
        let mut view = self.play.shelf_view(
            InstrumentKind::ALL
                .into_iter()
                .filter(|&k| self.favorites.contains(&instruments::builtin_of(k)))
                .collect(),
            (
                self.catalog.favorite_sounds(&used),
                self.catalog.favorite_effects(&used),
            ),
            library,
            self.plugins.home(),
            self.material_pick_view(),
        );
        view.unadd = self.unadd_view();
        view
    }

    /// 「あとから入れたもの」: the SF2 files that were added, and the scanned plugins as the
    /// catalog last took them in.
    pub(in crate::state) fn library_view(&self) -> LibraryView {
        let used = added::plugin_keys(&self.play.song().doc);
        let mut view = self.catalog.view(&used, self.play.pack_missing());
        view.favorites = (self.play.plugin_favorites())
            .view(|key, role| self.catalog.plugin(key, role).is_some());
        view.templates = self.play.templates().view();
        view.macros = self.play.macros().view();
        view
    }
}
