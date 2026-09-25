//! Runs a command with secrets injected and its output masked.

use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::thread;

use crate::Error;
use crate::mask::Masker;
use crate::resolve::EnvVar;

/// Spawns `argv` with `env` added to the current environment, streams stdout/stderr
/// through a [`Masker`], and returns the child's exit code.
pub fn run(argv: &[String], env: &[EnvVar]) -> Result<i32, Error> {
    let (program, args) = argv.split_first().ok_or(Error::NoCommand)?;
    // Resolves `npm` to `npm.cmd`, `python` to `python.exe`, etc. via PATH and PATHEXT.
    let resolved = which::which(program).map_err(|_| Error::CommandNotFound(program.clone()))?;

    let mut cmd = Command::new(&resolved);
    cmd.args(args)
        .envs(env.iter().map(|e| (&e.name, &e.value)))
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Pipes make tools drop colors; keep them when a human is watching a terminal.
    if std::io::stdout().is_terminal() && std::env::var_os("FORCE_COLOR").is_none() {
        cmd.env("FORCE_COLOR", "1");
    }

    let mut child = cmd.spawn().map_err(|e| Error::Spawn(format!("{}: {e}", resolved.display())))?;
    let secrets: Vec<(String, String)> = env.iter().map(|e| (e.name.clone(), e.value.clone())).collect();

    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let s1 = secrets.clone();
    let t_out = thread::spawn(move || pump(stdout, std::io::stdout(), &s1));
    let t_err = thread::spawn(move || pump(stderr, std::io::stderr(), &secrets));

    let status = child.wait()?;
    let _ = t_out.join();
    let _ = t_err.join();
    Ok(status.code().unwrap_or(1))
}

fn pump(mut from: impl Read, mut to: impl Write, secrets: &[(String, String)]) {
    let mut masker = Masker::new(secrets.iter().map(|(n, v)| (n.as_str(), v.as_str())));
    let mut buf = [0u8; 8192];
    // Keep draining even if our own output is gone, so the child never blocks on a full pipe.
    let mut open = true;
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let masked = masker.push(&buf[..n]);
                if open {
                    open = to.write_all(&masked).and_then(|_| to.flush()).is_ok();
                }
            }
        }
    }
    let _ = to.write_all(&masker.finish());
    let _ = to.flush();
}
