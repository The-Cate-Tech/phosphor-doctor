// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Phosphor Doctor in the terminal. Works without a desktop, over SSH, and at the
//! text screen you land on when graphics are what broke. Links no GTK on purpose (D16).

use petra_checks::{scan, Finding, Fix, Level, Options, Outcome, Real, Scan, CHECKS};
use phosphor_doctor::history::{changes, History};
use phosphor_doctor::settings::Settings;
use phosphor_doctor::text::{tame, when, wrap};
use phosphor_doctor::{bus, connector, report, runner, selftest, BYLINE, HOME_PAGE, VERSION};
use std::io::{IsTerminal, Write};
use std::process::{Command, ExitCode};

const HELP: &str = "Phosphor Doctor: finds what's wrong with this PC and says it in plain English

  phosphor-doctor                  open the window, or scan if there's no desktop
  phosphor-doctor scan             check this PC
      --deep                       also read the security log (asks for your password)
      --online                     also test the internet (contacts mirrors.rockylinux.org)
      --all                        also list what was checked and fine
      --json                       for other programs
  phosphor-doctor explain ID       everything about one finding
  phosphor-doctor open ID          the same in the window, after looking again
  phosphor-doctor fix ID           show a repair, and make it if you say yes
  phosphor-doctor history          what was found and changed before
  phosphor-doctor undo NUMBER      take a change back
  phosphor-doctor report           a report for asking for help, without your names and addresses
      --ai                         with instructions for an AI assistant on top
      --save FILE                  write it to a file
  phosphor-doctor link [on|off]    let Phosphor Local AI ask Doctor things (off at first)
  phosphor-doctor call TOOL [JSON] what Phosphor Local AI runs: one question, one answer
  phosphor-doctor --selftest       check that Doctor itself works here
  phosphor-doctor --tool-schema    what Phosphor and local AI models can ask it
  phosphor-doctor --version

ID is the word in [brackets] in a scan, or its number. Scanning only reads.
Nothing is ever changed without you agreeing to the exact command first.";

struct Say {
    color: bool,
    width: usize,
}

impl Say {
    fn new() -> Say {
        let tty = std::io::stdout().is_terminal();
        let mut w: libc::winsize = unsafe { std::mem::zeroed() };
        unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut w) };
        let width = if tty && w.ws_col > 0 { (w.ws_col as usize).clamp(40, 92) } else { 80 };
        Say { color: tty && std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").is_ok_and(|t| t != "dumb"), width }
    }
    fn c(&self, code: &str, t: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{t}\x1b[0m")
        } else {
            t.to_string()
        }
    }
    fn green(&self, t: &str) -> String {
        self.c("32", t)
    }
    fn dim(&self, t: &str) -> String {
        self.c("2", t)
    }
    fn bold(&self, t: &str) -> String {
        self.c("1", t)
    }
    fn wrap(&self, t: &str, indent: &str) {
        print!("{}", wrap(&tame(&t.replace('\n', " ")), self.width, indent));
    }
    // Words, not symbols: the text screen without a desktop can't draw many symbols.
    fn level(&self, l: Level) -> String {
        match l {
            Level::Serious => self.c("1;31", "SERIOUS"),
            Level::Problem => self.c("1;33", "PROBLEM"),
            Level::Note => self.c("1;36", "NOTE"),
        }
    }
}

fn main() -> ExitCode {
    // `phosphor-doctor scan | head` ends quietly.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let r = match args.first().map(String::as_str) {
        None => return open(),
        Some("--help" | "-h" | "help") => {
            println!("{HELP}\n\nPhosphor Doctor {VERSION}. {BYLINE}\n{HOME_PAGE}");
            Ok(0)
        }
        Some("--version" | "-V") => {
            println!("phosphor-doctor {VERSION}");
            Ok(0)
        }
        Some("--selftest") => Ok(selftest::run() as u8),
        Some("--tool-schema") => {
            println!("{}", serde_json::to_string_pretty(&bus::tool_schema()).unwrap());
            Ok(0)
        }
        Some("scan") => cmd_scan(&args[1..]),
        Some("explain" | "show") => cmd_explain(&args[1..]),
        Some("open") => cmd_open(&args[1..]),
        Some("fix") => cmd_fix(&args[1..]),
        Some("history") => cmd_history(),
        Some("undo") => cmd_undo(&args[1..]),
        Some("link") => cmd_link(&args[1..]),
        Some("call") => cmd_call(&args[1..]),
        Some("report") => cmd_report(&args[1..]),
        Some(x) => {
            eprintln!("phosphor-doctor: there's no command {x:?}\n\n{HELP}");
            Ok(2)
        }
    };
    match r {
        Ok(n) => ExitCode::from(n),
        Err(e) => {
            let _ = std::io::stdout().flush();
            eprint!("{}", wrap(&tame(&e), Say::new().width, ""));
            ExitCode::from(2)
        }
    }
}

/// The window if there is a desktop, else a scan right here.
fn open() -> ExitCode {
    if let Some(w) = phosphor_doctor::window() {
        match Command::new(w).status() {
            Ok(s) if s.success() => return ExitCode::SUCCESS,
            // 127: a library the window needs isn't there.
            Ok(s) if s.code() == Some(127) => {
                eprintln!("The window needs GTK 4: sudo dnf install gtk4 libadwaita libglvnd-gles\nHere is the scan in the terminal instead.\n")
            }
            _ => eprintln!("The window couldn't open. Here is the scan in the terminal instead.\n"),
        }
    }
    ExitCode::from(cmd_scan(&[]).unwrap_or(2))
}

fn take(args: &[String], known: &[&str]) -> Result<Vec<String>, String> {
    match args.iter().find(|a| a.starts_with('-') && !known.contains(&a.as_str())) {
        Some(a) => Err(format!("There's no option {a} here. See phosphor-doctor --help")),
        None => Ok(args.iter().filter(|a| !a.starts_with('-')).cloned().collect()),
    }
}

fn full_scan(o: &Options, quiet: bool) -> Scan {
    let live = !quiet && std::io::stderr().is_terminal();
    let n = std::sync::atomic::AtomicUsize::new(0);
    if live {
        eprint!("Looking...");
    }
    let s = scan(&Real, o, &|c| {
        if live {
            let n = n.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            eprint!("\r\x1b[KLooking... {n} of {}: {}", CHECKS.len(), c.title);
        }
    });
    if live {
        eprint!("\r\x1b[K");
    }
    s
}

fn cmd_scan(args: &[String]) -> Result<u8, String> {
    if !take(args, &["--deep", "--online", "--all", "--json"])?.is_empty() {
        return Err("scan takes no words after it. See phosphor-doctor --help".into());
    }
    let has = |a: &str| args.iter().any(|x| x == a);
    let p = Say::new();
    let mut o = Options { online: has("--online") || Settings::load().online, denials: None };
    if has("--deep") {
        o.denials = Some(runner::denials(true)?);
    }
    let s = full_scan(&o, has("--json"));
    History::open().note(&s);
    let worst = s.findings.iter().any(|f| f.level < Level::Note);
    if has("--json") {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "version": VERSION, "findings": s.findings, "checks": s.checks })).unwrap());
        return Ok(worst.into());
    }
    let count = |l| s.findings.iter().filter(|f| f.level == l).count();
    let many = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    println!();
    if s.findings.is_empty() {
        let all = !s.checks.iter().any(|c| matches!(c.outcome, Outcome::Unknown(_)));
        println!("{}", p.green(if all { "Doctor found nothing wrong." } else { "Doctor found nothing wrong in what it could check." }));
    } else {
        let parts: Vec<String> = [(count(Level::Serious), "serious problem"), (count(Level::Problem), "problem"), (count(Level::Note), "note")]
            .into_iter()
            .filter(|x| x.0 > 0)
            .map(|x| many(x.0, x.1))
            .collect();
        println!("{}", p.bold(&format!("Doctor found {}.", parts.join(", "))));
    }
    for (i, f) in s.findings.iter().enumerate() {
        println!("\n{:>2}. {}  {}", i + 1, p.level(f.level), p.bold(&tame(&f.title)));
        p.wrap(&f.what, "    ");
        println!("    {}{}", p.dim(&format!("[{}]", f.id)), if f.fixes.is_empty() { "" } else { " Doctor can repair this" });
    }
    let unknown: Vec<_> = s.checks.iter().filter_map(|c| if let Outcome::Unknown(w) = &c.outcome { Some((c, w)) } else { None }).collect();
    if !unknown.is_empty() {
        println!("\n{}", p.bold("Couldn't check:"));
        for (c, w) in unknown {
            p.wrap(&format!("{}: {w}", c.title), "  ");
        }
    }
    let fine: Vec<_> = s.checks.iter().filter(|c| matches!(c.outcome, Outcome::Fine(_))).collect();
    if has("--all") {
        println!("\n{}", p.bold("Checked and fine:"));
        for c in &s.checks {
            match &c.outcome {
                Outcome::Fine(w) => println!("  {}: {}", c.title, tame(w)),
                Outcome::Absent(w) => println!("  {}", p.dim(&format!("{}: {w}", c.title))),
                _ => {}
            }
        }
    } else if !fine.is_empty() {
        println!();
        p.wrap(&format!("Fine: {}", fine.iter().map(|c| c.title.as_str()).collect::<Vec<_>>().join(", ")), "");
    }
    println!();
    if !s.findings.is_empty() {
        println!("Read more:   phosphor-doctor explain 1");
        if let Some(i) = s.findings.iter().position(|f| !f.fixes.is_empty()) {
            println!("Repair it:   phosphor-doctor fix {}", i + 1);
        }
    }
    if !s.deep && s.checks.iter().any(|c| c.id == "selinux" && matches!(c.outcome, Outcome::Unknown(_))) {
        println!("Look deeper: phosphor-doctor scan --deep");
    }
    Ok(worst.into())
}

/// A finding by number in the last scan, by id, or by the start of an id. Looked at afresh.
fn find(what: &str) -> Result<(Finding, Options), String> {
    let last = History::open().last().ok_or("Scan first: phosphor-doctor scan")?;
    let all = &last.scan.findings;
    let old = match what.parse::<usize>() {
        Ok(n) => all.get(n.wrapping_sub(1)).ok_or(format!("The last scan had {} findings.", all.len()))?,
        Err(_) => match all.iter().find(|f| f.id == what) {
            Some(f) => f,
            None => match all.iter().filter(|f| f.id.starts_with(what)).collect::<Vec<_>>()[..] {
                [f] => f,
                [] => return Err(format!("Nothing called {what} was in the last scan. Scan again: phosphor-doctor scan")),
                ref many => return Err(format!("{what} could be {}.", many.iter().map(|f| f.id.as_str()).collect::<Vec<_>>().join(" or "))),
            },
        },
    };
    runner::refresh(old, &last.scan)
}

fn cmd_explain(args: &[String]) -> Result<u8, String> {
    let w = take(args, &[])?;
    let [w] = &w[..] else { return Err("Which one? For example: phosphor-doctor explain 1".into()) };
    let (f, _) = find(w)?;
    let p = Say::new();
    println!("\n{}  {}\n", p.level(f.level), p.bold(&tame(&f.title)));
    p.wrap(&f.what, "");
    if let Some(r) = History::open().recall(&f.id) {
        println!();
        p.wrap(&r, "");
    }
    if !f.evidence.is_empty() {
        println!("\n{}", p.bold("What Doctor saw"));
        f.evidence.iter().for_each(|e| println!("  {}", p.dim(&tame(e))));
    }
    for (i, x) in f.fixes.iter().enumerate() {
        println!("\n{}", p.bold(&format!("Repair{}: {}", if f.fixes.len() > 1 { format!(" {}", i + 1) } else { String::new() }, x.title)));
        teach(&p, x);
        println!("  Make this repair: phosphor-doctor fix {}{}", f.id, if i > 0 { format!(" {}", i + 1) } else { String::new() });
    }
    if !f.by_hand.is_empty() {
        println!("\n{}", p.bold("By hand"));
        for h in &f.by_hand {
            p.wrap(&h.why, "  ");
            println!("    {}\n", p.green(&tame(&h.command)));
        }
    }
    Ok(0)
}

/// What Phosphor Help runs: shows a finding, and nothing else (D38).
fn cmd_open(args: &[String]) -> Result<u8, String> {
    let w = take(args, &[])?;
    let [id] = &w[..] else { return Err("Which one? For example: phosphor-doctor open boot-full".into()) };
    if !phosphor_doctor::is_id(id) {
        return Err("That isn't a finding's id. They look like: service-cups".into());
    }
    if let Some(w) = phosphor_doctor::window() {
        if Command::new(w).arg(format!("--show={id}")).status().is_ok_and(|s| s.success()) {
            return Ok(0);
        }
    }
    // No window here: look again, then say it in the terminal.
    History::open().note(&full_scan(&Options { online: Settings::load().online, denials: None }, false));
    cmd_explain(std::slice::from_ref(id))
}

fn teach(p: &Say, x: &Fix) {
    println!("    {}", p.green(&tame(&x.job.line())));
    let parts = x.job.parts();
    let w = parts.iter().map(|q| q.0.chars().count()).max().unwrap_or(0).min(30);
    for (word, about) in parts.iter().map(|q| (tame(&q.0), &q.1)) {
        println!("      {word:<w$}  {}", p.dim(about));
    }
    println!();
    p.wrap(&x.changes, "  ");
    p.wrap(x.job.undo_text().unwrap_or(x.job.lasting_text()), "  ");
    if let Some(t) = x.job.takes() {
        p.wrap(t, "  ");
    }
}

fn cmd_fix(args: &[String]) -> Result<u8, String> {
    let w = take(args, &[])?;
    if w.is_empty() || w.len() > 2 {
        return Err("Which one? For example: phosphor-doctor fix 1".into());
    }
    let p = Say::new();
    let (f, o) = find(&w[0])?;
    if f.fixes.is_empty() {
        return Err(format!("Doctor has no repair of its own for this. What you can do by hand: phosphor-doctor explain {}", f.id));
    }
    let n = match w.get(1) {
        Some(n) => n
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=f.fixes.len()).contains(n))
            .ok_or(format!("There are {} repairs to choose from.", f.fixes.len()))?,
        None => 1,
    };
    let x = &f.fixes[n - 1];
    println!("\n{}  {}\n", p.level(f.level), p.bold(&tame(&f.title)));
    println!("{}", p.bold(&x.title));
    teach(&p, x);
    if f.fixes.len() > 1 && w.len() == 1 {
        println!();
        p.wrap(
            &format!("There {} too: phosphor-doctor explain {}", if f.fixes.len() == 2 { "is another repair" } else { "are other repairs" }, f.id),
            "  ",
        );
    }
    if let Some(r) = History::open().recall(&f.id) {
        println!();
        p.wrap(&r, "  ");
    }
    println!();
    // No --yes on purpose: a person reads it and agrees, each time (D6).
    if !std::io::stdin().is_terminal() {
        return Err("Repairs need a person at the keyboard to agree. Nothing was changed.".into());
    }
    print!("Run this? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut a = String::new();
    let _ = std::io::stdin().read_line(&mut a);
    if !matches!(a.trim().to_lowercase().as_str(), "y" | "yes") {
        println!("Nothing was changed.");
        return Ok(1);
    }
    println!("Working...");
    let d = runner::run(&x.job, true)?;
    if !d.output.trim().is_empty() {
        println!();
        d.output.lines().rev().take(30).collect::<Vec<_>>().iter().rev().for_each(|l| println!("  {}", p.dim(&tame(l))));
        println!();
    }
    let mut log = History::open();
    if !d.worked {
        log.tried(&f.check, &f.id, &f.title, &x.title, Some(false));
        println!("{}", p.c("1;31", "The command reported an error, so this may not be repaired."));
        return Ok(1);
    }
    let after = runner::look_again(&f, &x.job, &o);
    log.tried(&f.check, &f.id, &f.title, &x.title, runner::helped(d.worked, &after));
    let code = match after {
        Ok(None) => {
            println!("{}", p.green("Done. Doctor looked again, and the problem is gone."));
            0
        }
        Err(e) => {
            println!("{}", p.green("Done."));
            p.wrap(&e, "");
            0
        }
        Ok(Some(_)) => {
            println!("{}", p.c("1;33", "The repair ran, but the problem is still there."));
            p.wrap(&format!("See what else you can do: phosphor-doctor explain {}", f.id), "");
            1
        }
    };
    if !d.id.is_empty() && changes().iter().any(|r| r.0.id == d.id && r.1) {
        println!("Take it back with: phosphor-doctor undo {}", d.id);
    }
    Ok(code)
}

fn cmd_undo(args: &[String]) -> Result<u8, String> {
    let w = take(args, &[])?;
    let [id] = &w[..] else { return Err("Which change? The numbers are in: phosphor-doctor history".into()) };
    let p = Say::new();
    let all = changes();
    let (r, can) = all.iter().find(|r| r.0.id.eq_ignore_ascii_case(id)).ok_or(format!("There's no change {id} in the history."))?;
    if !can {
        return Err(format!("{} can't be undone, or already was.", r.id));
    }
    println!("\nThis takes back: {}", tame(&r.command));
    println!("by running:");
    let steps = r.undo().unwrap_or_default();
    for s in steps.iter().take(5) {
        println!("    {}{}", if r.id.starts_with('S') { "sudo " } else { "" }, p.green(&tame(&petra_checks::jobs::quoted(s))));
    }
    if steps.len() > 5 {
        println!("    and {} more like it", steps.len() - 5);
    }
    if !std::io::stdin().is_terminal() {
        return Err("Undoing needs a person at the keyboard to agree. Nothing was changed.".into());
    }
    print!("\nRun this? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut a = String::new();
    let _ = std::io::stdin().read_line(&mut a);
    if !matches!(a.trim().to_lowercase().as_str(), "y" | "yes") {
        println!("Nothing was changed.");
        return Ok(1);
    }
    let d = runner::undo(id, true)?;
    d.output.lines().for_each(|l| println!("  {}", p.dim(&tame(l))));
    println!("{}", if d.worked { p.green("Taken back.") } else { p.c("1;31", "That reported an error; it may not be taken back completely.") });
    Ok(u8::from(!d.worked))
}

fn cmd_history() -> Result<u8, String> {
    let p = Say::new();
    let h = History::open();
    println!("\n{}", p.bold("Changes Doctor made"));
    let c = changes();
    if c.is_empty() {
        println!("  None.");
    }
    for (r, can) in c.iter().take(30) {
        let note = match (&r.undoes, r.worked, can) {
            (Some(u), ..) => format!("took back {u}"),
            (_, false, _) => "reported an error".into(),
            (_, _, true) => format!("undo with: phosphor-doctor undo {}", r.id),
            _ => String::new(),
        };
        println!("  {:<4} {}  {}", r.id, when(r.time), tame(&r.command));
        if !note.is_empty() {
            println!("       {}", p.dim(&note));
        }
    }
    println!("\n{}", p.bold("What was found"));
    if h.events.is_empty() {
        println!("  Nothing yet.");
    }
    for e in h.events.iter().rev().take(40) {
        let what = match e.kind.as_str() {
            "found" => p.c("33", "found "),
            "gone" => p.green("gone  "),
            _ => p.c("36", "repair"),
        };
        let more = match (&e.repair, e.worked) {
            (Some(r), Some(true)) => format!(": {r}"),
            (Some(r), None) => format!(": {r} (result not seen yet)"),
            (Some(r), _) => format!(": {r} (didn't solve it)"),
            _ => String::new(),
        };
        println!("  {}  {what}  {}{more}", when(e.time), tame(&e.title));
    }
    Ok(0)
}

fn cmd_link(args: &[String]) -> Result<u8, String> {
    let mut s = Settings::load();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        [w @ ("on" | "off")] => {
            // The one thing a program on the other end must not decide for itself.
            if w == "on" && !std::io::stdin().is_terminal() {
                return Err("Switching Phosphor Link on needs a person at the keyboard.".into());
            }
            s.bus = w == "on";
            s.save();
            if Settings::load().bus != s.bus {
                return Err("The setting couldn't be saved in your home folder.".into());
            }
        }
        _ => return Err("Use: phosphor-doctor link on, or: phosphor-doctor link off".into()),
    }
    let p = Say::new();
    println!("Phosphor Link is {}.", if s.bus { "on" } else { "off" });
    p.wrap(
        if s.bus {
            "Phosphor Local AI can scan, read what was found (without your names and addresses), and ask for one of Doctor's repairs. Nothing runs until you agree to it in Doctor's window."
        } else {
            "Nothing can ask Doctor anything. Switch it on with: phosphor-doctor link on"
        },
        "",
    );
    Ok(0)
}

/// Always one line of JSON, also when something is wrong: a program reads this.
fn cmd_call(args: &[String]) -> Result<u8, String> {
    let more = match args.get(1).map(|a| a.trim()).filter(|a| !a.is_empty()) {
        None => Ok(serde_json::json!({})),
        Some(t) => {
            serde_json::from_str::<serde_json::Value>(t).ok().filter(|v| v.is_object()).ok_or("The part after the tool's name must be a JSON object")
        }
    };
    let a = match (args.first(), more) {
        _ if args.len() > 2 => bus::err("Give one tool and one JSON object"),
        (None, _) => bus::err("Which tool? phosphor-doctor --tool-schema lists them"),
        (_, Err(e)) => bus::err(e),
        (Some(t), Ok(v)) => connector::call(t, v, Settings::load().bus),
    };
    println!("{a}");
    Ok(u8::from(a["ok"] != true))
}

fn cmd_report(args: &[String]) -> Result<u8, String> {
    let ai = args.iter().any(|a| a == "--ai");
    let file = match args.iter().position(|a| a == "--save") {
        Some(i) => Some(args.get(i + 1).filter(|f| !f.starts_with('-')).ok_or("--save needs a file name after it")?.clone()),
        None => None,
    };
    let rest = take(args, &["--ai", "--save"])?;
    if rest.len() > usize::from(file.is_some()) {
        return Err("report takes only --ai and --save FILE".into());
    }
    let s = full_scan(&Options { online: Settings::load().online, denials: None }, true);
    let t = report::write(&Real, &s, ai);
    println!("{t}");
    let p = Say::new();
    if let Some(f) = file {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        o.open(&f).and_then(|mut o| o.write_all(t.as_bytes())).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!("{f} already exists, so nothing was saved. Choose another name.")
            } else {
                format!("{f}: {e}")
            }
        })?;
        eprintln!("{}", p.green(&format!("Saved as {f}")));
    }
    eprintln!("Doctor took out names, addresses and serial numbers it knows of. Read it once before you share it.");
    Ok(0)
}
