# Phosphor Doctor: Decisions

Numbered, never renumbered. A changed decision gets a new entry that says which one it replaces and why. D1–D9 are suite-wide and identical in every Phosphor repo.

### D1. Licence: GPL-3.0-or-later

Copyright held by Dennis Walter Godowsky personally, not the LLC. Names and icons are trademarks (see TRADEMARKS.md); forks rename. Matches every Phosphor app.

### D2. Docs before code

This repo starts as plans only, so the goals, paths and decisions are written down before development and don't get lost.

### D3. Zero telemetry, offline by default

No crash reporters, no analytics, no network code unless a feature needs it. Network features are off by default and announced first. CI proves it with `--selftest` under `unshare -rn`.

### D4. Main target: RHEL/Rocky 10+

It must work first and best there. Fedora, Debian and Arch are tested too.

### D5. Packages

AppImage, RPM (el10, `rpmbuild -ta` on clean Rocky, the reference build), .deb (Debian stable), Arch PKGBUILD, Flatpak (Flathub-shaped, not submitted yet), source tarball with vendored deps, SHA256SUMS.

### D6. Propose, preview, apply, journal, undo

Phosphor and local models only ever propose. A person approves every change in a preview. Applied changes are journaled and undoable where the job allows. There is no auto-apply switch.

### D7. Facts from code, words from the model

A deterministic engine computes, reads and checks. A model only explains, names, summarises and drafts, and its output is always labelled as AI. The app works fully with no model loaded.

### D8. Never run the GUI as root

Privileged steps go through a small helper with narrow polkit actions, one action per job.

### D9. Phosphor Modern look

Dark theme, thin white structure lines, phosphor green for meaning. Tokens copied from Phosphor Mic. Word icon per the suite design guide (https://github.com/The-Cate-Tech/phosphor-suite/blob/main/DESIGN-GUIDE.md).

### D10. Stack

Rust + GTK4/libadwaita, plus a plain-text CLI/TTY front end on the same engine. A polkit helper for fixes.

### D11. A command-line front end

`phosphor-doctor` has a plain-text CLI on the same engine as the window, for scripting, SSH and headless use.

### D12. Standalone app, not baked into Petra Setup or Phosphor (2026-12-20)

Doctor must work when Phosphor is broken, because Phosphor depends on the GPU stack and a broken GPU stack is Doctor's most common case.

### D13. CLI/TTY mode ships on day one: `phosphor-doctor scan`, `phosphor-doctor fix <id>` (2026-12-20)

Plain text, works at a TTY with no graphics and over SSH, so it also runs on the headless NAS. Fixes in a TTY go through pkexec with polkit's text agent.

### D14. The rules live in a shared crate, `petra-checks` (2026-12-20)

Petra Setup runs the same checks at the end of setup ("everything verified"); Doctor runs them on demand. Petra Setup installs Doctor by default but doesn't contain it. Phosphor reaches Doctor over the bus.
