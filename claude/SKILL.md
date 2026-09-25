---
name: wallenv
description: Use whenever a task needs API keys, tokens, secrets or environment variables (running a dev server, scripts, tests, migrations, deploy commands, SDK setup), when a project would normally need a .env file, or when the user asks to create or set up a wallenv project. The user keeps all secrets in wallenv, a local encrypted vault; Claude uses them by name without ever seeing the values.
---

# wallenv: use secrets without seeing them

The user stores every secret in **wallenv**, an encrypted local vault. You work with
variable **names** only. Values are injected into the processes you start and masked
in their output as `[wallenv:NAME]`.

## Rules
- Never ask the user to paste a key, token or password in the chat. When a variable is
  missing, declare it with `wallenv need` and tell the user to fill it in the wallenv app.
- Never read `.env` files and never print, log, echo or write secret values. Do not
  try to get around the masking.
- Do not hardcode secrets in code. Read them from the environment
  (`process.env.NAME`, `os.environ["NAME"]`, etc.).
- When the user asks you to create or set up a project in wallenv, do it right away with
  the commands below. There is no need to ask for confirmation.

## Commands
| Command | What it does |
|---|---|
| `wallenv ls` | Names available here: globals + the project linked to this folder, plus the ones still waiting for a value. |
| `wallenv init [NAME]` | Creates a project for the current folder and links it. The name defaults to the folder name. Safe to repeat. |
| `wallenv new NAME [--path DIR]` | Creates a project by name, optionally linked to a folder. |
| `wallenv need NAME... [--note "where to get it"] [--global \| -p NAME]` | Declares variables **without a value**. The user adds the values in the app. |
| `wallenv ref NAME [GLOBAL] [-p NAME]` | Makes a project variable read an existing global (e.g. `wallenv ref OPENAI_API_KEY DEEPSEEK_API_KEY`). |
| `wallenv run -- <cmd> [args]` | Runs the command with the secrets injected. It warns on stderr about variables still waiting for a value. |
| `wallenv run -p NAME -- <cmd>` | Same, forcing a project. |
| `wallenv which` / `wallenv projects` | Which project this folder uses / all projects and folders. |
| `wallenv envfile [-p NAME] [--out PATH]` | Writes a real `.env`. Only when a tool can read nothing else (e.g. a third-party docker-compose). Prefer `wallenv run`. |

Which variables get injected:
- **All globals**, plus the variables of the project linked to the current folder.
- A project variable wins over a global with the same name.
- Variables that are still waiting for a value are not injected.

## Setting up a project ("create it in wallenv", "set up the keys")
1. In the project folder: `wallenv init` (or `wallenv new NAME --path DIR` from elsewhere).
2. `wallenv ls` to see which globals already exist.
3. For each variable the code needs:
   - **A global with the same name exists:** nothing to do. It is already injected.
   - **A global exists under another name:** `wallenv ref CODE_NAME GLOBAL_NAME`.
   - **Otherwise:** `wallenv need NAME --note "where the user gets it"`.
     - Add `--global` for keys reused across projects, like a provider API key.
     - Leave `--global` off for keys specific to this project, like a database URL.
4. Tell the user, in one short list, which names are waiting for a value in the wallenv app.
5. If the folder already has a `.env`, ask the user before moving it into wallenv. With their
   OK, run `wallenv import .env` (it reads the file without showing you the values). Delete the
   file only if they say so.

## Running things
- `wallenv run -- npm run dev`, `wallenv run -- pytest`, `wallenv run -- npx prisma migrate dev`.
- For long-running servers, start `wallenv run -- ...` in the background as usual.
- If `wallenv run` warns that a value is missing, tell the user which one to fill in the app
  instead of working around it.
