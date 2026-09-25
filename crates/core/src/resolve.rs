//! Picks the project for a folder and builds the environment to inject.

use std::path::Path;

use crate::Error;
use crate::model::{Project, VarSource, VaultData};

/// Normalized, comparable form of a path: forward slashes, lowercase, no trailing slash.
pub fn normalize(path: &str) -> String {
    let p = path.trim().replace('\\', "/").to_lowercase();
    let p = p.strip_prefix("//?/").unwrap_or(&p).to_string();
    p.trim_end_matches('/').to_string()
}

/// The project whose linked folder is the longest prefix of `cwd`.
pub fn project_for_dir<'a>(data: &'a VaultData, cwd: &Path) -> Option<&'a Project> {
    let cwd = normalize(&cwd.to_string_lossy());
    data.projects
        .iter()
        .flat_map(|p| p.paths.iter().map(move |path| (p, normalize(path))))
        .filter(|(_, path)| !path.is_empty() && (cwd == *path || cwd.starts_with(&format!("{path}/"))))
        .max_by_key(|(_, path)| path.len())
        .map(|(p, _)| p)
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
    /// "global" or the project name.
    pub origin: String,
}

/// All globals, then the project's variables on top (a project var wins over a global
/// with the same name). Pending variables (no value yet) are left out; see [`pending`].
pub fn build_env(data: &VaultData, project: Option<&Project>) -> Result<Vec<EnvVar>, Error> {
    let mut env: Vec<EnvVar> = data
        .globals
        .iter()
        .filter(|s| !s.value.is_empty())
        .map(|s| EnvVar { name: s.name.clone(), value: s.value.clone(), origin: "global".into() })
        .collect();
    if let Some(p) = project {
        for var in &p.vars {
            let value = match &var.source {
                VarSource::Value { value } => value.clone(),
                VarSource::Ref { global } => data
                    .global(global)
                    .map(|s| s.value.clone())
                    .ok_or_else(|| Error::BrokenRef { var: var.name.clone(), global: global.clone() })?,
            };
            if value.is_empty() {
                continue;
            }
            env.retain(|e| e.name != var.name);
            env.push(EnvVar { name: var.name.clone(), value, origin: p.name.clone() });
        }
    }
    env.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(env)
}

/// Names that exist here but have no value yet (declared by `wallenv need` or Claude),
/// as (name, "global" or project name). A name that still resolves through another
/// source (e.g. a pending project var shadowing a filled global) is not reported.
pub fn pending(data: &VaultData, project: Option<&Project>) -> Vec<(String, String)> {
    let filled: Vec<String> = build_env(data, project).map(|e| e.into_iter().map(|v| v.name).collect()).unwrap_or_default();
    let mut out: Vec<(String, String)> = data
        .globals
        .iter()
        .filter(|s| s.value.is_empty())
        .map(|s| (s.name.clone(), "global".to_string()))
        .collect();
    if let Some(p) = project {
        for var in &p.vars {
            let empty = match &var.source {
                VarSource::Value { value } => value.is_empty(),
                VarSource::Ref { global } => data.global(global).is_some_and(|s| s.value.is_empty()),
            };
            if empty {
                out.push((var.name.clone(), p.name.clone()));
            }
        }
    }
    out.retain(|(name, _)| !filled.contains(name));
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> VaultData {
        let mut d = VaultData::default();
        d.set_global("DEEPSEEK_KEY", "ds-global".into());
        d.set_global("SHARED", "global-shared".into());
        d.set_project_var("web", "OPENAI_API_KEY", VarSource::Ref { global: "DEEPSEEK_KEY".into() });
        d.set_project_var("web", "SHARED", VarSource::Value { value: "web-shared".into() });
        d.project_mut("web").unwrap().paths.push(r"C:\Code\Web\".into());
        d.set_project_var("api", "X", VarSource::Value { value: "x".into() });
        d.project_mut("api").unwrap().paths.push(r"C:\Code\Web\api".into());
        d
    }

    #[test]
    fn longest_prefix_wins_and_is_case_insensitive() {
        let d = sample();
        assert_eq!(project_for_dir(&d, Path::new(r"c:\code\web\src")).unwrap().name, "web");
        assert_eq!(project_for_dir(&d, Path::new(r"C:\Code\Web\api\src")).unwrap().name, "api");
        assert_eq!(project_for_dir(&d, Path::new(r"C:\Code\Web")).unwrap().name, "web");
        assert!(project_for_dir(&d, Path::new(r"C:\Code\Website")).is_none());
    }

    #[test]
    fn project_overrides_and_aliases() {
        let d = sample();
        let env = build_env(&d, d.project("web")).unwrap();
        let get = |n: &str| env.iter().find(|e| e.name == n).map(|e| e.value.as_str());
        assert_eq!(get("OPENAI_API_KEY"), Some("ds-global"));
        assert_eq!(get("SHARED"), Some("web-shared"));
        assert_eq!(get("DEEPSEEK_KEY"), Some("ds-global"));
        assert_eq!(env.iter().filter(|e| e.name == "SHARED").count(), 1);
    }

    #[test]
    fn pending_vars_are_not_injected_but_reported() {
        let mut d = sample();
        d.add_pending(None, &["NEW_GLOBAL".into()], "");
        d.add_pending(Some("web"), &["WEB_TOKEN".into(), "SHARED".into()], "");
        let web = d.project("web").unwrap();
        let env = build_env(&d, Some(web)).unwrap();
        assert!(!env.iter().any(|e| e.name == "NEW_GLOBAL" || e.name == "WEB_TOKEN"));
        // SHARED already existed, so add_pending left its value alone.
        assert!(env.iter().any(|e| e.name == "SHARED" && e.value == "web-shared"));
        let names: Vec<String> = pending(&d, Some(web)).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, vec!["NEW_GLOBAL".to_string(), "WEB_TOKEN".to_string()]);
    }

    #[test]
    fn broken_ref_is_reported() {
        let mut d = sample();
        d.globals.retain(|s| s.name != "DEEPSEEK_KEY");
        assert!(matches!(build_env(&d, d.project("web")), Err(Error::BrokenRef { .. })));
    }
}
