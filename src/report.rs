//! Verdicts and report rendering (text, JSON, Markdown).

use std::fmt::Write;

use serde::Serialize;

use crate::diff::{Decoding, Finding, Role, Severity};
use crate::storage::Origin;

/// Overall result of a check, ordered from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Compatible,
    /// No unsafe change was seen, but not everything could be checked.
    Inconclusive,
    MigrationRequired,
    Breaking,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Compatible => "compatible",
            Verdict::Inconclusive => "inconclusive",
            Verdict::MigrationRequired => "migration-required",
            Verdict::Breaking => "breaking",
        }
    }

    /// Process exit code: 0 compatible, 1 migration required, 2 breaking,
    /// 4 inconclusive (3 is reserved for errors).
    pub fn exit_code(self) -> u8 {
        match self {
            Verdict::Compatible => 0,
            Verdict::MigrationRequired => 1,
            Verdict::Breaking => 2,
            Verdict::Inconclusive => 4,
        }
    }

    pub fn from_findings(findings: &[Finding]) -> Verdict {
        match findings.iter().map(|f| f.severity).max() {
            Some(Severity::Breaking) => Verdict::Breaking,
            Some(Severity::MigrationRequired) => Verdict::MigrationRequired,
            _ => Verdict::Compatible,
        }
    }

    pub fn parse(s: &str) -> Option<Verdict> {
        match s {
            "compatible" => Some(Verdict::Compatible),
            "inconclusive" => Some(Verdict::Inconclusive),
            "migration-required" => Some(Verdict::MigrationRequired),
            "breaking" => Some(Verdict::Breaking),
            _ => None,
        }
    }
}

/// A stored type that was selected for comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoredType {
    pub name: String,
    pub origin: Origin,
    pub role: Role,
}

/// A full report.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub verdict: Verdict,
    /// How the new contract unpacks structs; absent for interface-only reports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub struct_decoding: Option<Decoding>,
    pub storage_types: Vec<StoredType>,
    pub findings: Vec<Finding>,
    /// Reasons the check may be incomplete.
    pub unverified: Vec<String>,
}

/// Output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
    Markdown,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s {
            "text" => Some(Format::Text),
            "json" => Some(Format::Json),
            "markdown" | "md" => Some(Format::Markdown),
            _ => None,
        }
    }
}

impl Report {
    pub fn new(
        mut findings: Vec<Finding>,
        storage_types: Vec<StoredType>,
        mut unverified: Vec<String>,
        struct_decoding: Option<Decoding>,
    ) -> Report {
        findings.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then_with(|| a.subject.cmp(&b.subject))
                .then_with(|| a.code.cmp(b.code))
                .then_with(|| a.message.cmp(&b.message))
        });
        unverified.sort();
        unverified.dedup();
        let mut verdict = Verdict::from_findings(&findings);
        if verdict == Verdict::Compatible && !unverified.is_empty() {
            verdict = Verdict::Inconclusive;
        }
        Report {
            verdict,
            struct_decoding,
            storage_types,
            findings,
            unverified,
        }
    }

    pub fn render(&self, format: Format) -> String {
        match format {
            Format::Text => self.to_text(),
            Format::Json => {
                let mut s = serde_json::to_string_pretty(self).expect("report serializes");
                s.push('\n');
                s
            }
            Format::Markdown => self.to_markdown(),
        }
    }

    fn type_list(&self, quote: &str) -> String {
        self.storage_types
            .iter()
            .map(|t| {
                format!(
                    "{quote}{}{quote} ({}, {})",
                    t.name,
                    t.role.as_str(),
                    t.origin.as_str()
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn to_text(&self) -> String {
        let mut s = String::new();
        writeln!(s, "verdict: {}", self.verdict.as_str()).unwrap();
        if let Some(d) = self.struct_decoding {
            writeln!(s, "struct decoding of new version: {}", d.as_str()).unwrap();
        }
        if !self.storage_types.is_empty() {
            writeln!(s, "storage types: {}", self.type_list("")).unwrap();
        }
        if self.findings.is_empty() {
            writeln!(s, "no differences found").unwrap();
        }
        for f in &self.findings {
            writeln!(
                s,
                "[{}] {}/{}: {}",
                f.severity.as_str(),
                f.scope.as_str(),
                f.code,
                f.message
            )
            .unwrap();
            if let Some(h) = &f.hint {
                writeln!(s, "    hint: {h}").unwrap();
            }
        }
        for w in &self.unverified {
            writeln!(s, "unverified: {w}").unwrap();
        }
        s
    }

    fn to_markdown(&self) -> String {
        let mut s = String::new();
        let label = match self.verdict {
            Verdict::Compatible => "OK",
            Verdict::Inconclusive => "UNKNOWN",
            Verdict::MigrationRequired => "WARN",
            Verdict::Breaking => "FAIL",
        };
        writeln!(s, "## Upgradecheck: {label} `{}`\n", self.verdict.as_str()).unwrap();
        if !self.storage_types.is_empty() {
            writeln!(s, "Stored types compared: {}\n", self.type_list("`")).unwrap();
        }
        if self.findings.is_empty() {
            writeln!(s, "No differences found.").unwrap();
        } else {
            writeln!(s, "| Severity | Scope | Change | Detail |").unwrap();
            writeln!(s, "|---|---|---|---|").unwrap();
            for f in &self.findings {
                let detail = match &f.hint {
                    Some(h) => format!("{}. {h}", f.message),
                    None => f.message.clone(),
                };
                writeln!(
                    s,
                    "| {} | {} | `{}` | {} |",
                    f.severity.as_str(),
                    f.scope.as_str(),
                    f.code,
                    detail.replace('|', "\\|")
                )
                .unwrap();
            }
        }
        if !self.unverified.is_empty() {
            writeln!(s).unwrap();
            for w in &self.unverified {
                writeln!(s, "> unverified: {w}").unwrap();
            }
        }
        s
    }
}
