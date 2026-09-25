//! Installs the Claude Code integration: a global skill, a line in the global CLAUDE.md,
//! a `PreToolUse` guard hook and `Read` deny rules. Every edited file is backed up first
//! and the whole operation is idempotent.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::Error;

pub const SKILL: &str = include_str!("../../../claude/SKILL.md");

const CLAUDE_MD_LINE: &str = "- Secrets/API keys/env vars live in wallenv (local vault). Never ask for key values or read .env files: use the `wallenv` skill (`wallenv ls`, `wallenv run -- <cmd>`).";

pub const DENY_RULES: [&str; 7] = [
    "Read(~/AppData/Roaming/wallenv/**)",
    "Read(**/.env)",
    "Read(**/.env.local)",
    "Read(**/.env.*.local)",
    "Read(**/.env.development)",
    "Read(**/.env.production)",
    "Read(**/.env.test)",
];

pub fn claude_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".claude")
}

fn backup(path: &Path) -> Result<Option<PathBuf>, Error> {
    if !path.exists() {
        return Ok(None);
    }
    let stamp = crate::model::now();
    let name = format!("{}.wallenv-backup-{stamp}", path.file_name().unwrap().to_string_lossy());
    let dest = path.with_file_name(name);
    fs::copy(path, &dest)?;
    Ok(Some(dest))
}

/// Applies the hook and deny rules to a parsed settings.json. Returns true if changed.
pub fn patch_settings(settings: &mut Value, hook_command: &str) -> Result<bool, Error> {
    let root = settings.as_object_mut().ok_or_else(|| Error::Invalid("settings.json is not an object".into()))?;
    let mut changed = false;

    let permissions = root.entry("permissions").or_insert_with(|| json!({}));
    let deny = permissions
        .as_object_mut()
        .ok_or_else(|| Error::Invalid("permissions is not an object".into()))?
        .entry("deny")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| Error::Invalid("permissions.deny is not a list".into()))?;
    for rule in DENY_RULES {
        if !deny.iter().any(|r| r.as_str() == Some(rule)) {
            deny.push(json!(rule));
            changed = true;
        }
    }

    let pre = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::Invalid("hooks is not an object".into()))?
        .entry("PreToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| Error::Invalid("hooks.PreToolUse is not a list".into()))?;
    let already = pre.iter().any(|entry| {
        entry["hooks"].as_array().is_some_and(|hooks| {
            hooks.iter().any(|h| h["command"].as_str().is_some_and(|c| c.contains("wallenv") && c.ends_with(" guard")))
        })
    });
    if !already {
        pre.push(json!({
            "matcher": "Bash|PowerShell",
            "hooks": [{ "type": "command", "command": hook_command, "timeout": 10 }]
        }));
        changed = true;
    }
    Ok(changed)
}

/// Installs everything. `exe` is the wallenv binary the hook should call.
pub fn install(exe: &Path) -> Result<Vec<String>, Error> {
    let dir = claude_dir();
    let mut report = Vec::new();

    let skill_path = dir.join("skills").join("wallenv").join("SKILL.md");
    fs::create_dir_all(skill_path.parent().unwrap())?;
    if fs::read_to_string(&skill_path).ok().as_deref() != Some(SKILL) {
        fs::write(&skill_path, SKILL)?;
        report.push(format!("Skill written: {}", skill_path.display()));
    }

    let md = dir.join("CLAUDE.md");
    let current = fs::read_to_string(&md).unwrap_or_default();
    if !current.contains("wallenv") {
        backup(&md)?;
        let sep = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
        fs::write(&md, format!("{current}{sep}\n## Secrets\n\n{CLAUDE_MD_LINE}\n"))?;
        report.push(format!("Line added to {}", md.display()));
    }

    let settings_path = dir.join("settings.json");
    let mut settings: Value = match fs::read_to_string(&settings_path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text)?,
        _ => json!({}),
    };
    let hook = format!("\"{}\" guard", exe.to_string_lossy().replace('\\', "/"));
    if patch_settings(&mut settings, &hook)? {
        if let Some(b) = backup(&settings_path)? {
            report.push(format!("Backup: {}", b.display()));
        }
        fs::write(&settings_path, serde_json::to_string_pretty(&settings)? + "\n")?;
        report.push(format!("Guard hook and deny rules added to {}", settings_path.display()));
    }

    if report.is_empty() {
        report.push("Claude Code integration was already up to date.".into());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_is_idempotent_and_keeps_existing_entries() {
        let mut s = json!({
            "permissions": { "deny": ["Bash(rm -rf:*)"], "allow": ["Read"] },
            "hooks": { "PreToolUse": [{ "matcher": "Edit", "hooks": [] }] },
            "theme": "dark"
        });
        assert!(patch_settings(&mut s, "\"C:/x/wallenv.exe\" guard").unwrap());
        assert!(!patch_settings(&mut s, "\"C:/x/wallenv.exe\" guard").unwrap());
        assert_eq!(s["permissions"]["deny"].as_array().unwrap().len(), 1 + DENY_RULES.len());
        assert_eq!(s["hooks"]["PreToolUse"].as_array().unwrap().len(), 2);
        assert_eq!(s["theme"], "dark");
        assert_eq!(s["permissions"]["allow"][0], "Read");
    }

    #[test]
    fn skill_mentions_core_commands() {
        assert!(SKILL.contains("wallenv run --"));
        assert!(SKILL.contains("wallenv ls"));
    }
}
