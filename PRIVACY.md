# Phosphor Doctor: Privacy

- **Telemetry:** none. No analytics, no crash reporter, no account.
- **Network:** a scan sends nothing. Two things do, and only when you ask:
  - **The internet test** makes one connection to `https://mirrors.rockylinux.org/`, where Rocky's own updates start. It sees your internet address, like any website. You can switch it on for every scan in Settings; it's off by default.
  - **Clicking the version number** has `dnf` look for an update in the Phosphor repository.
- **What Doctor reads:** the system's log, the state of services, drives, network and sound, the list of installed packages, and the owner of a few settings files in your home folder. Not your documents.
- **The security log** is read only when you choose "Look deeper" and give an administrator's password.
- **Reports** are made on this PC, shown to you first, and never sent by Doctor. It takes out the computer's name, account names, home folders, IP and MAC addresses, serial numbers, IDs, email addresses, Tailscale names, Wi-Fi and VPN names, and values after words like `password=`. **It can only remove what it recognizes. Read a report before you share it.** Names of drives' folders, apps and services stay in, because they are usually the point.
- **History** stays in your home folder, readable only by you. The list of changes made as administrator (`/var/lib/phosphor-doctor/journal.jsonl`) can be read by other accounts on the same PC.
- **AI:** none inside Doctor. Phosphor Link is off by default and only reachable from your own account on this PC. What it hands to Phosphor Local AI has the same things taken out as a report, because the model may run on another computer. Local AI's own settings decide where that is.
- **Proof:** CI runs the self-test and a full scan with networking removed (`unshare -rn`).
