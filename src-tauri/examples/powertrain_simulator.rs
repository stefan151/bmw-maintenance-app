// SPDX-License-Identifier: GPL-3.0-or-later
//! Native read-only recording smoke check. No serial-opening path.
use beeemuu_lib::x5::{core::Controller, fixture::WorkshopSimulator, model, powertrain::Preset};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

fn main() -> Result<(), String> {
    let output = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass a simulator-output directory")?,
    );
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
    c.attach(Box::new(WorkshopSimulator::parked_service()), true)?;
    c.scan(|_, _, _| {})?;
    for preset in [Preset::Standard, Preset::Engine, Preset::ColdDrivetrain] {
        std::thread::sleep(Duration::from_millis(2100));
        let sample = c.sample_with_preset(preset)?;
        let count = match preset {
            Preset::Standard => 18,
            Preset::Engine => 26,
            Preset::ColdDrivetrain => 18,
        };
        if sample.readings.len() != count {
            return Err("Wrong recording channel count".into());
        }
        if preset != Preset::Standard
            && sample
                .readings
                .iter()
                .filter(|r| r.id.starts_with("dde_") || r.id.starts_with("egs_"))
                .any(|r| r.value.is_none())
        {
            return Err("Synthetic manufacturer acquisition missing".into());
        }
        println!(
            "SIMULATOR {}: {} timestamped channels; fixed manufacturer acquisition passed",
            preset.name(),
            count
        );
    }
    c.session.symptom_marks.push(model::SymptomMark {
        timestamp_ms: crate_timestamp(),
        kind: model::SymptomKind::Jerk,
    });
    c.disconnect();
    c.session.validate()?;
    for (name, body) in [
        (
            "powertrain-simulator.json",
            serde_json::to_string_pretty(&c.session).map_err(|e| e.to_string())?,
        ),
        ("powertrain-simulator.csv", model::csv(&c.session)),
        ("powertrain-simulator.txt", model::text_report(&c.session)),
    ] {
        std::fs::write(output.join(name), body).map_err(|e| e.to_string())?;
    }
    println!(
        "SIMULATOR: recording and local user-event report export passed. No real-car traffic."
    );
    Ok(())
}
fn crate_timestamp() -> u64 {
    beeemuu_lib::transport::readonly::now_ms()
}
