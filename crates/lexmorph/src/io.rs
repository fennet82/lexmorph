//! Terminal output: where commands write, and whether to color it.
pub mod report;

use std::io::Write;

/// The streams a command writes to, injected so tests can capture them in memory.
pub struct Output<'a> {
    /// Primary output: reports, diffs, JSON.
    pub stdout: &'a mut dyn Write,
    /// Diagnostics and `verify` command output.
    pub stderr: &'a mut dyn Write,
    /// Whether `stdout` gets ANSI colors.
    pub color: bool,
}

impl std::fmt::Debug for Output<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Output")
            .field("color", &self.color)
            .finish_non_exhaustive()
    }
}

/// Whether to color output: only on a terminal, never with `NO_COLOR` or `TERM=dumb`.
#[must_use]
pub fn color_enabled(stdout_is_terminal: bool) -> bool {
    stdout_is_terminal
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").map_or(true, |term| term != "dumb")
}
