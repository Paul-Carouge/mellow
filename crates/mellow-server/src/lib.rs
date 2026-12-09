//! The Mellow server. Modules follow the dependency direction transport → domain → storage (ARCHITECTURE.md §4.1).

pub mod commands;
pub mod config;
pub mod domain;
pub(crate) mod events;
pub(crate) mod gateway;
pub(crate) mod http;
#[cfg(test)]
mod query_report;
pub mod storage;
pub(crate) mod tls;
pub(crate) mod voice;
