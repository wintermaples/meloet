//! The windows that plugins put their own windows into, and what the person does to them from
//! outside the plugin. [`Display`] makes them on the main thread; on Linux they are X11
//! windows.

pub use crate::os::window::Display;

/// What happened to the windows made here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowEvent {
    /// The window is on the screen.
    Shown(u32),
    /// The person asked the window to close.
    CloseAsked(u32),
    /// The window has this size now.
    Sized(u32, u32, u32),
    /// A window right inside this one (the plugin's) takes this much room now.
    ChildSized(u32, u32, u32),
    /// The keyboard came to one of the windows, or left it.
    Focus,
}

/// Where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusAt {
    /// In this window made here, or in something inside it.
    Window(u32),
    /// In another window, which belongs to this X client (a plugin's menu or dialog).
    Client(u32),
    Elsewhere,
}
