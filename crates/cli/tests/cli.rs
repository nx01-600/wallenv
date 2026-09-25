//! End-to-end tests of the `wallenv` binary against a throwaway vault.

use std::path::Path;
use std::process::{Command, Output};

fn wallenv(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wallenv"))
        .args(args)
        .current_dir(cwd)
        .env("WALLENV_HOME", home)
        .output()
        .expect("run wallenv")
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn seeded() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("vault");
    let seed = tmp.path().join("seed.env");
    std::fs::write(&seed, "DEMO_KEY=sk-test-1234567890\nPORT=3000\n").unwrap();
    let out = wallenv(&home, tmp.path(), &["import", seed.to_str().unwrap(), "--global"]);
    assert!(out.status.success(), "{}", text(&out));
    (tmp, home)
}

#[test]
fn run_injects_masks_and_propagates_exit_code() {
    let (tmp, home) = seeded();
    let out = wallenv(
        &home,
        tmp.path(),
        &["run", "--", "node", "-e", "console.log(process.env.DEMO_KEY, process.env.PORT); console.error(process.env.DEMO_KEY); process.exit(3)"],
    );
    let all = text(&out);
    assert_eq!(out.status.code(), Some(3));
    assert!(!all.contains("sk-test-1234567890"), "value leaked: {all}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("[wallenv:DEMO_KEY] 3000"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("[wallenv:DEMO_KEY]"));
}

#[test]
fn project_resolution_by_linked_folder() {
    let (tmp, home) = seeded();
    let proj = tmp.path().join("proj");
    std::fs::create_dir(&proj).unwrap();
    assert!(wallenv(&home, &proj, &["link", "demo"]).status.success());
    assert_eq!(text(&wallenv(&home, &proj, &["which"])).trim(), "demo");
    let env = proj.join("p.env");
    std::fs::write(&env, "PROJECT_ONLY=project-secret-value\n").unwrap();
    assert!(wallenv(&home, &proj, &["import", env.to_str().unwrap()]).status.success());

    let ls = text(&wallenv(&home, &proj, &["ls"]));
    assert!(ls.contains("PROJECT_ONLY") && ls.contains("DEMO_KEY"));
    assert!(!ls.contains("project-secret-value") && !ls.contains("sk-test"));

    let outside = text(&wallenv(&home, tmp.path(), &["ls"]));
    assert!(!outside.contains("PROJECT_ONLY"));
}

#[test]
fn guard_blocks_env_dump_and_allows_normal_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let hook = |cmd: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_wallenv"))
            .arg("guard")
            .env("WALLENV_HOME", tmp.path())
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        let json = serde_json_line(cmd);
        child.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
        child.wait().unwrap().code()
    };
    assert_eq!(hook("wallenv run -- printenv"), Some(2));
    assert_eq!(hook("cat .env"), Some(2));
    assert_eq!(hook("wallenv run -- npm test"), Some(0));
}

fn serde_json_line(cmd: &str) -> String {
    format!(r#"{{"tool_name":"Bash","tool_input":{{"command":"{}"}}}}"#, cmd.replace('"', "\\\""))
}

#[test]
fn values_never_printed_by_listing_commands() {
    let (tmp, home) = seeded();
    for args in [&["ls"][..], &["projects"], &["which"]] {
        assert!(!text(&wallenv(&home, tmp.path(), args)).contains("sk-test-1234567890"));
    }
}
