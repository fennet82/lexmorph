//! What lexmorph reports: each finding's location, severity and code.

use serde::Serialize;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// What a finding is about. Serialized and printed in kebab-case (`target-exists`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    Collision,
    TargetExists,
    External,
    Import,
    Ambiguous,
    Possible,
    MixedCase,
    Contract,
    FolderScope,
    ParseError,
    NotUtf8,
    Unreadable,
    Internal,
    Rename,
    NotEnabled,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Collision => "collision",
            Code::TargetExists => "target-exists",
            Code::External => "external",
            Code::Import => "import",
            Code::Ambiguous => "ambiguous",
            Code::Possible => "possible",
            Code::MixedCase => "mixed-case",
            Code::Contract => "contract",
            Code::FolderScope => "folder-scope",
            Code::ParseError => "parse-error",
            Code::NotUtf8 => "not-utf8",
            Code::Unreadable => "unreadable",
            Code::Internal => "internal",
            Code::Rename => "rename",
            Code::NotEnabled => "not-enabled",
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for Code {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub severity: Severity,
    pub code: Code,
    pub message: String,
}
