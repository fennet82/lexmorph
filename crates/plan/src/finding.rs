//! What lexmorph reports: each finding's location, severity and code.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Whether a finding blocks `--write`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Blocks `--write`; exit code 1.
    Error,
    /// Something deliberately left alone; informational.
    Warning,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `pad`, not `write_str`: the report aligns columns with a width
        f.pad(match self {
            Self::Error => "error",
            Self::Warning => "warning",
        })
    }
}

/// What a finding is about. Serialized and printed in kebab-case (`target-exists`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// The new name already exists.
    Collision,
    /// A file or folder rename would overwrite an existing path.
    TargetExists,
    /// The name is not defined in the project (it comes from a library).
    External,
    /// A module import contains the word; imports are not renamed.
    Import,
    /// The name is defined as several kinds and only some are enabled.
    Ambiguous,
    /// The word sits inside another word (`tabla`).
    Possible,
    /// The word has mixed case (`bLa`).
    MixedCase,
    /// The rename changes something outside the repo (schema, API, wire, state).
    Contract,
    /// A folder can't move because it holds files no rule covers.
    FolderScope,
    /// The file or an embedded region has syntax errors and was skipped.
    ParseError,
    /// The file is not UTF-8 and was skipped.
    NotUtf8,
    /// The file could not be read and was skipped.
    Unreadable,
    /// A lexmorph bug.
    Internal,
    /// `lint`: the old word is still used.
    Rename,
    /// The name is renamed elsewhere, but its kind is not enabled here.
    NotEnabled,
    /// `allow_chains`: a word is both renamed and a rename target.
    Chain,
    /// No rule covers any file, so nothing was checked.
    NoFiles,
    /// A rule of the main config is the first match for no file.
    UnusedRule,
}

impl Code {
    /// The code's kebab-case name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Collision => "collision",
            Self::TargetExists => "target-exists",
            Self::External => "external",
            Self::Import => "import",
            Self::Ambiguous => "ambiguous",
            Self::Possible => "possible",
            Self::MixedCase => "mixed-case",
            Self::Contract => "contract",
            Self::FolderScope => "folder-scope",
            Self::ParseError => "parse-error",
            Self::NotUtf8 => "not-utf8",
            Self::Unreadable => "unreadable",
            Self::Internal => "internal",
            Self::Rename => "rename",
            Self::NotEnabled => "not-enabled",
            Self::Chain => "chain",
            Self::NoFiles => "no-files",
            Self::UnusedRule => "unused-rule",
        }
    }

    /// Whether findings of this code block `--write`.
    #[must_use]
    pub const fn severity(self) -> Severity {
        match self {
            Self::Collision | Self::TargetExists | Self::Rename | Self::NoFiles => Severity::Error,
            Self::External
            | Self::Import
            | Self::Ambiguous
            | Self::Possible
            | Self::MixedCase
            | Self::Contract
            | Self::FolderScope
            | Self::ParseError
            | Self::NotUtf8
            | Self::Unreadable
            | Self::Internal
            | Self::NotEnabled
            | Self::Chain
            | Self::UnusedRule => Severity::Warning,
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

impl PartialEq<&str> for Code {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

/// One reported problem or note, at a position in a file.
#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    /// Project-relative path.
    pub path: PathBuf,
    /// 1-based line; 0 for the whole file.
    pub line: usize,
    /// 1-based character column; 0 for the whole file.
    #[serde(rename = "col")]
    pub column: usize,
    /// Whether it blocks `--write`.
    pub severity: Severity,
    /// What it is about.
    pub code: Code,
    /// What happened and what to do.
    pub message: String,
}

impl Finding {
    /// A finding at `(line, column)` of `path`; `(0, 0)` is the whole file.
    #[must_use]
    pub fn new(path: &Path, (line, column): (usize, usize), code: Code, message: String) -> Self {
        Self {
            path: path.to_path_buf(),
            line,
            column,
            severity: code.severity(),
            code,
            message,
        }
    }
}
