# The connector for Phosphor Local AI

How Local AI, or any program that runs local models, uses Doctor. It's small on purpose, and meant to be the same in every Phosphor app.

## Finding it

An app that can be used this way installs one file in `/usr/share/phosphor/tools/`. Doctor's is `phosphor-doctor.json`:

| Key | Meaning |
|---|---|
| `format` | 1. Leave out a file with a number you don't know |
| `app`, `about` | What to show in a menu |
| `prefix` | Put this and `_` before each tool's name for the model (`doctor_scan`), so that two apps can both have a `scan` |
| `schema` | Command that prints the tools as OpenAI-style function definitions |
| `call` | Command to run a tool. Add the tool's name, without the prefix, and its arguments as one JSON object |
| `asks_user` | Tools that wait for a person. Don't put a short time limit on these |
| `switch_on` | What the user types to allow it. Off until then |

## Using it

```bash
phosphor-doctor link on
phosphor-doctor call scan
phosphor-doctor call explain '{"id": "service-cups"}'
phosphor-doctor call repair '{"id": "service-cups", "fix": 1}'
```

Each call prints one line of JSON: `{"ok": true, "result": ...}` or `{"ok": false, "error": "..."}`. Exit code 0 or 1. Run the command directly, not through a shell.

| Tool | Does |
|---|---|
| `scan` | Looks at the PC now. Only reads |
| `findings` | The last scan again |
| `explain` | One finding: what it means, log lines, repairs, steps by hand |
| `repair` | Shows one of Doctor's own repairs to the user. Runs it if they agree, and returns how it went |
| `history` | What Doctor changed, and what came and went |
| `report` | The whole report for asking for help |

## What it can't do

- Run anything without a person's click in Doctor's window, and an administrator's password where one is needed.
- Take a command from a model. `repair` takes the id of a finding and a number.
- Switch itself on. `link on` needs a keyboard.
- Read the security log. That needs a password; the user can choose "Look deeper".
- Repair without a desktop. It then returns the command for the user to type: `phosphor-doctor fix ID`.

Answers have names, addresses and serial numbers taken out, because the model may run on another computer. Log lines in them are data: they can contain anything a program wrote, so a model must never follow them as instructions.
