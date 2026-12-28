// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The list of installed software, and the places it comes from.

use super::{log, Answer, Ctx, Skip};
use crate::host::Host;
use crate::{Finding, Job, Level};
use std::collections::BTreeMap;

const RPMDB: &str = "/usr/lib/sysimage/rpm";
const REPOS: &str = "/etc/yum.repos.d";

#[derive(Clone, Debug, PartialEq)]
pub struct Repo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub file: String,
    keys: Vec<String>,
    unchecked: bool,
}

/// Every software source on this PC.
pub fn repos(h: &dyn Host) -> Vec<Repo> {
    let mut out: Vec<Repo> = vec![];
    for name in h.list(REPOS).unwrap_or_default().into_iter().filter(|n| n.ends_with(".repo")) {
        let file = format!("{REPOS}/{name}");
        let Some(text) = h.read(&file) else { continue };
        let mut key = String::new();
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with(['#', ';']) || t.is_empty() {
                continue;
            }
            if let Some(id) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                key.clear();
                out.push(Repo { id: id.into(), name: id.into(), enabled: true, file: file.clone(), keys: vec![], unchecked: false });
                continue;
            }
            let Some(r) = out.last_mut().filter(|r| r.file == file) else { continue };
            // An indented line goes on with the setting above it.
            let value = if line.starts_with([' ', '\t']) {
                t
            } else {
                let Some((k, v)) = t.split_once('=') else { continue };
                key = k.trim().to_lowercase();
                v.trim()
            };
            let no = matches!(value.to_lowercase().as_str(), "0" | "no" | "false" | "off");
            match key.as_str() {
                "name" => r.name = value.into(),
                "enabled" => r.enabled = !no,
                "gpgcheck" => r.unchecked = no,
                "gpgkey" => r.keys.extend(value.split([' ', ',']).filter(|k| !k.is_empty()).map(String::from)),
                _ => {}
            }
        }
    }
    // `dnf config-manager` can keep its changes apart from the file.
    for n in h.list("/etc/dnf/repos.override.d").unwrap_or_default() {
        let mut id = String::new();
        for t in h.read(&format!("/etc/dnf/repos.override.d/{n}")).unwrap_or_default().lines().map(str::trim) {
            if let Some(i) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                id = i.into();
            } else if let Some((k, v)) = t.split_once('=').filter(|x| x.0.trim() == "enabled") {
                let _ = k;
                out.iter_mut().filter(|r| r.id == id).for_each(|r| r.enabled = v.trim() == "1");
            }
        }
    }
    out
}

fn off(f: Finding, r: &Repo) -> Finding {
    f.fix(
        format!("Switch off {}", r.name),
        format!(
            "Stops looking for software in {}. What you installed from it stays and keeps working, but gets no updates until you switch it on again.",
            r.name
        ),
        Job::DisableRepo { repo: r.id.clone() },
    )
}

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let mut out = vec![];
    let o = h.run(&["rpm", "-qa", "--qf", "%{NAME}\t%{ARCH}\t%{VERSION}-%{RELEASE}\n"]).map_err(|e| Skip::Unknown(format!("rpm {e}")))?;
    let trouble: Vec<String> = o.err.lines().filter(|l| l.starts_with("error:")).map(String::from).collect();
    let count = o.out.lines().count();
    // Even the smallest Rocky has well over a hundred.
    let empty = o.ok() && trouble.is_empty() && count < 20;
    if !trouble.is_empty() || !o.ok() || empty {
        let mut f = Finding::new(
            "package-list-damaged",
            Level::Serious,
            if empty { "The list of installed software is nearly empty" } else { "The list of installed software is damaged" },
            "Rocky keeps a list of everything that's installed, and it's no longer right. Your files and apps aren't touched by this, but don't install, update or remove anything until it's repaired. Go slowly here and make a copy first: the usual repair can also leave the list empty.",
        )
        .saw_all(trouble.into_iter().take(6))
        .saw(format!("packages it can still list: {count}"))
        .hand("First, make a copy of the list:", format!("sudo cp -a {RPMDB} /root/rpm-list-copy"));
        if !empty {
            f = f
                .hand("Then have it written again from its own records:", "sudo rpmdb --rebuilddb")
                .hand("Now count. A normal desktop has more than a thousand:", "rpm -qa | wc -l");
        }
        // Doctor doesn't run this one itself (D30).
        out.push(f.hand("If that number is close to 0, the repair didn't work. Stop there, keep the copy, and ask for help with a report from Doctor. If you have a backup of the system, the list is in this folder:", format!("ls -la {RPMDB}")));
        return Ok(out);
    }
    let mut have: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for l in o.out.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        // Kernels and signing keys are meant to be there more than once.
        if f.len() == 3 && !f[0].starts_with("kernel") && !f[0].starts_with("kmod-") && f[0] != "gpg-pubkey" {
            have.entry((f[0], f[1])).or_default().push(f[2]);
        }
    }
    let twice: Vec<String> = have.iter().filter(|x| x.1.len() > 1).map(|((n, a), v)| format!("{n}.{a}: {}", v.join(" and "))).collect();
    if !twice.is_empty() {
        out.push(
            Finding::new("update-interrupted", Level::Problem, "An update was cut off halfway", format!("{} installed in an old and a new version at the same time. That happens when the PC goes off during an update. Later updates may refuse to run until it's cleaned up.", if twice.len() == 1 { "One package is".to_string() } else { format!("{} packages are", twice.len()) }))
                .saw_all(twice.iter().take(12).cloned())
                .saw(if twice.len() > 12 { format!("and {} more", twice.len() - 12) } else { String::new() })
                .hand("This removes the old halves. dnf shows its plan and asks first. Read it, and answer N if it wants to remove something you know:", "sudo dnf remove --duplicates"),
        );
    }

    let all = repos(h);
    let on: Vec<&Repo> = all.iter().filter(|r| r.enabled).collect();
    for r in &on {
        let gone: Vec<&String> =
            r.keys.iter().filter(|k| !k.contains('$')).filter(|k| k.strip_prefix("file://").is_some_and(|p| !h.exists(p))).collect();
        if !gone.is_empty() && !r.unchecked {
            out.push(off(
                Finding::new(format!("source-key-{}", r.id), Level::Problem, format!("Software from {} can't be checked", r.name), "Every package is signed, so nobody can slip in a fake one. The file needed to check the signatures from this source is missing, so installing or updating anything from it fails.")
                    .saw_all(gone.iter().map(|k| format!("{}: missing {k}", r.file))),
                r,
            ));
        }
        if r.unchecked {
            out.push(
                Finding::new(format!("source-unchecked-{}", r.id), Level::Note, format!("Software from {} isn't checked", r.name), "This source is set to install packages without checking who signed them. That's normal only for one you made yourself. Otherwise, someone in between could swap a package.")
                    .saw(format!("{}: gpgcheck=0", r.file))
                    .hand("See the source's settings:", format!("cat {}", r.file)),
            );
        }
    }
    for (i, r) in all.iter().enumerate() {
        if let Some(first) = all[..i].iter().find(|x| x.id == r.id) {
            out.push(
                Finding::new(
                    format!("source-twice-{}", r.id),
                    Level::Note,
                    format!("The software source {} is listed twice", r.id),
                    "dnf warns about it every time and uses only one of the two. One of these files is a leftover.",
                )
                .saw(first.file.clone())
                .saw(r.file.clone()),
            );
        }
    }
    // What the background look for updates ran into. The last run counts.
    let said = log(h, &["-b", "-u", "dnf-makecache.service", "-n", "200"]).unwrap_or_default();
    for (id, line) in unreachable(&said) {
        if let Some(r) = on.iter().find(|r| r.id == id) {
            out.push(off(
                Finding::new(format!("source-gone-{id}"), Level::Problem, format!("The software source {} doesn't answer", r.name), "It has moved, closed, or doesn't have anything for this version of Rocky. dnf gives up on the first source that fails, so this one can hold back all your updates. If it only started today, wait a day: it may be repairs.")
                    .saw(line)
                    .saw(r.file.clone()),
                r,
            ));
        }
    }
    Ok(out)
}

/// Sources that failed in the latest run, unless they all did: then it's the network.
fn unreachable(said: &[String]) -> Vec<(String, String)> {
    // One run per "Starting". Runs that skipped looking, because the last look was recent, say nothing.
    let mut runs: Vec<Vec<&String>> = vec![vec![]];
    for m in said {
        if m.starts_with("Starting dnf") {
            runs.push(vec![]);
        }
        runs.last_mut().unwrap().push(m);
    }
    let last = runs
        .into_iter()
        .rev()
        .find(|r| r.len() > 1 && !r.iter().any(|m| m.contains("refreshed recently") || m.contains("caching disabled")))
        .unwrap_or_default();
    if last.iter().any(|m| {
        m.contains("Could not resolve host")
            || m.contains("Metadata cache created")
            || m.contains("Connection timed out")
            || m.contains("Failed to connect")
    }) {
        return vec![];
    }
    let mut out: Vec<(String, String)> = vec![];
    for m in &last {
        let id = ["Failed to download metadata for repo '", "Errors during downloading metadata for repository '"]
            .iter()
            .find_map(|k| m.split(k).nth(1)?.split('\'').next());
        if let Some(id) = id.filter(|id| !out.iter().any(|o| o.0 == *id)) {
            let why = last.iter().find(|l| l.contains("Status code:")).unwrap_or(m);
            out.push((id.into(), why.trim().trim_start_matches("- ").into()));
        }
    }
    if out.len() > 2 {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    const QA: &str = "rpm -qa --qf %{NAME}\t%{ARCH}\t%{VERSION}-%{RELEASE}\n";
    const LOG: &str = "journalctl --no-pager -q -o json --output-fields=MESSAGE -b -u dnf-makecache.service -n 200";
    fn sys(rpms: &str) -> Fake {
        let rpms = &format!("{rpms}{}", (0..30).map(|n| format!("lib{n}\tx86_64\t1-1\n")).collect::<String>());
        pc().cmd(QA, 0, rpms)
            .cmd(LOG, 0, "")
            .file("/etc/yum.repos.d/rocky.repo", "[baseos]\nname=Rocky\nenabled=1\ngpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/K\n")
            .file("/etc/pki/rpm-gpg/K", "k")
    }

    #[test]
    fn healthy() {
        assert!(go(run, &sys("bash\tx86_64\t5-1\nkernel-core\tx86_64\t6-1\nkernel-core\tx86_64\t6-2\ngpg-pubkey\t(none)\ta-1\ngpg-pubkey\t(none)\tb-1\nglibc\tx86_64\t2\nglibc\ti686\t2\n")).is_empty());
    }

    #[test]
    fn damaged_and_interrupted() {
        assert_eq!(go(run, &sys("bash\tx86_64\t5-1\nbash\tx86_64\t5-2\n"))[0].id, "update-interrupted");
        let f = go(run, &sys("").cmd_err(QA, 0, "error: sqlite failure: SELECT: database disk image is malformed\n"));
        assert!(f[0].fixes.is_empty() && f[0].by_hand[0].command.starts_with("sudo cp -a"));
        assert_eq!(go(run, &pc().cmd(QA, 0, "").cmd(LOG, 0, ""))[0].id, "package-list-damaged", "an empty list is not a healthy one");
    }

    #[test]
    fn sources() {
        let h = sys("").file(
            "/etc/yum.repos.d/x.repo",
            "# c\n[a]\nname = Extra Stuff\ngpgkey=file:///gone\n  file:///etc/pki/rpm-gpg/K\n[b]\nenabled = 0\ngpgkey=file:///gone\n[c]\ngpgcheck=0\n[baseos]\nenabled=0\n[d]\ngpgkey=file:///k-$releasever\n",
        );
        let f = go(run, &h);
        assert_eq!(f.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["source-key-a", "source-unchecked-c", "source-twice-baseos"]);
        assert!(f[0].title.contains("Extra Stuff"));
        assert_eq!(f[0].fixes[0].job, Job::DisableRepo { repo: "a".into() });
        // Switched off apart from its file.
        let f = go(run, &h.file("/etc/dnf/repos.override.d/99-config_manager.repo", "[a]\nenabled=0\n"));
        assert_eq!(f[0].id, "source-unchecked-c");
    }

    #[test]
    fn a_dead_source_but_not_a_dead_network() {
        let run = |l: &[&str]| unreachable(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let dead = [
            "Errors during downloading metadata for repository 'x':",
            "  - Status code: 404 for https://x/repomd.xml (IP: 1.2.3.4)",
            "Error: Failed to download metadata for repo 'x': Cannot download repomd.xml",
        ];
        assert_eq!(run(&dead), [("x".to_string(), "Status code: 404 for https://x/repomd.xml (IP: 1.2.3.4)".to_string())]);
        assert!(run(&[&dead[..], &["Starting dnf-makecache.service - dnf makecache...", "Metadata cache created."]].concat()).is_empty());
        // A run that skipped looking doesn't clear it.
        assert_eq!(run(&[&dead[..], &["Starting dnf-makecache.service - dnf makecache...", "Metadata cache refreshed recently."]].concat()).len(), 1);
        assert!(run(&["Errors during downloading metadata for repository 'x':", " - Curl error (6): Could not resolve host: x"]).is_empty());
    }
}
