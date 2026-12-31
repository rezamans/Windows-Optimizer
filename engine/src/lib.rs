#[cfg(not(windows))]
compile_error!("Windows Optimizer builds for Windows only.");

pub mod backup;
pub mod control;
pub mod counters;
pub mod drivers;
pub mod facts;
pub mod health;
pub mod history;
pub mod icon;
pub mod junk;
pub mod memory;
pub mod metrics;
pub mod procs;
pub mod repair;
pub mod search;
pub mod security;
pub mod services;
pub mod speed;
pub mod startup;
pub mod sysinternals;
pub mod tasks;
pub mod tweaks;
pub mod users;
pub mod who;
pub mod win;
