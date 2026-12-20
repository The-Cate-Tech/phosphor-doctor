# Phosphor Doctor: Roadmap

## End goal

When something on a Linux PC breaks, anyone can find out what broke and fix it safely, in plain English, even with no graphics, without searching forums or pasting commands they don't understand.

## Milestones

| Version | Meaning |
|---|---|
| 0.0 (now) | Planning repo. Docs only. Open questions answered here first. |
| 0.1 | First usable release: the scope below, all packages, tested on Rocky 10 first. |
| 0.2+ | The "Later" list, one item at a time, each with its own decision entry. |
| 1.0 | Feature-complete for the end goal, tested on Petra and clean installs, docs current. |

## v0.1 scope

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

## Later

- A "describe it in your words" box ("my sound stopped"), which a model maps to rules.
- Boot-time comparison ("what changed since it last worked": packages, kernel, config), using Rewind's timeline.
- Petra Setup's post-setup verification page (uses petra-checks directly).

## Before code starts

1. Answer [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) and move each answer into [DECISIONS.md](DECISIONS.md).
2. Verify and record every licence listed in [LICENSING.md](LICENSING.md).
3. Make the icon with `tools/make-icon.py` per [docs/ICON.md](docs/ICON.md).
4. Copy the design tokens from Phosphor Mic.
