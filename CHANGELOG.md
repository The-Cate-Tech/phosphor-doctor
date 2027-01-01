# Changelog

## 0.2.2 (2026-12-31)

- **`phosphor-doctor open ID`** looks again and opens the window at one finding, also when Doctor is already open. Phosphor Help uses it to show a repair that someone suggested. It only shows it: reading, pressing the button and agreeing stay with you.

## 0.2.1 (2026-12-31)

- **Removing old kernels keeps two again.** The repair said that two kernels stay, but the option it used makes `dnf` keep only the newest and the one that's running. On a PC running its newest kernel, just one was left, with nothing to fall back on. Doctor now names the exact packages that go, and shows them before you agree. The newest two kernels always stay, and so does the one running now.
- The part that runs as administrator works that list out again by itself and refuses any other. It also stops if something else needs an old kernel, such as a driver built only for that one, and names it. Before, `dnf` would have removed that too.
- When nothing can go because the PC is running an old kernel, Doctor says so.
- **Check for updates gives a real answer.** It asked `dnf`, which silently skips the signed Phosphor repository when an ordinary account runs it, and then said "the newest". It now asks the system's package service (PackageKit, the one behind GNOME Software and KDE Discover) first and dnf only where that isn't running, and it never calls a skipped repository "the newest". With an update waiting it opens Discover on KDE and GNOME Software elsewhere.

## 0.2.0 (2026-12-29)

**A connector for Phosphor Local AI.** Off until you switch on Phosphor Link in Settings, or type `phosphor-doctor link on`.

- `phosphor-doctor call TOOL` answers one question at a time: scan, findings, explain, repair, history, report. The window doesn't have to be open.
- `repair` puts one of Doctor's own repairs on your screen, says that your AI asked for it, runs it only if you agree, and tells the AI how it went.
- Answers no longer contain your names, addresses and serial numbers, because the model may run on another computer.
- A small file in `/usr/share/phosphor/tools` lets Local AI find Doctor. See [docs/CONNECTOR.md](docs/CONNECTOR.md).

**Fixed, after reading every line again:**

- After a repair, Doctor said "the problem is gone" when it wasn't able to look again. It now says that it couldn't look.
- `explain` could suggest a restart that a full scan holds back because the next start is at risk.
- When two findings had the same name, `explain` and `fix` said the second one was gone.
- Errors the processor or memory corrected by itself were shown as a serious hardware fault. They're a note now.
- A drive of its own under `/var/lib` (Jellyfin's, for example) was never checked for free space.
- A drive group that isn't running was described as if its files could still be reached.
- "No network card" when NetworkManager's tool didn't answer, and "fine" when the internet test or the list of crashes couldn't be read.
- Commands to copy lost the backslashes in the names of some mounts, and one could be left without its file name.
- Undoing a label change no longer follows a folder that was swapped for a link.
- "Set the clock from the internet" is refused if that's already on, so undo can't switch off what was on before.
- Reports also lose short account names in paths, addresses hidden in the names of USB network adapters, and passwords given as `--password x` or `Bearer x`.
- The window can be closed during a scan, and doesn't get stuck after a mistake of Doctor's own.

## 0.1.0 (2026-12-28)

First release, for Rocky and RHEL 10.

- 13 checks: services, free space, starting up, drives, NVIDIA graphics, sound, network, software and updates, SELinux, hardware messages, crashes, the clock, and ownership of your own settings.
- 16 repairs, each one command, shown and explained word by word before you agree to it. Doctor looks again afterwards. Seven kinds can be taken back.
- A window, and a terminal mode that needs no desktop and works over SSH.
- "Look deeper" reads what SELinux blocked, with an administrator's password.
- History that recognizes a problem that comes back and remembers which repair was tried.
- A report for asking for help, with the names, addresses and serial numbers Doctor knows of taken out, and a version with instructions for an AI assistant.
- Phosphor Link, off by default: Phosphor and local models can read findings and suggest one of Doctor's repairs, never run one.
- Stethoscope icon.

## 0.0.0 (2026-12-20)

- Planning repo created: end goal, roadmap, decisions, architecture, licensing, privacy, test plan and the original handoff. No code yet.
