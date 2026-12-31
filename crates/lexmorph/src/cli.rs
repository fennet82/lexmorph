//! Command-line arguments.
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Rename a dictionary word across a codebase, by kind, with AST awareness.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Options shared by `run` and `lint`.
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
    /// Output format
    #[arg(long, value_enum, default_value_t = Format::Pretty, env = "LEXMORPH_FORMAT")]
    pub format: Format,
}

/// How reports are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// eslint-style text, with a diff for `run`
    Pretty,
    /// one JSON object, for tooling
    Json,
}

/// The subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Plan the rename and print a diff; --write applies it
    Run {
        /// Shared options.
        #[command(flatten)]
        common: Common,
        /// Apply the plan, then run each rule's verify command
        #[arg(long)]
        write: bool,
    },
    /// Create a lexmorph.toml with rules for the files the project has
    Init {
        /// Project root
        #[arg(default_value = ".")]
        path: PathBuf,
        /// The word to replace
        #[arg(long)]
        from: String,
        /// Its replacement
        #[arg(long)]
        to: String,
    },
    /// Print the config with defaults and extended files merged in, or what it says about FILE
    Config {
        /// A file to explain (relative to ROOT): its language, its rule, whether it is skipped
        file: Option<PathBuf>,
        /// Project root
        #[arg(long, default_value = ".")]
        root: PathBuf,
        /// Config file (default: ROOT/lexmorph.toml)
        #[arg(short, long, env = "LEXMORPH_CONFIG")]
        config: Option<PathBuf>,
        /// Output format
        #[arg(long, value_enum, default_value_t = Format::Pretty, env = "LEXMORPH_FORMAT")]
        format: Format,
    },
    /// List supported languages, their files and the kinds they produce
    Languages {
        /// Output format
        #[arg(long, value_enum, default_value_t = Format::Pretty, env = "LEXMORPH_FORMAT")]
        format: Format,
    },
    /// Report every occurrence that should be renamed; --fix applies them
    Lint {
        /// Shared options.
        #[command(flatten)]
        common: Common,
        /// Rename what lint reports
        #[arg(long)]
        fix: bool,
    },
}
