// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! A made-up PC with believable trouble, for pictures and for trying the window without
//! breaking anything: `PHOSPHOR_DOCTOR_DEMO=1 phosphor-doctor`. The real checks run on it.

use petra_checks::checks::selinux::{parse, Denial};
use petra_checks::host::Fake;

pub fn on() -> bool {
    std::env::var_os("PHOSPHOR_DOCTOR_DEMO").is_some()
}

pub fn denials() -> Vec<Denial> {
    let mut d = parse(
        r#"type=AVC msg=audit(1:1): avc:  denied  { read } for  pid=6108 comm="smbd" name="Recipes" dev="sdb1" ino=75 scontext=system_u:system_r:smbd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=dir permissive=0"#,
    );
    d[0].path = Some("/srv/share/Recipes".into());
    d[0].mislabeled = d[0].path.clone();
    d[0].should_be = Some("samba_share_t".into());
    d
}

pub fn pc() -> Fake {
    let (now, next) = ("6.12.0-264.16.1.el10_3.x86_64", "6.12.0-264.29.1.el10_3.x86_64");
    let card = "/sys/bus/pci/devices/0000:01:00.0";
    let log = |l: &[&str]| l.iter().map(|m| serde_json::json!({ "MESSAGE": m }).to_string() + "\n").collect::<String>();
    let j = "journalctl --no-pager -q -o json --output-fields=MESSAGE";
    let mut h = Fake::new()
        .env("WAYLAND_DISPLAY", "wayland-0")
        .env("XDG_CURRENT_DESKTOP", "GNOME")
        .env("XDG_SESSION_TYPE", "wayland")
        .env("HOME", "/home/sam")
        .file("/etc/hostname", "kitchen-pc")
        .file("/etc/passwd", "sam:x:1000:1000:Sam:/home/sam:/bin/bash")
        .file("/etc/os-release", "PRETTY_NAME=\"Rocky Linux 10.3 (Red Quartz)\"")
        .file("/proc/cpuinfo", "model name\t: Example 8-Core Processor")
        .file("/proc/meminfo", "MemTotal:       32768000 kB")
        .file("/proc/uptime", "90000.1 1.0")
        .file("/proc/sys/kernel/osrelease", now)
        .file("/etc/fstab", "UUID=AAAA / xfs defaults 0 0")
        .file("/dev/disk/by-uuid/AAAA", "")
        .file("/etc/yum.repos.d/rocky.repo", "[baseos]\nname=Rocky\n")
        .file("/etc/resolv.conf", "nameserver 192.168.1.1")
        .file("/sys/fs/selinux/enforce", "1")
        .file("/proc/asound/cards", " 0 [Generic        ]: HDA-Intel - HD-Audio Generic\n")
        .file("/proc/driver/nvidia/version", "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  595.71.05")
        .file(&format!("{card}/vendor"), "0x10de")
        .file(&format!("{card}/class"), "0x030000")
        .symlink(&format!("{card}/driver"), "../../bus/pci/drivers/nvidia")
        .owned("/home/sam", 0, 1000)
        .cmd("id -Gn", 0, "sam wheel")
        .cmd("getenforce", 0, "Enforcing")
        .cmd(&format!("{j} -k -b"), 0, &log(&["Linux version 6.12.0"]))
        .cmd("dkms status", 0, &format!("nvidia/595.71.05, {now}, x86_64: installed\n"))
        .cmd(&format!("modinfo -k {now} -n nvidia"), 0, "nvidia.ko.xz")
        .cmd("nvidia-smi -L", 0, "GPU 0")
        .cmd("systemctl list-units --failed --all --no-pager --output=json", 0, r#"[{"unit":"cups.service"}]"#)
        .cmd(
            "systemctl show --no-pager -p Description,Result,ExecMainCode,ExecMainStatus,ExecStart,FragmentPath,Where,What -- cups.service",
            0,
            "Description=CUPS Scheduler\nResult=exit-code\nExecMainCode=1\nExecMainStatus=1\nFragmentPath=/usr/lib/systemd/system/cups.service\n",
        )
        .cmd(
            &format!("{j} -b -u cups.service -n 8"),
            0,
            &log(&[
                "Starting cups.service - CUPS Scheduler...",
                "Unable to open listen socket for address 127.0.0.1:631 - Address already in use.",
                "cups.service: Main process exited, code=exited, status=1/FAILURE",
                "Failed to start cups.service - CUPS Scheduler.",
            ]),
        )
        .cmd(
            "df -l -B1 --output=source,fstype,size,avail,itotal,iavail,target",
            0,
            "Filesystem Type 1B-blocks Avail Inodes IFree Mounted on\n/dev/nvme0n1p3 xfs 480000000000 212000000000 9000 8000 /\n",
        )
        .cmd("nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device", 0, "enp5s0:ethernet:connected:Wired\n")
        .cmd("ip route show default", 0, "default via 192.168.1.1 dev enp5s0")
        .cmd("rpm -qa --qf %{NAME}\t%{ARCH}\t%{VERSION}-%{RELEASE}\n", 0, &(0..40).map(|n| format!("lib{n}\tx86_64\t5-1\n")).collect::<String>())
        .cmd("timedatectl show", 0, "NTP=yes\nCanNTP=yes\nNTPSynchronized=yes\n")
        .cmd("coredumpctl list --json=short --no-pager --since=-7d", 1, "")
        .cmd("systemctl --user is-active pipewire.service", 0, "active")
        .cmd("systemctl --user is-active wireplumber.service", 0, "active")
        .cmd("wpctl status", 0, "x\nAudio\n ├─ Sinks:\n │  *   52. Headphones [vol: 0.55 MUTED]\n │  \n")
        .cmd("wpctl get-volume @DEFAULT_AUDIO_SINK@", 0, "Volume: 0.55 [MUTED]");
    for k in [now, next] {
        h = h.file(&format!("/lib/modules/{k}/vmlinuz"), "").file(&format!("/lib/modules/{k}/build/Makefile"), "").owned(
            &format!("/boot/initramfs-{k}.img"),
            73_000_000,
            0,
        );
    }
    h
}
