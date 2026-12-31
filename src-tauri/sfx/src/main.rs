//! The program in front of a self-extracting file made by ToolDeck.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[path = "../../core/src/shared.rs"]
mod shared;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod unpack;

#[cfg(windows)]
fn main() {
    std::process::exit(ui::main());
}
#[cfg(not(windows))]
fn main() {}
