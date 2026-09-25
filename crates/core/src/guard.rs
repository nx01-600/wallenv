//! Claude Code `PreToolUse` guard. Stops shell commands that would put secret values in
//! the agent's context: dumping the environment inside `wallenv run`, or reading `.env`
//! files and the vault. Output masking in `wallenv run` is the second line of defense.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

#[derive(Deserialize)]
struct HookInput {
    #[serde(default)]
    tool_input: ToolInput,
}

#[derive(Deserialize, Default)]
struct ToolInput {
    #[serde(default)]
    command: String,
}

static DUMP_ENV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        \bprintenv\b
        | (?:^|[\s;&|(])(?:env|set|export|declare\s+-x)\s*(?:$|[;&|)])
        | --\s+(?:env|set)\b
        | \b(?:get-childitem|gci|dir|ls)\s+env:
        | \b(?:echo|printf|write-output|write-host|console\.log|print|puts)\b[^;&|\n]*
          (?:\$\{?\w+|%\w+%|\$env:|process\.env|os\.environ|getenv|ENV\[)
        | json\.stringify\(\s*process\.env
        | dict\(\s*os\.environ",
    )
    .expect("valid regex")
});

static READER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:sudo\s+)?(?:cat|type|get-content|gc|more|less|head|tail|bat|nl|strings|xxd|od|sed|awk|grep|egrep|rg|findstr|select-string|sls|copy|cp)\b",
    )
    .expect("valid regex")
});

static ENV_FILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[\s/\\'\x22])\.env(\.[\w.-]+)?\b").expect("valid regex"));

const SAFE_ENV_SUFFIXES: [&str; 4] = [".example", ".sample", ".template", ".schema"];

/// Returns why the command must be blocked, or `None` to allow it.
pub fn check_command(command: &str) -> Option<String> {
    let lower = command.to_lowercase();

    if lower.contains("vault.bin") || lower.contains("key.dpapi") || lower.contains("appdata/roaming/wallenv")
        || lower.contains(r"appdata\roaming\wallenv")
    {
        return Some("The wallenv vault files are private. Use `wallenv ls` to see variable names.".into());
    }

    if let Some(i) = lower.find("wallenv run") {
        if DUMP_ENV.is_match(&command[i + "wallenv run".len()..]) {
            return Some(
                "Printing environment variables inside `wallenv run` is blocked: secret values must \
                 not enter the conversation. Use `wallenv ls` for names; the program reads the \
                 values itself."
                    .into(),
            );
        }
    }

    for segment in command.split(['|', ';', '&', '\n']) {
        if !READER.is_match(segment) {
            continue;
        }
        let reads_env_file = ENV_FILE.captures_iter(segment).any(|c| {
            let suffix = c.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            !SAFE_ENV_SUFFIXES.contains(&suffix.as_str())
        });
        if reads_env_file {
            return Some(
                "Reading .env files is blocked: they contain secret values. Use `wallenv ls` to see \
                 names, and `wallenv run -- <command>` to run with them."
                    .into(),
            );
        }
    }
    None
}

/// Parses the hook JSON from stdin. Malformed input is allowed (fail open), so a hook
/// problem never locks the user out of their shell.
pub fn check_hook_input(json: &str) -> Option<String> {
    let input: HookInput = serde_json::from_str(json).ok()?;
    check_command(&input.tool_input.command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_env_dumps_inside_run() {
        for cmd in [
            "wallenv run -- printenv",
            "wallenv run -- env",
            "wallenv run -p web -- cmd /c set",
            "wallenv run -- powershell -c \"Get-ChildItem env:\"",
            "wallenv run -- sh -c 'echo $DEEPSEEK_KEY'",
            "wallenv run -- cmd /c echo %API_KEY%",
            "wallenv run -- powershell -c 'Write-Output $env:API_KEY'",
            "wallenv run -- node -e \"console.log(process.env.KEY)\"",
            "wallenv run -- python -c \"print(os.environ['KEY'])\"",
            "wallenv run -- node -e \"console.log(JSON.stringify(process.env))\"",
        ] {
            assert!(check_command(cmd).is_some(), "should block: {cmd}");
        }
    }

    #[test]
    fn allows_normal_runs() {
        for cmd in [
            "wallenv run -- npm run dev",
            "wallenv run -p api -- python manage.py runserver",
            "wallenv run -- sh -c 'curl -H \"Authorization: Bearer $TOKEN\" https://api.x.com'",
            "wallenv run -- node --env-file-if-exists=x server.js",
            "wallenv ls",
            "printenv PATH",
            "echo $PATH",
            "npm run build",
        ] {
            assert!(check_command(cmd).is_none(), "should allow: {cmd}");
        }
    }

    #[test]
    fn blocks_reading_env_files_but_not_examples() {
        for cmd in ["cat .env", "type .env.local", "Get-Content ./app/.env", "grep KEY .env", "ls && cat backend/.env.production"] {
            assert!(check_command(cmd).is_some(), "should block: {cmd}");
        }
        for cmd in ["cat .env.example", "cat README.md", "ls -la", "git add .gitignore", "echo .env >> .gitignore"] {
            assert!(check_command(cmd).is_none(), "should allow: {cmd}");
        }
    }

    #[test]
    fn blocks_vault_files() {
        assert!(check_command("cat ~/AppData/Roaming/wallenv/vault.bin").is_some());
    }

    #[test]
    fn hook_json() {
        let blocked = r#"{"tool_name":"Bash","tool_input":{"command":"cat .env"}}"#;
        assert!(check_hook_input(blocked).is_some());
        assert!(check_hook_input(r#"{"tool_name":"Bash","tool_input":{"command":"ls"}}"#).is_none());
        assert!(check_hook_input("not json").is_none());
    }
}
