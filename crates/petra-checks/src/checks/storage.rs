// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Drives that are missing, failing, or named in a list that no longer fits.

use super::{Answer, Ctx, Skip};
use crate::{Finding, Level};
use std::collections::BTreeMap;

pub fn run(ctx: &Ctx) -> Answer {
    let mut out = vec![];
    out.extend(raid(ctx));
    out.extend(read_only(ctx));
    let table = ctx.h.read("/etc/fstab");
    out.extend(fstab(ctx, table.as_deref().unwrap_or("")));
    match ctx.klog() {
        Ok(k) => out.extend(errors(k)),
        // Something was found without the log: say that rather than "couldn't look".
        Err(e) if out.is_empty() => return Err(e),
        Err(_) => {}
    }
    if out.is_empty() && table.is_none() {
        return Err(Skip::Unknown("/etc/fstab can't be read".into()));
    }
    Ok(out)
}

fn raid(ctx: &Ctx) -> Vec<Finding> {
    let Some(t) = ctx.h.read("/proc/mdstat") else { return vec![] };
    let mut out = vec![];
    let lines: Vec<&str> = t.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        let Some((name, about)) = l.split_once(" : ").filter(|x| x.0.starts_with("md")) else { continue };
        let more: Vec<&str> = lines[i + 1..].iter().take_while(|l| l.starts_with(' ')).copied().collect();
        // `[2/1] [U_]`: one of two drives is gone.
        let gone = more
            .iter()
            .any(|l| l.rsplit_once('[').is_some_and(|(_, u)| u.contains('_') && u.trim_end_matches(']').chars().all(|c| c == 'U' || c == '_')));
        let dead = about.starts_with("inactive");
        if !gone && !dead {
            continue;
        }
        let healing = more.iter().any(|l| l.contains("recovery") || l.contains("resync"));
        out.push(
            Finding::new(
                format!("raid-{name}"),
                if healing { Level::Problem } else { Level::Serious },
                if dead { format!("The drive group {name} isn't running") } else if healing { format!("The drive group {name} is rebuilding") } else { format!("The drive group {name} has lost a drive") },
                if healing {
                    "A replaced drive is being filled again. Until that's done, another failure could lose data. Leave the PC on."
                } else if dead {
                    "None of what's on it can be reached now. Usually more than one of its drives is missing, or it couldn't be put together at startup. Check that all its drives are connected. Don't create the group again and don't format anything: that can wipe files that are still there."
                } else {
                    "Your files are still there on the other drives, but the safety net is gone: if one more drive fails, they may be lost. Make sure you have a backup now, then find out which drive failed."
                },
            )
            .saw(*l)
            .saw_all(more.iter().map(|l| l.trim()))
            .hand("See which drive is missing. It's the one marked removed or faulty:", format!("sudo mdadm --detail /dev/{name}")),
        );
    }
    out
}

fn read_only(ctx: &Ctx) -> Option<Finding> {
    let m = ctx.h.read("/proc/mounts")?;
    let l = m.lines().rev().find(|l| l.split(' ').nth(1) == Some("/"))?;
    let mut w = l.split(' ').skip(2);
    let (kind, options) = (w.next()?, w.next()?);
    if matches!(kind, "overlay" | "squashfs" | "erofs" | "composefs") || !options.split(',').any(|o| o == "ro") {
        return None;
    }
    Some(
        Finding::new(
            "system-read-only",
            Level::Serious,
            "The system drive can't be written to",
            "Linux locks a drive this way when it finds errors on it, to protect what's there. Nothing can be saved until it's sorted out. Copy anything important to another drive before you restart.",
        )
        .saw(l)
        .hand("See what happened to it:", "sudo dmesg --level=err,warn | tail -n 40"),
    )
}

fn fstab(ctx: &Ctx, table: &str) -> Vec<Finding> {
    let h = ctx.h;
    let mut out = vec![];
    // Without this folder no drive could be found by name, and every line would look wrong.
    let can_look = h.list("/dev/disk/by-uuid").is_some();
    for l in table.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let (Some(what), Some(at), Some(kind)) = (f.first(), f.get(1), f.get(2)) else { continue };
        let opts: Vec<&str> = f.get(3).unwrap_or(&"defaults").split(',').collect();
        if opts.contains(&"noauto") || opts.contains(&"x-systemd.automount") || matches!(*kind, "nfs" | "nfs4" | "cifs" | "tmpfs" | "sshfs") {
            continue;
        }
        let what = what.replace('"', "");
        let dev = match what.split_once('=') {
            Some(("UUID", v)) => format!("/dev/disk/by-uuid/{v}"),
            Some(("PARTUUID", v)) => format!("/dev/disk/by-partuuid/{v}"),
            Some(("LABEL", v)) => format!("/dev/disk/by-label/{v}"),
            Some(("PARTLABEL", v)) => format!("/dev/disk/by-partlabel/{v}"),
            _ if what.starts_with("/dev/") => what.clone(),
            _ => continue,
        };
        if !can_look || h.exists(&dev) {
            continue;
        }
        let optional = opts.contains(&"nofail");
        let place = if *kind == "swap" { "swap space".to_string() } else { at.replace("\\040", " ") };
        let f = if optional {
            Finding::new(format!("drive-missing-{place}"), Level::Note, format!("The drive for {place} isn't here"), "It's in the list of drives to attach at startup, but it's not connected now. The PC starts fine without it. If it should be there, check its cable and power.")
        } else {
            Finding::new(
                format!("drive-missing-{place}"),
                Level::Serious,
                "The next start may stop at a black screen",
                format!("The list of drives to attach at startup (/etc/fstab) wants one for {place} that isn't connected. Without it, the PC waits, then stops at a text screen asking for the administrator password. Connect the drive, or tell the list that it may be missing."),
            )
            .hand(
                format!("Open the list, find the line shown above, and add ,nofail right after {}. Then the PC starts with or without that drive:", f.get(3).unwrap_or(&"defaults")),
                "sudo nano /etc/fstab",
            )
        };
        out.push(f.saw(l));
    }
    // Lines that can't be read at all.
    if let Ok(o) = h.run(&["findmnt", "--verify"]) {
        let bad: Vec<String> =
            o.both().lines().map(str::trim).filter(|l| l.starts_with("[E]") && !l.contains("unreachable")).map(String::from).collect();
        if !bad.is_empty() {
            out.push(
                Finding::new(
                    "fstab-mistake",
                    Level::Serious,
                    "The list of drives to attach has a mistake",
                    "A line in /etc/fstab can't be understood. The next start may stop at a text screen because of it.",
                )
                .saw_all(bad)
                .hand("See which line it means:", "findmnt --verify --verbose"),
            );
        }
    }
    out
}

/// The part of the kernel's message that names the drive.
fn device(m: &str) -> Option<String> {
    let after = |k: &str| {
        let r = m.split(k).nth(1)?;
        let d: String = r.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        Some(d).filter(|d| !d.is_empty())
    };
    after(", dev ")
        .or_else(|| after("on device "))
        .or_else(|| after("XFS ("))
        .or_else(|| after("error (device "))
        .or_else(|| after("BTRFS error (device "))
}

fn errors(k: &[String]) -> Vec<Finding> {
    let mut io: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    let mut fs: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for m in k {
        let Some(d) = device(m) else { continue };
        // An empty card reader, a pulled-out stick and a scratched DVD aren't dying drives.
        if d.starts_with("sr") || d.starts_with("loop") || d.starts_with("fd") {
            continue;
        }
        if m.contains("I/O error, dev ") || m.contains("medium error, dev ") || m.contains("critical target error, dev ") {
            io.entry(d).or_default().push(m);
        } else if (m.starts_with("XFS") && (m.contains("orruption") || m.contains("Metadata I/O Error") || m.contains("Shutting down filesystem")))
            || m.starts_with("EXT4-fs error")
            || m.starts_with("BTRFS error")
        {
            fs.entry(d).or_default().push(m);
        }
    }
    let last = |v: &[&String]| v.iter().rev().take(5).rev().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = vec![];
    for (d, v) in &io {
        out.push(
            Finding::new(
                format!("drive-errors-{d}"),
                Level::Serious,
                format!("The drive {d} is giving errors"),
                format!("The PC asked this drive for data {} since the last start and got an error back. That can be a loose cable, a stick that was pulled out, or a drive that's dying. Copy what matters to another drive first, then look further.", if v.len() == 1 { "once".into() } else { format!("{} times", v.len()) }),
            )
            .saw_all(last(v))
            .hand("Find out which drive that is:", "lsblk -o NAME,MODEL,SIZE,MOUNTPOINTS")
            .hand("Ask the drive itself how it's doing:", format!("sudo dnf install smartmontools && sudo smartctl -H -A /dev/{}", whole(d))),
        );
    }
    for (d, v) in &fs {
        out.push(
            Finding::new(
                format!("damaged-files-{d}"),
                Level::Serious,
                format!("The file system on {d} is damaged"),
                "The way files are kept on this drive has errors in it. More use can make it worse. Copy what matters to another drive before trying to repair it.",
            )
            .saw_all(last(v))
            .hand("Find out which drive that is:", "lsblk -o NAME,MODEL,SIZE,MOUNTPOINTS"),
        );
    }
    out
}

/// `sda3` is part of `sda`, `nvme0n1p2` of `nvme0n1`.
fn whole(d: &str) -> &str {
    let t = d.trim_end_matches(|c: char| c.is_ascii_digit());
    if d.starts_with("nvme") || d.starts_with("mmcblk") {
        return t.strip_suffix('p').unwrap_or(d);
    }
    if d.starts_with("sd") || d.starts_with("vd") {
        t
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    fn quiet() -> Fake {
        pc().cmd(KLOG, 0, &calm()).file("/etc/fstab", "").file("/dev/disk/by-uuid/AAAA", "")
    }

    #[test]
    fn raid_states() {
        let md = |s: &str| go(run, &quiet().file("/proc/mdstat", s));
        assert!(md("Personalities : [raid1]\nmd0 : active raid1 sdb1[1] sda1[0]\n      976630464 blocks super 1.2 [2/2] [UU]\n      bitmap: 0/8 pages\n\nunused devices: <none>\n").is_empty());
        let f = md("md0 : active raid1 sda1[0]\n      976630464 blocks super 1.2 [2/1] [U_]\n");
        assert_eq!((f[0].id.as_str(), f[0].level), ("raid-md0", Level::Serious));
        let f = md("md0 : active raid5 sda1[0] sdb1[1] sdc1[3]\n      9 blocks level 5, 512k chunk [3/2] [UU_]\n      [=>....]  recovery =  8.5% (1/2) finish=1min\n");
        assert_eq!(f[0].level, Level::Problem);
        let f = md("md0 : inactive sda1[0](S)\n      976630464 blocks super 1.2\n");
        assert!(f[0].level == Level::Serious && !f[0].what.contains("still there on the other drives"));
    }

    #[test]
    fn a_drive_that_is_not_there() {
        let f = go(run, &quiet().file("/etc/fstab", "# c\nUUID=AAAA / xfs defaults 0 0\nUUID=BBBB /mnt/films ext4 defaults 0 2\nUUID=CCCC /mnt/old\\040stuff ext4 defaults,nofail 0 2\nnas:/x /mnt/n nfs defaults 0 0\nUUID=DDDD /z ext4 noauto 0 0\n"));
        assert_eq!(
            f.iter().map(|f| (f.id.as_str(), f.level)).collect::<Vec<_>>(),
            [("drive-missing-mnt-films", Level::Serious), ("drive-missing-mnt-old-stuff", Level::Note)]
        );
    }

    #[test]
    fn kernel_complaints() {
        let k = lines(&[
            "blk_update_request: I/O error, dev sdb, sector 2048 op 0x0:(READ) flags 0x0",
            "I/O error, dev sdb, sector 4096 op 0x0:(READ)",
            "I/O error, dev sr0, sector 0",
            "XFS (dm-0): Metadata corruption detected at xfs_agf_read_verify",
            "XFS (vda4): Mounting V5 Filesystem",
            "EXT4-fs error (device sdc1): ext4_find_entry:1455: inode #2",
        ]);
        let f = go(run, &quiet().cmd(KLOG, 0, &k));
        assert_eq!(f.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["drive-errors-sdb", "damaged-files-dm-0", "damaged-files-sdc1"]);
        assert!(f[0].what.contains("2 times"));
        assert_eq!((whole("nvme0n1p2"), whole("nvme0n1"), whole("sda3")), ("nvme0n1", "nvme0n1", "sda"));
    }

    #[test]
    fn locked_system_drive() {
        assert_eq!(go(run, &quiet().file("/proc/mounts", "/dev/vda4 / xfs ro,relatime 0 0\n"))[0].id, "system-read-only");
        assert!(go(run, &quiet().file("/proc/mounts", "/dev/vda4 / xfs rw,errors=remount-ro 0 0\n")).is_empty());
    }
}
