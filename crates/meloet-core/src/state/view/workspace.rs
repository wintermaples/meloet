//! The layout of the section `workspace`: the bands as the layout rules lay them out.

use meloet_protocol::LayoutView;

use super::*;

pub(super) fn layout_view(layout: &layout::Layout) -> LayoutView {
    let side = |panel: &SidePanel| match panel {
        SidePanel::Shelf => Band::Shelf,
        SidePanel::Params => Band::Params,
    };
    LayoutView {
        meter: match layout.meter {
            layout::MeterSize::Full => MeterSize::Full,
            layout::MeterSize::Slim => MeterSize::Slim,
        },
        arrange_height: layout.arrange_height as f32,
        arrange_overview: layout.arrange_overview,
        lyrics_lane: layout.lyrics_lane,
        lyrics_strip: layout.lyrics_strip,
        lower: layout
            .bottom
            .iter()
            .map(|open| LowerBandView {
                band: bottom_band(open.band),
                height: open.height as f32,
            })
            .collect(),
        right_open: layout.side_open.iter().map(side).collect(),
        right_front: layout.side_front.as_ref().map(side),
        show_back_hint: layout.show_back_hint,
        lower_smallest: (layout.bottom.iter())
            .map(|open| layout::smallest(open.band) as f32)
            .collect(),
        right_width: layout.right_width as f32,
        right_width_max: layout.right_width_max as f32,
        chords_lane: layout.chords_lane,
    }
}
