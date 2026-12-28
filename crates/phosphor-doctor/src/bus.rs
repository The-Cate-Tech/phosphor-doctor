// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Phosphor Link: JSON lines over `$XDG_RUNTIME_DIR/phosphor-doctor.sock`, mode 0600,
//! off by default. Phosphor or a local model can read findings and suggest one of
//! Doctor's own repairs. It can't run one: `propose_fix` only opens it on your screen.
//!
//! Requests: `{"id": 1, "tool": "findings", "args": {}}`
//! Replies:  `{"id": 1, "ok": true, "result": ...}` or `{"id": 1, "ok": false, "error": "..."}`

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

pub struct Request {
    pub tool: String,
    pub args: Value,
    pub reply: mpsc::Sender<Value>,
}

const MAX_LINE: u64 = 1 << 20;
const MAX_CLIENTS: usize = 8;

pub fn path() -> Option<PathBuf> {
    // Never in /tmp, where another account could get there first.
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("phosphor-doctor.sock"))
}

pub struct Bus {
    stop: Arc<AtomicBool>,
    path: PathBuf,
}

impl Bus {
    pub fn start(hand: impl Fn(Request) + Send + Sync + 'static) -> Result<Bus, String> {
        let path = path().ok_or("Phosphor Link needs a normal desktop session")?;
        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Err("Another Phosphor Doctor already has it open".into());
            }
            let _ = std::fs::remove_file(&path);
        }
        // The folder is already yours alone (0700). The umask belongs to the whole
        // process, so it isn't touched while other threads may be writing files.
        let l = UnixListener::bind(&path).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        l.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let (s, hand, n) = (stop.clone(), Arc::new(hand), Arc::new(AtomicUsize::new(0)));
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((c, _)) if n.load(Ordering::Relaxed) < MAX_CLIENTS => {
                        let (hand, n) = (hand.clone(), n.clone());
                        n.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            let _ = c.set_nonblocking(false);
                            let _ = c.set_write_timeout(Some(Duration::from_secs(2)));
                            serve(c, &*hand);
                            n.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(120)),
                }
            }
        });
        Ok(Bus { stop, path })
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(&self.path);
    }
}

fn serve(s: UnixStream, hand: &dyn Fn(Request)) {
    let Ok(mut out) = s.try_clone() else { return };
    let mut r = BufReader::new(s);
    loop {
        let mut line = String::new();
        match r.by_ref().take(MAX_LINE).read_line(&mut line) {
            Ok(n) if n > 0 && (n as u64) < MAX_LINE => {}
            _ => return,
        }
        if line.trim().is_empty() {
            continue;
        }
        let mut a = match serde_json::from_str::<Value>(&line) {
            Err(e) => err(format!("bad JSON: {e}")),
            Ok(v) => {
                let (tx, rx) = mpsc::channel();
                hand(Request { tool: v["tool"].as_str().unwrap_or("").into(), args: v["args"].clone(), reply: tx });
                let mut a = rx.recv().unwrap_or_else(|_| err("Doctor was closed"));
                a["id"] = v["id"].clone();
                a
            }
        };
        if a["id"].is_null() {
            a["id"] = Value::Null;
        }
        if out.write_all(format!("{a}\n").as_bytes()).is_err() {
            return;
        }
    }
}

pub fn ok(v: Value) -> Value {
    json!({ "ok": true, "result": v })
}
pub fn err(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

/// OpenAI-style function definitions, for `--tool-schema`.
pub fn tool_schema() -> Value {
    let f = |name: &str, about: &str, props: Value, need: Value| json!({ "type": "function", "function": { "name": name, "description": about, "parameters": { "type": "object", "properties": props, "required": need } } });
    let id = json!({ "id": { "type": "string", "description": "A finding's id, from scan or findings" } });
    json!([
        f("scan", "Check this PC now. Only reads. Returns the findings, worst first, and what could not be checked.", json!({}), json!([])),
        f("findings", "The findings of the last scan, without scanning again.", json!({}), json!([])),
        f("explain", "Everything Doctor knows about one finding: the explanation, the log lines it rests on, the repairs Doctor can make, and the steps to do by hand.", id.clone(), json!(["id"])),
        f("propose_fix", "Open one of Doctor's own repairs on the user's screen. The user reads it and decides. This never runs anything, and commands of your own are not accepted.", json!({ "id": id["id"], "fix": { "type": "integer", "minimum": 1, "description": "Which of the finding's repairs, from 1" } }), json!(["id"])),
        f("report_redacted", "The report for asking others for help, with names, addresses and serial numbers removed.", json!({}), json!([])),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_tool_runs_a_repair() {
        let s = tool_schema();
        let names: Vec<&str> = s.as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["scan", "findings", "explain", "propose_fix", "report_redacted"]);
    }

    #[test]
    fn talks_over_a_socket() {
        let (a, b) = UnixStream::pair().unwrap();
        std::thread::spawn(move || serve(b, &|r| r.reply.send(ok(json!(r.tool))).unwrap()));
        let mut w = a.try_clone().unwrap();
        w.write_all(b"{\"id\":7,\"tool\":\"scan\"}\nnonsense\n").unwrap();
        let mut l = BufReader::new(a).lines();
        let v: Value = serde_json::from_str(&l.next().unwrap().unwrap()).unwrap();
        assert_eq!((v["id"].as_i64(), v["result"].as_str()), (Some(7), Some("scan")));
        assert!(l.next().unwrap().unwrap().contains("bad JSON"));
    }
}
