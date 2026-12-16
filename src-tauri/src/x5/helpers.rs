// SPDX-License-Identifier: GPL-3.0-or-later
//! Local interpreter processes have no vehicle handle. Bound their output and
//! lifetime so a stalled helper cannot hold the diagnostic worker forever.
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

pub(super) fn run(
    program: &Path,
    configure: impl FnOnce(&mut Command),
    input: Vec<u8>,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    if !program.is_file() {
        return Err("The installed helper is missing. Reinstall the Windows package.".into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Operation cancelled".into());
    }
    let mut command = Command::new(program);
    command
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    configure(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Cannot start local helper: {e}"))?;
    let mut stdin = child.stdin.take().expect("piped helper stdin");
    let stdout = child.stdout.take().expect("piped helper stdout");
    let stderr = child.stderr.take().expect("piped helper stderr");
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || read_bounded(stdout, MAX_OUTPUT));
    let errors = thread::spawn(move || read_bounded(stderr, 8192));

    let started = Instant::now();
    let status = loop {
        if cancel.load(Ordering::Acquire) || started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            break Err(if cancel.load(Ordering::Acquire) {
                "Operation cancelled".into()
            } else {
                "Local helper timed out".into()
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(30)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(error.to_string());
            }
        }
    };
    let sent = writer.join().map_err(|_| "Helper input worker failed")?;
    let output = reader.join().map_err(|_| "Helper output worker failed")?;
    let error = errors.join().map_err(|_| "Helper error worker failed")?;
    if !status?.success() {
        let error = error?;
        let error = String::from_utf8_lossy(&error);
        let message = error.trim();
        return Err(if message.is_empty() {
            "Local helper exited without a result".into()
        } else {
            message.chars().take(1600).collect()
        });
    }
    sent.map_err(|e| format!("Cannot send helper input: {e}"))?;
    output
}

fn read_bounded(stream: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    stream
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("Local helper response exceeded its size limit".into());
    }
    Ok(bytes)
}
