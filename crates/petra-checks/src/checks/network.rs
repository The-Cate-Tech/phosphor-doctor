// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Is there a connection, a way out, and someone who turns names into addresses?
//! Nothing is sent anywhere, unless the online test was asked for.

use super::{Answer, Ctx, Skip};
use crate::{Finding, Job, Level};

/// Asked only with the online test. Rocky's own mirror list, which dnf uses anyway.
pub const ONLINE: &str = "https://mirrors.rockylinux.org/";

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let restart = |f: Finding| {
        f.fix(
            "Restart networking",
            "Stops and starts the service that runs your connections. Your saved networks and passwords stay.",
            Job::RestartNetwork,
        )
    };
    let nm = h.run(&["nmcli", "-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"]);
    let route = h.text(&["ip", "route", "show", "default"]).ok_or(Skip::Unknown("The ip command didn't answer".into()))?;
    let route6 = h.text(&["ip", "-6", "route", "show", "default"]).unwrap_or_default();
    let resolv = h.read("/etc/resolv.conf");
    let servers: Vec<&str> =
        resolv.as_deref().unwrap_or("").lines().filter_map(|l| l.trim().strip_prefix("nameserver")?.split_whitespace().next()).collect();
    let out_there = !route.trim().is_empty() || !route6.trim().is_empty();

    if let Ok(o) = &nm {
        if o.err.contains("NetworkManager is not running") {
            return Ok(vec![restart(
                Finding::new(
                    "network-service-off",
                    Level::Problem,
                    "The network service isn't running",
                    "NetworkManager looks after Wi-Fi and wired connections. While it's stopped, nothing connects or reconnects.",
                )
                .saw(o.err.lines().next().unwrap_or("")),
            )]);
        }
    }
    // Without NetworkManager's list there's no telling a missing card from a missing answer.
    if !out_there {
        if let Err(e) = &nm {
            return Err(Skip::Unknown(format!("nmcli {e}")));
        }
    }
    let devices: Vec<Vec<String>> = nm.as_ref().map(|o| o.out.lines().map(fields).filter(|f| f.len() >= 3).collect()).unwrap_or_default();
    let real = |f: &&Vec<String>| matches!(f[1].as_str(), "wifi" | "ethernet" | "gsm" | "bt" | "bond" | "bridge" | "vlan" | "team");
    let shown: Vec<String> = devices.iter().filter(real).map(|f| format!("{} ({}): {}", f[0], f[1], f[2])).collect();

    if !out_there {
        let radio = h.text(&["nmcli", "-t", "-f", "WIFI-HW,WIFI", "radio"]).unwrap_or_default();
        let radio: Vec<&str> = radio.trim().split(':').collect();
        let has_wifi = devices.iter().any(|f| f[1] == "wifi");
        let joined: Vec<&Vec<String>> =
            devices.iter().filter(real).filter(|f| f[2].starts_with("connected") && !f[2].contains("externally")).collect();
        let f = if has_wifi && radio.first() == Some(&"disabled") {
            Finding::new("wifi-switch", Level::Problem, "Wi-Fi is switched off on the PC itself", "A switch on the side or a key with an aeroplane or antenna on it has turned the radio off. Linux can't turn that back on; use the switch or key.").saw_all(shown)
        } else if has_wifi && radio.get(1) == Some(&"disabled") {
            Finding::new(
                "wifi-off",
                Level::Problem,
                "Wi-Fi is switched off",
                "The PC isn't connected to anything, and its Wi-Fi is off. Aeroplane mode does this too.",
            )
            .saw_all(shown)
            .fix("Switch Wi-Fi on", "Turns the Wi-Fi radio on. It then joins a network it knows by itself.", Job::WifiOn)
        } else if !joined.is_empty() {
            restart(
                Finding::new("no-way-out", Level::Problem, "Connected, but with no way to the internet", "The PC has joined a network, but wasn't told which way leads out. The router usually says that. Restart the router if other devices have trouble too.")
                    .saw_all(shown)
                    .saw("no default route"),
            )
        } else if devices.iter().any(|f| f[1] == "ethernet" && f[2] == "unavailable") && !has_wifi {
            Finding::new(
                "no-cable",
                Level::Problem,
                "No network cable is plugged in",
                "The network port feels no signal. Check that the cable clicks in at both ends and that the router is on.",
            )
            .saw_all(shown)
        } else if shown.is_empty() {
            Finding::new(
                "no-network-card",
                Level::Problem,
                "No network card was found",
                "The PC sees neither a network port nor Wi-Fi it can use. If it does have one, its driver or firmware is missing.",
            )
            .hand("List the network hardware, working or not:", "lspci -nnk | grep -iA3 -E 'net|wireless'")
        } else {
            restart(
                Finding::new(
                    "not-connected",
                    Level::Problem,
                    "Not connected to any network",
                    "The network hardware is there, but no connection is active. Pick your network in the menu at the top right of the screen.",
                )
                .saw_all(shown),
            )
        };
        return Ok(vec![f]);
    }

    let mut out = vec![];
    let resolved = servers.iter().all(|s| *s == "127.0.0.53" || *s == "127.0.0.54") && !servers.is_empty();
    let active = |unit: &str| h.run(&["systemctl", "is-active", unit]).is_ok_and(|o| o.out.trim() == "active");
    if servers.is_empty() {
        out.push(restart(
            Finding::new("no-name-server", Level::Problem, "Websites can't be found by name", "The PC is connected, but it hasn't been told who turns names like rockylinux.org into addresses (DNS). So nearly everything online looks broken.").saw(match (&resolv, h.link("/etc/resolv.conf")) {
                (None, Some(to)) => format!("/etc/resolv.conf points to {to}, which doesn't exist"),
                (None, None) => "/etc/resolv.conf doesn't exist".into(),
                _ => "/etc/resolv.conf names no server".into(),
            }),
        ));
    } else if servers.contains(&"100.100.100.100") && !active("tailscaled.service") {
        out.push(restart(
            Finding::new("tailscale-left-names", Level::Problem, "Websites can't be found by name, because Tailscale is off", "Tailscale took over looking up names, but it isn't running now, so nobody answers. Start it again, or restart networking to go back to your router's.")
                .saw_all(servers.iter().map(|s| format!("nameserver {s}")))
                .hand("To use Tailscale:", "sudo systemctl start tailscaled"),
        ));
    } else if resolved && !active("systemd-resolved.service") {
        out.push(
            Finding::new(
                "resolver-off",
                Level::Problem,
                "Websites can't be found by name",
                "Looking up names is left to a service on this PC, systemd-resolved, and it isn't running.",
            )
            .saw_all(servers.iter().map(|s| format!("nameserver {s}")))
            .hand("Start it now and at every start:", "sudo systemctl enable --now systemd-resolved"),
        );
    }
    if out.is_empty() && ctx.o.online {
        out.extend(online(ctx)?);
    }
    Ok(out)
}

fn online(ctx: &Ctx) -> Result<Option<Finding>, Skip> {
    let r = ctx.h.run(&["curl", "-sS", "-o", "/dev/null", "--max-time", "12", "-w", "%{http_code}", ONLINE]);
    let o = match r {
        Ok(o) if o.ok() => return Ok(None),
        Ok(o) => o,
        Err(e) => return Err(Skip::Unknown(format!("The internet test couldn't run: curl {e}"))),
    };
    let (id, title, what) = match o.code {
        Some(6) => ("names-fail", "Websites can't be found by name", "The PC is connected, but nobody answers when it asks where a website is (DNS). Often that's the router: switch it off and on. A VPN that's half connected does it too."),
        Some(35 | 51 | 58 | 60) => ("secure-fail", "Secure connections are refused", "A website answered, but its certificate wasn't accepted. A wrong clock is the usual cause. On hotel or school Wi-Fi, a sign-in page may be in the way: open a browser."),
        _ => ("no-internet", "The internet can't be reached", "The PC is connected to your network, but nothing beyond it answers. See whether other devices are online. If not, it's the router or the provider."),
    };
    Ok(Some(Finding::new(id, Level::Problem, title, what).saw(o.err.trim())))
}

/// nmcli's own format: `:` between fields, `\:` inside one.
fn fields(l: &str) -> Vec<String> {
    let (mut v, mut c) = (vec![String::new()], l.chars());
    while let Some(x) = c.next() {
        match x {
            '\\' => v.last_mut().unwrap().extend(c.next()),
            ':' => v.push(String::new()),
            x => v.last_mut().unwrap().push(x),
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    fn net(devices: &str, route: &str, resolv: Option<&str>) -> Fake {
        let h = pc().cmd("nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device", 0, devices).cmd("ip route show default", 0, route).cmd(
            "ip -6 route show default",
            0,
            "",
        );
        match resolv {
            Some(r) => h.file("/etc/resolv.conf", r),
            None => h,
        }
    }
    const UP: &str = "enp5s0:ethernet:connected:Wired\nlo:loopback:connected (externally):lo\n";
    const GW: &str = "default via 192.168.1.1 dev enp5s0\n";
    fn id(h: &Fake) -> String {
        go(run, h).first().map(|f| f.id.clone()).unwrap_or_default()
    }

    #[test]
    fn states() {
        assert_eq!(id(&net(UP, GW, Some("nameserver 192.168.1.1\n"))), "");
        assert_eq!(id(&net(UP, GW, Some("# empty\n"))), "no-name-server");
        assert_eq!(id(&net(UP, GW, None).symlink("/etc/resolv.conf", "/run/gone")), "no-name-server");
        assert_eq!(id(&net(UP, GW, Some("nameserver 100.100.100.100\n"))), "tailscale-left-names");
        assert_eq!(id(&net(UP, GW, Some("nameserver 100.100.100.100\n")).cmd("systemctl is-active tailscaled.service", 0, "active\n")), "");
        assert_eq!(id(&net(UP, "", Some(""))), "no-way-out");
        assert_eq!(id(&net("enp5s0:ethernet:unavailable:\n", "", None)), "no-cable");
        assert_eq!(id(&net("lo:loopback:connected (externally):lo\n", "", None)), "no-network-card");
        assert_eq!(id(&net("wlp3s0:wifi:disconnected:\n", "", None)), "not-connected");
        assert_eq!(id(&net("wlp3s0:wifi:unavailable:\n", "", None).cmd("nmcli -t -f WIFI-HW,WIFI radio", 0, "enabled:disabled\n")), "wifi-off");
        assert_eq!(id(&net("wlp3s0:wifi:unavailable:\n", "", None).cmd("nmcli -t -f WIFI-HW,WIFI radio", 0, "disabled:disabled\n")), "wifi-switch");
        assert_eq!(
            id(&net("", "", None).cmd_err("nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device", 8, "Error: NetworkManager is not running.\n")),
            "network-service-off"
        );
    }

    #[test]
    fn nothing_is_sent_unless_asked() {
        // curl isn't set up in the fake PC; a finding would mean that it was called.
        let h = net(UP, GW, Some("nameserver 1.2.3.4")).cmd_err(
            &format!("curl -sS -o /dev/null --max-time 12 -w %{{http_code}} {ONLINE}"),
            6,
            "Could not resolve host",
        );
        assert!(go(run, &h).is_empty());
        let o = crate::Options { online: true, ..Default::default() };
        assert_eq!(run(&Ctx::new(&h, &o)).ok().unwrap()[0].id, "names-fail");
        // Asked for, but it couldn't run: that isn't "connected and fine".
        assert!(matches!(run(&Ctx::new(&net(UP, GW, Some("nameserver 1.2.3.4")), &o)), Err(Skip::Unknown(_))));
        let bare = pc().cmd("ip route show default", 0, "");
        assert!(matches!(run(&Ctx::new(&bare, &o)), Err(Skip::Unknown(_))), "no nmcli isn't no network card");
    }
}
