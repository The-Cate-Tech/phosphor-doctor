# Phosphor Doctor

<img src="data/icons/hicolor/128x128/apps/io.github.the_cate_tech.PhosphorDoctor.png" align="right" alt="">

**Something not right with your Linux PC?** Doctor reads what the PC already knows about itself and tells you what's wrong in plain English. It shows the exact repair, explains every word of it, and runs it only after you say yes.

For Rocky and RHEL 10. Part of the [Phosphor suite](https://github.com/The-Cate-Tech/phosphor-suite) by Dennis Godowsky, a.k.a. Cate-Tech.

![A finding with its repair explained word by word](docs/screenshots/finding.png)

## Install

Add the Phosphor repository once. After that, Doctor installs and updates like everything else:

```bash
sudo dnf install https://the-cate-tech.github.io/phosphor-packages/phosphor-repo.rpm
sudo dnf install phosphor-doctor
```

On a server without a desktop, leave the window's libraries out:

```bash
sudo dnf install --setopt=install_weak_deps=False phosphor-doctor
```

## What it looks at

| | Finds, for example |
|---|---|
| Background services | printing, sharing or the firewall has stopped, and why |
| Free space | a full system drive or `/boot`, and what can go |
| Starting up | a missing start file, a restart that's waiting, a removed kernel |
| Drives | errors, a degraded RAID, a drive in `/etc/fstab` that isn't there |
| NVIDIA graphics | no driver built for the next kernel, Secure Boot blocking it, half an update |
| Sound | the sound system has stopped, no speaker, muted |
| Network | Wi-Fi off, no way out, nobody to look up names, Tailscale leftovers |
| Software and updates | a damaged package list, an interrupted update, a dead software source |
| SELinux | what it blocked, wrong file labels, protection switched off |
| Hardware messages | missing firmware, processor faults, a graphics card that dropped out |
| Crashes | programs that keep crashing, memory that ran out, a PC that went off |
| Clock | wrong, or not kept right |
| Your files | settings that belong to root after a `sudo` too many |

It can make 16 kinds of repair. Each is one command. Afterwards Doctor looks again and says whether the problem is really gone. Many repairs can be taken back.

**When it can't check something, it says so.** It never calls something fine without looking.

## In the terminal

Works without a desktop, over SSH, and at the text screen you land on when graphics are what broke:

```bash
phosphor-doctor scan
phosphor-doctor explain 1
phosphor-doctor fix 1
```

`phosphor-doctor --help` lists the rest: `scan --deep`, `history`, `undo`, `report`.

## With Phosphor Local AI

Doctor can be used by a local AI: it scans, explains what was found in its own words, and asks for a repair. You still see the exact command in Doctor's window and decide. It's off until you allow it, in Settings or here:

```bash
phosphor-doctor link on
```

Local AI's menu for this comes with its next update. Other programs can use it now: [docs/CONNECTOR.md](docs/CONNECTOR.md).

## Asking for help

*Report for asking for help* in the menu, or `phosphor-doctor report`, writes down what's wrong without the names, addresses and serial numbers Doctor knows of. Read it once before you share it. There's a version for AI assistants too.

## What it doesn't do

- It doesn't repair by itself. You agree to every command, every time.
- It doesn't replace a backup. If it says a drive is failing, copy your files first.
- Secure Boot keys, `/etc/fstab` and damaged drives: it explains the steps, but you take them.
- No telemetry, no account. A scan sends nothing. See [PRIVACY.md](PRIVACY.md).

## Build it

```bash
sudo dnf install rust cargo gcc make gtk4-devel libadwaita-devel
make
sudo make install
```

`gtk4-devel` and `libadwaita-devel` need the CRB repository.

## More

[DECISIONS.md](DECISIONS.md) · [ARCHITECTURE.md](ARCHITECTURE.md) · [ROADMAP.md](ROADMAP.md) · [PRIVACY.md](PRIVACY.md) · [SECURITY.md](SECURITY.md) · [TESTING.md](TESTING.md) · [LICENSING.md](LICENSING.md) · [CHANGELOG.md](CHANGELOG.md) · [TRADEMARKS.md](TRADEMARKS.md)

GPL-3.0-or-later. Copyright (C) 2026 Dennis Walter Godowsky.

## AI assistance

Written with AI assistance (Claude, by Anthropic). Dennis Godowsky decides what it does and answers for it. Details: [AI-POLICY.md](AI-POLICY.md).
