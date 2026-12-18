#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod ui;

fn main() {
    #[cfg(windows)]
    {
        app::run();
    }
    #[cfg(not(windows))]
    {
        eprintln!("oxide-explorer is a Windows application");
        std::process::exit(1);
    }
}
