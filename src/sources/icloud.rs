//! Running the pyicloud CLI, shared by every iCloud widget. Apple has no public API, so this
//! drives `icloud <service> ...` with JSON output, one call at a time: two calls at once would
//! write the same session file and can log the session out.

use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::config;

pub const LOCKED: &str = "Keyring locked, unlock it to load";
pub const SIGN_IN: &str = "Signed out, run: icloud auth login";

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Whether the default Secret Service keyring is locked. pyicloud keeps the Apple password there
/// and, finding it locked, pops an unlock dialog and waits. False when there's no Secret Service.
pub fn keyring_locked() -> bool {
    Command::new("busctl")
        .args(["--user", "--timeout=3", "get-property", "org.freedesktop.secrets", "/org/freedesktop/secrets/aliases/default"])
        .args(["org.freedesktop.Secret.Collection", "Locked"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "b true")
}

/// One pyicloud call with JSON output and a hard timeout. Skipped while the keyring is locked,
/// so no unlock dialogs pile up behind the widget. `bin` and `session_dir` may start with `~/`.
pub fn run(bin: &str, session_dir: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let bin = config::expand(bin);
    if !bin.exists() {
        return Err("pyicloud not installed, see the setup guide".into());
    }
    if keyring_locked() {
        return Err(LOCKED.into());
    }
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // pyicloud keeps its session under $TMPDIR
    let session = config::expand(session_dir);
    let _ = std::fs::create_dir_all(session.join("pyicloud"));
    let tag = format!("{}-{:?}", std::process::id(), std::thread::current().id()).replace(|c: char| !c.is_alphanumeric() && c != '-', "");
    let out_path = config::cache_dir().join(format!("icloud-{tag}.out"));
    let err_path = config::cache_dir().join(format!("icloud-{tag}.err"));
    let mut child = Command::new(bin)
        .args(args)
        .args(["--format", "json", "--log-level", "error"])
        .env("TMPDIR", &session)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out_path).map_err(|e| e.to_string())?)
        .stderr(std::fs::File::create(&err_path).map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|e| e.to_string())?;
    let end = Instant::now() + timeout;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err("iCloud timed out".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let out = std::fs::read_to_string(&out_path).unwrap_or_default();
    let err = std::fs::read_to_string(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    if status.success() && out.trim_start().starts_with(['[', '{']) {
        return Ok(out);
    }
    let all = format!("{err}\n{out}");
    if all.contains("re-authentication") || all.contains("auth login") {
        return Err(SIGN_IN.into());
    }
    let msg = all.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("iCloud failed");
    Err(msg.chars().take(80).collect())
}
