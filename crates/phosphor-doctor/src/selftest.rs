// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! `--selftest`: does this copy work here? Changes nothing on the PC, needs no network.

use petra_checks::host::Fake;
use petra_checks::jobs::{Job, ROOT_JOBS};
use petra_checks::redact::Redactor;
use petra_checks::{scan, Finding, Level, Options, Outcome, Real, CHECKS};

pub fn run() -> i32 {
    let mut bad = 0;
    let mut say = |name: &str, ok: bool| {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
        bad += i32::from(!ok);
    };
    let s = scan(&Real, &Options::default(), &|_| {});
    say(&format!("all {} checks ran on this PC", CHECKS.len()), s.checks.len() == CHECKS.len());
    say("no check stopped with a mistake", !s.checks.iter().any(|c| matches!(&c.outcome, Outcome::Unknown(w) if w.contains("mistake of Doctor"))));
    let nothing = scan(&Fake::new(), &Options::default(), &|_| {});
    say("a PC that can't be read is never called fine", !nothing.checks.iter().any(|c| matches!(c.outcome, Outcome::Fine(_))));
    say(
        "every repair on offer is one the helper accepts",
        s.findings.iter().flat_map(|f| &f.fixes).all(|x| !x.job.needs_root() || Job::parse(x.job.name(), &x.job.args()).as_ref() == Ok(&x.job)),
    );
    say(
        "the helper refuses what it doesn't know",
        Job::parse("reboot", &[]).is_err() && Job::parse("restart-service", &["-x".into()]).is_err() && ROOT_JOBS.len() == 13,
    );
    let h = Fake::new().file("/etc/hostname", "bluebird").file("/etc/passwd", "dan:x:1000:1000::/home/dan:/bin/sh");
    let t = Redactor::new(&h).clean("bluebird dan 192.168.7.7 3c:7c:3f:1e:22:9a");
    say("reports lose names and addresses", t == "[computer] [user] [IP 1] [MAC 1]");
    let f = Finding::new("a B/c", Level::Note, "t", "w");
    say("findings survive being saved", serde_json::to_string(&f).ok().and_then(|t| serde_json::from_str::<Finding>(&t).ok()) == Some(f));
    println!("{}", if bad == 0 { "Everything works." } else { "Something doesn't work here." });
    i32::from(bad > 0)
}
