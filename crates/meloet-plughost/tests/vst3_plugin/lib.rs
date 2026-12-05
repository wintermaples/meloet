//! A VST3 plugin for the plugin host's tests on Windows (`tests/vst3.rs`), never handed out:
//! one effect that halves its input, with a view that goes into a window (HWND) and takes the
//! scale it is told. It writes what the host did to it, a line each, to the file
//! `MELOET_TEST_VST3_LOG` names, and writes to the C runtimes' standard output and error as a
//! plugin's `printf` would. With `MELOET_TEST_VST3_GROW` set, its view asks to be larger a
//! moment after it is attached. `MELOET_TEST_VST3_FAULT` makes it go wrong while it is read
//! (`fault` in `plugin.rs`).

#[cfg(windows)]
mod plugin;
