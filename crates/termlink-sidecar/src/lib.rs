//! Library for the sidecar crate.
//! arc-011 PH-1 sidecar library.
//!
//! B2 scope: `estate` (C-1 guard) and `testkit` (C-12 core).

pub mod estate;
pub mod testkit;
pub mod wire;
pub mod wiring;
pub mod store;
pub mod api;
pub mod send;
pub mod seqwin;
pub mod pull;
pub mod hub_key_pin;
pub mod revocation;
pub mod consumers;
pub mod fields;
pub mod host;
pub mod policy;
pub mod frame;
pub mod adapter;
pub mod deliver;
pub mod hook;
pub mod daemon;
pub mod client;
pub mod cli;
pub mod deadline;
pub mod beat;
pub mod book;
pub mod tools;
pub mod activity;
pub mod liveness;
pub mod mailhub;
pub mod lease;
pub mod forward;
pub mod election;
pub mod ladder;
pub mod meter;
pub mod mail_waiting;
pub mod enckey;
pub mod doorbell;
pub mod verdict;
