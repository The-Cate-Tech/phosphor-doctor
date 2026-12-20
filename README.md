# Phosphor Doctor

The "something's wrong" app. It reads the system's own logs, says in plain English what broke, and shows the exact fix before anything runs.

> **Status: planning.** No code yet. This repo holds the goals, decisions and plans so the idea is fully written down before development starts. Part of the [Phosphor suite](https://github.com/The-Cate-Tech/phosphor-suite) by Cate-Tech.

## End goal

When something on a Linux PC breaks, anyone can find out what broke and fix it safely, in plain English, even with no graphics, without searching forums or pasting commands they don't understand.

## What it will do

- It teaches. Every fix shows the command, what each part does, and what it will change. "Open in Pt" lets you run it yourself instead.
- A known-issues library comes first. Hand-written rules catch the common breakages before any model is involved:
  - the NVIDIA module not loaded, or the MOK not enrolled
  - a full disk or full /boot
  - SELinux denials
  - failed units
  - DNS down
  - a broken repo or GPG key
  - the audio sink missing
- Works when graphics don't. The CLI/TTY mode runs at a text console with no desktop and over SSH, which is exactly where people end up when a GPU driver breaks.
- Redacted "ask for help" report: a one-click bundle for a forum or a friend. Hostname, username, IPs, MACs and serials are scrubbed, and the report is previewed before it's saved.
- History: what broke, when, and what fixed it, so repeat problems are recognised.

## First release (v0.1)

- CLI/TTY front end and the GUI, both on the same engine.
- Collectors, all read-only:
  - `journalctl -o json` (this boot and the previous one)
  - the kernel log
  - `systemctl --failed`
  - SELinux denials (ausearch, and setroubleshoot text if present)
  - dnf history
  - disk usage
  - network reachability (local only, no external ping unless you allow it)
- A rules engine: each rule gives a symptom, evidence, a plain explanation and a fix recipe.
- Fixes run through polkit with narrow actions. Each run is journaled, and undo is shown where possible.
- A "Scan my system" button, a list of findings, and a detail pane.

See [ROADMAP.md](ROADMAP.md) for what comes after.

## How it fits the suite

Group: **Newcomer rescue**.

- petra-setup (shares the petra-checks crate)
- Phosphor (talks to it over the bus)
- Rewind ("what changed since it last worked")
- Disk (full-disk rules)
- Drivers (GPU rules)
- Scan (printer rules)

Every Phosphor app follows the same rules: zero telemetry, works fully without AI, a local model may only propose and a person approves, GPL-3.0-or-later, RHEL/Rocky 10+ first.

## Where things will live

| What | Where |
|---|---|
| Settings | `~/.config/phosphor-doctor/` |
| App data and the change journal | `~/.local/share/phosphor-doctor/journal.jsonl` |
| Cache (safe to delete) | `~/.cache/phosphor-doctor/` |
| Phosphor bus socket (off by default) | `$XDG_RUNTIME_DIR/phosphor-doctor.sock` (mode 0600) |
| polkit actions | `io.github.the_cate_tech.PhosphorDoctor.<job>`, one per job, in `/usr/share/polkit-1/actions/io.github.the_cate_tech.PhosphorDoctor.policy` |
| History of findings and fixes | `~/.local/share/phosphor-doctor/history.jsonl` |
| Saved redacted reports | `~/Documents/Doctor Reports/` (chosen on save) |
| Recipe library (shipped) | `/usr/share/phosphor-doctor/recipes/` |

## Identity

- Command: `phosphor-doctor`
- App ID: `io.github.the_cate_tech.PhosphorDoctor`
- Repo: `The-Cate-Tech/phosphor-doctor`

## Docs

| File | What's in it |
|---|---|
| [ROADMAP.md](ROADMAP.md) | v0.1 scope, what comes later, milestones |
| [DECISIONS.md](DECISIONS.md) | Every decision so far, numbered, with the reason |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Stack, parts, paths, how Phosphor connects |
| [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) | What must be decided before code |
| [LICENSING.md](LICENSING.md) | Licence, every dependency and how it's used |
| [PRIVACY.md](PRIVACY.md) | Exactly what touches the network, and what never does |
| [TESTING.md](TESTING.md) | The manual and CI test plan |
| [docs/HANDOFF.md](docs/HANDOFF.md) | The original planning brief, kept as written |
| [docs/ICON.md](docs/ICON.md) | Icon spec |
| [CHANGELOG.md](CHANGELOG.md), [TRADEMARKS.md](TRADEMARKS.md) | History, name and icon rules |

## Licence

GPL-3.0-or-later. Copyright (C) 2026 Dennis Walter Godowsky. See [LICENSE](LICENSE) and [LICENSING.md](LICENSING.md).
