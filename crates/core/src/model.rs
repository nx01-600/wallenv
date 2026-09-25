//! Vault data model. Global secrets are available everywhere; projects add their own
//! variables or re-export a global under another name.

use serde::{Deserialize, Serialize};

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct VaultData {
    #[serde(default = "current_version")]
    pub version: u32,
    #[serde(default)]
    pub globals: Vec<Secret>,
    #[serde(default)]
    pub projects: Vec<Project>,
}

fn current_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Secret {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub updated: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub note: String,
    /// Folders linked to this project; `wallenv run` inside them picks it automatically.
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub vars: Vec<ProjectVar>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectVar {
    pub name: String,
    pub source: VarSource,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub updated: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum VarSource {
    /// A value owned by the project. An empty value means "pending": declared, not filled yet.
    Value { value: String },
    /// Re-exports the global secret named `global`.
    Ref { global: String },
}

/// Env var names: letters, digits and underscores, not starting with a digit.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Default project name for a folder: its last path segment (`C:\code\my-app` -> `my-app`).
pub fn folder_name(path: &str) -> Option<String> {
    path.trim()
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
        .map(str::to_string)
}

impl VaultData {
    pub fn global(&self, name: &str) -> Option<&Secret> {
        self.globals.iter().find(|s| s.name == name)
    }

    pub fn project(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn project_mut(&mut self, name: &str) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Inserts or replaces a global secret, keeping its note/tags when not given.
    pub fn set_global(&mut self, name: &str, value: String) {
        match self.globals.iter_mut().find(|s| s.name == name) {
            Some(s) => {
                s.value = value;
                s.updated = now();
            }
            None => self.globals.push(Secret {
                name: name.to_string(),
                value,
                note: String::new(),
                tags: Vec::new(),
                updated: now(),
            }),
        }
        self.globals.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// Inserts or replaces a project variable. Creates the project if missing.
    pub fn set_project_var(&mut self, project: &str, name: &str, source: VarSource) {
        if self.project(project).is_none() {
            self.projects.push(Project {
                name: project.to_string(),
                note: String::new(),
                paths: Vec::new(),
                vars: Vec::new(),
            });
        }
        let p = self.project_mut(project).expect("project exists");
        match p.vars.iter_mut().find(|v| v.name == name) {
            Some(v) => {
                v.source = source;
                v.updated = now();
            }
            None => p.vars.push(ProjectVar {
                name: name.to_string(),
                source,
                note: String::new(),
                updated: now(),
            }),
        }
        p.vars.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// Creates a project if it does not exist. Returns true when it was created.
    pub fn ensure_project(&mut self, name: &str) -> bool {
        if self.project(name).is_some() {
            return false;
        }
        self.projects.push(Project { name: name.to_string(), note: String::new(), paths: vec![], vars: vec![] });
        self.projects.sort_by_key(|p| p.name.to_lowercase());
        true
    }

    /// Links a folder to a project, creating the project if needed. A folder belongs to one
    /// project only, so it is unlinked from any other project first. Returns true when the
    /// project was created.
    pub fn link_folder(&mut self, project: &str, path: &str) -> bool {
        let created = self.ensure_project(project);
        let norm = crate::resolve::normalize(path);
        for p in self.projects.iter_mut() {
            p.paths.retain(|x| crate::resolve::normalize(x) != norm);
        }
        self.project_mut(project).expect("project exists").paths.push(path.to_string());
        created
    }

    /// Declares variables without a value ("pending"): Claude or the CLI can create the
    /// names, and the user fills the values in the app. Existing variables are left alone.
    /// Returns (created, already existing).
    pub fn add_pending(&mut self, project: Option<&str>, names: &[String], note: &str) -> (usize, usize) {
        let (mut added, mut skipped) = (0, 0);
        for name in names {
            let exists = match project {
                Some(p) => self.project(p).is_some_and(|pr| pr.vars.iter().any(|v| &v.name == name)),
                None => self.global(name).is_some(),
            };
            if exists {
                skipped += 1;
                continue;
            }
            match project {
                Some(p) => {
                    self.set_project_var(p, name, VarSource::Value { value: String::new() });
                    let pr = self.project_mut(p).expect("project exists");
                    pr.vars.iter_mut().find(|v| &v.name == name).expect("just added").note = note.to_string();
                }
                None => {
                    self.set_global(name, String::new());
                    self.globals.iter_mut().find(|s| &s.name == name).expect("just added").note = note.to_string();
                }
            }
            added += 1;
        }
        (added, skipped)
    }

    /// Imports `(name, value)` pairs into a project or the globals.
    /// Returns (added, skipped existing).
    pub fn import(&mut self, project: Option<&str>, pairs: &[(String, String)], overwrite: bool) -> (usize, usize) {
        let (mut added, mut skipped) = (0, 0);
        for (name, value) in pairs {
            let exists = match project {
                Some(p) => self.project(p).is_some_and(|pr| pr.vars.iter().any(|v| &v.name == name)),
                None => self.global(name).is_some(),
            };
            if exists && !overwrite {
                skipped += 1;
                continue;
            }
            match project {
                Some(p) => self.set_project_var(p, name, VarSource::Value { value: value.clone() }),
                None => self.set_global(name, value.clone()),
            }
            added += 1;
        }
        (added, skipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("DEEPSEEK_API_KEY"));
        assert!(valid_name("_x1"));
        assert!(!valid_name("1ABC"));
        assert!(!valid_name("MY-KEY"));
        assert!(!valid_name(""));
    }

    #[test]
    fn link_folder_creates_and_moves_links() {
        let mut v = VaultData::default();
        assert!(v.link_folder("a", r"C:\code\x"));
        assert!(!v.link_folder("a", r"C:\code\y"));
        assert!(v.link_folder("b", r"c:/code/x/"));
        assert_eq!(v.project("a").unwrap().paths, vec![r"C:\code\y".to_string()]);
        assert_eq!(v.project("b").unwrap().paths.len(), 1);
    }

    /// Default project name for a folder: its last path segment.
    #[test]
    fn folder_names() {
        assert_eq!(folder_name(r"C:\Users\me\proyectos\cali-cuida\"), Some("cali-cuida".into()));
        assert_eq!(folder_name("/home/me/app"), Some("app".into()));
        assert_eq!(folder_name(r"C:\"), None);
    }

    #[test]
    fn serde_shape_is_stable() {
        let mut v = VaultData::default();
        v.set_project_var("web", "A", VarSource::Ref { global: "G".into() });
        let json = serde_json::to_string(&v).unwrap();
        assert!(json.contains(r#""kind":"ref","global":"G""#));
        assert_eq!(serde_json::from_str::<VaultData>(&json).unwrap(), v);
    }
}
