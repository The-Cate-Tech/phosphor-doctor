// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Programs that crashed, memory that ran out, and a PC that went off without warning.

use super::{log, Answer, Ctx, Skip};
use crate::{Finding, Level};
use std::collections::BTreeMap;

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let k = ctx.klog()?;
    let mut out = vec![];

    let killed: Vec<String> = k
        .iter()
        .filter(|m| m.contains("Out of memory: Killed process") || m.contains("Memory cgroup out of memory: Killed process"))
        .cloned()
        .collect();
    if !killed.is_empty() {
        let names: std::collections::BTreeSet<&str> = killed.iter().filter_map(|m| m.split('(').nth(1)?.split(')').next()).collect();
        let names = names.into_iter().collect::<Vec<_>>().join(", ");
        out.push(
            Finding::new("out-of-memory", Level::Problem, "The PC ran out of memory", format!("When memory is completely full, Linux ends a program to keep the rest going. It ended: {names}. That program may have been the greedy one, or just the biggest. With large AI models or many browser tabs open, close some first."))
                .saw_all(killed.iter().rev().take(5).rev().cloned())
                .hand("See what uses the most memory now:", "ps -eo rss,comm --sort=-rss | head -n 12"),
        );
    }

    match h.run(&["coredumpctl", "list", "--json=short", "--no-pager", "--since=-7d"]) {
        // It ends with 1 when there are none, and says so. Any other complaint means it couldn't look.
        Ok(o) if !o.ok() && !o.err.trim().is_empty() && !o.err.contains("No coredumps found") => {
            if out.is_empty() {
                return Err(Skip::Unknown(format!("The list of crashes can't be read: {}", o.err.lines().next().unwrap_or("").trim())));
            }
        }
        Ok(o) => out.extend(dumps(&o.out)),
        Err(e) if out.is_empty() => return Err(Skip::Unknown(format!("coredumpctl {e}"))),
        Err(_) => {}
    }

    let boots: Vec<serde_json::Value> =
        h.run(&["journalctl", "--list-boots", "--no-pager", "-o", "json"]).ok().and_then(|o| serde_json::from_str(&o.out).ok()).unwrap_or_default();
    if boots.len() > 1 {
        if let Ok(end) = log(h, &["-b", "-1", "-n", "60"]) {
            if !end.is_empty() && !clean(&end) {
                out.push(
                    Finding::new("went-off", Level::Note, "Last time, the PC went off without shutting down", "It lost power, froze, or was switched off with the button. Once is nothing to worry about. If it keeps happening by itself, think of heat, the power supply, or memory.")
                        .saw("the log stops at:")
                        .saw_all(end.iter().rev().take(4).rev().cloned())
                        .hand("Read the last minutes before it went off:", "journalctl -b -1 -e"),
                );
            }
        }
    }
    Ok(out)
}

fn clean(end: &[String]) -> bool {
    const SIGNS: [&str; 7] = [
        "Journal stopped",
        "Reached target shutdown.target",
        "Reached target reboot.target",
        "Reached target poweroff.target",
        "System is powering down",
        "System is rebooting",
        "Shutting down.",
    ];
    end.iter().any(|m| {
        SIGNS.iter().any(|s| m.contains(s))
            || (m.starts_with("Reached target") && (m.contains("Power Off") || m.contains("Reboot") || m.contains("Shutdown")))
    })
}

fn dumps(json: &str) -> Vec<Finding> {
    let v: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    let mut by: BTreeMap<String, (usize, u64, i64)> = BTreeMap::new();
    for d in &v {
        let Some(exe) = d["exe"].as_str() else { continue };
        let e = by.entry(exe.into()).or_default();
        e.0 += 1;
        e.1 = e.1.max(d["time"].as_u64().unwrap_or(0));
        e.2 = d["sig"].as_i64().unwrap_or(0);
    }
    by.into_iter()
        .map(|(exe, (n, _, sig))| {
            let name = exe.rsplit('/').next().unwrap_or(&exe).to_string();
            let often = n >= 3;
            Finding::new(
                format!("crashed-{name}"),
                if often { Level::Problem } else { Level::Note },
                if often { format!("{name} keeps crashing") } else { format!("{name} crashed {}", if n == 1 { "once".into() } else { format!("{n} times") }) },
                format!(
                    "In the last week this program stopped by itself {}. {}",
                    if n == 1 { "once".to_string() } else { format!("{n} times") },
                    if often { "That's usually a bug in the program or one of its add-ons. Look for an update first. If you know which add-on or file sets it off, leave that out." } else { "If it isn't bothering you, there's nothing to do." }
                ),
            )
            .saw(format!("{exe}: {n} in 7 days, signal {sig}"))
            .hand("See the details, for a bug report:", format!("coredumpctl info {}", crate::jobs::quoted(std::slice::from_ref(&exe))))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn crashes() {
        let d = |n: usize| {
            dumps(&format!("[{}]", vec![r#"{"time":1798496034835134,"pid":1,"sig":6,"corefile":"present","exe":"/usr/bin/foo"}"#; n].join(",")))
        };
        assert_eq!((d(1)[0].level, d(1)[0].title.as_str()), (Level::Note, "foo crashed once"));
        assert_eq!((d(3)[0].level, d(3)[0].title.as_str()), (Level::Problem, "foo keeps crashing"));
        assert!(dumps("").is_empty());
    }

    #[test]
    fn a_list_that_cannot_be_read_is_not_empty() {
        let q = "coredumpctl list --json=short --no-pager --since=-7d";
        let h = pc().cmd(KLOG, 0, &calm());
        assert!(run(&Ctx::new(&h, &Default::default())).is_err());
        assert!(matches!(
            run(&Ctx::new(&pc().cmd(KLOG, 0, &calm()).cmd_err(q, 1, "Failed to open journal\n"), &Default::default())),
            Err(Skip::Unknown(_))
        ));
        assert!(go(run, &pc().cmd(KLOG, 0, &calm()).cmd_err(q, 1, "No coredumps found.\n")).is_empty());
    }

    #[test]
    fn memory_and_power() {
        let base = || {
            pc().cmd("coredumpctl list --json=short --no-pager --since=-7d", 1, "").cmd(
                "journalctl --list-boots --no-pager -o json",
                0,
                r#"[{"index":-1},{"index":0}]"#,
            )
        };
        let last = "journalctl --no-pager -q -o json --output-fields=MESSAGE -b -1 -n 60";
        let h = base().cmd(KLOG, 0, &lines(&["Out of memory: Killed process 4242 (llama-server) total-vm:9kB"])).cmd(
            last,
            0,
            &lines(&["Reached target reboot.target - System Reboot.", "Journal stopped"]),
        );
        let f = go(run, &h);
        assert_eq!(f.len(), 1);
        assert!(f[0].what.contains("llama-server"));
        assert_eq!(go(run, &base().cmd(KLOG, 0, &calm()).cmd(last, 0, &lines(&["CPU0: something"])))[0].id, "went-off");
    }
}
