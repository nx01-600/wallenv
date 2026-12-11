<p align="center">
  <img src="assets/logo.png" width="112" alt="wallenv logo">
</p>

<h1 align="center">wallenv</h1>

<p align="center">An encrypted wallet for your API keys on Windows, built so AI coding agents can use them without ever seeing them.</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-dea584?logo=rust&logoColor=black">
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%2F11%20x64-0078D6?logo=windows&logoColor=white">
  <img alt="Claude Code" src="https://img.shields.io/badge/Claude%20Code-integration-D97757">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

<p align="center">
  <img src="docs/screenshot.png" width="820" alt="The wallenv desktop app showing global variables with their values hidden">
</p>

A local, encrypted wallet for environment variables on Windows. You get a desktop app for
keeping and finding your keys, and a command line that injects them into any process. The
command line is built so that AI coding agents such as Claude Code can use your secrets by
name without ever seeing their values.

- **One place for every key.** Global keys (`DEEPSEEK_API_KEY`) are available everywhere.
  Projects add their own keys or reuse a global under another name.
- **No `.env` files in your own projects.** Link a folder to a project, then use
  `wallenv run -- npm run dev`.
- **Agent-safe.** Values are injected into the child process and masked in its output as
  `[wallenv:NAME]`. A Claude Code hook blocks the usual ways a value could leak into the
  conversation.
- **Light.** It is a native Rust binary plus a Tauri window (WebView2). Nothing runs in the
  background. With the window open it uses about 110 MB (WebView2 renders without the GPU),
  and each CLI call uses about 8 MB for a fraction of a second.

## Install

Requirements: Windows 10/11 x64. Nothing else: WebView2 ships with Windows, and the binaries
carry their own C runtime.

**One command** (PowerShell):

```powershell
irm https://raw.githubusercontent.com/nx01-600/wallenv/main/scripts/install.ps1 | iex
```

It installs the desktop app for your user into `%LOCALAPPDATA%\wallenv`, puts the `wallenv`
command next to it and adds that folder to your PATH. Open a new terminal afterwards.

**By hand:** from the [latest release](https://github.com/nx01-600/wallenv/releases/latest),
run `wallenv_x.y.z_x64-setup.exe`, then copy `wallenv.exe` into a folder on your PATH.

**First steps:**

```powershell
wallenv add OPENAI_API_KEY        # paste the value at the hidden prompt
cd my-project; wallenv init       # a project for this folder
wallenv run -- npm run dev        # runs with the keys injected and masked
wallenv setup-claude              # optional: teach Claude Code to use it safely
```

You can do all of this from the app too: open **wallenv** from the Start menu. To connect
Claude Code from there, go to **Settings** and click **Set up Claude Code**.

**From source:** Rust (stable, MSVC) and Node 18+.

```powershell
cargo install --path crates/cli   # command line
cd app; npm install; npm run build   # installer in target/release/bundle/nsis/
```

## Everyday use

| Command | What it does |
|---|---|
| `wallenv run -- <cmd> [args]` | Runs the command with the secrets injected and masked in its output |
| `wallenv run -p NAME -- <cmd>` | Same, with an explicit project |
| `wallenv ls [-p NAME]` | Lists the variable names available here (never values) |
| `wallenv init [NAME]` | Creates a project for the current folder and links it (name defaults to the folder name) |
| `wallenv new NAME [--path DIR]` | Creates a project by name, optionally linked to a folder |
| `wallenv need NAME... [--note TEXT] [--global \| -p NAME]` | Declares variables without a value; you fill them in the app (useful for Claude) |
| `wallenv ref NAME [GLOBAL] [-p NAME]` | Makes a project variable read an existing global |
| `wallenv link NAME` | Links the current folder to a project, creating the project if needed |
| `wallenv unlink` / `wallenv which` / `wallenv projects` | Manage and inspect folder links |
| `wallenv add NAME [-p NAME]` | Adds a value through a hidden prompt (interactive terminals only) |
| `wallenv rm NAME [-p NAME]` | Deletes a variable |
| `wallenv import FILE [-p NAME \| --global] [--overwrite] [--delete]` | Migrates an existing `.env` |
| `wallenv envfile [-p NAME] [--out .env]` | Writes a real `.env` for tools that need one and adds it to `.gitignore` |
| `wallenv backup FILE` / `wallenv restore FILE` | Password-protected portable backup |
| `wallenv open` | Opens the desktop app |
| `wallenv setup-claude` | Installs the Claude Code integration |

Which variables get injected:
- **All globals**, plus the variables of the project linked to the current folder.
- The project wins on a name clash.
- A project variable can be a **reference to a global**, e.g. `OPENAI_API_KEY` → `DEEPSEEK_API_KEY`.
- A variable can be **pending**: declared by name, with no value yet. It shows as "Needs a
  value" in the app, is not injected, and `wallenv run` warns about it. This lets Claude set up a
  project while you only paste the keys.

## How it is stored

`%APPDATA%\wallenv\` contains:

| File | Contents |
|---|---|
| `vault.bin` | All data as JSON, encrypted with AES-256-GCM (authenticated: tampering is detected) |
| `key.dpapi` | The random 256-bit data key, encrypted with Windows DPAPI for the current user |
| `vault.bin.bak` | The previous version of the vault, kept on every save |

Other details:
- The desktop app asks for **Windows Hello** (PIN, fingerprint or face) when it opens. If
  Hello is not set up, the vault is still protected by your Windows account.
- Values are sent to the UI one at a time, only when you reveal or copy them.
- A copied value is wiped from the clipboard after 30 s.
- The app locks after 10 minutes idle.
- Backups (`.wallenvbak`) use a key derived from your password with Argon2id (64 MiB, 3
  passes). They open on any machine with that password.

## Claude Code integration

`wallenv setup-claude` installs these pieces and backs up every file it edits:

1. A global skill (`~/.claude/skills/wallenv/SKILL.md`). It teaches Claude to use
   `wallenv ls` and `wallenv run`, and never to ask for or print values.
2. One line in `~/.claude/CLAUDE.md` so every session knows wallenv exists.
3. A `PreToolUse` hook (`wallenv guard`) for Bash/PowerShell. Inside `wallenv run` it blocks
   commands that dump the environment (`printenv`, `env`, `set`, `echo $X`, `$env:X`,
   `process.env` / `os.environ` printing), and it blocks reading `.env` files and the vault.
4. `Read` deny rules for `.env`, `.env.local`, `.env.*.local`, the development, production and
   test variants, and the vault folder. `.env.example` stays readable.

## Threat model

It protects against:
- Someone getting the vault files: a stolen disk image, a synced or backed-up folder. Without
  your Windows account (or the backup password) the files are ciphertext.
- Secrets reaching an AI agent's context by accident (a printed config, an error message
  echoing a key, reading a `.env`).
- `.env` files being committed.

It does **not** protect against:
- Malware running as your Windows user. It can call DPAPI just like wallenv does.
- A deliberately adversarial agent. For example, one could make a program write a value to a
  file and then read that file. Masking and the guard stop accidents, not attacks.
- Values shorter than 6 characters. They are not masked because they would garble ordinary
  output. Don't store real secrets that short.

## Development

```powershell
cargo test                 # core + CLI integration tests
cd app; npx tauri dev      # run the app with hot reload of app/src
```

Open `app/src/index.html` through any static server to preview the UI with a fake backend
(`mock.js`, demo data only).

Layout:

| Path | Contents |
|---|---|
| `crates/core` | Vault, crypto, DPAPI, resolution, masking runner, guard, Claude setup |
| `crates/cli` | The `wallenv` command |
| `app/src-tauri` | Desktop app backend (Tauri commands, Windows Hello) |
| `app/src` | UI (plain HTML/CSS/JS; design system in `DESIGN.md`) |
| `claude/SKILL.md` | The skill installed into Claude Code |

## License

MIT
