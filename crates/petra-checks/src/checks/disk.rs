// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Drives that are full, or about to be.

use super::{kernel, Answer, Ctx, Skip};
use crate::{size, Finding, Job, Level};

const MB: u64 = 1_000_000;
const GB: u64 = 1_000 * MB;

struct Fs {
    kind: String,
    size: u64,
    avail: u64,
    files: u64,
    files_left: u64,
    at: String,
}

fn volumes(text: &str) -> Vec<Fs> {
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<Fs> = text
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let source = w.next()?.to_string();
            let kind = w.next()?.to_string();
            let mut n = || w.next().and_then(|x| if x == "-" { Some(0) } else { x.parse::<u64>().ok() });
            let (size, avail, files, files_left) = (n()?, n()?, n()?, n()?);
            let at = w.collect::<Vec<_>>().join(" ");
            let real = !matches!(kind.as_str(), "tmpfs" | "devtmpfs" | "squashfs" | "iso9660" | "udf" | "overlay" | "efivarfs" | "composefs" | "ramfs")
                && !kind.starts_with("fuse.")
                && size > 0
                && !at.starts_with("/run/media") // other people's sticks and discs may be full on purpose
                // Containers bring their own small worlds; a drive of yours under /var/lib counts.
                && !["docker", "containers", "containerd", "kubelet", "flatpak"].iter().any(|d| at.starts_with(&format!("/var/lib/{d}/")));
            real.then_some((source, Fs { kind, size, avail, files, files_left, at }))
        })
        .filter(|(s, _)| seen.insert(s.clone()))
        .map(|x| x.1)
        .collect();
    v.sort_by(|a, b| a.at.cmp(&b.at));
    v
}

/// `take up 1.2G in the file system` as bytes.
fn journal_size(t: &str) -> Option<u64> {
    let w = t.split("take up ").nth(1)?.split_whitespace().next()?;
    let (n, u) = w.split_at(w.find(|c: char| c.is_ascii_alphabetic())?);
    let k = match u.chars().next()? {
        'B' => 1.0,
        'K' => 1024.0,
        'M' => 1048576.0,
        'G' => 1073741824.0,
        _ => return None,
    };
    Some((n.parse::<f64>().ok()? * k) as u64)
}

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    // df waits forever for a network share that went away, so it only looks at local ones.
    let o = h.run(&["df", "-l", "-B1", "--output=source,fstype,size,avail,itotal,iavail,target"]).map_err(|e| Skip::Unknown(format!("df {e}")))?;
    let vols = volumes(&o.out);
    if vols.is_empty() {
        return Err(Skip::Unknown("df listed no drives".into()));
    }
    let folder = |p: &str| h.run(&["du", "-sxB1", p]).ok().and_then(|o| o.out.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
    let holds = |p: &str| {
        vols.iter().filter(|v| v.at == "/" || p == v.at || p.starts_with(&format!("{}/", v.at))).max_by_key(|v| v.at.len()).map(|v| v.at.clone())
    };
    let mut out = vec![];
    for v in &vols {
        let left = format!("{}: {} free of {} ({})", v.at, size(v.avail), size(v.size), v.kind);
        if v.at == "/boot" || v.at == "/boot/efi" {
            let need = if v.at == "/boot" { 160 * MB } else { 8 * MB };
            if v.avail < need {
                let kernels = kernel::installed(h);
                let mut f = Finding::new(
                    if v.at == "/boot" { "boot-full" } else { "efi-full" },
                    if v.avail < need / 4 { Level::Serious } else { Level::Problem },
                    format!("Only {} left where the PC starts from", size(v.avail)),
                    format!("{} is a small, separate place for the files that start the PC. The next kernel update needs room there. Without it, the update can break off halfway, and then the PC may not start.", v.at),
                )
                .saw(left)
                .saw(format!("installed kernels: {}", kernels.join(", ")));
                let old = kernel::old(h);
                let packages = if v.at == "/boot" { kernel::old_packages(h).unwrap_or_default() } else { vec![] };
                if !packages.is_empty() {
                    f = f.fix(
                        if old.len() == 1 { "Remove the oldest kernel" } else { "Remove the oldest kernels" },
                        format!("Uninstalls {}. The newest two stay, and so does the one running now.", old.join(", ")),
                        Job::RemoveOldKernels { packages },
                    );
                }
                if v.at == "/boot" && old.is_empty() && kernels.len() > kernel::KEEP {
                    f = f.saw("the PC is running its oldest kernel, so none can go yet; after a restart into a newer one, Doctor can remove it");
                }
                out.push(f.hand("See what takes up the room:", format!("sudo du -ah {} | sort -h | tail -n 15", v.at)));
            }
            continue;
        }
        let system = matches!(v.at.as_str(), "/" | "/var" | "/home" | "/usr" | "/tmp" | "/var/log" | "/var/tmp");
        // Percentages mislead: 5% of an 8 TB drive is plenty.
        let level = match (system, v.avail) {
            (true, a) if a < GB / 2 => Some(Level::Serious),
            (true, a) if a < 5 * GB && a < v.size / 10 => Some(Level::Problem),
            (false, a) if a < GB && a < v.size / 50 => Some(Level::Problem),
            _ => None,
        };
        let no_files = v.files > 0 && v.files_left < v.files / 50;
        if no_files && level.is_none() {
            out.push(
                Finding::new(
                    format!("files-full-{}", if v.at == "/" { "system" } else { &v.at }),
                    Level::Problem,
                    format!("{} can hold hardly any more files", v.at),
                    "There's still room, but the drive can only keep track of a fixed number of files and nearly all are used. Usually one folder has filled up with a huge number of tiny ones.",
                )
                .saw(left.clone())
                .saw(format!("{} of {} file slots left", v.files_left, v.files))
                .hand("Find the folders with the most files:", format!("sudo du --inodes -x {} | sort -n | tail -n 15", v.at)),
            );
        }
        let Some(level) = level else { continue };
        let what = if v.at == "/home" {
            "This is where your own files and settings live. When it's completely full, apps can't save, and you may not be able to log in to the desktop."
        } else if system {
            "This is the drive the system itself runs from. When it's completely full, updates fail, apps can't save, and the desktop may not start."
        } else {
            "Nothing more can be saved there."
        };
        let mut f = Finding::new(
            format!("full-{}", if v.at == "/" { "system" } else { &v.at }),
            level,
            format!("{} is almost full: {} left", if v.at == "/" { "The system drive" } else { &v.at }, size(v.avail)),
            what,
        )
        .saw(left);
        if holds("/var/log/journal").as_ref() == Some(&v.at) {
            let j = h.text(&["journalctl", "--disk-usage"]).as_deref().and_then(journal_size).unwrap_or(0);
            f = f.saw(format!("the system's log: {}", size(j)));
            if j > 400 * MB {
                f = f.fix(
                    format!("Trim the system's log (frees about {})", size(j - 210 * MB)),
                    "Deletes the oldest log entries and keeps the newest 200 MB. If you're still hunting an older problem, save a report first.",
                    Job::TrimJournal,
                );
            }
        }
        if holds("/var/cache/dnf").as_ref() == Some(&v.at) {
            let d = folder("/var/cache/dnf");
            f = f.saw(format!("downloaded packages and lists: {}", size(d)));
            if d > 300 * MB {
                f = f.fix(
                    "Delete downloaded packages",
                    "Deletes package files that dnf downloaded and has already installed. Nothing is uninstalled.",
                    Job::ClearPackageCache,
                );
            }
        }
        if let Some(home) = h.var("HOME").filter(|p| holds(p).as_ref() == Some(&v.at)) {
            let t = folder(&format!("{home}/.local/share/Trash"));
            f = f.saw(format!("your trash: {}", size(t)));
            if t > 100 * MB {
                f = f.hand(format!("Empty your trash. This deletes the {} in it for good:", size(t)), "gio trash --empty");
            }
            f = f.hand("See which of your folders are the biggest:", "du -xh --max-depth=1 ~ | sort -h | tail -n 15");
        }
        if v.at != "/home" {
            f = f.hand(
                if v.at == "/" { "See which folders on the whole drive are the biggest:" } else { "See which folders are the biggest:" },
                format!("sudo du -xh --max-depth=2 {} | sort -h | tail -n 15", v.at),
            );
        }
        out.push(f);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    const DF: &str = "df -l -B1 --output=source,fstype,size,avail,itotal,iavail,target";
    fn pc_with(rows: &str) -> Fake {
        pc().cmd(DF, 0, &format!("Filesystem Type 1B-blocks Avail Inodes IFree Mounted on\n{rows}"))
    }

    #[test]
    fn a_big_drive_at_95_percent_is_fine() {
        let f = go(run, &pc_with("/dev/sda1 xfs 8000000000000 400000000000 1000000 900000 /mnt/films\n/dev/vda4 xfs 500000000000 90000000000 100 90 /\ntmpfs tmpfs 1000 0 10 0 /tmp\n"));
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn a_full_system_drive_offers_what_would_help() {
        let h = pc_with("/dev/vda4 xfs 100000000000 300000000 1000000 900000 /\n")
            .cmd("journalctl --disk-usage", 0, "Archived and active journals take up 3.9G in the file system.\n")
            .cmd("du -sxB1 /var/cache/dnf", 0, "1200000000\t/var/cache/dnf\n");
        let f = go(run, &h);
        assert_eq!((f.len(), f[0].level, f[0].id.as_str()), (1, Level::Serious, "full-system"));
        assert_eq!(f[0].fixes.iter().map(|x| x.job.name()).collect::<Vec<_>>(), ["trim-journal", "clear-package-cache"]);
    }

    #[test]
    fn a_full_boot_offers_old_kernels_only_if_there_are_any() {
        let boot = "/dev/vda3 xfs 1000000000 30000000 500000 499000 /boot\n";
        assert!(go(run, &pc_with(boot))[0].fixes.is_empty());
        let mut h = pc_with(boot);
        for k in ["6.12.0-1.el10.x86_64", "6.12.0-2.el10.x86_64", "6.12.0-10.el10.x86_64"] {
            h = h.file(&format!("/lib/modules/{k}/vmlinuz"), "");
        }
        let list = "kernel-core 6.12.0-1.el10.x86_64\nkernel-core 6.12.0-2.el10.x86_64\nkernel-core 6.12.0-10.el10.x86_64\n";
        h = h.file("/proc/sys/kernel/osrelease", "6.12.0-10.el10.x86_64\n").cmd(
            "rpm -qa --qf %{NAME} %{VERSION}-%{RELEASE}.%{ARCH}\\n kernel*",
            0,
            list,
        );
        let f = go(run, &h);
        assert_eq!(f[0].fixes[0].job, Job::RemoveOldKernels { packages: vec!["kernel-core-6.12.0-1.el10.x86_64".into()] });
        assert_eq!(f[0].level, Level::Serious);
    }

    #[test]
    fn a_drive_of_its_own_for_an_app_is_looked_at() {
        let row = |at: &str| format!("/dev/sdb1 xfs 4000000000000 200000000 1000000 900000 {at}\n");
        assert_eq!(go(run, &pc_with(&row("/var/lib/jellyfin")))[0].id, "full-var-lib-jellyfin");
        let root = "/dev/vda4 xfs 500000000000 90000000000 100 90 /\n";
        assert!(go(run, &pc_with(&format!("{root}{}", row("/var/lib/docker/x")))).is_empty());
    }

    #[test]
    fn sizes() {
        assert_eq!(journal_size("Archived and active journals take up 16M in the file system."), Some(16 << 20));
        assert_eq!(size(1_260_000_000), "1.3 GB");
    }
}
