//! ZorinRust shared logic.
//!
//! Everything here is free of GUI and of privileged system calls so it can be
//! unit tested on any Linux box. The programs in `apps/` are thin shells around
//! these modules.

pub mod clean;
pub mod config;
pub mod desktop;
pub mod du;
pub mod exec;
pub mod fmt;
pub mod i18n;
pub mod journal;
pub mod proc;
pub mod search;
pub mod theme;
pub mod treemap;
pub mod xdg;

#[cfg(test)]
mod testutil;
