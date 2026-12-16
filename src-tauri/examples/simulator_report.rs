// SPDX-License-Identifier: GPL-3.0-or-later
//! Reproducible offline workflow. This example can only construct the simulator.
use beeemuu_lib::x5::{core::Controller, fixture::WorkshopSimulator, model};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};
fn main() -> Result<(), String> {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass an output folder for simulator reports")?,
    );
    let mut controller = Controller::new(Arc::new(AtomicBool::new(false)));
    controller.attach(Box::new(WorkshopSimulator::default()), true)?;
    controller.scan(|m, _, _| {
        println!(
            "Simulator {}: detected={}, faults={:?}",
            m.name,
            m.detected,
            m.faults.as_ref().map(Vec::len)
        )
    })?;
    for n in 0..3 {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        controller.sample()?;
    }
    controller.disconnect();
    controller.session.validate()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&controller.session).map_err(|e| e.to_string())?;
    let imported: model::Session = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    imported.validate()?;
    for (name, content) in [
        ("simulator-session.json", json),
        ("simulator-session.csv", model::csv(&imported)),
        ("simulator-session.txt", model::text_report(&imported)),
    ] {
        std::fs::write(dir.join(name), content).map_err(|e| e.to_string())?;
    }
    println!(
        "Export/import round-trip passed: {} modules, {} sweeps, provenance {}",
        imported.modules.len(),
        imported.samples.len(),
        imported.mode
    );
    Ok(())
}
