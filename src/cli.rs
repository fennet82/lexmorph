//! Command-line arguments.
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Rename a dictionary word across a codebase, by kind, with AST awareness.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Debug, Clone, clap::Args)]
pub struct Common {
    /// Project root
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Config file (default: PATH/lexmorph.toml)
    #[arg(short, long, env = "LEXMORPH_CONFIG")]
    pub config: Option<PathBuf>,
    /// Use the dictionary backwards (to → from)
    #[arg(long)]
    pub reverse: bool,
    #[arg(long, value_enum, default_value_t = Format::Pretty, env = "LEXMORPH_FORMAT")]
    pub format: Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Pretty,
    Json,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Plan the rename and print a diff; --write applies it
    Run {
        #[command(flatten)]
        common: Common,
        /// Apply the plan, then run each rule's verify command
        #[arg(long)]
        write: bool,
    },
    /// List supported languages, their files and the kinds they produce
    Languages {
        #[arg(long, value_enum, default_value_t = Format::Pretty, env = "LEXMORPH_FORMAT")]
        format: Format,
    },
    /// Report every occurrence that should be renamed; --fix applies them
    Lint {
        #[command(flatten)]
        common: Common,
        /// Rename what lint reports
        #[arg(long)]
        fix: bool,
    },
}
