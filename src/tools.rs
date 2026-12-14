//! Local subprocesses only. No shell, network, or automatic downloads.
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub const MAX_OUTPUT: u64 = 32 * 1024 * 1024;

pub fn locate(name: &str) -> Option<PathBuf> {
    let filename = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let sibling = env::current_exe()
        .ok()?
        .parent()?
        .join("tools")
        .join(&filename);
    if sibling.is_file() {
        return fs::canonicalize(sibling).ok();
    }
    env::var_os("PATH")
        .into_iter()
        .flat_map(|p| env::split_paths(&p).collect::<Vec<_>>())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(&filename))
        .find_map(|p| {
            if p.is_file() {
                fs::canonicalize(p).ok()
            } else {
                None
            }
        })
}

pub fn run(mut cmd: Command, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    let mut out = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut err = tempfile::tempfile().map_err(|e| e.to_string())?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(out.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(err.try_clone().map_err(|e| e.to_string())?));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start tool: {e}"))?;
    let start = Instant::now();
    let status = loop {
        let too_large = [&out, &err]
            .iter()
            .any(|f| f.metadata().map_or(true, |m| m.len() > MAX_OUTPUT));
        if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(90) || too_large
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Tool cancelled, timed out, or exceeded its output limit".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    };
    if !status.success() {
        let mut message = String::new();
        err.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let _ = err.take(8192).read_to_string(&mut message);
        return Err(format!("Tool failed ({status}): {}", message.trim()));
    }
    if out.metadata().map_err(|e| e.to_string())?.len() > MAX_OUTPUT {
        return Err("Tool output limit exceeded".into());
    }
    out.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    out.take(MAX_OUTPUT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err("Tool output limit exceeded".into());
    }
    Ok(bytes)
}

pub fn exiftool(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    // Disable user configuration: ExifTool configuration files may contain Perl code.
    cmd.args(["-config", ""]);
    cmd
}
