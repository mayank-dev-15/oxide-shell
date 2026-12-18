//! Portable model and Win32 glue shared by the Oxide Shell crates.
//!
//! Everything except [`win`] builds and is tested on any host; the Win32
//! module only exists on Windows.

pub mod config;
pub mod entry;
pub mod history;
pub mod wide;

pub mod anim;
pub mod fsx;

#[cfg(windows)]
pub mod win;
