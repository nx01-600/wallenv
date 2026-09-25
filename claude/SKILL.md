---
name: wallenv
description: Use whenever a task needs API keys, tokens, secrets or environment variables (running a dev server, scripts, tests, migrations, deploy commands, SDK setup), or when a project would normally need a .env file. The user keeps all secrets in wallenv, a local encrypted vault; Claude uses them by name without ever seeing the values.
---

# wallenv: use secrets without seeing them

The user stores every secret in **wallenv**, an encrypted local vault. You work with
variable **names** only. Values are injected into the processes you start and masked
in their output as `[wallenv:NAME]`.

## Rules
- Never ask the user to paste a key, token or password. If a variable is missing, tell
  them its exact name and ask them to add it in the wallenv app (or `wallenv add NAME`
  in their own terminal).
- Never read `.env` files and never print, log, echo or write secret values. Do not
  try to get around the masking.
- Do not hardcode secrets in code. Read them from the environment
  (`process.env.NAME`, `os.environ["NAME"]`, etc.).

## Commands
| Command | What it does |
|---|---|
| `wallenv ls` | Names available here (globals + the project linked to this folder). |
| `wallenv ls -p NAME` | Names for a specific project. |
| `wallenv which` | Which project this folder is linked to. |
| `wallenv projects` | All projects and their linked folders. |
| `wallenv run -- <cmd> [args]` | Runs the command with the secrets injected. |
| `wallenv run -p NAME -- <cmd>` | Same, forcing a project. |
| `wallenv envfile [-p NAME] [--out PATH]` | Writes a real `.env`. Only when a tool can read nothing else (e.g. a third-party docker-compose). Prefer `wallenv run`. |

Globals are always injected; a project's variables are added on top and win on name
clashes. Linking a folder to a project (`wallenv link NAME`, run inside the folder) is
the user's call: suggest it, don't do it silently.

## Typical flow
1. `wallenv ls` to see what exists.
2. Write code that reads the variables by name.
3. Run it: `wallenv run -- npm run dev`, `wallenv run -- pytest`, `wallenv run -- npx prisma migrate dev`.
4. For long-running servers, start `wallenv run -- ...` in the background as usual.
