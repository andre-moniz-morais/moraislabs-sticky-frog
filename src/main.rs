//! Sticky Frog — lightweight sticky notes for Windows, in Rust + Win32 + RichEdit.
#![windows_subsystem = "windows"]

mod app;
mod editor;
mod fonts;
mod note;
mod popup;
mod rich;
mod store;
mod util;

fn main() {
    app::run();
}
