//! av: a ledger for verification runs. It hands out an execution id, lists the rules,
//! records what the agent reports, refuses to end while records are missing, and prints
//! a report. It runs nothing and judges nothing; `main.rs` only parses arguments.

pub mod html;
pub mod report;
pub mod rules;
pub mod run;
pub mod xdg;
