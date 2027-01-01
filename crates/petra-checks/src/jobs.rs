// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The things Doctor can do, and nothing else. A job turns into exactly one
//! command, built here and only here: the window, the terminal and the helper that
//! runs as root all use this same line, so what you read is what runs (D18).

use crate::checks::kernel;
use crate::host::{run_for, Host, Out};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "kebab-case")]
pub enum Job {
    // As administrator, through the helper.
    RestartService {
        unit: String,
    },
    RestartNetwork,
    TrimJournal,
    ClearPackageCache,
    /// By name. Notes made before 0.2.1 have no names.
    RemoveOldKernels {
        #[serde(default)]
        packages: Vec<String>,
    },
    FixLabel {
        path: String,
    },
    AllowInSelinux {
        boolean: String,
    },
    EnforceSelinux,
    SyncClock,
    DisableRepo {
        repo: String,
    },
    BuildDriver {
        tool: String,
        kernel: String,
    },
    RebuildStartImage {
        kernel: String,
    },
    // As you, without a password.
    RestartMyService {
        unit: String,
    },
    RestartSound,
    Unmute,
    WifiOn,
}

/// SELinux switches Doctor may turn on. Each one loosens a rule, so the list is
/// short and every entry says what it opens.
pub const BOOLEANS: [(&str, &str); 4] = [
    ("httpd_can_network_connect", "lets the web server open connections to other programs and computers"),
    ("samba_enable_home_dirs", "lets Windows file sharing (Samba) read and write people's home folders"),
    ("httpd_enable_homedirs", "lets the web server read web pages kept in home folders"),
    ("virt_use_nfs", "lets virtual machines use disks kept on a network share"),
];

pub const ROOT_JOBS: [&str; 12] = [
    "restart-service",
    "restart-network",
    "trim-journal",
    "clear-package-cache",
    "remove-old-kernels",
    "fix-label",
    "allow-in-selinux",
    "enforce-selinux",
    "sync-clock",
    "disable-repo",
    "build-driver",
    "rebuild-start-image",
];

fn plain(s: &str, more: &str) -> bool {
    !s.is_empty() && s.len() < 256 && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
}

fn unit_ok(u: &str) -> bool {
    plain(u, "@._:-\\")
        && !u.starts_with('.')
        && [".service", ".mount", ".socket", ".timer", ".path", ".target", ".swap"].iter().any(|e| u.ends_with(e))
}

impl Job {
    pub fn name(&self) -> &'static str {
        match self {
            Job::RestartService { .. } => "restart-service",
            Job::RestartNetwork => "restart-network",
            Job::TrimJournal => "trim-journal",
            Job::ClearPackageCache => "clear-package-cache",
            Job::RemoveOldKernels { .. } => "remove-old-kernels",
            Job::FixLabel { .. } => "fix-label",
            Job::AllowInSelinux { .. } => "allow-in-selinux",
            Job::EnforceSelinux => "enforce-selinux",
            Job::SyncClock => "sync-clock",
            Job::DisableRepo { .. } => "disable-repo",
            Job::BuildDriver { .. } => "build-driver",
            Job::RebuildStartImage { .. } => "rebuild-start-image",
            Job::RestartMyService { .. } => "restart-my-service",
            Job::RestartSound => "restart-sound",
            Job::Unmute => "unmute",
            Job::WifiOn => "wifi-on",
        }
    }

    pub fn args(&self) -> Vec<String> {
        match self {
            Job::RestartService { unit } | Job::RestartMyService { unit } => vec![unit.clone()],
            Job::FixLabel { path } => vec![path.clone()],
            Job::AllowInSelinux { boolean } => vec![boolean.clone()],
            Job::DisableRepo { repo } => vec![repo.clone()],
            Job::BuildDriver { tool, kernel } => vec![tool.clone(), kernel.clone()],
            Job::RebuildStartImage { kernel } => vec![kernel.clone()],
            Job::RemoveOldKernels { packages } => packages.clone(),
            _ => vec![],
        }
    }

    /// A job as the helper gets it: from a command line, so nothing in it is trusted.
    pub fn parse(name: &str, args: &[String]) -> Result<Job, String> {
        let one = || match args {
            [a] => Ok(a.clone()),
            _ => Err(format!("{name} needs exactly one thing to work on")),
        };
        let job = match name {
            "restart-service" => Job::RestartService { unit: one()? },
            "fix-label" => Job::FixLabel { path: one()? },
            "allow-in-selinux" => Job::AllowInSelinux { boolean: one()? },
            "disable-repo" => Job::DisableRepo { repo: one()? },
            "rebuild-start-image" => Job::RebuildStartImage { kernel: one()? },
            "build-driver" => match args {
                [t, k] => Job::BuildDriver { tool: t.clone(), kernel: k.clone() },
                _ => return Err("build-driver needs a tool and a kernel".into()),
            },
            "remove-old-kernels" => Job::RemoveOldKernels { packages: args.to_vec() },
            _ if !args.is_empty() => return Err(format!("{name} takes nothing after it")),
            "restart-network" => Job::RestartNetwork,
            "trim-journal" => Job::TrimJournal,
            "clear-package-cache" => Job::ClearPackageCache,
            "enforce-selinux" => Job::EnforceSelinux,
            "sync-clock" => Job::SyncClock,
            _ => return Err(format!("no such job: {name}")),
        };
        job.valid()?;
        Ok(job)
    }

    /// The shape of what a job is given.
    pub fn valid(&self) -> Result<(), String> {
        let good = match self {
            Job::RestartService { unit } | Job::RestartMyService { unit } => unit_ok(unit),
            Job::FixLabel { path } => {
                path.starts_with('/')
                    && path.len() < 4096
                    && !path.chars().any(char::is_control)
                    && !path.ends_with('/')
                    && path.split('/').skip(1).all(|p| !matches!(p, "" | "." | ".."))
                    // Never a whole top-level folder.
                    && path.matches('/').count() >= 2
            }
            Job::AllowInSelinux { boolean } => BOOLEANS.iter().any(|b| b.0 == boolean),
            Job::DisableRepo { repo } => plain(repo, "._:-+"),
            Job::BuildDriver { tool, kernel } => matches!(tool.as_str(), "dkms" | "akmods") && plain(kernel, "._-+~"),
            Job::RebuildStartImage { kernel } => plain(kernel, "._-+~"),
            Job::RemoveOldKernels { packages } => !packages.is_empty() && packages.iter().all(|p| plain(p, "._-+~") && p.starts_with("kernel-")),
            _ => true,
        };
        if good {
            Ok(())
        } else {
            Err(format!("{} can't work on {:?}", self.name(), self.args().join(" ")))
        }
    }

    pub fn needs_root(&self) -> bool {
        ROOT_JOBS.contains(&self.name())
    }

    /// The whole command, word by word, each with what it means.
    pub fn parts(&self) -> Vec<(String, String)> {
        let p = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let service = |unit: &str| ("systemctl", "the program that starts and stops services", unit.to_string());
        match self {
            Job::RestartService { unit } => {
                let s = service(unit);
                p(&[(s.0, s.1), ("restart", "stop it if it's running, then start it again"), (&s.2, "the service that failed")])
            }
            Job::RestartMyService { unit } => {
                let s = service(unit);
                p(&[
                    (s.0, s.1),
                    ("--user", "yours, not the whole PC's"),
                    ("restart", "stop it if it's running, then start it again"),
                    (&s.2, "the service that failed"),
                ])
            }
            Job::RestartNetwork => p(&[
                ("systemctl", "the program that starts and stops services"),
                ("restart", "stop it, then start it again"),
                ("NetworkManager.service", "the service that runs Wi-Fi and wired connections"),
            ]),
            Job::TrimJournal => p(&[
                ("journalctl", "the program that keeps the system's log"),
                ("--vacuum-size=200M", "delete the oldest log entries until about 200 MB are left"),
            ]),
            Job::ClearPackageCache => p(&[
                ("dnf", "Rocky's program for installing and updating software"),
                ("clean", "throw away things it only keeps to save time"),
                ("packages", "the downloaded packages, which are already installed"),
            ]),
            // Never `--oldinstallonly`: dnf 4.20 then leaves only the newest and the running
            // kernel, whatever limit it's given, so often nothing to fall back on (D37).
            Job::RemoveOldKernels { packages } => {
                let mut v = p(&[
                    ("dnf", "Rocky's program for installing and updating software"),
                    ("remove", "uninstall"),
                    ("--assumeyes", "don't ask again; you agree here instead"),
                    ("--noautoremove", "only these, and nothing that merely looks unused afterwards"),
                ]);
                v.extend(packages.iter().map(|n| (n.clone(), "a part of an old kernel".to_string())));
                v
            }
            Job::FixLabel { path } => p(&[
                ("restorecon", "puts back the SELinux label a file should have"),
                ("-R", "for a folder, everything inside it too"),
                ("-v", "say what was changed"),
                (path, "the file or folder with the wrong label"),
            ]),
            Job::AllowInSelinux { boolean } => {
                let why = BOOLEANS.iter().find(|b| b.0 == boolean).map_or("", |b| b.1);
                p(&[("setsebool", "changes one of SELinux's ready-made switches"), ("-P", "also after a restart"), (&format!("{boolean}=on"), why)])
            }
            Job::EnforceSelinux => p(&[("setenforce", "switches SELinux between protecting and only watching"), ("1", "protecting")]),
            Job::SyncClock => p(&[
                ("timedatectl", "the program that looks after the clock"),
                ("set-ntp", "set the clock from time servers on the internet"),
                ("true", "yes, from now on"),
            ]),
            Job::DisableRepo { repo } => p(&[
                ("dnf", "Rocky's program for installing and updating software"),
                ("config-manager", "change where it gets software from"),
                ("--set-disabled", "stop using this source, but keep its settings"),
                (repo, "the source that's broken"),
            ]),
            Job::BuildDriver { tool, kernel } if tool == "dkms" => p(&[
                ("dkms", "builds drivers that don't come with the kernel"),
                ("autoinstall", "build and install every one that's missing"),
                ("-k", "for this kernel:"),
                (kernel, "the kernel that has no driver yet"),
            ]),
            Job::BuildDriver { kernel, .. } => p(&[
                ("akmods", "builds drivers that don't come with the kernel"),
                ("--force", "even if an earlier try failed"),
                ("--kernels", "for this kernel:"),
                (kernel, "the kernel that has no driver yet"),
            ]),
            Job::RebuildStartImage { kernel } => p(&[
                ("dracut", "makes the small file the PC starts from"),
                ("--force", "replace the one that's missing or damaged"),
                ("--kver", "for this kernel:"),
                (kernel, "the kernel whose start file is broken"),
            ]),
            Job::RestartSound => p(&[
                ("systemctl", "the program that starts and stops services"),
                ("--user", "yours, not the whole PC's"),
                ("restart", "stop them, then start them again"),
                ("wireplumber.service", "decides which speaker gets the sound"),
                ("pipewire.service", "carries the sound"),
                ("pipewire-pulse.service", "does the same for programs made for the older sound system"),
            ]),
            Job::Unmute => p(&[
                ("wpctl", "controls speakers and microphones"),
                ("set-mute", "mute or unmute"),
                ("@DEFAULT_AUDIO_SINK@", "the speaker or headphones in use now"),
                ("0", "not muted"),
            ]),
            Job::WifiOn => p(&[("nmcli", "controls the network"), ("radio", "the wireless part"), ("wifi", "Wi-Fi"), ("on", "switch it on")]),
        }
    }

    pub fn command(&self) -> Vec<String> {
        self.parts().into_iter().map(|p| p.0).collect()
    }

    /// The command as you would type it.
    pub fn line(&self) -> String {
        format!("{}{}", if self.needs_root() { "sudo " } else { "" }, quoted(&self.command()))
    }

    /// How to take it back, in words. `None`: it can't be, and `lasting` says why that's all right.
    pub fn undo_text(&self) -> Option<&'static str> {
        match self {
            Job::FixLabel { .. } => Some("Doctor notes the old labels and can put them back."),
            Job::AllowInSelinux { .. } => Some("Doctor can switch it off again."),
            Job::EnforceSelinux => Some("Doctor can switch it back to only watching."),
            Job::SyncClock => Some("Doctor can switch it off again."),
            Job::DisableRepo { .. } => Some("Doctor can switch the source back on."),
            Job::Unmute => Some("Doctor can mute it again."),
            Job::WifiOn => Some("Doctor can switch Wi-Fi off again."),
            _ => None,
        }
    }

    pub fn lasting_text(&self) -> &'static str {
        match self {
            Job::TrimJournal => "This can't be undone: the old log entries are gone. No personal files are touched.",
            Job::ClearPackageCache => "Nothing to undo: dnf downloads a package again if it ever needs it.",
            Job::RemoveOldKernels { .. } => "This can't be undone here, but the newest two kernels stay, and so does the one running now.",
            Job::RestartService { .. } | Job::RestartMyService { .. } | Job::RestartNetwork | Job::RestartSound => {
                "Nothing to undo: a restart changes no settings."
            }
            Job::BuildDriver { .. } => "Nothing to undo: it only adds the driver for that kernel.",
            _ => "Nothing to undo: it only makes a file again that the PC needs.",
        }
    }

    /// What a person should know about waiting.
    pub fn takes(&self) -> Option<&'static str> {
        match self {
            Job::BuildDriver { .. } => Some("This can take several minutes. Don't switch the PC off."),
            Job::RebuildStartImage { .. } | Job::RemoveOldKernels { .. } => Some("This can take a few minutes. Don't switch the PC off."),
            Job::RestartNetwork => Some("Your connection drops for a few seconds. If you're connected over SSH, wait for it to come back."),
            _ => None,
        }
    }

    /// Is this job called for right now? The helper asks before it acts, so having
    /// the password isn't enough to restart a healthy service with it.
    pub fn ready(&self, h: &dyn Host) -> Result<(), String> {
        self.valid()?;
        let state = |argv: &[&str]| h.run(argv).map(|o| o.out.trim().to_string()).unwrap_or_default();
        match self {
            Job::RestartService { unit } => match state(&["systemctl", "is-failed", "--", unit]).as_str() {
                "failed" => Ok(()),
                s => Err(format!("{unit} hasn't failed (it is {}), so there is nothing to restart", if s.is_empty() { "unknown" } else { s })),
            },
            Job::RestartMyService { unit } => match state(&["systemctl", "--user", "is-failed", "--", unit]).as_str() {
                "failed" => Ok(()),
                _ => Err(format!("{unit} hasn't failed, so there is nothing to restart")),
            },
            // Exactly what is old now, worked out again here: never a kernel somebody else named.
            Job::RemoveOldKernels { packages } => match kernel::old_packages(h) {
                Ok(now) if now.is_empty() => Err("there are no old kernels to remove".into()),
                // dnf would take along whatever needs them, such as a driver built only for that
                // kernel, and nobody was shown that. rpm's trial run says so and changes nothing.
                Ok(now) if now == *packages => {
                    let mut ask = vec!["rpm", "-e", "--test"];
                    ask.extend(packages.iter().map(String::as_str));
                    match h.run(&ask) {
                        Ok(o) if o.ok() => Ok(()),
                        Ok(o) => {
                            let who = o
                                .both()
                                .lines()
                                .filter_map(|l| l.split_once("is needed by (installed) "))
                                .map(|l| l.1.trim().to_string())
                                .collect::<std::collections::BTreeSet<_>>();
                            Err(if who.is_empty() {
                                "rpm says the old kernels can't be removed, so nothing was changed".into()
                            } else {
                                format!(
                                    "something else on this PC needs an old kernel, so nothing was changed: {}",
                                    who.into_iter().collect::<Vec<_>>().join(", ")
                                )
                            })
                        }
                        Err(e) => Err(format!("rpm {e}")),
                    }
                }
                Ok(_) => Err("the installed kernels aren't the ones on that list. Look again first".into()),
                Err(e) => Err(e),
            },
            Job::FixLabel { path } => {
                let real = std::fs::canonicalize(path).map_err(|e| format!("{path}: {e}"))?;
                if real.as_os_str() != path.as_str() {
                    return Err(format!("{path} is reached through a link; the real place is {}", real.display()));
                }
                match h.run(&["matchpathcon", "-V", path]) {
                    Ok(o) if o.out.contains(" should be ") => Ok(()),
                    Ok(_) => Err(format!("{path} already has the right label")),
                    Err(e) => Err(format!("matchpathcon {e}")),
                }
            }
            // Otherwise "take it back" would switch off something that was on before.
            Job::SyncClock if state(&["timedatectl", "show", "-p", "NTP", "--value"]) == "yes" => {
                Err("the clock is already set from the internet".into())
            }
            Job::EnforceSelinux if state(&["getenforce"]) != "Permissive" => Err("SELinux isn't in watch-only mode".into()),
            Job::DisableRepo { repo } => {
                if crate::checks::packages::repos(h).iter().any(|r| r.id == *repo && r.enabled) {
                    Ok(())
                } else {
                    Err(format!("there is no software source called {repo} switched on"))
                }
            }
            Job::BuildDriver { kernel, .. } | Job::RebuildStartImage { kernel } if !kernel::installed(h).contains(kernel) => {
                Err(format!("kernel {kernel} isn't installed"))
            }
            _ => Ok(()),
        }
    }
}

pub fn quoted(words: &[String]) -> String {
    words
        .iter()
        .map(|w| {
            if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "@%+=:,./_-~".contains(c)) {
                w.clone()
            } else {
                format!("'{}'", w.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One line of the journal of changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// `S4`: made as administrator. `U2`: made as you.
    pub id: String,
    pub time: u64,
    pub uid: u32,
    pub job: Job,
    pub command: String,
    pub worked: bool,
    /// What was there before: label changes as `path\told label`, or a switch's old value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<String>,
    /// This line says that another one was taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
}

impl Record {
    /// The commands that take it back. Only from Doctor's own notes, never from the person asking.
    pub fn undo(&self) -> Option<Vec<Vec<String>>> {
        if !self.worked || self.undoes.is_some() {
            return None;
        }
        let one = |v: &[&str]| Some(vec![v.iter().map(|s| s.to_string()).collect()]);
        match &self.job {
            Job::FixLabel { .. } if !self.before.is_empty() => self
                .before
                .iter()
                .map(|l| l.split_once('\t').map(|(p, c)| ["chcon", "--no-dereference", "--", c, p].map(String::from).to_vec()))
                .collect(),
            Job::AllowInSelinux { boolean } if self.before == ["off"] => one(&["setsebool", "-P", &format!("{boolean}=off")]),
            Job::EnforceSelinux => one(&["setenforce", "0"]),
            Job::SyncClock => one(&["timedatectl", "set-ntp", "false"]),
            Job::DisableRepo { repo } => one(&["dnf", "config-manager", "--set-enabled", repo]),
            Job::Unmute => one(&["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "1"]),
            Job::WifiOn => one(&["nmcli", "radio", "wifi", "off"]),
            _ => None,
        }
    }
}

const LONG: Duration = Duration::from_secs(6 * 3600);

/// Run a job here and now, as whoever we are. Returns what it printed and the notes for undoing it.
pub fn perform(job: &Job, h: &dyn Host) -> Result<(Out, Vec<String>), String> {
    job.ready(h)?;
    let mut before = vec![];
    if let Job::AllowInSelinux { boolean } = job {
        let now = h.text(&["getsebool", boolean]).unwrap_or_default();
        before.push(if now.trim_end().ends_with("on") { "on" } else { "off" }.to_string());
    }
    let cmd = job.command();
    let argv: Vec<&str> = cmd.iter().map(String::as_str).collect();
    // Never cut short: a half-done package removal is worse than a slow one.
    let o = run_for(&argv, LONG).map_err(|e| format!("{} {e}", cmd[0]))?;
    if matches!(job, Job::FixLabel { .. }) {
        before = o.out.lines().filter_map(relabeled).collect();
    }
    Ok((o, before))
}

/// `Relabeled /a b from X to Y` as `path\told label`.
fn relabeled(line: &str) -> Option<String> {
    let rest = line.strip_prefix("Relabeled ")?;
    let (rest, _to) = rest.rsplit_once(" to ")?;
    let (path, from) = rest.rsplit_once(" from ")?;
    Some(format!("{path}\t{from}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Fake;

    pub fn all() -> Vec<Job> {
        let s = String::from;
        vec![
            Job::RestartService { unit: s("cups.service") },
            Job::RestartNetwork,
            Job::TrimJournal,
            Job::ClearPackageCache,
            Job::RemoveOldKernels { packages: vec![s("kernel-core-6.12.0-1.el10.x86_64"), s("kernel-modules-6.12.0-1.el10.x86_64")] },
            Job::FixLabel { path: s("/var/www/index.html") },
            Job::AllowInSelinux { boolean: s("samba_enable_home_dirs") },
            Job::EnforceSelinux,
            Job::SyncClock,
            Job::DisableRepo { repo: s("epel") },
            Job::BuildDriver { tool: s("dkms"), kernel: s("6.12.0-1.el10.x86_64") },
            Job::RebuildStartImage { kernel: s("6.12.0-1.el10.x86_64") },
            Job::RestartMyService { unit: s("a@b.service") },
            Job::RestartSound,
            Job::Unmute,
            Job::WifiOn,
        ]
    }

    #[test]
    fn every_root_job_survives_the_trip_to_the_helper() {
        let mut n = 0;
        for j in all() {
            assert!(!j.command().is_empty() && j.parts().iter().all(|p| !p.1.is_empty()), "{j:?}");
            if j.needs_root() {
                assert_eq!(Job::parse(j.name(), &j.args()).unwrap(), j);
                n += 1;
            } else {
                assert!(Job::parse(j.name(), &j.args()).is_err(), "{j:?} must never run as root");
            }
        }
        assert_eq!(n, ROOT_JOBS.len());
    }

    #[test]
    fn nothing_odd_gets_through() {
        for (n, a) in [
            ("restart-service", "--now.service"),
            ("restart-service", "a b.service"),
            ("restart-service", "sshd"),
            ("restart-service", "../x.service"),
            ("restart-service", "x;reboot.service"),
            ("fix-label", "/etc"),
            ("fix-label", "/"),
            ("fix-label", "relative/x"),
            ("fix-label", "/var/www/../../etc/shadow"),
            ("fix-label", "/var//www"),
            ("fix-label", "/var/www/"),
            ("fix-label", "/var/www/a\nb"),
            ("allow-in-selinux", "deny_ptrace"),
            ("disable-repo", "--all"),
            ("disable-repo", "*"),
            ("disable-repo", "a b"),
            ("rebuild-start-image", "../../x"),
            ("restart-network", "x"),
            ("remove-old-kernels", "bash"),
            ("remove-old-kernels", "--oldinstallonly"),
            ("remove-old-kernels", "kernel-*"),
            ("reboot", ""),
        ] {
            assert!(Job::parse(n, &[a.to_string()]).is_err(), "{n} {a}");
        }
        assert!(Job::parse("build-driver", &["sh".into(), "6.12".into()]).is_err());
        assert!(Job::parse("restart-service", &[]).is_err());
        assert!(Job::parse("remove-old-kernels", &[]).is_err());
    }

    #[test]
    fn a_healthy_service_is_left_alone() {
        let j = Job::RestartService { unit: "sshd.service".into() };
        assert!(j.ready(&Fake::new().cmd("systemctl is-failed -- sshd.service", 1, "active\n")).is_err());
        assert!(j.ready(&Fake::new().cmd("systemctl is-failed -- sshd.service", 0, "failed\n")).is_ok());
    }

    #[test]
    fn a_clock_that_is_kept_right_is_left_alone() {
        let q = "timedatectl show -p NTP --value";
        assert!(Job::SyncClock.ready(&Fake::new().cmd(q, 0, "yes\n")).is_err());
        assert!(Job::SyncClock.ready(&Fake::new().cmd(q, 0, "no\n")).is_ok());
    }

    #[test]
    fn a_note_from_before_the_names_can_still_be_read() {
        let old = r#"{"id":"S1","time":1,"uid":1000,"job":{"job":"remove-old-kernels"},"command":"dnf remove","worked":true}"#;
        assert_eq!(serde_json::from_str::<Record>(old).unwrap().job, Job::RemoveOldKernels { packages: vec![] });
    }

    #[test]
    fn labels_are_noted_for_undo() {
        let l = "Relabeled /srv/a from b to c.txt from unconfined_u:object_r:user_home_t:s0 to unconfined_u:object_r:var_t:s0";
        let r = Record {
            id: "S1".into(),
            time: 0,
            uid: 0,
            job: Job::FixLabel { path: "/srv/x".into() },
            command: String::new(),
            worked: true,
            before: vec![relabeled(l).unwrap()],
            undoes: None,
        };
        assert_eq!(
            r.undo().unwrap(),
            vec![vec!["chcon", "--no-dereference", "--", "unconfined_u:object_r:user_home_t:s0", "/srv/a from b to c.txt"]]
        );
    }

    #[test]
    fn quoting() {
        assert_eq!(quoted(&["a".into(), "b c'd".into()]), r"a 'b c'\''d'");
    }
}
