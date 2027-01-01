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

### D15. v0.1 covers Rocky and RHEL 10 only (2026-12-28)

Dennis's go-ahead of Dec 28. The rules know Rocky's tools, paths and package names. Other systems get a scan with more "couldn't check", never a wrong "fine".

### D16. The terminal program links no GTK (2026-12-28)

`phosphor-doctor` and the window are two programs. A broken graphics stack is Doctor's most common case, and a program linked to GTK wouldn't even start there. The RPM only *recommends* GTK, so a headless NAS can leave it out with `--setopt=install_weak_deps=False`.

### D17. One repair is one command (2026-12-28)

No chains in 0.1. One command can be read, understood and taken back; five can't. A finding may offer several repairs to choose from.

### D18. Repairs are built in one place (2026-12-28)

`petra-checks/src/jobs.rs` turns a job into its command. The window, the terminal and the root helper all use that same code, so the command you read is the one that runs. The helper takes a job name and one or two values, never a command, and checks both again.

### D19. The helper checks that a repair is called for (2026-12-28)

It only restarts a service that has really failed, only relabels a file whose label is really wrong, only removes the kernels that are old by its own count (D37). Knowing the password isn't enough to use Doctor's helper for something else.

### D20. "Couldn't check" is never "fine" (2026-12-28)

Every check ends in one of four ways: fine, found, couldn't look (and why), or not on this PC. On Rocky 10 an ordinary account can't read what SELinux blocked, so without "Look deeper" the SELinux check says exactly that. A test runs all checks on a PC where nothing can be read and fails if one says fine.

### D21. Undo trusts only the helper's own notes (2026-12-28)

Changes made as administrator are written to `/var/lib/phosphor-doctor/journal.jsonl`, which only root can write. Undo takes a number from that list, not a command or an old value from whoever asks. Replaces the planned single journal in the home folder.

### D22. No `--yes` (2026-12-28)

The terminal asks each time and refuses without a person at a keyboard. Follows from D6.

### D23. Doctor looks again after a repair (2026-12-28)

"The command worked" isn't "the problem is gone". It repeats the check and says which it is. A repair that didn't help is remembered and mentioned the next time.

### D24. RPM only in 0.1 (2026-12-28)

An AppImage or Flatpak can't install a root helper with its polkit policy by itself, and a Doctor that can't repair isn't worth shipping. Narrows D5; follows the suite rule that the RPM in the Phosphor repository is the release.

### D25. petra-checks lives in this repo (2026-12-28)

As its own crate, without GTK. Phosphor Petra Installer is Python, so it can use the same checks through `phosphor-doctor scan --json`. It moves to its own repo if a second Rust app needs it. Settles how D14 works in practice.

### D26. No model inside Doctor yet (2026-12-28)

0.1 explains everything itself. Phosphor Link (off by default) lets Phosphor or a local model read findings and put one of Doctor's own repairs on the screen. It can't run one, and it can't suggest a command of its own. `report --ai` writes a report with instructions for any assistant.

### D27. Secure Boot, /etc/fstab, damaged drives: explained, not done (2026-12-28)

Enrolling a key needs a person at the blue screen, a wrong fstab edit stops the PC from starting, and repairing a file system can lose files. Doctor shows the steps and says what to do first.

### D28. The icon is a stethoscope (Dennis, 2026-12-28)

Replaces the planned PC tower with a heartbeat line.

### D29. No restart is offered while the next start is at risk (2026-12-28)

If the newest kernel has no NVIDIA driver, no start file, or fstab wants a missing drive, the "restart is waiting" finding says to wait instead of showing the restart command.

### D30. Doctor doesn't rebuild the package list itself (2026-12-28)

It was a repair until the test in a Rocky 10.3 VM: on a damaged database, `rpmdb --rebuilddb` reported success and left a list with no packages in it. Now Doctor explains it: copy first, rebuild, then count. A nearly empty list is a serious finding too.

### D31. A refused password is final (2026-12-28)

sudo only steps in when polkit itself doesn't work. An early build also tried sudo after a wrong password, which on a PC with password-free sudo made the repair anyway. Found in the same VM test.

### D32. The connector is a command, not a server (2026-12-29)

Dennis asked for a tiny connector so local AI can analyse a PC with Doctor and operate it. `phosphor-doctor call TOOL JSON` prints one line of JSON and ends. It needs no open window, no port and no library, and works from any program. If the window is open, the command passes the question on to it. A file in `/usr/share/phosphor/tools` says that Doctor is there; the other Phosphor apps can do the same. The contract is docs/CONNECTOR.md.

### D33. An AI may ask for a repair; a person's click runs it (2026-12-29)

Replaces the part of D26 where a repair was only shown. The AI now also hears how it ended, so it can go on helping. D6 stands: there's no switch that lets a repair run without the person. A log line can hold text written to fool a model, and a small model can be wrong; the question on screen is what stands between those and an administrator's command. It says who asked, and Cancel is the default. One question at a time.

### D34. What goes to a model is redacted (2026-12-29)

0.1.0 handed findings over as they were, "because it stays here". But Local AI can use a model on another computer. So the connector takes out the same things as the report. Ids that hold a path are rewritten too, and Doctor recognizes both forms.

### D35. Looking at one part says the same as a full scan (2026-12-29)

`explain`, `fix` and the look after a repair run one check. They must use the same names as a scan, hold back a restart for the same reasons (D29), and never take "couldn't look" for "gone" (D20). All three went wrong in 0.1.0.

### D36. Check for updates asks PackageKit first (2026-12-30)

The suite's rule since 2026-12-30; the evidence and the options that were turned down are in SOFTWARE-MANAGERS.md in The-Cate-Tech/phosphor-packages. Found with Phosphor Mic on Rocky 10.3: `dnf check-update` run by an ordinary account skips a signed repository (the key isn't in that account's dnf cache and `--assumeno` declines it) and still exits with 0, so the button said "the newest" with an update waiting. PackageKit, the service behind GNOME Software and KDE Discover, holds the key and answers correctly for any account, whichever repository the package came from. So: `pkcon -p get-updates` first; dnf only where that can't be asked, and a repository dnf skipped is reported as "couldn't check". Never `-y`, never a key accepted, nothing installed, no forced refresh (it can ask for a password). The answer is as fresh as PackageKit's cache. To install, the button opens Discover on KDE and GNOME Software elsewhere. Known gap: Fedora Workstation 44 and later, where GNOME Software no longer uses PackageKit; nothing was tested on Fedora.

### D37. Old kernels are removed by name (2026-12-31)

`dnf remove --oldinstallonly --setopt=installonly_limit=2` looks like it keeps two. It doesn't: dnf 4.20 ignores the limit there and keeps only the newest and the running kernel. Found while building Phosphor Disk (its D27); Doctor 0.1.0 and 0.2.0 had it. Now Doctor lists the packages itself: those that exist once per kernel, of every kernel except the newest two and the running one. The list is part of the repair, so what you read is still what runs (D18). The helper works the list out again and refuses one that differs, so it can't be used to remove another package or another kernel. `--noautoremove` keeps dnf from taking anything that merely looks unused. dnf also removes whatever needs the packages it's given, so the helper first asks `rpm -e --test`; if anything else needs them, it names it and stops. Two is Doctor's own number, not the PC's `installonly_limit`: this repair is for a full `/boot`, where the usual three no longer fit. Notes written by older versions have no list and can still be read.

### D38. Other apps may point at a finding, and nothing more (2026-12-31)

Phosphor Help lets a trusted person suggest one of Doctor's repairs. It needs a way to bring someone to that repair without Phosphor Link, which is for local AI and off by default. `phosphor-doctor open ID` looks again and selects the finding. It takes only an id, runs nothing, answers nothing to the caller, and needs no switch: it does no more than a person scrolling there.
