// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The checks. Each one looks at a single part of the PC and only reads.

pub mod clock;
pub mod crashes;
pub mod disk;
pub mod hardware;
pub mod home;
pub mod kernel;
pub mod network;
pub mod nvidia;
pub mod packages;
pub mod selinux;
pub mod services;
pub mod sound;
pub mod storage;

use crate::host::Host;
use crate::{Checked, Finding, Level, Options, Outcome, Scan};
use std::sync::OnceLock;

pub struct Ctx<'a> {
    pub h: &'a dyn Host,
    pub o: &'a Options,
    klog: OnceLock<Result<Vec<String>, String>>,
}

/// Why a check has nothing to report.
pub enum Skip {
    Unknown(String),
    Absent(String),
}

pub type Answer = Result<Vec<Finding>, Skip>;

pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    /// Said when it looked and found nothing.
    pub fine: &'static str,
    run: fn(&Ctx) -> Answer,
}

pub const CHECKS: [Check; 13] = [
    Check { id: "services", title: "Background services", fine: "None have failed", run: services::run },
    Check { id: "space", title: "Free space", fine: "Every drive has room", run: disk::run },
    Check { id: "start", title: "Starting up", fine: "The newest kernel is running and its files are whole", run: kernel::run },
    Check { id: "drives", title: "Drives", fine: "All there, no errors logged", run: storage::run },
    Check { id: "graphics", title: "NVIDIA graphics", fine: "The driver is running", run: nvidia::run },
    Check { id: "sound", title: "Sound", fine: "A speaker is ready and not muted", run: sound::run },
    Check { id: "network", title: "Network", fine: "Connected, and names can be looked up", run: network::run },
    Check { id: "software", title: "Software and updates", fine: "The package list and sources are in order", run: packages::run },
    Check { id: "selinux", title: "SELinux", fine: "Protecting, and it has blocked nothing since the last start", run: selinux::run },
    Check { id: "hardware", title: "Hardware messages", fine: "The kernel reports no faults", run: hardware::run },
    Check { id: "crashes", title: "Crashes", fine: "None in the last week", run: crashes::run },
    Check { id: "clock", title: "Clock", fine: "Set from the internet", run: clock::run },
    Check { id: "home", title: "Your files", fine: "You own your own settings", run: home::run },
];

impl<'a> Ctx<'a> {
    pub fn new(h: &'a dyn Host, o: &'a Options) -> Ctx<'a> {
        Ctx { h, o, klog: OnceLock::new() }
    }

    /// The kernel's messages since the last start.
    pub fn klog(&self) -> Result<&[String], Skip> {
        self.klog
            .get_or_init(|| match log(self.h, &["-k", "-b"]) {
                // A running kernel has always said something. Silence means there's no log, not that all is well.
                Ok(l) if l.is_empty() => Err("The system's log has nothing from the kernel, so there's nothing to go by.".into()),
                l => l,
            })
            .as_deref()
            .map_err(|e| Skip::Unknown(e.clone()))
    }
}

/// Messages from the system's log, oldest first. Errors when this user may only see their own.
pub fn log(h: &dyn Host, which: &[&str]) -> Result<Vec<String>, String> {
    let mut argv = vec!["journalctl", "--no-pager", "-q", "-o", "json", "--output-fields=MESSAGE"];
    argv.extend(which);
    if h.uid() != 0 && !may_read_log(h) {
        return Err("Your account can't read the system's log. An administrator's can.".into());
    }
    match h.run(&argv) {
        Ok(o) if o.ok() || !o.out.is_empty() => Ok(o.out.lines().filter_map(message).collect()),
        // journalctl ends with 1 when it simply has no matching lines.
        Ok(o) if o.err.trim().is_empty() => Ok(vec![]),
        Ok(o) => Err(format!("The system's log can't be read: {}", o.err.lines().next().unwrap_or("").trim())),
        Err(e) => Err(format!("journalctl {e}")),
    }
}

/// Members of these groups may read it; journalctl only hints at that on a terminal.
fn may_read_log(h: &dyn Host) -> bool {
    h.text(&["id", "-Gn"]).is_none_or(|g| g.split_whitespace().any(|g| matches!(g, "wheel" | "adm" | "systemd-journal" | "root")))
}

fn message(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    match &v["MESSAGE"] {
        serde_json::Value::String(s) => Some(s.clone()),
        // Text with odd bytes arrives as numbers.
        serde_json::Value::Array(a) => {
            Some(String::from_utf8_lossy(&a.iter().filter_map(|n| n.as_u64().map(|n| n as u8)).collect::<Vec<_>>()).into_owned())
        }
        _ => None,
    }
}

fn one(c: &Check, ctx: &Ctx) -> (Checked, Vec<Finding>) {
    // A mistake in one check must not take the others with it.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (c.run)(ctx)));
    let (outcome, found) = match r {
        Ok(Ok(f)) if f.is_empty() => (Outcome::Fine(c.fine.into()), f),
        Ok(Ok(f)) => (Outcome::Found(f.len()), f),
        Ok(Err(Skip::Unknown(w))) => (Outcome::Unknown(w), vec![]),
        Ok(Err(Skip::Absent(w))) => (Outcome::Absent(w), vec![]),
        Err(_) => (Outcome::Unknown("This check stopped with a mistake of Doctor's own. Please report it.".into()), vec![]),
    };
    let mut found: Vec<Finding> = found.into_iter().map(|f| Finding { check: c.id.into(), ..f }).collect();
    name_apart(&mut found);
    (Checked { id: c.id.into(), title: c.title.into(), outcome }, found)
}

/// Run every check side by side. `done` hears about each as it finishes.
pub fn scan(h: &dyn Host, o: &Options, done: &(dyn Fn(&Checked) + Sync)) -> Scan {
    let ctx = Ctx::new(h, o);
    let results: Vec<_> = std::thread::scope(|s| {
        let t: Vec<_> = CHECKS
            .iter()
            .map(|c| {
                let ctx = &ctx;
                s.spawn(move || {
                    let r = one(c, ctx);
                    done(&r.0);
                    r
                })
            })
            .collect();
        t.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    let mut scan = Scan { online: o.online, deep: o.denials.is_some(), ..Default::default() };
    for (c, f) in results {
        scan.checks.push(c);
        scan.findings.extend(f);
    }
    hold_restart(&mut scan.findings);
    scan.findings.sort_by_key(|f| f.level);
    scan
}

/// Two findings must never answer to the same name. Done per check, so that looking
/// again at one check gives the same names as a full scan.
fn name_apart(found: &mut [Finding]) {
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    for f in found {
        let n = seen.entry(f.id.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            f.id = format!("{}-{n}", f.id);
        }
    }
}

const REBOOT: &str = "systemctl reboot";

/// The checks whose findings can make the next start go wrong.
const RISKS: [&str; 3] = ["start", "drives", "graphics"];

/// Never offer a restart next to a finding that says the next start may go wrong.
fn hold_restart(all: &mut [Finding]) {
    let risk = all
        .iter()
        .find(|f| {
            f.level == Level::Serious
                && (f.id == "nvidia-next-kernel" || f.id == "fstab-mistake" || f.id.starts_with("start-file-") || f.id.starts_with("drive-missing-"))
        })
        .map(|f| f.title.clone());
    let Some(risk) = risk else { return };
    for f in all.iter_mut().filter(|f| f.by_hand.iter().any(|h| h.command == REBOOT)) {
        f.by_hand.retain(|h| h.command != REBOOT);
        f.what = format!("{} Don't restart yet: first take care of \u{201c}{risk}\u{201d}.", f.what.trim_end_matches(" Restarting puts it right."));
    }
}

pub fn scan_one(h: &dyn Host, o: &Options, id: &str) -> Option<(Checked, Vec<Finding>)> {
    let ctx = Ctx::new(h, o);
    let (seen, mut found) = one(CHECKS.iter().find(|c| c.id == id)?, &ctx);
    // A restart is only safe advice after looking at what could spoil the next start (D29).
    if found.iter().any(|f| f.by_hand.iter().any(|h| h.command == REBOOT)) {
        for c in CHECKS.iter().filter(|c| c.id != id && RISKS.contains(&c.id)) {
            found.extend(one(c, &ctx).1);
        }
        hold_restart(&mut found);
        found.retain(|f| f.check == id);
    }
    Some((seen, found))
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use crate::host::Fake;

    pub fn go(run: fn(&Ctx) -> Answer, h: &Fake) -> Vec<Finding> {
        let o = Options::default();
        match run(&Ctx::new(h, &o)) {
            Ok(f) => f,
            Err(Skip::Unknown(e)) => panic!("couldn't look: {e}"),
            Err(Skip::Absent(e)) => panic!("not there: {e}"),
        }
    }
    pub fn lines(l: &[&str]) -> String {
        l.iter().map(|m| serde_json::json!({ "MESSAGE": m }).to_string() + "\n").collect()
    }
    pub const KLOG: &str = "journalctl --no-pager -q -o json --output-fields=MESSAGE -k -b";
    /// A kernel log in which nothing is wrong.
    pub fn calm() -> String {
        lines(&["Linux version 6.12.0"])
    }
    pub fn pc() -> Fake {
        Fake::new().cmd("id -Gn", 0, "dan wheel\n")
    }

    #[test]
    fn an_empty_pc_never_looks_healthy() {
        // Nothing can be read: no check may claim that all is well.
        let s = scan(&Fake::new(), &Options::default(), &|_| {});
        for c in &s.checks {
            assert!(!matches!(c.outcome, Outcome::Fine(_)), "{} says fine without looking", c.id);
        }
        assert_eq!(s.checks.len(), CHECKS.len());
    }

    #[test]
    fn no_restart_into_a_black_screen() {
        let restart = Finding::new("restart-waiting", Level::Note, "R", "A newer kernel is installed.").hand("Now:", "systemctl reboot");
        let mut alone = [restart.clone()];
        hold_restart(&mut alone);
        assert_eq!(alone[0], restart);
        let mut both = [restart, Finding::new("nvidia-next-kernel", Level::Serious, "Black", "b")];
        hold_restart(&mut both);
        assert!(both[0].by_hand.is_empty() && both[0].what.contains("Don't restart yet"));
    }

    #[test]
    fn looking_at_one_part_says_the_same_as_a_full_scan() {
        let k = ["6.12.0-1.el10.x86_64", "6.12.0-2.el10.x86_64"];
        // A newer kernel waits, and a drive that fstab needs twice over isn't there.
        let h = pc()
            .cmd(KLOG, 0, &calm())
            .file("/proc/sys/kernel/osrelease", k[0])
            .file(&format!("/lib/modules/{}/vmlinuz", k[0]), "")
            .file(&format!("/lib/modules/{}/vmlinuz", k[1]), "")
            .file("/dev/disk/by-uuid/AAAA", "")
            .file("/etc/fstab", "UUID=B none swap sw 0 0\nUUID=C none swap sw 0 0\n");
        let o = Options::default();
        let all = scan(&h, &o, &|_| {});
        for id in ["start", "drives"] {
            let mut full: Vec<_> = all.findings.iter().filter(|f| f.check == id).cloned().collect();
            let mut one = scan_one(&h, &o, id).unwrap().1;
            full.sort_by(|a, b| a.id.cmp(&b.id));
            one.sort_by(|a, b| a.id.cmp(&b.id));
            assert!(!one.is_empty());
            assert_eq!(one, full);
        }
        let start = scan_one(&h, &o, "start").unwrap().1;
        assert!(start[0].by_hand.is_empty() && start[0].what.contains("Don't restart yet"));
    }

    #[test]
    fn no_log_is_not_good_news() {
        let s = scan(&pc().cmd(KLOG, 0, ""), &Options::default(), &|_| {});
        for id in ["hardware", "crashes"] {
            assert!(s.checks.iter().any(|c| c.id == id && matches!(c.outcome, Outcome::Unknown(_))), "{id}");
        }
    }

    #[test]
    fn a_stranger_to_the_log_is_told_so() {
        let h = Fake::new().cmd("id -Gn", 0, "mia\n").cmd(KLOG, 0, "");
        assert!(log(&h, &["-k", "-b"]).is_err());
    }
}
