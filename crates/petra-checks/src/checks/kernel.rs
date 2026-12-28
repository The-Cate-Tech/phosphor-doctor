// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Will it start next time? Kernels, their start files, and a restart that's waiting.

use super::{Answer, Ctx, Skip};
use crate::host::Host;
use crate::{size, Finding, Job, Level};
use std::cmp::Ordering;

/// Installed kernels, newest first.
pub fn installed(h: &dyn Host) -> Vec<String> {
    let mut v: Vec<String> =
        h.list("/lib/modules").unwrap_or_default().into_iter().filter(|k| h.exists(&format!("/lib/modules/{k}/vmlinuz"))).collect();
    v.sort_by(|a, b| newer(b, a));
    v
}

pub fn running(h: &dyn Host) -> Option<String> {
    h.read("/proc/sys/kernel/osrelease").map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

/// The way RPM compares versions: numbers as numbers.
pub fn newer(a: &str, b: &str) -> Ordering {
    let cut = |s: &str| {
        let mut v: Vec<String> = vec![];
        let mut digit = None;
        for c in s.chars() {
            if !c.is_ascii_alphanumeric() {
                digit = None;
            } else if digit == Some(c.is_ascii_digit()) {
                v.last_mut().unwrap().push(c);
            } else {
                digit = Some(c.is_ascii_digit());
                v.push(c.into());
            }
        }
        v
    };
    let (x, y) = (cut(a), cut(b));
    for (p, q) in x.iter().zip(&y) {
        let o = match (p.parse::<u64>(), q.parse::<u64>()) {
            (Ok(p), Ok(q)) => p.cmp(&q),
            (Ok(_), _) => Ordering::Greater,
            (_, Ok(_)) => Ordering::Less,
            _ => p.cmp(q),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len())
}

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let now = running(h).ok_or(Skip::Unknown("The running kernel doesn't say its version".into()))?;
    let have = installed(h);
    if have.is_empty() {
        return Err(Skip::Unknown("No installed kernels were found, as in a container".into()));
    }
    let mut out = vec![];
    if !have.contains(&now) {
        out.push(
            Finding::new(
                "kernel-gone",
                Level::Problem,
                "The kernel you're running has been removed",
                "An update replaced the kernel while the PC was on. Anything that needs a driver it hasn't loaded yet won't work: a USB stick, a VPN, a virtual machine. Restarting puts it right.",
            )
            .saw(format!("running: {now}"))
            .saw(format!("installed: {}", have.join(", ")))
            .hand("Save your work, then:", "systemctl reboot"),
        );
    } else if have[0] != now {
        out.push(
            Finding::new("restart-waiting", Level::Note, "A restart is waiting to finish an update", "A newer kernel is installed. It starts being used after the next restart. Nothing is wrong, and there's no hurry unless the update fixed a security hole.")
                .saw(format!("running: {now}"))
                .saw(format!("newest installed: {}", have[0]))
                .hand("When it suits you:", "systemctl reboot"),
        );
    }
    // Whole start files are tens of MB; a full /boot leaves a stub or nothing. A PC
    // with none at all starts some other way (a unified kernel image, a container host).
    let start = |k: &str| h.stat(&format!("/boot/initramfs-{k}.img")).map(|s| s.0);
    if have.iter().any(|k| start(k).is_some()) {
        for (i, k) in have.iter().enumerate() {
            let s = start(k);
            if s.is_some_and(|s| s > 4_000_000) {
                continue;
            }
            let newest = i == 0;
            out.push(
                Finding::new(
                    format!("start-file-{k}"),
                    if newest { Level::Serious } else { Level::Note },
                    if newest { "The PC may not start next time".to_string() } else { format!("An older kernel ({k}) can't be started") },
                    format!(
                        "The start file for {} is {}. The PC needs it to reach your drives while starting. This usually happens when an update was interrupted or /boot was full.{}",
                        if newest { "the newest kernel, the one it starts by default," } else { "this kernel" },
                        if s.is_none() { "missing" } else { "damaged" },
                        if newest && have.len() > 1 { " Until it's fixed, you can still pick an older kernel in the menu that shows when the PC starts." } else { "" }
                    ),
                )
                .saw(match s {
                    None => format!("/boot/initramfs-{k}.img: not there"),
                    Some(s) => format!("/boot/initramfs-{k}.img: only {}", size(s)),
                })
                .fix("Make the start file again", format!("Writes a new /boot/initramfs-{k}.img. If /boot is full, make room there first."), Job::RebuildStartImage { kernel: k.clone() }),
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    const A: &str = "6.12.0-9.el10.x86_64";
    const B: &str = "6.12.0-10.1.el10.x86_64";

    fn two(run: &str) -> Fake {
        pc().file("/proc/sys/kernel/osrelease", &format!("{run}\n"))
            .file(&format!("/lib/modules/{A}/vmlinuz"), "")
            .file(&format!("/lib/modules/{B}/vmlinuz"), "")
            .file("/lib/modules/6.1.0-old/leftover", "")
            .owned(&format!("/boot/initramfs-{A}.img"), 50_000_000, 0)
    }

    #[test]
    fn versions() {
        assert_eq!(newer(B, A), Ordering::Greater);
        assert_eq!(newer("6.12.0-264.16.1.el10_3", "6.12.0-264.el10_3"), Ordering::Greater);
        assert_eq!(installed(&two(A)), [B, A]);
    }

    #[test]
    fn a_missing_start_file_is_serious() {
        let f = go(run, &two(B));
        assert_eq!((f.len(), f[0].level), (1, Level::Serious));
        assert_eq!(f[0].fixes[0].job, Job::RebuildStartImage { kernel: B.into() });
    }

    #[test]
    fn waiting_and_removed() {
        let whole = |h: Fake| h.owned(&format!("/boot/initramfs-{B}.img"), 50_000_000, 0);
        assert!(go(run, &whole(two(B))).is_empty());
        assert_eq!(go(run, &whole(two(A)))[0].id, "restart-waiting");
        assert_eq!(go(run, &whole(two("6.12.0-1.el10.x86_64")))[0].id, "kernel-gone");
    }
}
