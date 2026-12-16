// SPDX-License-Identifier: GPL-3.0-or-later
pub mod annotations;
pub mod core;
pub mod cluster;
pub mod coding;
pub mod dpf;
pub mod factory;
pub mod fault_clear;
pub mod vtg;
pub mod fixture;
mod helpers;
pub mod library;
pub mod identity;
pub mod inspection;
pub mod upgrades;
pub mod language;
pub mod maintenance;
pub mod model;
pub mod persistence;
mod recordings;
pub mod workshop;
pub mod powertrain;
use model::*;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    inner: Arc<Mutex<core::Controller>>,
    cancel: Arc<AtomicBool>,
}
impl Default for AppState {
    fn default() -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        Self {
            inner: Arc::new(Mutex::new(core::Controller::new(cancel.clone()))),
            cancel,
        }
    }
}
pub fn close_and_save(window: tauri::Window) {
    let state = window.state::<AppState>();
    state.cancel.store(true, Ordering::Release);
    let inner = state.inner.clone();
    let dir = report_dir(window.app_handle());
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| -> Result<(), String> {
            let mut c = inner.lock().map_err(|e| e.to_string())?;
            c.disconnect();
            if !c.session.modules.is_empty() || !c.session.samples.is_empty() || !c.session.traffic.is_empty() || !c.session.coding_actions.is_empty() {
                persist(&dir?, &c.session)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                let _ = window.destroy();
            }
            Err(e) => {
                let _=window.emit("x5-error",format!("Could not save before closing: {e}. Export the current report or fix local storage, then close again."));
            }
        }
    });
}
async fn worker<T: Send + 'static>(
    state: tauri::State<'_, AppState>,
    f: impl FnOnce(&mut core::Controller) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = inner
            .try_lock()
            .map_err(|_| "Another operation is in progress; stop it or wait for completion")?;
        f(&mut c)
    })
    .await
    .map_err(|e| format!("Diagnostic worker failed: {e}"))?
}
// Reset before queuing work so an immediate Stop cannot be lost when the
// blocking worker starts. In-memory/file commands never reset cancellation.
fn prepare_read(state: &tauri::State<'_, AppState>) -> Result<(), String> {
    let c = state
        .inner
        .try_lock()
        .map_err(|_| "Another operation is in progress")?;
    c.cancel.store(false, Ordering::Release);
    Ok(())
}
#[derive(Serialize)]
pub struct Snapshot {
    connection: String,
    session: Session,
    supported_pids: Vec<u8>,
    language_plan: Option<language::Review>,
    vtg_plan: Option<vtg::Review>,
    coding_plan: Option<coding::Review>,
    clear_plan: Option<fault_clear::Review>,
    battery_plan: Option<workshop::Review>,
}
fn snapshot(c: &mut core::Controller) -> Snapshot {
    c.sync();
    let mut supported_pids: Vec<_> = c.supported.iter().copied().collect();
    supported_pids.sort();
    Snapshot {
        connection: c.connection.clone(),
        session: c.session.clone(),
        supported_pids,
        language_plan: c.language_plan.as_ref().map(|p| p.review.clone()),
        vtg_plan: c.vtg_plan.as_ref().map(|p|p.review.clone()),
        coding_plan: c.coding_plan.as_ref().map(|p|p.review.clone()),
        clear_plan: c.clear_plan.as_ref().map(|p| p.review.clone()),
        battery_plan: c.battery_plan.as_ref().map(|p| p.review.clone()),
    }
}
#[derive(Serialize)]
pub struct Port {
    name: String,
    manufacturer: Option<String>,
    product: Option<String>,
    vid: Option<u16>,
    pid: Option<u16>,
    suspected_adapter: bool,
}
#[tauri::command]
pub async fn x5_ports() -> Result<Vec<Port>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let ports = serialport::available_ports()
            .map_err(|e| format!("Cannot enumerate COM ports: {e}"))?;
        let mut out: Vec<_> = ports
            .into_iter()
            .map(|p| {
                let mut item = Port {
                    name: p.port_name,
                    manufacturer: None,
                    product: None,
                    vid: None,
                    pid: None,
                    suspected_adapter: false,
                };
                if let serialport::SerialPortType::UsbPort(u) = p.port_type {
                    item.suspected_adapter = u.vid == 0x0403;
                    item.vid = Some(u.vid);
                    item.pid = Some(u.pid);
                    item.manufacturer = u.manufacturer;
                    item.product = u.product;
                }
                item
            })
            .collect();
        out.sort_by(|a, b| {
            b.suspected_adapter
                .cmp(&a.suspected_adapter)
                .then(a.name.cmp(&b.name))
        });
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_connect(
    state: tauri::State<'_, AppState>,
    kind: String,
    port: Option<String>,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    worker(state, move |c| {
        if c.transport.is_some() {
            return Err("Disconnect the current session before opening another port".into());
        }
        if c.cancel.load(Ordering::Acquire) {
            return Err("Connection cancelled".into());
        }
        let sim = matches!(kind.as_str(),"simulator"|"simulator_service");
        let inner: Box<dyn crate::transport::Transport> = match kind.as_str() {
            "simulator" => Box::new(fixture::WorkshopSimulator::default()),
            "simulator_service" => Box::new(fixture::WorkshopSimulator::parked_service()),
            "vehicle" => {
                let port = port.ok_or("Select a COM port")?;
                if !valid_com(&port) {
                    return Err("Use a Windows COM port such as COM3".into());
                }
                let cable = crate::transport::kdcan::KdcanTransport::open(&port, true)
                    .map_err(|e| format!("{e}. Check the USB driver, cable and selected port; close other diagnostic software."))?;
                Box::new(cable)
            }
            _ => return Err("Only simulator or D-CAN serial connections are supported".into()),
        };
        c.attach(inner, sim)?;
        Ok(snapshot(c))
    }).await
}
fn valid_com(p: &str) -> bool {
    p.strip_prefix("COM").is_some_and(|n| {
        !n.is_empty()
            && n.len() <= 5
            && !n.starts_with('0')
            && n.bytes().all(|c| c.is_ascii_digit())
    })
}
#[tauri::command]
pub fn x5_cancel(state: tauri::State<'_, AppState>) {
    state.cancel.store(true, Ordering::Release);
    if let Ok(mut c) = state.inner.try_lock() {
        c.clear_pending_writes();
    }
}
#[tauri::command]
pub async fn x5_disconnect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Snapshot, String> {
    state.cancel.store(true, Ordering::Release);
    let inner = state.inner.clone();
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = inner.lock().map_err(|e| e.to_string())?;
        c.disconnect();
        if !c.session.modules.is_empty() || !c.session.traffic.is_empty() || !c.session.coding_actions.is_empty() {
            persist(&dir, &c.session)?;
        }
        Ok(snapshot(&mut c))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_scan(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Snapshot, String> {
    run_scan(app, state, false).await
}
#[tauri::command]
pub async fn x5_baseline(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Snapshot, String> {
    run_scan(app, state, true).await
}
async fn run_scan(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    baseline: bool,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let progress = |m: &Module, done, total| {
            let _ = app.emit(
                "x5-progress",
                serde_json::json!({"module":m,"done":done,"total":total}),
            );
        };
        let stage = |stage: &str| {
            let _ = app.emit("x5-stage", stage);
        };
        let mut result = if baseline {
            c.capture_baseline(progress, stage, |session| persist(&dir, session).map(|_| ()))
        } else {
            c.scan_with_details(progress, stage)
        };
        if baseline && result.is_ok() && c.session.modules.iter().any(|m| m.address == 0x40 && m.detected)
            && factory::available(&app, 0x40) {
            let _ = app.emit("x5-stage", "Reading CAS vehicle order and diagnostic references…");
            if let Err(error) = factory::read(&app, c, 0x40) {
                if c.transport.is_none() || c.cancel.load(Ordering::Acquire) {
                    result = Err(error);
                } else {
                    c.session.notes.push(format!("CAS vehicle order capture incomplete: {error}"));
                }
            }
        }
        if baseline && result.is_ok() && c.session.identities.iter().any(|identity| {
            factory::profile(workshop::TARGET).is_some_and(|profile| profile.matches(identity))
        }) {
            let _ = app.emit("x5-stage", "Reading DDE battery history and CBS service evidence…");
            if let Err(error) = c.capture_workshop() {
                if c.transport.is_none() || c.cancel.load(Ordering::Acquire) {
                    result = Err(error);
                } else {
                    c.session.notes.push(format!("Workshop capture incomplete: {error}"));
                }
            }
        }
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    })
    .await
}
#[tauri::command]
pub async fn x5_sample(app: tauri::AppHandle, state: tauri::State<'_, AppState>, preset: Option<powertrain::Preset>) -> Result<Sample, String> {
    prepare_read(&state)?;
    worker(state, move |c| {
        let sample = c.sample_with_preset(preset.unwrap_or_default())?;
        c.session.archived_samples = recordings::append(&app, &c.session, &sample)?;
        Ok(sample)
    }).await
}
#[tauri::command]
pub async fn x5_transmission_adaptations(app: tauri::AppHandle,state:tauri::State<'_,AppState>) -> Result<Snapshot,String> {
    prepare_read(&state)?;
    let dir=report_dir(&app)?;
    worker(state,move|c|{
        let result=c.read_transmission_adaptations();
        c.sync();persist(&dir,&c.session)?;result?;Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_mark_symptom(app: tauri::AppHandle,state:tauri::State<'_,AppState>,kind:model::SymptomKind)->Result<Snapshot,String>{
    let dir=report_dir(&app)?;
    let timestamp_ms=crate::transport::readonly::now_ms();
    let inner=state.inner.clone();
    // A local event may queue behind an in-flight sweep. Preserve click time;
    // this path never acquires the cable or resets the cancellation flag.
    tauri::async_runtime::spawn_blocking(move||{
        let mut c=inner.lock().map_err(|e|e.to_string())?;
        if c.transport.is_none() || c.session.samples.is_empty() {return Err("Start a connected recording before marking a symptom".into());}
        if timestamp_ms<c.session.started_at_ms {return Err("Session changed before the event could be recorded".into());}
        if c.session.symptom_marks.len()>=128 {return Err("The session reached its event marker limit".into());}
        c.session.symptom_marks.push(model::SymptomMark{timestamp_ms,kind});
        c.sync();persist(&dir,&c.session)?;Ok(snapshot(&mut c))
    }).await.map_err(|e|format!("Event recording failed: {e}"))?
}
#[tauri::command]
pub async fn x5_inspect(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    address: u8,
    coding: bool,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.inspect_module(address, coding);
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    })
    .await
}
#[tauri::command]
pub async fn x5_cic_software(app:tauri::AppHandle,state:tauri::State<'_,AppState>)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move|c|{let result=c.inspect_cic_software();c.sync();persist(&dir,&c.session)?;result?;Ok(snapshot(c))}).await
}
#[tauri::command]
pub async fn x5_snapshot(state: tauri::State<'_, AppState>) -> Result<Snapshot, String> {
    worker(state, |c| Ok(snapshot(c))).await
}
#[tauri::command]
pub async fn x5_factory_library(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: library::Request,
) -> Result<serde_json::Value, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| library::execute(&app, c, &dir, request)).await
}
#[tauri::command]
pub async fn x5_import_diagnostic_definitions(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    prepare_read(&state)?;
    worker(state, move |c| factory::import(&app, c)).await
}
#[tauri::command]
pub async fn x5_read_module_diagnostics(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    address: u8,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = factory::read(&app, c, address);
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_workshop_read(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.capture_workshop();
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_prepare_battery(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.prepare_battery(&dir);
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_apply_battery(app: tauri::AppHandle, state: tauri::State<'_, AppState>, id: String,
    confirmation: String, replacement_confirmed: bool) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.apply_battery(&id, &confirmation, replacement_confirmed, |s| persist(&dir, s).map(|_| ()));
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_prepare_fault_clear(
    app: tauri::AppHandle, state: tauri::State<'_, AppState>, address: u8,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.prepare_fault_clear(&dir, address);
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_apply_fault_clear(
    app: tauri::AppHandle, state: tauri::State<'_, AppState>,
    id: String, confirmation: String, conditions_confirmed: bool,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        c.apply_fault_clear(&id, &confirmation, conditions_confirmed, |s| persist(&dir, s).map(|_| ()))?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_prepare_language(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    direction: language::Direction,
    backup_id: Option<String>,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = (match direction {
            language::Direction::EnableEnglish if backup_id.is_none() => {
                c.prepare_language(direction)
            }
            direction => backup_id
                .as_deref()
                .ok_or_else(|| "Select the saved original German backup".to_string())
                .and_then(|id| c.prepare_from_original(&dir, id, direction)),
        })
        .and_then(|_| c.backup_language_plan(&dir));
        if result.is_err() {
            c.language_plan = None;
        }
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    })
    .await
}
#[tauri::command]
pub async fn x5_language_backups(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<language::BackupInfo>, String> {
    let dir = report_dir(&app)?;
    worker(state, move |c| c.language_backups(&dir)).await
}
#[tauri::command]
pub async fn x5_check_language(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        let result = c.check_language_backup(&dir, &id);
        c.sync();
        persist(&dir, &c.session)?;
        result?;
        Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_export_language_backup(
    app: tauri::AppHandle,
    id: String,
) -> Result<Option<String>, String> {
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("Original German coding backup", &["json"])
            .set_file_name(format!("Original-German-CIC-{id}.json"))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        language::export_original_backup(&dir, &id, &path)?;
        Ok(Some(path.to_string_lossy().into()))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_import_language_backup(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter(
                "Original German coding backup and adjacent SHA-256",
                &["json"],
            )
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        language::import_original_backup(&dir, &path).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_apply_language(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    confirmation: String,
    stable_power_confirmed: bool,
) -> Result<Snapshot, String> {
    prepare_read(&state)?;
    let dir = report_dir(&app)?;
    worker(state,move |c| {
        let result=c.apply_language(&id,&confirmation,stable_power_confirmed,|s|{
            let stage=s.language_actions.last().map(|a|match a.status.as_str(){
                "master_copy_intent"=>"Saving reviewed coding to CIC master storage…",
                "reference_crc_intent"=>"Saving CIC reference checksum…",
                _=>"Applying reviewed working coding…",
            }).unwrap_or("Checking reviewed coding…");
            let _=app.emit("x5-stage",stage);
            persist(&dir,s).map(|_|())
        });
        c.sync();persist(&dir,&c.session).map_err(|e|format!("Check the recorded language-action outcome before retrying; final local report save failed: {e}"))?;
        result?;Ok(snapshot(c))
    }).await
}

#[tauri::command]
pub async fn x5_vtg_status(app:tauri::AppHandle,state:tauri::State<'_,AppState>)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move |c| {
        let result=c.inspect_vtg_status();c.sync();persist(&dir,&c.session)?;result?;Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_prepare_vtg_oil(app:tauri::AppHandle,state:tauri::State<'_,AppState>)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move |c| {
        let result=c.prepare_vtg_oil(&dir);
        if result.is_err(){c.vtg_plan=None;}
        c.sync();persist(&dir,&c.session)?;result?;Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_apply_vtg_oil(app:tauri::AppHandle,state:tauri::State<'_,AppState>,id:String,
    confirmation:String,oil_changed_and_power_confirmed:bool)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move |c| {
        let result=c.apply_vtg_oil(&id,&confirmation,oil_changed_and_power_confirmed,|s| {
            let stage=s.vtg_actions.last().and_then(|a|a.steps.last()).map(|s|s.name.as_str()).unwrap_or("");
            let _=app.emit("x5-stage",if stage=="service_restart" {"Completing the reviewed VTG service restart…"} else {"Applying the reviewed VTG oil-service reset…"});
            persist(&dir,s).map(|_|())
        });
        c.sync();persist(&dir,&c.session).map_err(|e|format!("Check the recorded VTG outcome before any retry; final report save failed: {e}"))?;
        result?;Ok(snapshot(c))
    }).await
}

#[tauri::command]
pub async fn x5_prepare_coding(app:tauri::AppHandle,state:tauri::State<'_,AppState>,feature:crate::transport::comfort_coding::Feature,
    direction:coding::Direction,backup_id:Option<String>,draft:Option<coding::DraftEvidence>)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move |c| {
        let result=c.prepare_coding_with_draft(&dir,feature,direction,backup_id.as_deref(),draft.as_ref());
        c.sync();persist(&dir,&c.session)?;result?;Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_apply_coding(app:tauri::AppHandle,state:tauri::State<'_,AppState>,id:String,confirmation:String,conditions_confirmed:bool)->Result<Snapshot,String> {
    prepare_read(&state)?;let dir=report_dir(&app)?;
    worker(state,move |c| {
        let result=c.apply_coding(&dir,&id,&confirmation,conditions_confirmed,|s| {
            let _=app.emit("x5-coding-progress",serde_json::json!({"stage":s.coding_actions.last().and_then(|a|a.steps.last()).map(|s|s.name.as_str()).unwrap_or("preflight")}));
            persist(&dir,s).map(|_|())
        });
        c.sync();persist(&dir,&c.session).map_err(|e|format!("Check the coding outcome before retrying; final report could not save: {e}"))?;
        result?;Ok(snapshot(c))
    }).await
}
#[tauri::command]
pub async fn x5_coding_backups(app:tauri::AppHandle,state:tauri::State<'_,AppState>)->Result<Vec<coding::BackupInfo>,String> {
    let dir=report_dir(&app)?;worker(state,move |c|c.coding_backups(&dir)).await
}
#[tauri::command]
pub async fn x5_export_coding_backup(app:tauri::AppHandle,state:tauri::State<'_,AppState>,id:String)->Result<Option<String>,String> {
    let dir=report_dir(&app)?;
    let destination=app.dialog().file().add_filter("E70 coding backup",&["json"]).set_file_name(format!("E70-coding-{id}.json")).blocking_save_file();
    let Some(destination)=destination else{return Ok(None);};
    let path=destination.into_path().map_err(|e|e.to_string())?;
    worker(state,move |_|{coding::export_backup(&dir,&id,&path)?;Ok(Some(path.to_string_lossy().into()))}).await
}
#[tauri::command]
pub async fn x5_import_coding_backup(app:tauri::AppHandle,state:tauri::State<'_,AppState>)->Result<Option<String>,String> {
    let dir=report_dir(&app)?;
    let source=app.dialog().file().add_filter("E70 coding backup and adjacent checksum",&["json"]).blocking_pick_file();
    let Some(source)=source else{return Ok(None);};let path=source.into_path().map_err(|e|e.to_string())?;
    worker(state,move |_|coding::import_backup(&dir,&path).map(Some)).await
}
fn report_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|p| p.join("sessions"))
        .map_err(|e| e.to_string())
}
fn persist(dir: &Path, s: &Session) -> Result<String, String> {
    s.validate()?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create history folder: {e}"))?;
    let path = dir.join(format!("{}.json", s.id));
    let temp = dir.join(format!("{}.tmp", s.id));
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err("Session exceeds 16 MiB report limit".into());
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&temp, &path).map_err(|e| format!("Cannot save history: {e}"))?;
    Ok(path.to_string_lossy().into())
}
fn read_report(path: &Path) -> Result<Session, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_REPORT_BYTES {
        return Err("Report exceeds 16 MiB limit".into());
    }
    let mut bytes = vec![];
    file.take(MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err("Report exceeds 16 MiB limit".into());
    }
    let mut session: Session =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid diagnostic report: {e}"))?;
    session.validate()?;
    annotations::enrich(&mut session);
    Ok(session)
}
fn local_report(dir: &Path, id: &str) -> Result<Session, String> {
    if !valid_id(id) {
        return Err("Invalid session ID".into());
    }
    read_report(&dir.join(format!("{id}.json")))
}
#[tauri::command]
pub async fn x5_save(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let dir = report_dir(&app)?;
    worker(state, move |c| {
        c.sync();
        persist(&dir, &c.session)
    })
    .await
}
#[derive(Serialize)]
pub struct HistoryItem {
    id: String,
    started_at_ms: u64,
    mode: String,
    vin: Option<String>,
    modules: usize,
    faults: Option<usize>,
    samples: u64,
}
#[tauri::command]
pub async fn x5_history(app: tauri::AppHandle) -> Result<Vec<HistoryItem>, String> {
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        if !dir.exists() {
            return Ok(vec![]);
        }
        let mut out = vec![];
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.path().extension().is_some_and(|e| e == "json") {
                let s = read_report(&entry.path())?;
                out.push(HistoryItem {
                    id: s.id,
                    started_at_ms: s.started_at_ms,
                    mode: s.mode,
                    vin: s.vin,
                    modules: s.modules.iter().filter(|m| m.detected).count(),
                    faults: if s.modules.iter().any(|m| m.faults.is_some()) {
                        Some(
                            s.modules
                                .iter()
                                .flat_map(|m| m.faults.iter().flatten())
                                .count(),
                        )
                    } else {
                        None
                    },
                    samples: s.archived_samples.max(s.samples.len() as u64),
                });
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.started_at_ms));
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_load(app: tauri::AppHandle, id: String) -> Result<Session, String> {
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || local_report(&dir, &id))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn x5_import(app: tauri::AppHandle) -> Result<Option<Session>, String> {
    let dir = report_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move||{
    let Some(file)=app.dialog().file().add_filter("Diagnostic JSON report",&["json"]).blocking_pick_file() else{return Ok(None)};
    let path=file.into_path().map_err(|e|e.to_string())?;let mut s=read_report(&path)?;
    // Imports get a fresh local identity and cannot overwrite a local session.
    s.notes.push(format!("Imported report; original session {}. Vehicle/simulator provenance is preserved; file content is user supplied and unauthenticated.",s.id));
    s.id=format!("{}-{}",crate::transport::readonly::now_ms(),std::process::id());
    s.archived_samples = 0;
    persist(&dir,&s)?;Ok(Some(s))
}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn x5_export(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    format: String,
    id: Option<String>,
) -> Result<Option<String>, String> {
    let dir = report_dir(&app)?;
    let session = if let Some(id) = id {
        tauri::async_runtime::spawn_blocking(move || local_report(&dir, &id))
            .await
            .map_err(|e| e.to_string())??
    } else {
        worker(state, |c| {
            c.sync();
            Ok(c.session.clone())
        })
        .await?
    };
    tauri::async_runtime::spawn_blocking(move || {
        if format == "recording_csv" {
            let Some(file) = app.dialog().file().add_filter("Full measurement recording", &["csv"])
                .set_file_name(format!("BMW-X5-recording-{}.csv", session.id))
                .blocking_save_file() else { return Ok(None) };
            let path = file.into_path().map_err(|e| e.to_string())?;
            recordings::export(&app, &session, &path)?;
            return Ok(Some(path.to_string_lossy().into()));
        }
        let (extension, content) = match format.as_str() {
            "json" => (
                "json",
                serde_json::to_string_pretty(&session).map_err(|e| e.to_string())?,
            ),
            "csv" => ("csv", csv(&session)),
            "txt" => ("txt", text_report(&session)),
            _ => return Err("Choose JSON, CSV or printable text".into()),
        };
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("Diagnostic report", &[extension])
            .set_file_name(format!("BMW-X5-{}.{}", session.id, extension))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        Ok(Some(path.to_string_lossy().into()))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_ports_do_not_accept_paths_or_device_names() {
        for p in ["COM1", "COM12"] {
            assert!(valid_com(p));
        }
        for p in ["COM0", "com3", "COM3/../x", "C:\\file", "\\\\.\\COM3", ""] {
            assert!(!valid_com(p));
        }
    }
    #[test]
    fn local_history_survives_overwrite_and_import_validation() {
        let dir = std::env::temp_dir().join(format!(
            "x5-history-test-{}-{}",
            crate::transport::readonly::now_ms(),
            std::process::id()
        ));
        let mut s = Session::new("simulator");
        persist(&dir, &s).unwrap();
        s.vin = Some("WBAVA31050NL12345".into());
        persist(&dir, &s).unwrap();
        assert_eq!(local_report(&dir, &s.id).unwrap().vin, s.vin);
        assert!(local_report(&dir, "../escape").is_err());
        std::fs::remove_file(dir.join(format!("{}.json", s.id))).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn native_surface_contains_only_approved_commands() {
        let source = include_str!("../lib.rs");
        for forbidden in [
            "commands::",
            "security_access,",
            "clear_faults,",
            "run_service_function,",
            "read_raw,",
            "set_session,",
        ] {
            assert!(!source.contains(forbidden));
        }
    }
}
