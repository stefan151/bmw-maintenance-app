// SPDX-License-Identifier: GPL-3.0-or-later
//! Local maintenance storage. This module has no Controller or Transport dependency.
use super::{helpers, local_report, report_dir};
use serde_json::{json, Value};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    path::Path,
    sync::atomic::AtomicBool,
    time::Duration,
};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const MAX_REQUEST: usize = 2 * 1024 * 1024;

fn invoke_store(app: &tauri::AppHandle, request: Value) -> Result<Value, String> {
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
    let input = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    if input.len() > MAX_REQUEST {
        return Err("Maintenance request exceeds its size limit".into());
    }
    let response = helpers::run(
        &python.join("python.exe"),
        |cmd| {
            cmd.arg("-B")
                .arg(python.join("maintenance_store.py"))
                .arg(database);
        },
        input,
        &AtomicBool::new(false),
        Duration::from_secs(20),
    )?;
    serde_json::from_slice(&response).map_err(|_| "Invalid maintenance store response".into())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Choose a new export filename: {e}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}

fn csv(backup: &Value) -> String {
    let mut result =
        String::from("component,date,odometer_km,cost,currency,parts,fluid,notes,invoice\r\n");
    if let Some(records) = backup["workspace"]["services"].as_array() {
        for row in records {
            let values = [
                "component",
                "day",
                "km",
                "cost",
                "currency",
                "parts",
                "fluid",
                "notes",
                "invoice",
            ];
            let fields = values.map(|key| match &row[key] {
                Value::Number(value) => value.to_string(),
                value => super::model::csv_cell(value.as_str().unwrap_or_default()),
            });
            result.push_str(&fields.join(","));
            result.push_str("\r\n");
        }
    }
    result
}

#[tauri::command]
pub async fn x5_maintenance(app: tauri::AppHandle, mut request: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let action = request["action"].as_str().unwrap_or_default().to_owned();
        match action.as_str() {
            "list" | "profile" | "workspace" | "odometer" | "service" | "rule" | "recordings"
            | "evidence" => {}
            "attach" => {
                let id = request["session"]
                    .as_str()
                    .ok_or("Select a saved diagnostic session")?;
                let report = local_report(&report_dir(&app)?, id)?;
                request["report"] = json!({
                    "id": report.id, "mode": report.mode, "vin": report.vin,
                    "started_at_ms": report.started_at_ms
                });
            }
            "import" => {
                let Some(choice) = app
                    .dialog()
                    .file()
                    .add_filter("Maintenance JSON", &["json"])
                    .blocking_pick_file()
                else {
                    return Ok(Value::Null);
                };
                let path = choice.into_path().map_err(|e| e.to_string())?;
                let mut input = Vec::new();
                std::fs::File::open(path)
                    .map_err(|e| e.to_string())?
                    .take((MAX_REQUEST + 1) as u64)
                    .read_to_end(&mut input)
                    .map_err(|e| e.to_string())?;
                if input.len() > MAX_REQUEST {
                    return Err("Maintenance backup exceeds its size limit".into());
                }
                let bundle: Value = serde_json::from_slice(&input)
                    .map_err(|_| "Invalid maintenance backup JSON")?;
                return invoke_store(&app, json!({"action":"restore","bundle":bundle}));
            }
            "export_json" | "export_csv" => {
                let format = if action == "export_json" {
                    "json"
                } else {
                    "csv"
                };
                let result = invoke_store(
                    &app,
                    json!({"action":"backup","profile":request["profile"]}),
                )?;
                if format == "json"
                    && serde_json::to_vec(&json!({"action":"restore","bundle":&result}))
                        .map_err(|e| e.to_string())?
                        .len()
                        > MAX_REQUEST
                {
                    return Err("Maintenance backup exceeds the restore limit".into());
                }
                let Some(choice) = app
                    .dialog()
                    .file()
                    .add_filter("Maintenance export", &[format])
                    .set_file_name(format!("maintenance.{format}"))
                    .blocking_save_file()
                else {
                    return Ok(Value::Null);
                };
                let path = choice.into_path().map_err(|e| e.to_string())?;
                if path.extension().and_then(|e| e.to_str()) != Some(format) {
                    return Err("Choose a filename with the selected extension".into());
                }
                let bytes = if format == "json" {
                    serde_json::to_vec(&result).map_err(|e| e.to_string())?
                } else {
                    csv(&result).into_bytes()
                };
                write_new(&path, &bytes)?;
                return Ok(json!({"saved":true}));
            }
            _ => return Err("Unsupported maintenance operation".into()),
        }
        invoke_store(&app, request)
    })
    .await
    .map_err(|e| e.to_string())?
}
