// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! SELinux: is it on, and what did it block? An ordinary account can't read the
//! security log on Rocky 10, so without the helper this check says exactly that.

use super::{Answer, Ctx, Skip};
use crate::host::{run_for, Host};
use crate::jobs::BOOLEANS;
use crate::{Finding, Job, Level};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Things blocked for the same reason, together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Denial {
    pub comm: String,
    pub source: String,
    pub target: String,
    pub class: String,
    pub perms: String,
    pub name: String,
    pub count: usize,
    /// Only logged, not stopped.
    pub permissive: bool,
    #[serde(default)]
    pub ino: u64,
    /// Filled in by the helper.
    #[serde(default)]
    pub path: Option<String>,
    /// The topmost file or folder with the wrong label, if that's the cause.
    #[serde(default)]
    pub mislabeled: Option<String>,
    #[serde(default)]
    pub should_be: Option<String>,
}

fn kind(context: &str) -> String {
    context.split(':').nth(2).unwrap_or("").to_string()
}

/// `avc:  denied  { read } for  pid=1 comm="httpd" name="x" ...`
pub fn parse(raw: &str) -> Vec<Denial> {
    let mut out: Vec<Denial> = vec![];
    for l in raw.lines().filter(|l| l.contains("avc:") && l.contains("denied")) {
        let perms = l.split('{').nth(1).and_then(|r| r.split('}').next()).unwrap_or("").trim().to_string();
        let get = |k: &str| {
            let r = l.split(&format!(" {k}=")).nth(1)?;
            Some(match r.strip_prefix('"') {
                Some(q) => q.split('"').next()?.to_string(),
                None => unhex(r.split([' ', '\'']).next()?),
            })
        };
        let path = get("path").filter(|p| p.starts_with('/'));
        let d = Denial {
            comm: get("comm").unwrap_or_default(),
            source: kind(&get("scontext").unwrap_or_default()),
            target: kind(&get("tcontext").unwrap_or_default()),
            class: get("tclass").unwrap_or_default(),
            perms,
            name: get("name").or_else(|| path.clone()).or_else(|| get("dest").map(|p| format!("port {p}"))).unwrap_or_default(),
            count: 1,
            permissive: get("permissive").as_deref() == Some("1"),
            ino: get("ino").and_then(|i| i.parse().ok()).unwrap_or(0),
            path,
            ..Default::default()
        };
        match out.iter_mut().find(|o| (&o.comm, &o.source, &o.target, &o.class, &o.name) == (&d.comm, &d.source, &d.target, &d.class, &d.name)) {
            Some(o) => {
                o.count += 1;
                for p in d.perms.split(' ') {
                    if !o.perms.split(' ').any(|q| q == p) {
                        o.perms.push_str(&format!(" {p}"));
                    }
                }
            }
            None => out.push(d),
        }
    }
    out
}

/// The audit log writes names with spaces in them as hexadecimal.
fn unhex(s: &str) -> String {
    let hex = s.len() >= 4
        && s.len().is_multiple_of(2)
        && s.chars().all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c))
        && s.chars().any(|c| c.is_ascii_uppercase());
    if !hex {
        return s.to_string();
    }
    let b: Vec<u8> = (0..s.len()).step_by(2).filter_map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect();
    String::from_utf8(b).ok().filter(|t| !t.chars().any(char::is_control)).unwrap_or_else(|| s.to_string())
}

fn wrong_label(h: &dyn Host, path: &str) -> Option<(String, String)> {
    let o = h.run(&["matchpathcon", "-V", path]).ok()?.out;
    let (have, want) = o.trim().rsplit_once(" has context ")?.1.split_once(", should be ")?;
    // The user part differs all the time and means nothing.
    Some((kind(have), kind(want))).filter(|(a, b)| a != b && !b.is_empty() && b != "<<none>>")
}

/// As administrator: read the log, find the files, compare their labels.
pub fn read_denials(h: &dyn Host) -> Result<Vec<Denial>, String> {
    let o = h
        .run(&["ausearch", "--input-logs", "--raw", "-m", "AVC,USER_AVC", "-ts", "boot"])
        .map_err(|e| format!("ausearch {e}. It comes with the package audit"))?;
    if !o.ok() && !o.err.contains("no matches") {
        return Err(format!("The security log can't be read: {}", o.err.lines().next().unwrap_or("").trim()));
    }
    let mut v = parse(&o.out);
    v.truncate(60);
    // The log names the file but not its folder; the file's number finds it.
    let want: Vec<u64> = v
        .iter()
        .filter(|d| d.path.is_none() && d.ino > 0 && matches!(d.class.as_str(), "file" | "dir" | "lnk_file" | "sock_file"))
        .map(|d| d.ino)
        .take(20)
        .collect();
    if !want.is_empty() {
        let mut argv: Vec<String> = ["find", "/etc", "/var", "/srv", "/opt", "/usr/local", "/home", "/root", "-xdev", "("].map(String::from).to_vec();
        for (i, n) in want.iter().enumerate() {
            if i > 0 {
                argv.push("-o".into());
            }
            argv.extend(["-inum".into(), n.to_string()]);
        }
        argv.extend([")", "-printf", "%i\\t%f\\t%p\\n"].map(String::from));
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        if let Ok(o) = run_for(&a, Duration::from_secs(60)) {
            for l in o.out.lines() {
                let f: Vec<&str> = l.splitn(3, '\t').collect();
                if f.len() == 3 {
                    // Another drive may use the same number, so the name has to fit too.
                    v.iter_mut().filter(|d| d.path.is_none() && d.ino.to_string() == f[0] && d.name == f[1]).for_each(|d| d.path = Some(f[2].into()));
                }
            }
        }
    }
    for d in &mut v {
        let Some(p) = d.path.clone() else { continue };
        let Some((_, want)) = wrong_label(h, &p) else { continue };
        d.should_be = Some(want);
        // Someone moved a whole folder here: mend it from the top.
        let mut top = p.clone();
        while let Some((up, _)) = top.rsplit_once('/').filter(|u| u.0.matches('/').count() >= 2) {
            if wrong_label(h, up).is_none() {
                break;
            }
            top = up.to_string();
        }
        d.mislabeled = Some(top);
    }
    // Mended since it was logged: the log keeps the line until the next start.
    v.retain(|d| match (&d.path, &d.mislabeled) {
        (Some(p), None) => h.text(&["stat", "-c", "%C", p]).is_none_or(|c| kind(c.trim()) == d.target),
        _ => true,
    });
    v.retain(|d| switch(d).is_none_or(|b| !h.text(&["getsebool", b]).is_some_and(|o| o.trim_end().ends_with("on"))));
    Ok(v)
}

/// The ready-made switch for this, if it's one Doctor knows.
fn switch(d: &Denial) -> Option<&'static str> {
    let home = matches!(d.target.as_str(), "user_home_t" | "user_home_dir_t" | "home_root_t");
    match (d.source.as_str(), d.class.as_str()) {
        ("httpd_t", "tcp_socket") if d.perms.contains("name_connect") => Some("httpd_can_network_connect"),
        ("smbd_t", _) if home => Some("samba_enable_home_dirs"),
        ("httpd_t", _) if home && d.path.as_ref().is_some_and(|p| p.starts_with("/home/")) => Some("httpd_enable_homedirs"),
        ("svirt_t", _) if d.target == "nfs_t" => Some("virt_use_nfs"),
        _ => None,
    }
}

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let Some(on) = h.read("/sys/fs/selinux/enforce") else {
        let c = h.read("/etc/selinux/config").ok_or(Skip::Absent("This system doesn't use SELinux".into()))?;
        let set = setting(&c);
        return Ok(vec![Finding::new(
            "selinux-off",
            Level::Note,
            "SELinux is switched off",
            "SELinux limits what a program can do if someone breaks into it. It's on by default in Rocky, and off here. Switching it back on needs care: every file has to get its label again, which can take a while at the next start.",
        )
        .saw(format!("/etc/selinux/config: SELINUX={set}"))
        .saw(h.read("/proc/cmdline").filter(|c| c.contains("selinux=0")).map(|_| "startup setting: selinux=0".to_string()).unwrap_or_default())
        .hand("Read how to do it safely:", "man 8 selinux")]);
    };
    let mut out = vec![];
    if on.trim() == "0" {
        let set = h.read("/etc/selinux/config").map(|c| setting(&c)).unwrap_or_default();
        let f = Finding::new("selinux-watching", Level::Note, "SELinux is only watching, not protecting", if set == "enforcing" { "Someone switched its protection off until the next restart, usually while testing. It writes down what it would have blocked, but blocks nothing." } else { "It's set to write down what it would have blocked, but it blocks nothing, also after a restart." })
            .saw("now: permissive")
            .saw(format!("at the next start: {set}"));
        out.push(if set == "enforcing" {
            f.fix(
                "Switch protection back on",
                "SELinux starts blocking again right away. If an app stops working because of it, Doctor can show what was blocked.",
                Job::EnforceSelinux,
            )
        } else {
            f.hand(
                "Protect from the next start on. Look at what it logged first, so nothing you need gets blocked:",
                "sudo sed -i 's/^SELINUX=.*/SELINUX=enforcing/' /etc/selinux/config",
            )
        });
    }
    match &ctx.o.denials {
        Some(d) => out.extend(explain(d)),
        None if out.is_empty() => {
            return Err(Skip::Unknown(
                "SELinux is on. What it blocked is in the security log, which only an administrator can read. Look deeper to include it.".into(),
            ))
        }
        None => {}
    }
    Ok(out)
}

fn setting(config: &str) -> String {
    config.lines().find_map(|l| l.trim().strip_prefix("SELINUX=")).unwrap_or("unknown").trim().to_lowercase()
}

fn explain(all: &[Denial]) -> Vec<Finding> {
    let mut out: Vec<Finding> = vec![];
    for d in all {
        let line = format!(
            "{} ({}) was refused {} on {} {} ({}), {} time{}",
            d.comm,
            d.source,
            d.perms,
            d.class,
            d.path.as_deref().unwrap_or(&d.name),
            d.target,
            d.count,
            if d.count == 1 { "" } else { "s" }
        );
        let id = match (&d.mislabeled, switch(d)) {
            (Some(p), _) => format!("selinux-label-{p}"),
            (None, Some(b)) => format!("selinux-{b}"),
            _ => format!("selinux-{}-{}", d.comm, d.target),
        };
        let id = crate::slug(&id);
        if let Some(f) = out.iter_mut().find(|f| f.id == id) {
            f.evidence.push(line);
            continue;
        }
        let verb = if d.permissive { "would have blocked" } else { "blocked" };
        out.push(match (&d.mislabeled, switch(d)) {
            (Some(top), _) => {
                let job = Job::FixLabel { path: top.clone() };
                let f = Finding::new(
                    id,
                    Level::Problem,
                    format!("SELinux {verb} {} from using {}", d.comm, d.path.as_deref().unwrap_or(top)),
                    format!("Every file has a label that says which programs may use it. {top} has the wrong one, most likely because it was moved here from another folder instead of copied. Putting the right label back is the proper repair; SELinux can stay on."),
                )
                .saw(line)
                .saw(format!("label now: {}, should be: {}", d.target, d.should_be.as_deref().unwrap_or("?")));
                if job.valid().is_ok() {
                    f.fix("Put the right label back", format!("Changes only the SELinux label of {top}{}. Contents, owner and permissions stay as they are.", if d.class == "file" && d.path.as_ref() == Some(top) { "" } else { " and of what's in it" }), job)
                } else {
                    f
                }
            }
            (None, Some(b)) => {
                let what = BOOLEANS.iter().find(|x| x.0 == b).map_or("", |x| x.1);
                Finding::new(id, Level::Problem, format!("SELinux {verb} something {} tried", d.comm), format!("This is off by default for safety, and there's a ready-made switch for it: {b}. It {what}. Only switch it on if you set {} up to do this. If you didn't, leave it blocked: that's SELinux doing its job.", d.comm))
                    .saw(line)
                    .fix("Allow it", format!("It {what}, now and after every restart. This loosens protection a little."), Job::AllowInSelinux { boolean: b.into() })
            }
            _ => Finding::new(id, Level::Note, format!("SELinux {verb} something {} tried", d.comm), "Doctor doesn't know a safe repair for this one. If everything you use works, you can leave it: many of these are harmless. If something is broken, the command below gives an explanation. Don't switch SELinux off to get around it.")
                .saw(line)
                .hand("Let SELinux explain it:", format!("sudo ausearch -m AVC -ts boot -c '{}' | audit2why", d.comm.replace('\'', ""))),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;
    use crate::Options;

    const RAW: &str = r#"type=AVC msg=audit(1798496367.318:380): avc:  denied  { read } for  pid=6108 comm="httpd" name="index.html" dev="vda4" ino=7523 scontext=system_u:system_r:httpd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=file permissive=0
type=SYSCALL msg=audit(1798496367.318:380): arch=c000003e syscall=257 success=no comm="httpd" exe="/usr/sbin/httpd"
type=AVC msg=audit(1798496368.318:381): avc:  denied  { open } for  pid=6108 comm="httpd" name="index.html" dev="vda4" ino=7523 scontext=system_u:system_r:httpd_t:s0 tcontext=unconfined_u:object_r:user_home_t:s0 tclass=file permissive=0
type=AVC msg=audit(1798496369.318:382): avc:  denied  { name_connect } for  pid=6108 comm="httpd" dest=8096 scontext=system_u:system_r:httpd_t:s0 tcontext=system_u:object_r:http_cache_port_t:s0 tclass=tcp_socket permissive=0
type=AVC msg=audit(1798496369.318:383): avc:  denied  { read } for  pid=9 comm=4D79204170 name="x" ino=1 scontext=a:b:foo_t:s0 tcontext=a:b:bar_t:s0 tclass=file permissive=0
"#;

    #[test]
    fn reading_the_log() {
        let d = parse(RAW);
        assert_eq!(d.len(), 3);
        assert_eq!((d[0].count, d[0].perms.as_str(), d[0].ino, d[0].target.as_str()), (2, "read open", 7523, "user_home_t"));
        assert_eq!(d[1].name, "port 8096");
        assert_eq!(d[2].comm, "My Ap");
        assert_eq!(unhex("1234"), "1234");
        assert_eq!(unhex("httpd"), "httpd");
    }

    #[test]
    fn each_kind_gets_its_own_answer() {
        let mut d = parse(RAW);
        d[0].path = Some("/var/www/html/index.html".into());
        d[0].mislabeled = d[0].path.clone();
        d[0].should_be = Some("httpd_sys_content_t".into());
        let f = explain(&d);
        assert_eq!(f[0].fixes[0].job, Job::FixLabel { path: "/var/www/html/index.html".into() });
        assert_eq!(f[1].fixes[0].job, Job::AllowInSelinux { boolean: "httpd_can_network_connect".into() });
        assert!(f[2].fixes.is_empty() && f[2].level == Level::Note);
    }

    #[test]
    fn never_fine_without_looking() {
        let h = pc().file("/sys/fs/selinux/enforce", "1");
        assert!(matches!(run(&Ctx::new(&h, &Options::default())), Err(Skip::Unknown(_))));
        let o = Options { denials: Some(vec![]), ..Default::default() };
        assert!(run(&Ctx::new(&h, &o)).is_ok_and(|f| f.is_empty()));
    }

    #[test]
    fn modes() {
        let h = |now: &str, set: &str| {
            pc().file("/sys/fs/selinux/enforce", now)
                .file("/etc/selinux/config", &format!("# SELINUX= can take\nSELINUX={set}\nSELINUXTYPE=targeted\n"))
        };
        assert_eq!(go(run, &h("0", "enforcing"))[0].fixes[0].job, Job::EnforceSelinux);
        assert!(go(run, &h("0", "permissive"))[0].fixes.is_empty());
        let off: Fake = pc().file("/etc/selinux/config", "SELINUX=disabled\n");
        assert_eq!(go(run, &off)[0].id, "selinux-off");
    }
}
