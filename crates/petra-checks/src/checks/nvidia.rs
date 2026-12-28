// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! NVIDIA: is the driver there, built for the right kernel, allowed, and running?

use super::{kernel, Answer, Ctx, Skip};
use crate::{Finding, Job, Level};

const KEYS: [&str; 2] = ["/var/lib/dkms/mok.pub", "/etc/pki/akmods/certs/public_key.der"];

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let pci = "/sys/bus/pci/devices";
    let read = |d: &str, f: &str| h.read(&format!("{pci}/{d}/{f}")).unwrap_or_default().trim().to_string();
    let Some(devices) = h.list(pci) else { return Err(Skip::Unknown("The list of cards in this PC can't be read".into())) };
    let cards: Vec<String> = devices.into_iter().filter(|d| read(d, "vendor") == "0x10de" && read(d, "class").starts_with("0x03")).collect();
    if cards.is_empty() {
        return Err(Skip::Absent("No NVIDIA card in this PC".into()));
    }
    let driver = |d: &str| h.link(&format!("{pci}/{d}/driver")).and_then(|l| l.rsplit('/').next().map(String::from));
    let lines: Vec<String> =
        cards.iter().map(|d| format!("card {d} ({}): driver {}", read(d, "device"), driver(d).unwrap_or_else(|| "none".into()))).collect();
    // A card handed to a virtual machine is meant to be out of reach.
    if cards.iter().all(|d| driver(d).as_deref() == Some("vfio-pci")) {
        return Err(Skip::Absent("The NVIDIA card is set aside for virtual machines".into()));
    }
    let now = kernel::running(h).unwrap_or_default();
    let newest = kernel::installed(h).into_iter().next().unwrap_or_else(|| now.clone());
    let packages = h.text(&["rpm", "-qa", "--qf", "%{NAME}\n", "*nvidia*"]).unwrap_or_default();
    let dkms = h.text(&["dkms", "status"]).unwrap_or_default();
    let by_dkms = dkms.lines().any(|l| l.starts_with("nvidia"));
    let by_akmods = packages.lines().any(|p| p.starts_with("akmod-nvidia"));
    let module = |k: &str| h.run(&["modinfo", "-k", k, "-n", "nvidia"]).is_ok_and(|o| o.ok());
    let has = by_dkms
        || by_akmods
        || module(&now)
        || packages
            .lines()
            .any(|p| (p.starts_with("kmod-nvidia") || p.contains("nvidia-driver") || p.contains("nvidia-open")) && !p.contains("firmware"));
    let tool = if by_dkms { "dkms" } else { "akmods" };
    let build = |f: Finding, k: &str| {
        if !h.exists(&format!("/lib/modules/{k}/build/Makefile")) {
            return f
                .saw(format!("the parts needed to build for {k} aren't installed"))
                .hand("First install the parts needed to build it:", format!("sudo dnf install kernel-devel-{k}"))
                .hand("Then build the driver:", Job::BuildDriver { tool: tool.into(), kernel: k.into() }.line());
        }
        f.fix(
            "Build the driver",
            format!("Builds and installs the NVIDIA driver you already have for kernel {k}. Restart afterwards."),
            Job::BuildDriver { tool: tool.into(), kernel: k.into() },
        )
    };

    if let Some(v) = h.read("/proc/driver/nvidia/version") {
        let mut out = vec![];
        if let Ok(o) = h.run(&["nvidia-smi", "-L"]) {
            let said = o.both();
            if said.contains("version mismatch") {
                out.push(
                    Finding::new(
                        "nvidia-mismatch",
                        Level::Problem,
                        "The NVIDIA driver was updated while it was running",
                        "Half of it is new and half is old, so games, video and AI programs can't use the card. Restarting puts it right.",
                    )
                    .saw(v.lines().next().unwrap_or(""))
                    .saw_all(said.lines().map(String::from))
                    .hand("Save your work, then:", "systemctl reboot"),
                );
            } else if !o.ok() {
                out.push(
                    Finding::new("nvidia-no-answer", Level::Problem, "The NVIDIA card doesn't answer", "The driver is loaded, but the card doesn't respond to it. Restart first. If it stays this way, the card may be loose, too hot, or short of power.").saw_all(said.lines().take(6).map(String::from)),
                );
            }
        }
        if (by_dkms || by_akmods) && newest != now && !module(&newest) {
            out.push(build(
                Finding::new(
                    "nvidia-next-kernel",
                    Level::Serious,
                    "After the next restart, the screen may stay black",
                    "A new kernel is installed, but the NVIDIA driver hasn't been built for it yet. Build it before you restart.",
                )
                .saw(format!("running: {now} (has the driver)"))
                .saw(format!("next: {newest} (has none)"))
                .saw_all(dkms.lines().map(String::from)),
                &newest,
            ));
        }
        return Ok(out);
    }

    if !has {
        if cards.iter().any(|d| driver(d).as_deref() == Some("nouveau")) {
            return Ok(vec![Finding::new(
                "nvidia-basic-driver",
                Level::Note,
                "The NVIDIA card runs on the basic driver",
                "The desktop works, but games are slow, and AI and video programs can't use the card. NVIDIA's own driver isn't installed. Phosphor Petra Installer can set it up.",
            )
            .saw_all(lines)]);
        }
        return Ok(vec![Finding::new("nvidia-no-driver", Level::Problem, "The NVIDIA card has no driver", "Nothing is driving the card, so the screen may be slow or stuck at a low resolution. Phosphor Petra Installer can set up NVIDIA's driver.").saw_all(lines)]);
    }

    // Installed but not running: find out why, most certain reason first.
    if !module(&now) {
        return Ok(vec![build(
            Finding::new(
                "nvidia-not-built",
                Level::Problem,
                "The NVIDIA driver is missing for this kernel",
                "NVIDIA's driver has to be built again for every kernel update, and for this one that didn't happen or didn't work.",
            )
            .saw_all(lines)
            .saw(format!("kernel: {now}"))
            .saw_all(dkms.lines().map(String::from)),
            &now,
        )]);
    }
    let klog = ctx.klog().unwrap_or(&[]);
    let refused: Vec<String> =
        klog.iter().filter(|m| m.contains("unavailable key is rejected") || m.contains("Key was rejected by service")).cloned().collect();
    let secure = h.run(&["mokutil", "--sb-state"]).is_ok_and(|o| o.both().contains("SecureBoot enabled"));
    let key = KEYS.iter().find(|k| h.run(&["mokutil", "--test-key", k]).is_ok_and(|o| o.both().contains("is not enrolled")));
    if secure && (!refused.is_empty() || key.is_some()) {
        let mut f = Finding::new(
            "nvidia-secure-boot",
            Level::Problem,
            "Secure Boot is blocking the NVIDIA driver",
            "Secure Boot only lets in drivers signed with a key the PC knows. Yours was built and signed here, but the PC hasn't been told to trust that key. You do that once, and you don't have to switch Secure Boot off.",
        )
        .saw_all(lines)
        .saw_all(refused.into_iter().take(3));
        let k = key.copied().unwrap_or(if by_akmods { KEYS[1] } else { KEYS[0] });
        f = f.saw(format!("signing key: {k}{}", if key.is_some() { " (not trusted yet)" } else { "" }));
        return Ok(vec![f
            .hand("Hand the key over. It asks you to make up a password; you need it once, a minute from now:", format!("sudo mokutil --import {k}"))
            .hand("Restart. On the blue screen choose Enroll MOK, Continue, Yes, type that password, then Reboot. If you miss the screen, do both steps again:", "systemctl reboot")]);
    }
    let cmdline = h.read("/proc/cmdline").unwrap_or_default();
    if let Some(b) = cmdline.split_whitespace().find(|w| w.contains("blacklist=") && w.split(['=', ',']).skip(1).any(|m| m == "nvidia")) {
        return Ok(vec![Finding::new(
            "nvidia-switched-off",
            Level::Problem,
            "The NVIDIA driver is switched off at startup",
            "A startup setting tells the kernel not to load it. Someone may have added it to get past a black screen.",
        )
        .saw_all(lines)
        .saw(b)
        .hand("Take that setting out again, then restart:", format!("sudo grubby --update-kernel=ALL --remove-args={b}"))]);
    }
    if cards.iter().any(|d| driver(d).as_deref() == Some("nouveau")) {
        return Ok(vec![Finding::new("nvidia-nouveau-first", Level::Problem, "The basic driver took the NVIDIA card first", "NVIDIA's own driver is installed, but the basic one (nouveau) started earlier and holds the card. If you've just installed the driver, restarting is enough.")
            .saw_all(lines)
            .hand("If a restart doesn't change it, tell the kernel to leave the basic driver out, then restart again:", "sudo grubby --update-kernel=ALL --args='rd.driver.blacklist=nouveau modprobe.blacklist=nouveau'")]);
    }
    let said: Vec<String> = klog.iter().filter(|m| m.contains("NVRM") || m.to_lowercase().contains("nvidia")).rev().take(6).cloned().collect();
    Ok(vec![Finding::new(
        "nvidia-not-loaded",
        Level::Problem,
        "The NVIDIA driver is installed but not running",
        "It's there for this kernel, but it wasn't started. If you've just installed it, restart once.",
    )
    .saw_all(lines)
    .saw_all(said.into_iter().rev())
    .hand("To see what stops it, start it by hand. If it says nothing, it worked:", "sudo modprobe nvidia")])
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    const A: &str = "6.12.0-9.el10.x86_64";
    const B: &str = "6.12.0-10.el10.x86_64";
    const D: &str = "/sys/bus/pci/devices/0000:0a:00.0";

    fn card(driver: &str) -> Fake {
        let h = pc()
            .cmd(KLOG, 0, &calm())
            .file(&format!("{D}/vendor"), "0x10de\n")
            .file(&format!("{D}/class"), "0x030000\n")
            .file(&format!("{D}/device"), "0x2705\n")
            .file("/proc/sys/kernel/osrelease", A)
            .file(&format!("/lib/modules/{A}/vmlinuz"), "")
            .file(&format!("/lib/modules/{A}/build/Makefile"), "");
        if driver.is_empty() {
            h
        } else {
            h.symlink(&format!("{D}/driver"), &format!("../../../../bus/pci/drivers/{driver}"))
        }
    }
    fn dkms(h: Fake) -> Fake {
        h.cmd("dkms status", 0, "nvidia/595.71, 6.12.0-9.el10.x86_64, x86_64: installed\n")
    }
    fn built(h: Fake, k: &str) -> Fake {
        h.cmd(&format!("modinfo -k {k} -n nvidia"), 0, "/lib/modules/x/extra/nvidia.ko.xz\n")
    }
    fn first(h: &Fake) -> Finding {
        go(run, h).remove(0)
    }

    #[test]
    fn no_card_no_opinion() {
        assert!(matches!(
            run(&Ctx::new(&pc().file("/sys/bus/pci/devices/0000:00:01.0/vendor", "0x1022"), &Default::default())),
            Err(Skip::Absent(_))
        ));
    }

    #[test]
    fn working() {
        let h = built(dkms(card("nvidia")), A).file("/proc/driver/nvidia/version", "NVRM version: 595.71").cmd("nvidia-smi -L", 0, "GPU 0");
        assert!(go(run, &h).is_empty());
        // The trap: fine today, black after the next restart.
        let f = first(&h.file(&format!("/lib/modules/{B}/vmlinuz"), "").file(&format!("/lib/modules/{B}/build/Makefile"), ""));
        assert_eq!((f.id.as_str(), f.level), ("nvidia-next-kernel", Level::Serious));
        assert_eq!(f.fixes[0].job, Job::BuildDriver { tool: "dkms".into(), kernel: B.into() });
    }

    #[test]
    fn mismatch() {
        let h = built(dkms(card("nvidia")), A).file("/proc/driver/nvidia/version", "NVRM version: 595.71").cmd(
            "nvidia-smi -L",
            18,
            "Failed to initialize NVML: Driver/library version mismatch\n",
        );
        assert_eq!(first(&h).id, "nvidia-mismatch");
    }

    #[test]
    fn reasons_it_does_not_run() {
        assert_eq!(first(&card("nouveau")).id, "nvidia-basic-driver");
        assert_eq!(first(&card("")).id, "nvidia-no-driver");
        assert_eq!(first(&dkms(card(""))).id, "nvidia-not-built");
        let h = || built(dkms(card("")), A);
        assert_eq!(first(&h()).id, "nvidia-not-loaded");
        assert_eq!(first(&built(dkms(card("nouveau")), A)).id, "nvidia-nouveau-first");
        assert_eq!(first(&h().file("/proc/cmdline", "ro quiet modprobe.blacklist=nvidia,x")).id, "nvidia-switched-off");
        // The usual line that keeps nouveau away must not be mistaken for it.
        assert_eq!(first(&h().file("/proc/cmdline", "ro rd.driver.blacklist=nouveau modprobe.blacklist=nouveau")).id, "nvidia-not-loaded");
        let f = first(&h().cmd("mokutil --sb-state", 0, "SecureBoot enabled\n").cmd(
            "mokutil --test-key /var/lib/dkms/mok.pub",
            0,
            "/var/lib/dkms/mok.pub is not enrolled\n",
        ));
        assert_eq!(f.id, "nvidia-secure-boot");
        assert!(f.fixes.is_empty() && f.by_hand[0].command == "sudo mokutil --import /var/lib/dkms/mok.pub");
    }

    #[test]
    fn building_needs_the_parts() {
        let mut h = dkms(card(""));
        h.files.remove(&format!("/lib/modules/{A}/build/Makefile"));
        let f = first(&h);
        assert!(f.fixes.is_empty() && f.by_hand[0].command.ends_with(&format!("kernel-devel-{A}")));
    }
}
