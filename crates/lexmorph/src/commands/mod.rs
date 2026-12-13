//! One handler per subcommand; each delegates to `core` and writes through `io::Output`.
pub mod languages;
pub mod rename;
