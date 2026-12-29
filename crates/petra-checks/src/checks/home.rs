// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Settings in your home folder that belong to root, which happens after running a
//! desktop app with sudo once.

use super::{Answer, Ctx, Skip};
use crate::{jobs::quoted, Finding, Level};

const PLACES: [&str; 22] = [
    "",
    ".bashrc",
    ".bash_history",
    ".bash_profile",
    ".ssh",
    ".ssh/known_hosts",
    ".gitconfig",
    ".gnupg",
    ".Xauthority",
    ".ICEauthority",
    ".local",
    ".local/share",
    ".local/state",
    ".local/share/applications",
    ".cache",
    ".cache/dconf",
    ".config",
    ".config/dconf",
    ".config/dconf/user",
    ".config/gtk-3.0",
    ".config/gtk-4.0",
    ".config/pulse",
];

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    if h.uid() == 0 {
        return Err(Skip::Absent("Running as root, so there's no home folder of yours to look at".into()));
    }
    let home = h.var("HOME").ok_or(Skip::Unknown("Your home folder isn't set".into()))?;
    if h.stat(&home).is_none() {
        return Err(Skip::Unknown(format!("Your home folder, {home}, can't be read")));
    }
    let bad: Vec<String> = PLACES
        .iter()
        .map(|p| if p.is_empty() { home.clone() } else { format!("{home}/{p}") })
        .filter(|p| h.stat(p).is_some_and(|s| s.1 == 0))
        .collect();
    if bad.is_empty() {
        return Ok(vec![]);
    }
    // Repairing a folder repairs what's in it.
    let top: Vec<String> = bad.iter().filter(|p| !bad.iter().any(|q| p.starts_with(&format!("{q}/")))).cloned().collect();
    let mut cmd: Vec<String> = ["sudo", "chown", "-R", "--no-dereference"].map(String::from).to_vec();
    cmd.push(h.text(&["id", "-un"]).map_or(format!("{}:", h.uid()), |u| format!("{}:", u.trim())));
    cmd.extend(top);
    Ok(vec![Finding::new(
        "home-owned-by-root",
        Level::Problem,
        "Some of your own settings belong to the administrator",
        "Programs you start can't change these, so settings get forgotten, or an app won't open. It usually happens after running a desktop app with sudo.",
    )
    .saw_all(bad.iter().map(|p| format!("{p}: belongs to root")))
    .hand("This makes them yours again. Read the list above first, and only run it if all of them should be yours:", quoted(&cmd))])
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    #[test]
    fn roots_files_in_your_home() {
        let h = pc().env("HOME", "/home/dan").cmd("id -un", 0, "dan\n").owned("/home/dan", 0, 1000).owned("/home/dan/.bashrc", 9, 1000);
        assert!(go(run, &h).is_empty());
        let f = go(run, &h.owned("/home/dan/.config", 0, 0).owned("/home/dan/.config/dconf", 0, 0));
        assert_eq!(f[0].by_hand[0].command, "sudo chown -R --no-dereference dan: /home/dan/.config");
    }
}
