//! The windows that plugins put their own windows into, and what the person does to them from
//! outside the plugin. [`Display`] makes them on the main thread; on Linux they are X11
//! windows, on Windows top-level windows of this process.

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
    /// A window right inside this one (the plugin's) takes this much room now. X11 only: on
    /// Windows a VST3 view always says its size.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    ChildSized(u32, u32, u32),
    /// The keyboard came to one of the windows, or left it.
    Focus,
    /// The window is on a monitor of this many dots per inch now (96 is a scale of 1). Windows
    /// only.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    Scaled(u32, u32),
}

/// Where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusAt {
    /// In this window made here, or in something inside it.
    Window(u32),
    /// In another window, which belongs to this X client, or on Windows to this thread of
    /// this process (a plugin's menu or dialog).
    Client(u32),
    Elsewhere,
}
