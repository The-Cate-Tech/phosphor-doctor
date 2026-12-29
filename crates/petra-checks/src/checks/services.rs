// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Services that systemd started and that failed.

use super::{log, Answer, Ctx, Skip};
use crate::jobs::quoted;
use crate::{Finding, Job, Level};
use std::collections::HashMap;

/// Unit, name people know, what stops working, and whether it matters.
const KNOWN: [(&str, &str, &str, Level); 32] = [
    (
        "fwupd-refresh.service",
        "The search for firmware updates",
        "Usually it only means the internet was away for a moment. It tries again by itself.",
        Level::Note,
    ),
    (
        "systemd-networkd-wait-online.service",
        "Waiting for the network at startup",
        "Starting up took longer because the network wasn't ready. Nothing is broken by it.",
        Level::Note,
    ),
    ("NetworkManager.service", "Networking", "Wi-Fi and wired connections don't work.", Level::Serious),
    ("gdm.service", "The login screen", "The desktop doesn't start.", Level::Serious),
    ("systemd-logind.service", "Logging in", "Logging in, sleep and the power button may not work.", Level::Serious),
    ("firewalld.service", "The firewall", "Nothing filters connections coming in from the network.", Level::Problem),
    ("cups.service", "Printing", "Nothing prints.", Level::Problem),
    ("bluetooth.service", "Bluetooth", "Bluetooth headphones, mice and keyboards don't connect.", Level::Problem),
    ("sshd.service", "Remote login (SSH)", "Nobody can log in to this PC over the network.", Level::Problem),
    ("smb.service", "Windows file sharing (Samba)", "Shared folders can't be reached from other computers.", Level::Problem),
    ("nmb.service", "Windows network names (Samba)", "Older computers may not find this one by its name.", Level::Note),
    ("nfs-server.service", "File sharing (NFS)", "Shared folders can't be reached from other computers.", Level::Problem),
    ("httpd.service", "The web server (Apache)", "Web pages from this PC don't load.", Level::Problem),
    ("nginx.service", "The web server (nginx)", "Web pages from this PC don't load.", Level::Problem),
    ("jellyfin.service", "Jellyfin", "Your films and music can't be streamed.", Level::Problem),
    ("tailscaled.service", "Tailscale", "Your other devices can't reach this PC through Tailscale.", Level::Problem),
    ("docker.service", "Docker", "Containers don't run.", Level::Problem),
    ("libvirtd.service", "Virtual machines", "Virtual machines don't start.", Level::Problem),
    ("chronyd.service", "Setting the clock", "The clock slowly drifts, and in time secure websites stop working.", Level::Problem),
    ("auditd.service", "The security log", "SELinux still protects, but what it blocks isn't written down.", Level::Problem),
    ("polkit.service", "Asking for permission", "Password windows don't appear, so apps can't make system changes.", Level::Serious),
    ("dkms.service", "Building extra drivers", "Drivers such as NVIDIA's may be missing after a kernel update.", Level::Problem),
    ("akmods.service", "Building extra drivers", "Drivers such as NVIDIA's may be missing after a kernel update.", Level::Problem),
    ("systemd-modules-load.service", "Loading drivers at startup", "A driver named in /etc/modules-load.d couldn't be loaded.", Level::Problem),
    ("firstboot-graphical.service", "First-time setup", "Only matters on a new installation.", Level::Note),
    (
        "dnf-makecache.service",
        "The search for updates",
        "Usually it only means the internet was away for a moment. It tries again by itself.",
        Level::Note,
    ),
    (
        "NetworkManager-wait-online.service",
        "Waiting for the network at startup",
        "Starting up took longer because the network wasn't ready. Nothing is broken by it.",
        Level::Note,
    ),
    ("kdump.service", "Saving kernel crash reports", "Only matters to people who study kernel crashes.", Level::Note),
    ("mcelog.service", "Logging hardware errors", "Not needed on most PCs.", Level::Note),
    ("setroubleshootd.service", "SELinux explanations", "SELinux still protects; only its pop-up explanations are missing.", Level::Note),
    ("fwupd.service", "Firmware updates", "Updates for the PC's built-in software can't be looked for.", Level::Note),
    ("packagekit.service", "Software (the app store)", "GNOME Software can't look for updates.", Level::Problem),
];

struct Unit {
    name: String,
    mine: bool,
    show: HashMap<String, String>,
}

fn failed(ctx: &Ctx, mine: bool) -> Result<Vec<Unit>, String> {
    let sys: &[&str] = if mine { &["systemctl", "--user"] } else { &["systemctl"] };
    let run = |more: &[&str]| ctx.h.run(&[sys, more].concat());
    let o = run(&["list-units", "--failed", "--all", "--no-pager", "--output=json"]).map_err(|e| format!("systemctl {e}"))?;
    let v: Vec<serde_json::Value> =
        serde_json::from_str(&o.out).map_err(|_| format!("systemctl couldn't say: {}", o.err.lines().next().unwrap_or("no answer")))?;
    let mut units = vec![];
    for name in v.iter().filter_map(|u| u["unit"].as_str()) {
        let s = run(&["show", "--no-pager", "-p", "Description,Result,ExecMainCode,ExecMainStatus,ExecStart,FragmentPath,Where,What", "--", name]);
        let show = s.map(|o| o.out).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
        units.push(Unit { name: name.into(), mine, show });
    }
    Ok(units)
}

pub fn run(ctx: &Ctx) -> Answer {
    let mut units = failed(ctx, false).map_err(Skip::Unknown)?;
    // Over SSH or as root there may be no session of your own; that isn't a fault.
    units.extend(failed(ctx, true).unwrap_or_default());
    Ok(units.into_iter().map(|u| describe(ctx, u)).collect())
}

fn describe(ctx: &Ctx, u: Unit) -> Finding {
    let get = |k: &str| u.show.get(k).map(String::as_str).unwrap_or("");
    let short = u.name.trim_end_matches(".service");
    let known = KNOWN.iter().find(|k| k.0 == u.name);
    let desc = Some(get("Description")).filter(|d| !d.is_empty() && *d != u.name).unwrap_or(short);
    let exe = get("ExecStart").split("path=").nth(1).and_then(|p| p.split(' ').next()).unwrap_or("").to_string();
    let (code, status, result) = (get("ExecMainCode"), get("ExecMainStatus"), get("Result"));
    let own_file = get("FragmentPath").starts_with("/etc/systemd/system/") || u.mine;

    // Restarting can't help when the reason is in the file that describes the service.
    let (why, restart) = match (result, code, status) {
        ("exit-code", _, "203") if !exe.is_empty() && !ctx.h.exists(&exe) => (format!("The program it starts, {exe}, isn't on this PC. It was removed, moved, or its name is misspelled."), false),
        ("exit-code", _, "203") => (format!("The system wasn't able to start its program{}. Often it isn't marked as a program, or SELinux blocks it because it's in a home folder.", if exe.is_empty() { String::new() } else { format!(", {exe}") }), false),
        ("exit-code", _, "200") => ("The folder it should work in doesn't exist.".into(), false),
        ("exit-code", _, "217") => ("The user account it should run as doesn't exist.".into(), false),
        ("exit-code", _, "226") => ("A folder it needs doesn't exist, so its protected space couldn't be set up.".into(), false),
        ("timeout", ..) => ("It took too long to start, and the system gave up on it.".into(), true),
        ("oom-kill", ..) => ("The PC ran out of memory and stopped it.".into(), true),
        ("core-dump" | "signal", ..) => ("Its program crashed.".into(), true),
        ("watchdog", ..) => ("It stopped answering, and the system ended it.".into(), true),
        ("start-limit-hit", ..) => ("It failed several times in a row, so the system stopped trying.".into(), true),
        ("dependency", ..) => ("Something it needs didn't start.".into(), true),
        ("exit-code", _, s) if !s.is_empty() && s != "0" => (format!("Its program stopped with error {s}. The lines below are the last thing it said."), true),
        _ => ("The system doesn't say why. The lines below are the last thing it logged.".into(), true),
    };

    let which = if u.mine { "--user-unit" } else { "-u" };
    let said = log(ctx.h, &["-b", which, &u.name, "-n", "8"]).unwrap_or_default();
    // Names of mounts have backslashes in them, which a terminal would swallow.
    let typed = quoted(std::slice::from_ref(&u.name));
    let show_cmd = format!("{}journalctl -b {} {typed} -n 50", if u.mine { "" } else { "sudo " }, which);
    let mount = u.name.ends_with(".mount");
    let id = format!("{}-{short}", if u.mine { "my-service" } else { "service" });

    let mut f = if mount {
        Finding::new(
            id,
            Level::Problem,
            format!("The drive for {} isn't attached", get("Where")),
            format!("At startup the system tried to attach a drive or share at {} and couldn't. The files on it can't be seen until it is. Check that it's plugged in and switched on.", get("Where")),
        )
        .saw(if get("What").is_empty() { String::new() } else { format!("wanted: {}", get("What")) })
    } else {
        let (name, effect, level) = match known {
            Some(k) => (k.1.to_string(), k.2, k.3),
            None if u.mine => (desc.to_string(), "It belongs to your desktop session, not the whole PC.", Level::Note),
            None => (desc.to_string(), "It's a program that works in the background. Whatever depends on it doesn't work right now.", Level::Problem),
        };
        Finding::new(id, level, format!("{name} has {}", if known.is_some() { "stopped working" } else { "failed" }), format!("{effect} {why}"))
    };
    f = f.saw(format!(
        "{} failed ({}{})",
        u.name,
        if result.is_empty() { "no reason given" } else { result },
        if status.is_empty() || status == "0" { String::new() } else { format!(", status {status}") }
    ));
    f = f.saw_all(said);
    if restart {
        let job = if u.mine { Job::RestartMyService { unit: u.name.clone() } } else { Job::RestartService { unit: u.name.clone() } };
        if job.valid().is_ok() {
            let title = if mount { "Try to attach it again" } else { "Start it again" };
            f = f.fix(title, format!("Stops {short} if any of it is still running and starts it fresh. No settings or files change. If the cause is still there, it fails again and Doctor tells you."), job);
        }
    } else if own_file {
        f = f.hand(
            "Its settings need correcting. This opens them in an editor:",
            format!("{}systemctl {}edit --full {typed}", if u.mine { "" } else { "sudo " }, if u.mine { "--user " } else { "" }),
        );
    } else if !get("FragmentPath").is_empty() {
        f = f.hand(
            "See which package it came from. Reinstalling that usually repairs it:",
            format!("rpm -qf {}", quoted(&[get("FragmentPath").to_string()])),
        );
    }
    f.hand("Read more of what it said:", show_cmd)
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    fn with(name: &str, show: &str) -> Fake {
        pc().cmd(
            "systemctl list-units --failed --all --no-pager --output=json",
            0,
            &format!(r#"[{{"unit":"{name}","load":"loaded","active":"failed"}}]"#),
        )
        .cmd(
            &format!("systemctl show --no-pager -p Description,Result,ExecMainCode,ExecMainStatus,ExecStart,FragmentPath,Where,What -- {name}"),
            0,
            show,
        )
        .cmd(&format!("journalctl --no-pager -q -o json --output-fields=MESSAGE -b -u {name} -n 8"), 0, &lines(&["cannot open config file"]))
    }

    #[test]
    fn a_service_that_can_be_restarted() {
        let f = go(run, &with("cups.service", "Description=CUPS Scheduler\nResult=exit-code\nExecMainCode=1\nExecMainStatus=1\n"));
        assert_eq!(f[0].id, "service-cups");
        assert!(f[0].title.starts_with("Printing"));
        assert_eq!(f[0].fixes[0].job, Job::RestartService { unit: "cups.service".into() });
        assert!(f[0].evidence.iter().any(|e| e == "cannot open config file"));
    }

    #[test]
    fn no_restart_when_the_program_is_gone() {
        let f = go(run, &with("a.service", "Result=exit-code\nExecMainCode=1\nExecMainStatus=203\nExecStart={ path=/usr/bin/nope ; argv[]=/usr/bin/nope ; }\nFragmentPath=/etc/systemd/system/a.service\n"));
        assert!(f[0].fixes.is_empty());
        assert!(f[0].what.contains("/usr/bin/nope") && f[0].what.contains("isn't on this PC"));
        assert!(f[0].by_hand[0].command.contains("edit --full a.service"));
    }

    #[test]
    fn commands_to_copy_survive_a_terminal() {
        let show = "Result=exit-code\nExecMainCode=1\nExecMainStatus=203\nExecStart={ path=/nope ; }\nFragmentPath=\n";
        let f = go(run, &with(r"mnt-my\\x2dfilms.mount", "").cmd("x", 0, ""));
        assert!(f[0].by_hand.last().unwrap().command.contains(r"'mnt-my\x2dfilms.mount'"), "{:?}", f[0].by_hand);
        let f = go(run, &with("run-r1.service", show));
        assert!(f[0].by_hand.iter().all(|h| h.command.trim_end() != "rpm -qf"));
    }

    #[test]
    fn none_failed() {
        assert!(go(run, &pc().cmd("systemctl list-units --failed --all --no-pager --output=json", 0, "[]")).is_empty());
    }
}
