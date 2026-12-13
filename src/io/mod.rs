//! Terminal output: where commands write, and whether to color it.
pub mod report;

use std::io::Write;

/// Primary output (`out`: diffs, reports, JSON) and diagnostics (`err`), injected so tests can
/// capture both in memory.
pub struct Output<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    pub color: bool,
}

/// Color only on a terminal, and never with `NO_COLOR` set or `TERM=dumb`.
pub fn color_enabled(stdout_is_terminal: bool) -> bool {
    stdout_is_terminal
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").map_or(true, |t| t != "dumb")
}
