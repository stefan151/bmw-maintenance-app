// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline desktop-workflow validation. No serial or network transport exists here.
use beeemuu_lib::x5::{core::Controller, fixture::WorkshopSimulator, model};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
};
fn main() -> Result<(), String> {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass a simulator-output folder")?,
    );
    let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
    c.attach(Box::new(WorkshopSimulator::default()), true)?;
    c.scan_with_details(
        |m, n, total| println!("{n}/{total}: {} detected={}", m.name, m.detected),
        |stage| println!("{stage}"),
    )?;
    c.sample()?;
    c.disconnect();
    c.session.validate()?;
    let json = serde_json::to_string_pretty(&c.session).map_err(|e| e.to_string())?;
    let s: model::Session = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    s.validate()?;
    if s.module_details.len() != 2 || !s.module_details.iter().all(|d| d.finished) {
        return Err("Simulator did not finish both module captures".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    for (name, content) in [
        ("workshop-simulator.json", json),
        ("workshop-simulator.csv", model::csv(&s)),
        ("workshop-simulator.txt", model::text_report(&s)),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, content)
            .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    }
    println!(
        "Round-trip: {} responding modules; {} captures; {} raw exchanges; provenance {}",
        s.modules.iter().filter(|m| m.detected).count(),
        s.module_details.len(),
        s.traffic.len(),
        s.mode
    );
    Ok(())
}
