//! The `scrigno` program. All of it is in the library (`src/lib.rs`); this is the entry point.
// no console window behind the GUI in Windows release builds
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    scrigno::run()
}
