// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! petra-checks: what Phosphor Doctor and Phosphor Petra Installer know about a
//! Rocky/RHEL PC. Every check only reads. Facts come from the system's own tools
//! and files; nothing here guesses, and a check that couldn't look says so instead
//! of saying "fine".

pub mod checks;
pub mod host;
pub mod jobs;
pub mod redact;

use serde::{Deserialize, Serialize};

pub use checks::{scan, scan_one, CHECKS};
pub use host::{Host, Real};
pub use jobs::Job;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Worst first, so sorting puts what matters on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Data or the next start is at risk.
    Serious,
    /// Something doesn't work.
    Problem,
    /// Nothing is broken; worth knowing.
    Note,
}

/// One thing a person can agree to: a single job, and what it will change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub title: String,
    pub changes: String,
    pub job: Job,
}

/// A step Doctor explains but doesn't run, with its command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ByHand {
    pub why: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable between scans, and typed by people: `service-cups`.
    pub id: String,
    pub check: String,
    pub level: Level,
    pub title: String,
    /// What it is, for someone who has never opened a terminal.
    pub what: String,
    /// The lines this rests on, as the system wrote them.
    pub evidence: Vec<String>,
    #[serde(default)]
    pub fixes: Vec<Fix>,
    #[serde(default)]
    pub by_hand: Vec<ByHand>,
}

impl Finding {
    pub fn new(id: impl Into<String>, level: Level, title: impl Into<String>, what: impl Into<String>) -> Finding {
        Finding {
            id: slug(&id.into()),
            check: String::new(),
            level,
            title: title.into(),
            what: what.into(),
            evidence: vec![],
            fixes: vec![],
            by_hand: vec![],
        }
    }
    pub fn saw(mut self, line: impl Into<String>) -> Finding {
        let line: String = line.into();
        let line = line.trim_end();
        if !line.is_empty() {
            self.evidence.push(line.chars().take(600).collect());
        }
        self
    }
    pub fn saw_all<S: Into<String>>(self, lines: impl IntoIterator<Item = S>) -> Finding {
        lines.into_iter().fold(self, |f, l| f.saw(l))
    }
    pub fn fix(mut self, title: impl Into<String>, changes: impl Into<String>, job: Job) -> Finding {
        self.fixes.push(Fix { title: title.into(), changes: changes.into(), job });
        self
    }
    pub fn hand(mut self, why: impl Into<String>, command: impl Into<String>) -> Finding {
        self.by_hand.push(ByHand { why: why.into(), command: command.into() });
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result", content = "detail", rename_all = "lowercase")]
pub enum Outcome {
    /// Looked, and it's fine. The text says what was fine.
    Fine(String),
    Found(usize),
    /// Could not look, and why. Never shown as fine.
    Unknown(String),
    /// This PC doesn't have the thing.
    Absent(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Checked {
    pub id: String,
    pub title: String,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scan {
    pub findings: Vec<Finding>,
    pub checks: Vec<Checked>,
    /// The online test was part of it.
    #[serde(default)]
    pub online: bool,
    /// The security log was part of it.
    #[serde(default)]
    pub deep: bool,
}

/// What a scan may do beyond reading what this user can read.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Ask Rocky's mirror server whether the internet works.
    pub online: bool,
    /// SELinux denials, already read as administrator by the helper.
    pub denials: Option<Vec<checks::selinux::Denial>>,
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub fn size(bytes: u64) -> String {
    const U: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (bytes as f64, 0);
    while v >= 1000.0 && i < 4 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 || v >= 10.0 {
        format!("{v:.0} {}", U[i])
    } else {
        format!("{v:.1} {}", U[i])
    }
}
