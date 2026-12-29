// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! What a local AI may ask of Doctor, and what it gets back (D32 to D34). Looking is
//! answered right here. A repair always goes to the window, where a person decides.
//!
//! Everything handed over is redacted: the model behind Phosphor Local AI can run on
//! another computer, so what goes out here may leave this one.

use crate::bus::{err, ok};
use crate::history::{changes, History};
use crate::text::{tame, when};
use crate::{bus, report, runner};
use petra_checks::redact::Redactor;
use petra_checks::{scan, Finding, Host, Options, Outcome, Real, Scan};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const OFF: &str = "Phosphor Link is switched off. Only the user can switch it on: in Doctor under Settings, or with: phosphor-doctor link on";

/// An id without account names in it. Finding ids can hold a path.
fn public(r: &mut Redactor, id: &str) -> String {
    petra_checks::slug(&r.clean(id))
}

/// The finding meant by an id as it was handed out, or as Doctor itself writes it.
pub fn pick(s: &Scan, id: &str, h: &dyn Host) -> Result<Finding, String> {
    if let Some(f) = s.findings.iter().find(|f| f.id == id) {
        return Ok(f.clone());
    }
    let mut r = Redactor::new(h);
    match s.findings.iter().filter(|f| public(&mut r, &f.id) == id).collect::<Vec<_>>()[..] {
        [f] => Ok(f.clone()),
        [] => Err("No finding has that id. Use scan or findings, and copy an id from there".into()),
        _ => Err("More than one finding answers to that id. Ask the user to open Doctor".into()),
    }
}

/// Which repair, from 1. Small models often send numbers as text.
pub fn which(v: &Value) -> Result<usize, String> {
    let n = match v {
        Value::Null => Some(1),
        Value::String(s) if s.trim().is_empty() => Some(1),
        Value::String(s) => s.trim().parse().ok(),
        v => v.as_u64(),
    };
    n.filter(|n| (1..100).contains(n)).map(|n| n as usize).ok_or("fix must be a number from 1".into())
}

fn first_sentence(t: &str) -> &str {
    t.find(". ").map_or(t, |i| &t[..=i])
}

pub fn list(s: &Scan, time: Option<u64>, h: &dyn Host) -> Value {
    let mut r = Redactor::new(h);
    let mut c = |t: &str| r.clean(&tame(t));
    let findings: Vec<Value> = s
        .findings
        .iter()
        .map(|f| json!({ "id": petra_checks::slug(&c(&f.id)), "level": f.level, "title": c(&f.title), "about": c(first_sentence(&f.what)), "repairs": f.fixes.len() }))
        .collect();
    let blind: Vec<Value> = s
        .checks
        .iter()
        .filter_map(|x| if let Outcome::Unknown(w) = &x.outcome { Some(json!({ "part": x.title, "why": c(w) })) } else { None })
        .collect();
    let mut v = json!({ "findings": findings, "could_not_check": blind });
    if let Some(t) = time {
        v["looked"] = json!(when(t));
    }
    v
}

pub fn explain(f: &Finding, h: &dyn Host) -> Value {
    let mut r = Redactor::new(h);
    let mut c = |t: &str| r.clean(&tame(t));
    let from = f.evidence.len().saturating_sub(8);
    json!({
        "id": petra_checks::slug(&c(&f.id)),
        "level": f.level,
        "title": c(&f.title),
        "what": c(&f.what),
        "log_lines": f.evidence[from..].iter().map(|e| c(e).chars().take(300).collect::<String>()).collect::<Vec<_>>(),
        "repairs": f.fixes.iter().enumerate().map(|(i, x)| json!({
            "fix": i + 1, "title": c(&x.title), "changes": c(&x.changes), "command": c(&x.job.line()),
            "undo": x.job.undo_text().unwrap_or(x.job.lasting_text()),
        })).collect::<Vec<_>>(),
        "by_hand": f.by_hand.iter().map(|x| json!({ "why": c(&x.why), "command": c(&x.command) })).collect::<Vec<_>>(),
    })
}

/// What Doctor changed and what came and went, newest first.
pub fn history(h: &dyn Host) -> Value {
    let mut r = Redactor::new(h);
    let mut c = |t: &str| r.clean(&tame(t));
    let log = History::open();
    json!({
        "changes": changes().iter().take(10).map(|(x, can)| json!({ "number": x.id, "when": when(x.time), "command": c(&x.command), "worked": x.worked, "can_be_undone": can })).collect::<Vec<_>>(),
        "events": log.events.iter().rev().take(20).map(|e| json!({ "when": when(e.time), "what": e.kind, "title": c(&e.title), "repair": e.repair.as_deref().map(&mut c), "helped": e.worked })).collect::<Vec<_>>(),
    })
}

/// How a repair ended, in words a model can pass on.
pub fn outcome(d: &runner::Done, after: &Result<Option<Finding>, String>, h: &dyn Host) -> Value {
    let mut r = Redactor::new(h);
    let lines: Vec<String> = d.output.trim().lines().rev().take(12).map(|l| r.clean(&tame(l)).chars().take(300).collect()).collect();
    let (gone, say) = match after {
        _ if !d.worked => (Some(false), "The command reported an error, so this may not be repaired.".to_string()),
        Ok(None) => (Some(true), "Doctor looked again, and the problem is gone.".into()),
        Ok(Some(_)) => (Some(false), "The repair ran, but the problem is still there.".into()),
        Err(e) => (None, r.clean(e)),
    };
    let undo = changes().into_iter().find(|c| c.0.id == d.id && c.1).map(|c| c.0.id);
    json!({ "ran": true, "worked": d.worked, "problem_gone": gone, "say": say, "output": lines.into_iter().rev().collect::<Vec<_>>(), "undo_number": undo })
}

/// `phosphor-doctor call TOOL {...}`: one question, one answer. The window answers if it's
/// open; if not, looking works without it, and a repair opens it.
pub fn call(tool: &str, args: Value, linked: bool) -> Value {
    if !linked {
        return err(OFF);
    }
    let known = bus::tool_schema().as_array().is_some_and(|a| a.iter().any(|t| t["function"]["name"] == tool));
    if !known {
        return err(format!("There is no tool called {tool}"));
    }
    let wait = Duration::from_secs(if tool == "repair" { 1800 } else { 180 });
    if let Some(a) = bus::ask(tool, &args, wait) {
        return a;
    }
    let last = || History::open().last();
    match tool {
        "scan" => {
            let s = scan(&Real, &Options { online: crate::settings::Settings::load().online, denials: None }, &|_| {});
            History::open().note(&s);
            ok(list(&s, None, &Real))
        }
        "history" => ok(history(&Real)),
        _ => {
            let Some(l) = last() else { return err("Nothing has been looked at yet. Use scan first") };
            match tool {
                "findings" => ok(list(&l.scan, Some(l.time), &Real)),
                "report" => ok(json!(report::write(&Real, &l.scan, false))),
                "explain" => match pick(&l.scan, args["id"].as_str().unwrap_or(""), &Real) {
                    Ok(f) => ok(explain(&f, &Real)),
                    Err(e) => err(e),
                },
                _ => match pick(&l.scan, args["id"].as_str().unwrap_or(""), &Real) {
                    Ok(f) => repair(&f, &args, wait),
                    Err(e) => err(e),
                },
            }
        }
    }
}

/// Bring up the window and put the question there.
fn repair(f: &Finding, args: &Value, wait: Duration) -> Value {
    let n = match which(&args["fix"]) {
        Ok(n) if n <= f.fixes.len() => n,
        Ok(_) => return err("Doctor has no such repair for this. Use explain to see which ones there are"),
        Err(e) => return err(e),
    };
    let by_hand = || {
        err(format!("A person has to agree to a repair, and Doctor's window can't open here. Ask the user to run this in a terminal: phosphor-doctor fix {} {n}", f.id))
    };
    let Some(mut w) = crate::open_window() else { return by_hand() };
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(150));
        if let Some(a) = bus::ask("repair", args, wait) {
            return a;
        }
        // It ends by itself with 0 when it only woke up a window that was already open.
        if w.try_wait().is_ok_and(|s| s.is_some_and(|s| !s.success())) {
            break;
        }
    }
    by_hand()
}

#[cfg(test)]
mod tests {
    use super::*;
    use petra_checks::host::Fake;
    use petra_checks::{Job, Level};

    fn pc() -> (Fake, Scan) {
        let h = Fake::new().file("/etc/hostname", "bluebird").file("/etc/passwd", "dan:x:1000:1000:Dan:/home/dan:/bin/bash");
        let f = Finding::new(
            "selinux-label-/home/dan/web",
            Level::Problem,
            "SELinux blocked httpd from using /home/dan/web",
            "Every file has a label. This one is wrong.",
        )
        .saw("bluebird httpd: 192.168.0.9 \x1b[2J")
        .fix("Put the right label back", "Changes the label of /home/dan/web.", Job::FixLabel { path: "/home/dan/web".into() });
        (h, Scan { findings: vec![f], ..Default::default() })
    }

    #[test]
    fn nothing_private_is_handed_over() {
        let (h, s) = pc();
        for v in [list(&s, None, &h), explain(&s.findings[0], &h)] {
            let t = v.to_string();
            assert!(!t.contains("dan") && !t.contains("bluebird") && !t.contains("192.168") && !t.contains("\\u001b"), "{t}");
        }
    }

    #[test]
    fn an_id_that_was_handed_out_finds_its_way_back() {
        let (h, s) = pc();
        let id = list(&s, None, &h)["findings"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(id, "selinux-label-home-user-web");
        assert_eq!(pick(&s, &id, &h).unwrap(), s.findings[0]);
        assert_eq!(pick(&s, "selinux-label-home-dan-web", &h).unwrap(), s.findings[0]);
        assert!(pick(&s, "rm -rf /", &h).is_err());
    }

    #[test]
    fn numbers_as_models_send_them() {
        let good = [(json!(null), 1), (json!(2), 2), (json!("2"), 2), (json!(""), 1)];
        good.iter().for_each(|(v, n)| assert_eq!(which(v), Ok(*n)));
        for bad in [json!("two"), json!(0), json!(-1), json!(1.5), json!([2]), json!("1; reboot")] {
            assert!(which(&bad).is_err(), "{bad} must not quietly become repair 1");
        }
    }

    #[test]
    fn switched_off_means_off() {
        assert_eq!(call("scan", json!({}), false)["error"], OFF);
        assert_eq!(call("reboot", json!({}), true)["ok"], false);
    }
}
