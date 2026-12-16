// SPDX-License-Identifier: GPL-3.0-or-later
use super::{
    helpers,
    model::{Sample, Session},
};
use serde::Deserialize;
use std::{path::Path, sync::atomic::AtomicBool, time::Duration};
use tauri::Manager;

#[derive(Deserialize)]
struct Outcome {
    count: u64,
}

fn run(
    app: &tauri::AppHandle,
    session: &Session,
    sample: Option<&Sample>,
    destination: Option<&Path>,
) -> Result<u64, String> {
    let database = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("recordings")
        .join("measurements.sqlite3");
    let python = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("x5-runtime")
        .join("python");
    let input = sample
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let output = helpers::run(
        &python.join("python.exe"),
        |cmd| {
            cmd.arg("-B").arg(python.join("recording_store.py"));
            if let Some(destination) = destination {
                cmd.arg("export")
                    .arg(&database)
                    .arg(&session.id)
                    .arg("--output")
                    .arg(destination)
                    .arg("--mode")
                    .arg(&session.mode);
            } else {
                cmd.arg("append").arg(&database).arg(&session.id);
            }
        },
        input,
        // Finish archiving an acquired sample even if the user stops polling.
        &AtomicBool::new(false),
        Duration::from_secs(if destination.is_some() { 60 } else { 10 }),
    )?;
    let result: Outcome =
        serde_json::from_slice(&output).map_err(|e| format!("Invalid recording result: {e}"))?;
    Ok(result.count)
}

pub(super) fn append(
    app: &tauri::AppHandle,
    session: &Session,
    sample: &Sample,
) -> Result<u64, String> {
    run(app, session, Some(sample), None)
}

pub(super) fn export(
    app: &tauri::AppHandle,
    session: &Session,
    path: &Path,
) -> Result<u64, String> {
    run(app, session, None, Some(path))
}
