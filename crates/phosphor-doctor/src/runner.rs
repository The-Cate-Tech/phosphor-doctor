// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Carries out a repair that a person agreed to: as root through the helper, or as you.

use crate::history::{changes, History};
use crate::text::now;
use petra_checks::checks::selinux::Denial;
use petra_checks::host::run_for;
use petra_checks::jobs::{perform, quoted, Job, Record};
use petra_checks::{scan_one, Finding, Host, Options, Outcome, Real, Scan};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const HELPER: &str = match option_env!("PHOSPHOR_DOCTOR_HELPER") {
    Some(p) => p,
    None => "/usr/libexec/phosphor-doctor-helper",
};

#[derive(Clone, Debug, Default)]
pub struct Done {
    pub worked: bool,
    pub output: String,
    pub id: String,
}

fn root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// Ask for permission and run one helper job. On a terminal the password question
/// appears right there, also without a desktop and over SSH.
fn helper(args: &[String], terminal: bool) -> Result<serde_json::Value, String> {
    match Command::new(HELPER).arg("version").stdin(Stdio::null()).output() {
        Ok(o) if String::from_utf8_lossy(&o.stdout).trim() == petra_checks::VERSION => {}
        Ok(_) => return Err("The part of Doctor that makes repairs is from another version. Reinstall it: sudo dnf reinstall phosphor-doctor".into()),
        Err(_) => {
            return Err(format!("The part of Doctor that makes repairs isn't installed ({HELPER}). Reinstall it: sudo dnf reinstall phosphor-doctor"))
        }
    }
    let with = |first: &[&str]| {
        let mut c = Command::new(first.first().copied().unwrap_or(HELPER));
        if !first.is_empty() {
            c.args(&first[1..]).arg(HELPER);
        }
        c.args(args).stdin(if terminal { Stdio::inherit() } else { Stdio::null() }).stderr(Stdio::piped()).stdout(Stdio::piped());
        c.spawn().and_then(|c| c.wait_with_output())
    };
    let mut o = if root() { with(&[]) } else { with(&["pkexec"]) };
    // polkit itself can be what's broken; then sudo asks for the same password. But a
    // wrong password or a "no" is an answer, and sudo must not get a second chance at it.
    let broken = match &o {
        Err(_) => true,
        Ok(x) => x.status.code() == Some(127) && !refused(&String::from_utf8_lossy(&x.stderr)),
    };
    if !root() && terminal && broken {
        eprintln!("The usual way to ask for permission doesn't work here, so sudo asks instead.");
        o = Command::new("sudo")
            .arg("--")
            .arg(HELPER)
            .args(args)
            .stderr(Stdio::inherit())
            .stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .spawn()
            .and_then(|c| c.wait_with_output());
    }
    let o = o.map_err(|e| format!("Asking for permission didn't work: {e}"))?;
    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
    match o.status.code() {
        Some(0) => serde_json::from_slice(&o.stdout).map_err(|_| "Doctor's helper gave an answer that can't be read".to_string()),
        Some(126) => Err("You didn't give permission, so nothing was changed.".into()),
        Some(127) if refused(&err) => Err("The password wasn't accepted, or this account isn't allowed to do that. Nothing was changed.".into()),
        Some(127) => Err("Permission couldn't be asked for, so nothing was changed. The command shown can be run in a terminal instead.".into()),
        _ => Err(err.lines().last().unwrap_or("It stopped without saying why").trim_start_matches("phosphor-doctor-helper: ").to_string()),
    }
}

/// pkexec says 127 both when permission is refused and when it couldn't ask.
fn refused(err: &str) -> bool {
    err.contains("Not authorized")
}

fn done(v: serde_json::Value) -> Done {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Done { worked: v["worked"].as_bool().unwrap_or(false), output: s("output"), id: s("id") }
}

pub fn run(job: &Job, terminal: bool) -> Result<Done, String> {
    job.valid()?;
    if job.needs_root() {
        let mut args = vec![job.name().to_string()];
        args.extend(job.args());
        return helper(&args, terminal).map(done);
    }
    let (o, before) = perform(job, &Real)?;
    let id = History::open().add_record(|id| Record {
        id,
        time: now(),
        uid: unsafe { libc::geteuid() },
        job: job.clone(),
        command: quoted(&job.command()),
        worked: o.ok(),
        before,
        undoes: None,
    });
    Ok(Done { worked: o.ok(), output: o.both(), id })
}

pub fn undo(id: &str, terminal: bool) -> Result<Done, String> {
    let all = changes();
    let (r, can) = all.iter().find(|r| r.0.id.eq_ignore_ascii_case(id)).ok_or(format!("There's no change {id} in the history."))?;
    if !can {
        return Err(format!("{} can't be undone, or already was.", r.id));
    }
    if r.id.starts_with('S') {
        return helper(&["undo".into(), r.id.clone()], terminal).map(done);
    }
    let (mut worked, mut output, mut line) = (true, String::new(), String::new());
    for s in r.undo().unwrap_or_default() {
        let argv: Vec<&str> = s.iter().map(String::as_str).collect();
        let o = run_for(&argv, Duration::from_secs(60)).map_err(|e| format!("{} {e}", s[0]))?;
        worked &= o.ok();
        output.push_str(&o.both());
        line = quoted(&s);
    }
    let id = History::open().add_record(|id| Record {
        id,
        time: now(),
        uid: unsafe { libc::geteuid() },
        job: r.job.clone(),
        command: line,
        worked,
        before: vec![],
        undoes: Some(r.id.clone()),
    });
    Ok(Done { worked, output, id })
}

/// What SELinux blocked, from the log only an administrator can read.
pub fn denials(terminal: bool) -> Result<Vec<Denial>, String> {
    let v = helper(&["read-denials".into()], terminal)?;
    serde_json::from_value(v["denials"].clone()).map_err(|e| e.to_string())
}

/// Did it help? Looks again at just that part. `None`: it's gone.
/// `Err`: can't be seen until later, and why.
pub fn look_again(f: &Finding, job: &Job, o: &Options) -> Result<Option<Finding>, String> {
    if matches!(job, Job::BuildDriver { .. }) && f.id == "nvidia-not-built" {
        return Err("The driver is built. Restart the PC to start using it.".into());
    }
    // A service can start fine and fall over a second later.
    std::thread::sleep(Duration::from_millis(match job {
        Job::RestartService { .. } | Job::RestartMyService { .. } => 2500,
        Job::RestartNetwork => 6000,
        Job::RestartSound => 3000,
        Job::SyncClock => 1500,
        _ => 300,
    }));
    if matches!(job, Job::SyncClock) {
        return Err("It's switched on. The clock is set within a few minutes, when a time server answers.".into());
    }
    // Reading the security log again would mean one more password. The switch or the
    // label itself can be seen without.
    let gone = match job {
        Job::FixLabel { path } => Real.run(&["matchpathcon", "-V", path]).ok().map(|o| o.out.contains("verified")),
        Job::AllowInSelinux { boolean } => Real.text(&["getsebool", boolean]).map(|t| t.trim_end().ends_with("on")),
        _ => None,
    };
    if let Some(gone) = gone {
        return Ok((!gone).then(|| f.clone()));
    }
    let (seen, now) = scan_one(&Real, o, &f.check).ok_or("That check doesn't exist")?;
    still(f, job, &seen.outcome, now)
}

/// Not being able to look isn't the same as gone (D20).
fn still(f: &Finding, job: &Job, seen: &Outcome, now: Vec<Finding>) -> Result<Option<Finding>, String> {
    match (now.into_iter().find(|n| n.id == f.id), seen) {
        (Some(n), _) => Ok(Some(n)),
        // This check always says so without the security log; that SELinux is on, it did see.
        (None, Outcome::Unknown(_)) if matches!(job, Job::EnforceSelinux) => Ok(None),
        (None, Outcome::Unknown(why)) => Err(format!("Doctor couldn't look again, so it can't say whether that helped. {why}")),
        (None, _) => Ok(None),
    }
}

/// A finding of an earlier scan as it is now, before anything is done about it.
pub fn refresh(old: &Finding, scan: &Scan) -> Result<(Finding, Options), String> {
    let o = Options { online: scan.online, denials: None };
    // From the security log: looking again would ask for a password just to read. The
    // helper makes sure the repair is still called for before it does anything.
    if old.check == "selinux" && scan.deep && !matches!(old.id.as_str(), "selinux-off" | "selinux-watching") {
        return Ok((old.clone(), o));
    }
    let (seen, now) = scan_one(&Real, &o, &old.check).ok_or("That check doesn't exist any more")?;
    match (now.into_iter().find(|f| f.id == old.id), seen.outcome) {
        (Some(f), _) => Ok((f, o)),
        (None, Outcome::Unknown(why)) => Err(format!("Doctor can't look at \u{201c}{}\u{201d} right now. {why}", old.title)),
        (None, _) => Err(format!("\u{201c}{}\u{201d} is no longer there. Nothing to repair.", old.title)),
    }
}

/// For the history: helped, didn't, or couldn't be seen.
pub fn helped(worked: bool, after: &Result<Option<Finding>, String>) -> Option<bool> {
    match after {
        _ if !worked => Some(false),
        Ok(left) => Some(left.is_none()),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use petra_checks::Level;

    #[test]
    fn not_seeing_it_is_not_the_same_as_gone() {
        let f = Finding::new("no-way-out", Level::Problem, "t", "w");
        let blind = Outcome::Unknown("The ip command didn't answer".into());
        let fine = Outcome::Fine(String::new());
        assert!(still(&f, &Job::RestartNetwork, &blind, vec![]).is_err());
        assert_eq!(still(&f, &Job::EnforceSelinux, &blind, vec![]), Ok(None));
        assert_eq!(still(&f, &Job::RestartNetwork, &fine, vec![]), Ok(None));
        assert_eq!(still(&f, &Job::RestartNetwork, &fine, vec![f.clone()]), Ok(Some(f.clone())));
        assert_eq!((helped(true, &Err("x".into())), helped(false, &Ok(None)), helped(true, &Ok(None))), (None, Some(false), Some(true)));
    }

    #[test]
    fn a_refusal_is_not_a_breakdown() {
        assert!(super::refused("Error executing command as another user: Not authorized\n\nThis incident has been reported."));
        assert!(!super::refused("Error executing command as another user: No authentication agent found."));
        assert!(!super::refused("Error getting authority: Error initializing authority: Could not connect: No such file or directory"));
    }
}
