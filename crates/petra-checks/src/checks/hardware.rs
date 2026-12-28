// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! What the kernel says about the hardware: missing firmware, faults, a crashing card.

use super::{Answer, Ctx};
use crate::{Finding, Level};

/// Text in the message, what it is, and what stops working. Only lines that mean the
/// device gave up: drivers try several firmware versions, and the misses are normal.
const FIRMWARE: [(&[&str], &str, &str); 5] = [
    (&["iwlwifi", "no suitable firmware found"], "wifi", "The Wi-Fi card"),
    (&["rtw8", "failed to", "firmware"], "wifi", "The Wi-Fi card"),
    (&["mt79", "ailed to", "firmware"], "wifi", "The Wi-Fi or Bluetooth card"),
    (&["ath1", "failed to fetch", "firmware"], "wifi", "The Wi-Fi card"),
    (&["sof", "firmware", "missing"], "sound", "The sound card"),
];

pub fn run(ctx: &Ctx) -> Answer {
    let k = ctx.klog()?;
    let mut out: Vec<Finding> = vec![];
    for (words, id, name) in FIRMWARE {
        let hits: Vec<String> = k.iter().filter(|m| words.iter().all(|w| m.contains(w))).take(4).cloned().collect();
        let id = format!("firmware-{id}");
        if hits.is_empty() || out.iter().any(|f| f.id == id) {
            continue;
        }
        out.push(
            Finding::new(id, Level::Problem, format!("{name} is missing its firmware"), "Firmware is a small file the device needs before it can work. It comes in a package of its own that isn't installed or is too old for this device.")
                .saw_all(hits)
                .hand("Install or update it, then restart. Without Wi-Fi, use a network cable or share your phone's connection over USB:", if name.contains("sound") { "sudo dnf install alsa-sof-firmware" } else { "sudo dnf install linux-firmware NetworkManager-wifi" }),
        );
    }
    let pick = |f: &dyn Fn(&str) -> bool| k.iter().filter(|m| f(m)).cloned().collect::<Vec<String>>();
    let last = |v: &[String]| v.iter().rev().take(5).rev().cloned().collect::<Vec<_>>();

    let faults = pick(&|m| {
        (m.contains("[Hardware Error]") && (m.contains("Machine check") || m.contains("Uncorrected") || m.contains("Fatal")))
            || m.contains("mce: Uncorrected")
    });
    if !faults.is_empty() {
        out.push(
            Finding::new("hardware-fault", Level::Serious, "The processor reported a hardware fault", "This comes from the hardware itself, not from Linux. Usual causes are overclocking, memory settings that are too fast (XMP or EXPO), heat, or a failing part. Set the PC's own settings (BIOS) back to standard first.")
                .saw_all(last(&faults)),
        );
    }
    let xid = pick(&|m| m.contains("NVRM: Xid"));
    if !xid.is_empty() {
        let fell = xid.iter().any(|m| m.contains("): 79,"));
        out.push(
            Finding::new(
                "nvidia-faults",
                if fell { Level::Serious } else { Level::Problem },
                if fell { "The NVIDIA card dropped out".to_string() } else { format!("The NVIDIA card reported {} fault{}", xid.len(), if xid.len() == 1 { "" } else { "s" }) },
                if fell {
                    "The PC lost contact with the card. That's nearly always power, heat or a loose fit: check the power cables and that the card sits firmly, and undo any overclocking."
                } else {
                    "A program or the driver made the card stumble. One now and then after a game or AI program crashed is harmless. If they keep coming, undo any overclocking and update the driver."
                },
            )
            .saw_all(last(&xid)),
        );
    }
    let oops = pick(&|m| m.starts_with("BUG: ") || m.contains("Oops: ") || m.contains("kernel BUG at"));
    if !oops.is_empty() {
        out.push(
            Finding::new("kernel-fault", Level::Problem, "The kernel hit a fault and carried on", "Part of the system may be stuck until you restart. If it happens again, a driver is the likely cause, most often one that didn't come with Rocky.")
                .saw_all(last(&oops))
                .hand("Save your work, then:", "systemctl reboot"),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn real_faults_and_normal_noise() {
        let f = |l: &[&str]| go(run, &pc().cmd(KLOG, 0, &lines(l))).into_iter().map(|f| f.id).collect::<Vec<_>>();
        assert!(f(&[
            "iwlwifi 0000:03:00.0: Direct firmware load for iwlwifi-ty-a0-gf-a0-89.ucode failed with error -2",
            "iwlwifi 0000:03:00.0: loaded firmware version 86",
            "mce: CPU0: Thermal monitoring enabled (TM1)",
            "regulatory.db failed"
        ])
        .is_empty());
        assert_eq!(f(&["iwlwifi 0000:03:00.0: no suitable firmware found!"]), ["firmware-wifi"]);
        assert_eq!(f(&["NVRM: Xid (PCI:0000:0a:00): 79, pid=1, GPU has fallen off the bus."]), ["nvidia-faults"]);
        assert_eq!(f(&["BUG: unable to handle page fault for address: 0"]), ["kernel-fault"]);
        assert_eq!(f(&["mce: [Hardware Error]: CPU 3: Machine check events logged", "[Hardware Error]: Uncorrected error"]), ["hardware-fault"]);
    }
}
