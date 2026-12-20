> Kept as written when the repo was created. Later changes go in DECISIONS.md, not here.

# Phosphor Doctor — Handoff

The "something's wrong" app. It reads the system's own logs, says in plain English what broke, and shows the exact fix before anything runs.

- Repo The-Cate-Tech/phosphor-doctor. App ID io.github.the_cate_tech.PhosphorDoctor. Command `phosphor-doctor`.
- Icon: a black PC tower front panel with a white heartbeat (ECG) line across it, "Doctor" in green.
- Stack: Rust + GTK4/libadwaita, plus a plain-text CLI/TTY front end on the same engine. A polkit helper for fixes.

## What sets it apart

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

## Decisions (2026-12-20)

1. Standalone app, not baked into Petra Setup or Phosphor. Doctor must work when Phosphor is broken, because Phosphor depends on the GPU stack and a broken GPU stack is Doctor's most common case.
2. CLI/TTY mode ships on day one: `phosphor-doctor scan`, `phosphor-doctor fix <id>`. Plain text, works at a TTY with no graphics and over SSH, so it also runs on the headless NAS. Fixes in a TTY go through pkexec with polkit's text agent.
3. The rules live in a shared crate, `petra-checks`. Petra Setup runs the same checks at the end of setup ("everything verified"); Doctor runs them on demand. Petra Setup installs Doctor by default but doesn't contain it. Phosphor reaches Doctor over the bus.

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

## Phosphor and local models

- Model: explains a finding in plainer words, answers follow-up questions, and maps free-text symptoms to collectors. It never invents a fix. Fixes come only from the recipe library.
- Unknown errors: the model may draft a possible explanation, labelled "AI guess, not verified", with no run button.
- Bus tools: `scan`, `findings`, `explain`, `propose_fix`, `report_redacted`. Phosphor can say "Doctor found 2 problems" by voice.
- Fence: read-only collectors are always allowed. Fixes are proposed only, and Dennis approves each one.

## Licensing notes

- Read logs by calling system tools or through D-Bus. Don't vendor them.
- The recipe library is original writing, GPL-3.0-or-later. If text is adapted from Rocky or Fedora docs, check their licence and record it in LICENSING.md.

## Open questions for Dennis

1. Should v0.1 cover only Rocky/RHEL 10, or Fedora too?
2. Should the redacted report also have a "copy for Claude/Phosphor" form?
3. Can fixes chain (several steps) in v0.1, or one step only?
4. Where does the petra-checks crate live: inside petra-setup's repo, or its own repo?
