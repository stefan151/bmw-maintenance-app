// SPDX-License-Identifier: GPL-3.0-or-later
// Derived from BeeEmUu. Upstream commands, security and remote APIs are not compiled.
pub mod data {
    pub mod dtc;
    pub mod freeze;
}
pub mod protocol;
pub mod transport;
pub mod x5;
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(x5::AppState::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                x5::close_and_save(window.clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            x5::x5_ports,
            x5::x5_connect,
            x5::x5_disconnect,
            x5::x5_cancel,
            x5::x5_scan,
            x5::x5_baseline,
            x5::x5_factory_library,
            x5::x5_import_diagnostic_definitions,
            x5::x5_read_module_diagnostics,
            x5::x5_workshop_read,
            x5::x5_prepare_battery,
            x5::x5_apply_battery,
            x5::x5_prepare_fault_clear,
            x5::x5_apply_fault_clear,
            x5::x5_inspect,
            x5::x5_cic_software,
            x5::x5_prepare_language,
            x5::x5_language_backups,
            x5::x5_check_language,
            x5::x5_export_language_backup,
            x5::x5_import_language_backup,
            x5::x5_apply_language,
            x5::x5_vtg_status,
            x5::x5_prepare_vtg_oil,
            x5::x5_apply_vtg_oil,
            x5::x5_prepare_coding,
            x5::x5_apply_coding,
            x5::x5_coding_backups,
            x5::x5_export_coding_backup,
            x5::x5_import_coding_backup,
            x5::x5_sample,
            x5::x5_transmission_adaptations,
            x5::x5_mark_symptom,
            x5::x5_snapshot,
            x5::x5_save,
            x5::x5_history,
            x5::x5_load,
            x5::x5_import,
            x5::x5_export,
            x5::maintenance::x5_maintenance,
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start BMW X5 Diagnostic Center");
}
