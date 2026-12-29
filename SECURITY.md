# Security

## Reporting

Please report security problems privately: open the [Security tab](https://github.com/The-Cate-Tech/phosphor-doctor/security) and choose **Report a vulnerability**. If that button isn't there, open an issue that only asks for a private contact, and leave the details out of it.

## What the root helper can and can't do

`/usr/libexec/phosphor-doctor-helper` is the only part that runs as root.

- It knows 12 repairs, undo, and reading what SELinux blocked. It takes a name and at most two values, never a command.
- Every value is checked for its shape, and most jobs for whether they're called for: a service must have failed, a label must be wrong, a kernel must be installed.
- Every job needs an administrator's password through polkit. Only reading the log keeps the permission for a few minutes.
- It drops the caller's environment, uses a fixed search path, and starts tools directly, without a shell.
- Undo reads only its own notes, which only root can write.
- Undoing a label change follows no links.
- Four SELinux switches can be turned on. Each loosens a rule, and Doctor says so.

The window refuses to run as root.

## What a local AI can and can't do

Only after a person switches Phosphor Link on. It can look, and it can ask for a repair by the id of a finding and a number. It can't send a command. Every repair waits for a click in Doctor's window, with Cancel as the default, and then for the password. Text in logs can be written to fool a model; the worst that can do is bring up one of Doctor's own repairs, for a problem that's really there.

## How this is checked

Unit tests cover what the helper refuses. A weekly scan looks for leaked secrets (gitleaks) and dependencies with known vulnerabilities (OSV-Scanner). This app has had no outside security review.

## Supported versions

Only the newest release gets fixes.
