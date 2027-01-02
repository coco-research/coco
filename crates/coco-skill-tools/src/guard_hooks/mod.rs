//! Fail-closed shell and config guard hooks (`guard-destructive`, `guard-config`).
#![forbid(unsafe_code)]

pub mod cmdline;
pub mod cmdline_scan;
pub mod destructive_sql;
pub mod lex;
pub mod lex_cmd;
pub mod lex_core;
pub mod lex_cursor;
pub mod lex_sub;
pub mod lex_sub_state;
