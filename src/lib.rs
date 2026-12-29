//! Scrigno, a local password manager: every module of the program, and `run`, which is what `main` calls.
//!
//! The program lives in a library so that the fuzzers (`fuzz/`) can reach the parsers of untrusted input through
//! `fuzz_api`, which exists only in fuzzing builds. Nothing here is a public interface for other programs.
// New `unsafe` must be a deliberate choice: the few modules that need it carry an `allow` with a reason, and
// every block needs a `// SAFETY:` comment. (Test code may use `unsafe` freely, but still documents it.)
#![cfg_attr(not(test), deny(unsafe_code))]
#![deny(clippy::undocumented_unsafe_blocks)]

// first, so `t!` and `tf!` are in scope in every module below
#[macro_use]
mod i18n;

mod breach;
mod browser;
mod cli;
mod crypto;
mod demo;
mod export;
mod foreground;
#[cfg(fuzzing)]
pub mod fuzz_api;
mod generator;
mod hardening;
mod hotkey;
mod hub;
mod idle;
mod import;
mod ipc;
mod passkey;
mod peer;
mod qr;
mod recovery;
mod screen_lock;
mod ssh;
mod textsafe;
mod time;
mod totp;
mod ui;
mod update;
mod vault;
mod watchtower;
#[cfg(windows)]
mod winuser;
mod zeroizing_alloc;

// Every freed block is wiped: copies of secrets that no wrapper type can reach (see the module).
#[global_allocator]
static ALLOCATOR: zeroizing_alloc::ZeroizingAlloc = zeroizing_alloc::Wiping(std::alloc::System);

use eframe::egui;

/// The program: hardening, the command line or the window. `main` only calls this.
pub fn run() -> eframe::Result {
    // `env::args` would panic on an argument that is not UTF-8: refuse it with a message instead
    let args = std::env::args_os()
        .map(|a| a.into_string())
        .collect::<Result<Vec<String>, _>>();
    let command = args
        .as_ref()
        .is_ok_and(|args| cli::is_command(args) || browser::host::is_start(args));
    hardening::apply(command);
    // before anything is said, the command line included
    i18n::set(i18n::load_from(&vault::data_dir()));
    let Ok(args) = args else {
        eprintln!(
            "scrigno: {}",
            t!(
                "an argument is not valid UTF-8 text",
                "un argomento non è testo UTF-8 valido"
            )
        );
        std::process::exit(2);
    };
    // `scrigno read|run|status|mcp` is the command line, not the window
    if browser::host::is_start(&args) {
        std::process::exit(browser::host::main(&args));
    }
    if command {
        std::process::exit(cli::main(&args));
    }
    let flag_value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    // `--lang it` shows this run in another language without changing the saved choice (for screenshots)
    if let Some(l) = flag_value("--lang").and_then(|c| i18n::Lang::from_code(c)) {
        i18n::set(l);
    }
    // `--size 960x600` sets the window size, to check the layout at other sizes
    let size = flag_value("--size")
        .and_then(|v| v.split_once('x'))
        .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))
        .unwrap_or([1280.0, 800.0]);
    let screenshot = flag_value("--screenshot").map(|path| ui::ShotArgs {
        path: std::path::PathBuf::from(path),
        view: flag_value("--view").cloned().unwrap_or_default(),
        dark: args.iter().any(|a| a == "--dark"),
        ppp: flag_value("--ppp")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|p| *p >= 0.5 && *p <= 4.0),
        size,
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Scrigno")
        .with_inner_size(size)
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = ui::window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let mut options = eframe::NativeOptions::default();
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    options.viewport = viewport;

    eframe::run_native(
        "Scrigno",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, screenshot)))),
    )
}
