// SPDX-License-Identifier: GPL-3.0-or-later
//! Compiled Windows simulator validation. This executable has no serial-opening path.
use beeemuu_lib::{
    transport::{
        cic_save::SavePermit,
        comfort_coding::{Feature, Permit},
        Result as WireResult, Transport,
    },
    x5::{coding::Direction, core::Controller, fixture::WorkshopSimulator, model},
};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc, Mutex},
};
struct Shared(Arc<Mutex<WorkshopSimulator>>);
impl Transport for Shared {
    fn name(&self) -> &'static str {
        "Simulator: synthetic E70/N57 comfort validation"
    }
    fn request(&mut self, t: u8, p: &[u8]) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().request(t, p)
    }
    fn comfort_coding(&mut self, p: &mut Permit) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().comfort_coding(p)
    }
    fn cic_language_save(&mut self, p: &mut SavePermit) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().cic_language_save(p)
    }
}
fn main() -> Result<(), String> {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass a simulator-output directory")?,
    );
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, f) in [
        ("digital-speed", Feature::DigitalSpeed),
        ("digital-speed-correction", Feature::DigitalSpeedCorrection),
        ("empty-bc-page", Feature::EmptyBcPage),
        ("remote-tailgate", Feature::RemoteTailgateClosing),
        ("cic-service-history", Feature::CicServiceHistory),
    ] {
        let sim = Arc::new(Mutex::new(WorkshopSimulator::parked_service()));
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.attach(Box::new(Shared(sim.clone())), true)?;
        let review = c.prepare_coding(&dir, f, Direction::Enable, None)?;
        c.apply_coding(&dir, &review.id, &review.confirmation, true, |s| {
            s.validate()
        })?;
        sim.lock().unwrap().simulate_power_cycle();
        let [hi, lo] = f.block().to_be_bytes();
        let read = c
            .transport
            .as_mut()
            .unwrap()
            .request(f.target(), &[0x22, hi, lo])
            .map_err(|e| e.to_string())?;
        if f.enabled(read.get(3..).unwrap_or(&[])) != Some(true) {
            return Err("Synthetic power-cycle did not retain coding".into());
        }
        c.disconnect();
        c.session.validate()?;
        std::fs::write(
            dir.join(format!("{name}-simulator.json")),
            serde_json::to_vec_pretty(&c.session).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            dir.join(format!("{name}-simulator.txt")),
            model::text_report(&c.session),
        )
        .map_err(|e| e.to_string())?;
        println!("SIMULATOR {name}: complete backup, reviewed write, finalization, full verification and synthetic power-cycle passed");
    }
    Ok(())
}
