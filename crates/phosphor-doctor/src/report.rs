// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The "ask for help" report: what's wrong, without who you are. Always shown before
//! it is saved or copied, and never sent anywhere by Doctor.

use crate::VERSION;
use petra_checks::redact::Redactor;
use petra_checks::{Host, Level, Outcome, Scan};

/// Plain facts a helper always asks for.
pub fn about(h: &dyn Host) -> Vec<(String, String)> {
    let mut v = vec![];
    let mut add = |k: &str, x: Option<String>| {
        if let Some(x) = x.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
            v.push((k.to_string(), x));
        }
    };
    let field = |file: &str, key: &str, sep: char| {
        h.read(file)
            .and_then(|t| t.lines().find_map(|l| l.split_once(sep).filter(|x| x.0.trim() == key).map(|x| x.1.trim().trim_matches('"').to_string())))
    };
    add("System", field("/etc/os-release", "PRETTY_NAME", '='));
    add("Kernel", h.read("/proc/sys/kernel/osrelease"));
    add("Desktop", h.var("XDG_CURRENT_DESKTOP").map(|d| format!("{d} on {}", h.var("XDG_SESSION_TYPE").unwrap_or_else(|| "unknown".into()))));
    add("Processor", field("/proc/cpuinfo", "model name", ':'));
    add(
        "Memory",
        field("/proc/meminfo", "MemTotal", ':').and_then(|m| m.split(' ').next()?.parse::<u64>().ok()).map(|k| petra_checks::size(k * 1024)),
    );
    let gpus = h
        .text(&["lspci", "-mm"])
        .unwrap_or_default()
        .lines()
        .filter(|l| l.contains("VGA compatible") || l.contains("3D controller") || l.contains("Display controller"))
        .map(|l| l.split('"').skip(3).step_by(2).take(2).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>();
    add("Graphics", Some(gpus.join("; ")));
    add(
        "NVIDIA driver",
        h.read("/proc/driver/nvidia/version").and_then(|t| t.lines().next().map(|l| l.trim_start_matches("NVRM version:").trim().to_string())),
    );
    add("SELinux", h.text(&["getenforce"]));
    add("Phosphor Doctor", Some(VERSION.into()));
    v
}

pub fn write(h: &dyn Host, scan: &Scan, for_ai: bool) -> String {
    let mut t = String::new();
    if for_ai {
        t.push_str(
            "I'm using Linux and something is wrong with my PC. Below is a report from Phosphor Doctor, a tool that reads the system's own logs. \
             Names, addresses and serial numbers were replaced by stand-ins such as [user] and [IP 1].\n\n\
             Please explain in plain English what is most likely wrong and what to do about it. I may be new to Linux. \
             Give one step at a time, say what each command does before I run it, and tell me when a step can't be undone. \
             Don't suggest switching off SELinux or the firewall. If the report doesn't show enough to be sure, say so and ask me for what you need.\n\n",
        );
    }
    t.push_str("# Phosphor Doctor report\n\n");
    for (k, v) in about(h) {
        t.push_str(&format!("- {k}: {v}\n"));
    }
    t.push_str(&format!("\n## What was found ({})\n", scan.findings.len()));
    if scan.findings.is_empty() {
        t.push_str("\nNothing.\n");
    }
    for f in &scan.findings {
        let l = match f.level {
            Level::Serious => "serious",
            Level::Problem => "problem",
            Level::Note => "note",
        };
        t.push_str(&format!("\n### {} ({l}, {})\n\n{}\n", f.title, f.id, f.what));
        if !f.evidence.is_empty() {
            // Four marks, so a log line with three can't end the block.
            t.push_str(&format!("\n````text\n{}\n````\n", f.evidence.iter().map(|e| crate::text::tame(e)).collect::<Vec<_>>().join("\n")));
        }
    }
    t.push_str("\n## What was checked\n\n");
    for c in &scan.checks {
        let (m, d) = match &c.outcome {
            Outcome::Fine(d) => ("fine", d.clone()),
            Outcome::Found(n) => ("found", format!("{n} above")),
            Outcome::Unknown(d) => ("COULD NOT CHECK", d.clone()),
            Outcome::Absent(d) => ("not here", d.clone()),
        };
        t.push_str(&format!("- {}: {m}. {d}\n", c.title));
    }
    Redactor::new(h).clean(&t)
}

pub fn file_name() -> String {
    let t = crate::text::now() as libc::time_t;
    let d = unsafe {
        let mut tm = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    format!("Doctor report {}-{:02}-{:02}.md", d.tm_year + 1900, d.tm_mon + 1, d.tm_mday)
}

#[cfg(test)]
mod tests {
    use super::*;
    use petra_checks::host::Fake;
    use petra_checks::Finding;

    #[test]
    fn names_are_gone_from_the_whole_report() {
        let h = Fake::new()
            .file("/etc/hostname", "bluebird")
            .file("/etc/passwd", "dan:x:1000:1000:Dan:/home/dan:/bin/bash")
            .file("/etc/os-release", "PRETTY_NAME=\"Rocky Linux 10.3 (Red Quartz)\"\n");
        let f =
            Finding::new("x", Level::Problem, "Drive for /home/dan is full", "w").saw("bluebird kernel: 192.168.0.9 said ``` no").saw("esc \x1b[2J");
        let s = Scan { findings: vec![f], ..Default::default() };
        for ai in [false, true] {
            let t = write(&h, &s, ai);
            assert!(!t.contains("dan") && !t.contains("bluebird") && !t.contains("192.168") && !t.contains('\x1b'), "{t}");
            assert!(t.contains("Rocky Linux 10.3"));
        }
    }
}
