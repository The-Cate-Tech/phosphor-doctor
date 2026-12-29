# Phosphor Doctor: Architecture

Rust, in three crates.

| Crate | What it is |
|---|---|
| `petra-checks` | The engine. The checks, the jobs (repairs) and the redaction. No GTK, no network code of its own. |
| `phosphor-doctor` | Two programs on top of it: `phosphor-doctor` (terminal, links no GTK) and `phosphor-doctor-window` (GTK 4 and libadwaita, in `/usr/libexec`). |
| `phosphor-doctor-helper` | The only part that runs as root. Started through polkit for one job at a time. |

## How a scan works

`Host` is the PC as the checks see it: run a tool, read a file, list a folder. `Real` is this PC; `Fake` is a made-up one for tests. All checks run side by side. A tool that doesn't answer within 25 seconds is stopped, because broken PCs hang. Each check returns findings, or says why it couldn't look.

A `Finding` has an id, a level (serious, problem, note), a title, a plain explanation, the evidence as the system wrote it, repairs Doctor can make, and steps to do by hand.

## How a repair works

1. A finding carries a `Job`, such as `RestartService { unit }`. `jobs.rs` turns it into its one command, with a meaning for each word.
2. The person reads that and agrees.
3. Jobs that need root go to `pkexec phosphor-doctor-helper JOB VALUE`. Each job has its own polkit action and always asks for an administrator's password. In a terminal, sudo takes over if polkit is what's broken.
4. The helper forgets its surroundings, checks the job and the value, checks that the repair is called for, runs the command, and writes a line in its journal.
5. Doctor runs the check again and says whether the problem is gone.

Jobs that don't need root (sound, Wi-Fi radio, your own services) run as you and never reach the helper.

## Where things live

| What | Where |
|---|---|
| Settings | `~/.config/phosphor-doctor/settings.json` |
| History, last scan, changes made as you | `~/.local/share/phosphor-doctor/` |
| Changes made as administrator | `/var/lib/phosphor-doctor/journal.jsonl` (root writes, everyone may read) |
| polkit actions | `/usr/share/polkit-1/actions/io.github.the_cate_tech.PhosphorDoctor.policy` |
| Phosphor Link socket (off by default) | `$XDG_RUNTIME_DIR/phosphor-doctor.sock` (mode 0600) |

## Phosphor Link

`phosphor-doctor call TOOL JSON` is the way in; docs/CONNECTOR.md describes it for other programs. `connector.rs` answers what only looks. If the window is open, the question goes to it over the socket, as JSON lines: `{"id": 1, "tool": "findings", "args": {}}`. `repair` always goes to the window, opening it if needed, and waits for the person's answer.

## For other programs

`phosphor-doctor scan --json` prints findings and checks. Exit code 1 means something is broken.
