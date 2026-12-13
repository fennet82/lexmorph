//! One handler per subcommand; each delegates to the `scan` and `plan` crates and writes through `io::Output`.
pub mod languages;
pub mod rename;
