# Phosphor Doctor: Testing

## Automatic, on every push

`cargo fmt`, `cargo clippy -D warnings`, 71 unit tests, then the self-test and a full scan with networking removed (`unshare -rn`), on Rocky 10. The checks are tested against made-up PCs, so a black screen or a dying drive can be tested without having one. CI also makes sure the terminal program links no GTK.

## Done for 0.1.0 (2026-12-28)

On a Rocky 10.3 virtual machine with systemd, SELinux enforcing and polkit asking for real passwords. Each fault was really made, not simulated:

| Fault | Found | Repaired by Doctor | Taken back |
|---|---|---|---|
| Web page moved with the wrong SELinux label (site said 403, then 200) | yes | yes | yes |
| Web server not allowed to connect onward | yes | yes | yes |
| SELinux switched to watch-only | yes | yes | |
| Service that fails, cause removed | yes | yes (terminal and window) | |
| Service that keeps failing | yes | says it's still there | |
| Service whose program is missing | yes | offers no restart | |
| Software source without its key | yes | yes | yes |
| Time servers switched off | yes | yes | |
| `/etc/resolv.conf` gone; NetworkManager stopped | yes | yes | |
| Newest kernel's start file missing | yes | yes; the VM then started from it | |
| `/boot` nearly full with three kernels | yes | yes; the running kernel stayed. This test missed that only that one was left (fixed in 0.2.1, D37) | |
| System drive full, missing drive in fstab, settings owned by root, memory full, crashes, power cut | yes | explained | |
| Damaged package list | yes | explained only, see D30 | |

Also: wrong password, "no" at the question, no keyboard, an account that isn't an administrator, polkit switched off (sudo takes over), a clean restart (no false alarm), an installation without GTK, and requests the helper must refuse (healthy service, `/etc/shadow`, a link, `..`, unknown switches).

## Done for 0.2.0 (2026-12-29)

In a Rocky 10.3 container with systemd, GNOME and polkit asking for real passwords, with the RPM installed. Phosphor Local AI's own toolbox code made the calls, reading Doctor's file in `/usr/share/phosphor/tools`. No model was involved, and Local AI has no menu for this yet.

- Switched off: every call refused. `link on` without a keyboard: refused.
- A service that really failed: found, explained, no user name, computer name or address in the answers.
- `repair`: "Cancel" changed nothing; a wrong password changed nothing; the right one restarted the service, and Doctor told the caller that the problem was gone.
- While the question is on screen, other calls for a scan or repair are turned away.
- Wrong numbers, unknown ids and unknown tools are refused. "2" sent as text means repair 2, not 1.
- Without a desktop, `repair` returns the command for the user to type.
- Installed without GTK, upgraded from 0.1.0, removed.

Not tested: undoing a label change with the new link check in place on a real SELinux system (unit test only), and the new texts for corrected hardware errors and stopped drive groups on real hardware.

## Not yet tested on real hardware

The VM has no graphics card, sound or Wi-Fi. These rules are only tested against made-up PCs:

- [ ] NVIDIA: driver missing for the next kernel, version mismatch, Secure Boot key
- [ ] Sound: muted, sound system stopped, no speaker
- [ ] Wi-Fi off, missing firmware
- [ ] RAID, drive errors
- [ ] GNOME's own password window (tested with polkit's text agent)
- [ ] "Open in a terminal"
- [ ] A scan on a healthy desktop should find nothing that isn't true

## Try the window without breaking anything

`PHOSPHOR_DOCTOR_DEMO=1 phosphor-doctor` shows a made-up PC with believable trouble. It runs nothing.

## Done for 0.2.2 (2026-12-31)

By Claude, on Rocky 10.3 in a container, as an ordinary account, with the window on a virtual X11 screen. Dennis has not tested it.

- `phosphor-doctor open ID` with two real faults (software sources without their keys): opens at the right one, also when the window was already open.
- An id that isn't there any more: says so and shows what was checked, not another finding.
- `../x` as an id: refused. Without a desktop: looks again and says it in the terminal.

Not tested: Wayland, a real GNOME or KDE desktop, and while a repair is running.

## Done for 0.2.1 (2026-12-31)

By Claude, in a Rocky 10.3 container with the RPM installed and four real kernels (6.12.0-264.25.1, .27.1, .28.1 and .29.1). A container shares its host's kernel, so "the running kernel" was set by hand. Dennis has not tested it.

| Test | Result |
|---|---|
| The command of 0.2.0, newest kernel running | one kernel left out of four: the mistake, seen |
| 0.2.1, newest kernel running | the newest two stay |
| 0.2.1, oldest kernel running | that one and the newest two stay |
| Helper asked to remove `bash`, the newest kernel, only one of the two old ones, or nothing | refused, nothing changed |
| Another package needs an old kernel | refused, and that package is named |
| Scan, repair and look again in the terminal, on a small `/boot` drive | the list shown is the list removed; it says the problem is still there, which is true for a drive of 117 MB |
| Upgrade from 0.2.0 with a note written by it | the history can still be read |

Not tested: restarting into the kernel that stayed, this repair in Doctor's window or with a password question, a real PC.

## The update check after the change of 2026-12-30 (released in 0.2.1)

By Claude, in a cloud container. Dennis has not tested it.

- Tested: its unit tests for reading PackageKit's and dnf's answers pass.
- Tested with Phosphor Mic, not with Phosphor Doctor: the two commands themselves, on Rocky 10.3 as an ordinary account with a signed test repository offering a newer version. `pkcon -p get-updates` reported it; `dnf -q --assumeno check-update` exited with 0 and reported nothing.
- Not tested: the button clicked in Phosphor Doctor's window; opening Discover on KDE; Fedora. The RPM of 0.2.1 has it.
