// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! A wrong clock breaks secure websites, updates and logins, and never says so.

use super::{Answer, Ctx, Skip};
use crate::{Finding, Job, Level};

/// Nothing built after this can run before it.
const BUILT: u64 = 1_798_400_000; // December 2026

pub fn run(ctx: &Ctx) -> Answer {
    let t = ctx.h.text(&["timedatectl", "show"]).ok_or(Skip::Unknown("timedatectl didn't answer".into()))?;
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Ok(judge(get("NTP"), get("CanNTP"), get("NTPSynchronized"), get("TimeUSec"), now, uptime(ctx)))
}

fn uptime(ctx: &Ctx) -> u64 {
    ctx.h.read("/proc/uptime").and_then(|u| u.split('.').next()?.parse().ok()).unwrap_or(0)
}

fn judge(ntp: &str, can: &str, synced: &str, shown: &str, now: u64, up: u64) -> Vec<Finding> {
    let wrong = now < BUILT;
    if synced == "yes" && !wrong {
        return vec![];
    }
    // chrony needs a few minutes after a start.
    if ntp == "yes" && !wrong && up < 900 {
        return vec![];
    }
    let f = if wrong {
        Finding::new("clock-wrong", Level::Problem, "The clock is wrong", "It shows a date in the past. Secure websites and updates refuse to work when the date is far off. If this comes back every time the PC has been unplugged, the small battery on its mainboard is empty.")
    } else if ntp != "yes" {
        Finding::new("clock-by-hand", Level::Note, "Nothing keeps the clock right", "The clock isn't being set from the internet, so it slowly drifts. When it's a few minutes off, secure websites, logins and updates start to fail in confusing ways.")
    } else {
        Finding::new("clock-not-synced", Level::Note, "The clock hasn't been checked since the last start", "It should be set from the internet but no time server has answered. That's normal without internet. If you are online, a firewall may be blocking it.")
            .hand("See which time servers it tries:", "chronyc sources")
    }
    .saw(format!("now: {shown}"))
    .saw(format!("set from the internet: {}, confirmed: {synced}", if ntp == "yes" { "on" } else { "off" }));
    vec![if can == "no" {
        f.hand(
            "The program that does this isn't installed. This installs and starts it:",
            "sudo dnf install chrony && sudo systemctl enable --now chronyd",
        )
    } else if ntp != "yes" {
        f.fix("Set the clock from the internet", "Turns on time servers, now and after every restart. The clock may jump once.", Job::SyncClock)
    } else {
        f
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock() {
        let ids = |ntp, can, s, now, up| judge(ntp, can, s, "", now, up).iter().map(|f| (f.id.clone(), f.fixes.len())).collect::<Vec<_>>();
        assert!(ids("yes", "yes", "yes", BUILT + 9, 5000).is_empty());
        assert!(ids("yes", "yes", "no", BUILT + 9, 60).is_empty());
        assert_eq!(ids("no", "yes", "no", BUILT + 9, 60), [("clock-by-hand".into(), 1)]);
        assert_eq!(ids("no", "no", "no", BUILT + 9, 60), [("clock-by-hand".into(), 0)]);
        assert_eq!(ids("no", "yes", "no", 1_000, 60), [("clock-wrong".into(), 1)]);
    }
}
