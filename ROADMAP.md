# Phosphor Doctor: Roadmap

## End goal

When something on a Linux PC breaks, anyone can find out what broke and fix it safely, in plain English, even with no graphics, without searching forums or pasting commands they don't understand.

## Milestones

| Version | Meaning |
|---|---|
| 0.0 | Planning repo. Docs only. |
| 0.1 | The scope below, as an RPM for Rocky and RHEL 10. |
| 0.2 (now) | The connector for Phosphor Local AI, and fixes from a full read-through. |
| 0.3+ | The "Later" list, one item at a time, each with its own decision entry. |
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

- The other end of the connector: "Phosphor apps on this PC" in Phosphor Local AI's TOOLS menu. Planned for its next update.
- The hands-on checks on real hardware listed in [TESTING.md](TESTING.md), first of all NVIDIA.
- More to look at: printing, Bluetooth, Flatpak apps, firmware updates.
- A "describe it in your words" box ("my sound stopped"), which a model maps to checks.
- "What changed since it last worked" (packages, kernel, settings), using Rewind's timeline.
- Phosphor Petra Installer's page after setup, through `phosphor-doctor scan --json`.
