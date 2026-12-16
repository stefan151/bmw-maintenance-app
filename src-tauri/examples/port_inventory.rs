// SPDX-License-Identifier: GPL-3.0-or-later
//! OS metadata only: this example never opens a COM port or sends car traffic.
fn main() -> Result<(), String> {
    let ports = tauri::async_runtime::block_on(beeemuu_lib::x5::x5_ports())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&ports).map_err(|e| e.to_string())?
    );
    Ok(())
}
