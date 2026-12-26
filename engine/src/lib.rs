#[cfg(not(windows))]
compile_error!("Windows Optimizer builds for Windows only.");

pub mod drivers;
pub mod history;
pub mod junk;
pub mod metrics;
pub mod procs;
pub mod startup;
pub mod timeline;
pub mod tweaks;
pub mod who;
pub mod win;
