//! Pure domain logic: no terminal output, no process exit, no CLI parsing.
pub mod apply;
pub mod capture;
pub mod collisions;
pub mod decide;
pub mod finding;
pub mod lang;
pub mod paths;
pub mod plan;
pub mod scan;
#[cfg(test)]
mod testkit;
pub mod walk;
pub mod words;
