//! av: a ledger for verification runs. It keeps the constraints' files in shape, hands out an execution id, lists the constraints,
//! records what the agent reports, refuses to end while records are missing, and prints
//! a report. It runs nothing and judges nothing; `main.rs` only parses arguments.

pub mod constraints;
pub mod edit;
pub mod evidence;
pub mod html;
pub mod lang;
pub mod projects;
pub mod report;
pub mod run;
pub mod xdg;
