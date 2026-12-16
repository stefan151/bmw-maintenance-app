// SPDX-License-Identifier: GPL-3.0-or-later
use super::{core::Controller, helpers, local_report};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Browse {
        report_id: Option<String>,
        definition: Option<String>,
        #[serde(default)]
        query: String,
        #[serde(default)]
        expert: bool,
        #[serde(default)]
        page: u8,
    },
    Import,
    Compile,
    Export,
    Draft {
        report_id: Option<String>,
        library_sha256: String,
        edits: BTreeMap<String, Vec<String>>,
    },
}

pub(super) fn execute(
    app: &tauri::AppHandle,
    controller: &mut Controller,
    reports: &Path,
    request: Request,
) -> Result<Value, String> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("factory-data")
        .join("E70-library.json");
    let report = |id: Option<String>, controller: &mut Controller| {
        if let Some(id) = id {
            return local_report(reports, &id);
        }
        controller.sync();
        Ok(controller.session.clone())
    };
    let (action, args, input, timeout) = match request {
        Request::Browse {
            report_id,
            definition,
            query,
            expert,
            page,
        } => {
            if !path.is_file() {
                return Ok(json!({"installed": false}));
            }
            if query.len() > 512 || definition.as_ref().is_some_and(|d| d.len() > 40) {
                return Err("Catalogue search is too long".into());
            }
            (
                "browse",
                vec![],
                json!({
                    "report": report(report_id, controller)?, "definition": definition,
                    "query": query, "expert": expert, "page": page,
                }),
                15,
            )
        }
        Request::Import => {
            let Some(file) = app
                .dialog()
                .file()
                .add_filter("E70 factory library", &["json"])
                .blocking_pick_file()
            else {
                return Ok(Value::Null);
            };
            let source = file.into_path().map_err(|e| e.to_string())?;
            ("import", vec![("--source", source)], Value::Null, 30)
        }
        Request::Compile => {
            let Some(folder) = app
                .dialog()
                .file()
                .set_title("Select the E70 factory data package or DATEN/E70 folder")
                .blocking_pick_folder()
            else {
                return Ok(Value::Null);
            };
            let folder = folder.into_path().map_err(|e| e.to_string())?;
            let args = compile_folders(&folder)?;
            ("compile", args, Value::Null, 180)
        }
        Request::Export => {
            if !path.is_file() {
                return Err("Import or compile an E70 library first".into());
            }
            let Some(file) = app
                .dialog()
                .file()
                .add_filter("E70 factory library", &["json"])
                .set_file_name("BMW-E70-factory-library.json")
                .blocking_save_file()
            else {
                return Ok(Value::Null);
            };
            let destination = file.into_path().map_err(|e| e.to_string())?;
            if destination
                .canonicalize()
                .ok()
                .zip(path.canonicalize().ok())
                .is_some_and(|(a, b)| a == b)
            {
                return Err("Choose an export location outside the installed library".into());
            }
            std::fs::copy(&path, &destination)
                .map_err(|e| format!("Cannot export library: {e}"))?;
            return Ok(json!({"path":destination}));
        }
        Request::Draft {
            report_id,
            library_sha256,
            edits,
        } => {
            if library_sha256.len() != 64
                || edits.len() > 16
                || edits.values().flatten().any(|edit| edit.len() > 321)
                || edits.values().map(Vec::len).sum::<usize>() > 128
            {
                return Err("Invalid staged coding selections".into());
            }
            (
                "draft",
                vec![],
                json!({
                    "report": report(report_id, controller)?, "library_sha256": library_sha256,
                    "edits": edits,
                }),
                15,
            )
        }
    };
    let root = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("x5-runtime");
    let python = root.join("python");
    let input = serde_json::to_vec(&input).map_err(|e| e.to_string())?;
    let output = helpers::run(
        &python.join("python.exe"),
        |command| {
            command
                .arg("-B")
                .arg(python.join("library_workbench.py"))
                .arg(action)
                .arg("--library")
                .arg(&path);
            for (name, folder) in args {
                command.arg(name).arg(folder);
            }
        },
        input,
        &controller.cancel,
        Duration::from_secs(timeout),
    )?;
    serde_json::from_slice(&output).map_err(|e| format!("Invalid factory library result: {e}"))
}

fn compile_folders(folder: &Path) -> Result<Vec<(&'static str, PathBuf)>, String> {
    let nested = folder.join("NCSEXPER").join("DATEN").join("E70");
    let daten = if nested.is_dir() {
        nested
    } else if folder.join("DATEN").join("E70").is_dir() {
        folder.join("DATEN").join("E70")
    } else if folder
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("E70"))
    {
        folder.to_path_buf()
    } else {
        return Err("Select the E70 DATEN folder or its parent package".into());
    };
    let standard_tools = daten
        .parent()
        .and_then(Path::parent)
        .filter(|parent| parent.join("SGDAT").is_dir());
    let ecu = standard_tools
        .and_then(Path::parent)
        .map(|parent| parent.join("EDIABAS").join("ECU"))
        .filter(|path| path.is_dir());
    let data_root = standard_tools.unwrap_or(&daten).to_path_buf();
    let mut args = vec![("--daten", daten), ("--data-root", data_root)];
    if let Some(ecu) = ecu {
        args.push(("--ecu", ecu));
    }
    Ok(args)
}
