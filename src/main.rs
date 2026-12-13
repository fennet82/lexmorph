mod apply;
mod config;
mod lang;
mod paths;
mod plan;
mod report;
mod scan;
mod words;

use clap::{Parser, Subcommand, ValueEnum};
use plan::Severity;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

/// Rename a dictionary word across a codebase, by kind, with AST awareness.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args)]
struct Common {
    /// Project root
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Config file (default: PATH/lexmorph.toml)
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// Use the dictionary backwards (to → from)
    #[arg(long)]
    reverse: bool,
    #[arg(long, value_enum, default_value_t = Format::Pretty)]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Format {
    Pretty,
    Json,
}

#[derive(Subcommand)]
enum Cmd {
    /// Plan the rename and print a diff; --write applies it
    Run {
        #[command(flatten)]
        common: Common,
        #[arg(long)]
        write: bool,
    },
    /// List supported languages, their files and the kinds they produce
    Languages {
        #[arg(long, value_enum, default_value_t = Format::Pretty)]
        format: Format,
    },
    /// Report every occurrence that should be renamed; --fix applies them
    Lint {
        #[command(flatten)]
        common: Common,
        #[arg(long)]
        fix: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("lexmorph: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let (common, write, is_lint) = match cli.cmd {
        Cmd::Run { common, write } => (common, write, false),
        Cmd::Lint { common, fix } => (common, fix, true),
        Cmd::Languages { format } => {
            print!("{}", report::languages(format == Format::Json));
            return Ok(ExitCode::SUCCESS);
        }
    };
    let cfg_path = common
        .config
        .clone()
        .unwrap_or_else(|| common.path.join("lexmorph.toml"));
    let mut cfg = config::Config::load(&cfg_path)?;
    if common.reverse {
        cfg = cfg.reversed();
    }
    let project = scan::project(&common.path, &cfg);
    let plan = plan::build(&project, &cfg);

    let mut findings = plan.findings.clone();
    if is_lint {
        // no collision scan: after forward, the target word is everywhere by design
        findings.extend(plan::lint_findings(&project, &plan));
    } else {
        findings.extend(plan::collisions(&project, &cfg, &plan));
    }
    let blocking = if is_lint && write {
        &plan.findings
    } else {
        &findings
    };
    let has_errors = blocking.iter().any(|f| f.severity == Severity::Error);

    let mut verify: Vec<(String, bool)> = Vec::new();
    if write && !has_errors {
        apply::write(&project, &plan)?;
        verify = apply::verify(&project, &cfg, &plan);
    }
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    match common.format {
        Format::Json => println!("{}", report::json(&plan, &findings, &verify)),
        Format::Pretty => {
            print!(
                "{}",
                report::pretty(&project, &plan, &findings, !is_lint && !write, color)
            );
            for (cmd, ok) in &verify {
                println!(
                    "{} {cmd}",
                    if *ok { "verify ok:" } else { "verify failed:" }
                );
            }
        }
    }
    let failed = has_errors || verify.iter().any(|(_, ok)| !ok);
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}
