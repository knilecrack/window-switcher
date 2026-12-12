#![windows_subsystem = "windows"]

use anyhow::Result;

use window_switcher::{alert, init_logging, load_config, start, utils::SingleInstance};

fn main() {
    if let Err(err) = run() {
        alert!("{err}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_SYSTEM_AWARE,
        );
    }

    let config = load_config().unwrap_or_default();
    init_logging(&config)?;

    let instance = SingleInstance::create("WindowSwitcherMutex")?;
    if !instance.is_single() {
        // Another instance is running, signal it to reload config
        SingleInstance::signal_reload_config()?;
        return Ok(());
    }

    start(&config)
}
