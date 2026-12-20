# Phosphor Doctor: Architecture

Planned design. Nothing here is built yet; update this file as code lands.

## Stack

Rust + GTK4/libadwaita, plus a plain-text CLI/TTY front end on the same engine. A polkit helper for fixes.

## Parts

- **Window** (`phosphor-doctor`): GTK4/libadwaita in the Phosphor Modern look.
- **CLI** (`phosphor-doctor <command>`): plain text on the same engine. `--selftest`, `--tool-schema`, `--version` always exist.
- **Engine**: the deterministic core. Everything the app knows comes from here, never from a model.
- **Helper** (`phosphor-doctor-helper`): the only part that runs as root, started by polkit for one narrow job at a time. Each job is journaled.
- **Bus** (off by default): JSON lines over `$XDG_RUNTIME_DIR/phosphor-doctor.sock`. `phosphor-doctor --tool-schema` prints OpenAI-style function definitions so Phosphor or any local model runner can find the tools.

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

## Phosphor and local models

- Model: explains a finding in plainer words, answers follow-up questions, and maps free-text symptoms to collectors. It never invents a fix. Fixes come only from the recipe library.
- Unknown errors: the model may draft a possible explanation, labelled "AI guess, not verified", with no run button.
- Bus tools: `scan`, `findings`, `explain`, `propose_fix`, `report_redacted`. Phosphor can say "Doctor found 2 problems" by voice.
- Fence: read-only collectors are always allowed. Fixes are proposed only, and Dennis approves each one.

Planned bus tools: `scan`, `findings`, `explain`, `propose_fix`, `report_redacted`.

**Fence:** read-only collectors are always allowed. Fixes are proposed only, and Dennis approves each one.

The model transport is a loopback llama-server or a running Phosphor, both off by default. Models are user-loaded GGUFs and never bundled.

## Suite connections

- petra-setup (shares the petra-checks crate)
- Phosphor (talks to it over the bus)
- Rewind ("what changed since it last worked")
- Disk (full-disk rules)
- Drivers (GPU rules)
- Scan (printer rules)
