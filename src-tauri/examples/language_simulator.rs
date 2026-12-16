// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline guarded-service validation; constructs only a synthetic transport.
use beeemuu_lib::transport::{
    cic_language::Permit, cic_save::SavePermit, Result as WireResult, Transport,
};
use beeemuu_lib::x5::{core::Controller, fixture::WorkshopSimulator, language::Direction, model};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc, Mutex},
};
struct Shared(Arc<Mutex<WorkshopSimulator>>);
impl Transport for Shared {
    fn name(&self) -> &'static str {
        "Simulator: synthetic E70/N57 workshop fixture"
    }
    fn request(&mut self, a: u8, p: &[u8]) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().request(a, p)
    }
    fn cic_language_write(&mut self, p: &mut Permit) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().cic_language_write(p)
    }
    fn cic_language_save(&mut self, p: &mut SavePermit) -> WireResult<Vec<u8>> {
        self.0.lock().unwrap().cic_language_save(p)
    }
    fn vtg_oil_service(&mut self,p:&mut beeemuu_lib::transport::vtg_oil::OilPermit)->WireResult<Vec<u8>> {
        self.0.lock().unwrap().vtg_oil_service(p)
    }
}
fn export(dir: &std::path::Path, stem: &str, s: &model::Session) -> Result<(), String> {
    s.validate()?;
    for (extension, content) in [
        (
            "json",
            serde_json::to_string_pretty(s).map_err(|e| e.to_string())?,
        ),
        ("txt", model::text_report(s)),
        ("csv", model::csv(s)),
    ] {
        std::fs::write(dir.join(format!("{stem}.{extension}")), content)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn main() -> Result<(), String> {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Pass a simulator-output directory")?,
    );
    let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
    let sim = Arc::new(Mutex::new(WorkshopSimulator::parked_service()));
    c.attach(Box::new(Shared(sim.clone())), true)?;
    let p = c.prepare_language(Direction::EnableEnglish)?;
    c.backup_language_plan(&dir)?;
    let original_path = c.session.id.clone();
    println!("SIMULATOR: original backup saved; reviewed working/master/CRC plan prepared");
    let mut journals = 0;
    c.apply_language(&p.id, &p.confirmation, true, |s| {
        journals += 1;
        let bytes = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("before-step-{journals}.json")), bytes)
            .map_err(|e| e.to_string())
    })?;
    assert_eq!(journals, 3);
    let writes: Vec<_> = c
        .session
        .traffic
        .iter()
        .filter(|e| e.request.starts_with("2E ") || e.request.starts_with("31 "))
        .collect();
    assert_eq!(writes.len(), 3);
    assert_eq!(writes[1].request, "31 62");
    assert_eq!(writes[2].request, "31 63");
    export(&dir, "language-simulator", &c.session)?;
    c.disconnect();
    sim.lock().unwrap().simulate_power_cycle();
    c.attach(Box::new(Shared(sim.clone())), true)?;
    c.check_language_backup(&dir, &p.id)?;
    assert_eq!(
        c.session.language_checks.last().unwrap().state,
        beeemuu_lib::x5::persistence::State::EnglishCodingObserved
    );
    export(&dir, "after-english-cycle", &c.session)?;
    let restore = c.prepare_original_restore(&dir, &p.id)?;
    c.backup_language_plan(&dir)?;
    c.apply_language(&restore.id, &restore.confirmation, true, |s| {
        std::fs::write(
            dir.join("restore-intent.json"),
            serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    })?;
    export(&dir, "restore-simulator", &c.session)?;
    c.disconnect();
    sim.lock().unwrap().simulate_power_cycle();
    c.attach(Box::new(Shared(sim.clone())), true)?;
    c.check_language_backup(&dir, &p.id)?;
    assert_eq!(
        c.session.language_checks.last().unwrap().state,
        beeemuu_lib::x5::persistence::State::OriginalCodingObserved
    );
    export(&dir, "after-restore-cycle", &c.session)?;
    c.disconnect();c.attach(Box::new(Shared(sim)),true)?;
    c.scan_with_details(|_,_,_|{},|_|{})?;
    assert_eq!(c.session.module_details.len(),4);
    let tailgate = c.session.module_details.iter().find(|d| d.address == 0x6B).unwrap();
    assert!(tailgate.finished);
    assert_eq!(tailgate.items.iter().filter(|i| i.coding_block).count(), 8);
    assert_eq!(tailgate.items[1].response.as_deref(), Some("5A 9B 13"));
    assert_eq!(tailgate.items[3].value.as_deref(), Some("Remote tailgate closing: Disabled (TASTER_FBD)"));
    c.inspect_cic_software()?;
    assert!(c.session.cic_software.as_ref().unwrap().version.error.is_none());
    let cluster=c.session.module_details.iter().find(|d|d.address==0x60).unwrap();
    assert!(cluster.finished);assert_eq!(cluster.items.len(),3);
    assert_eq!(cluster.items[2].request,"22 30 00");
    assert_eq!(cluster.items[2].value.as_deref(), Some("Digital speed page: Disabled (BC_DIGITAL_V)"));
    assert!(c.session.identities.iter().any(|i|i.address==0x60&&i.profile.as_deref()==Some("KOMB70")));
    let sample=c.sample()?;
    let speed=sample.readings.iter().find(|r|r.id=="speed").unwrap();
    assert_eq!(speed.value,Some(0.));assert_eq!(speed.unit,"km/h");assert_eq!(speed.pid,Some(0x0D));
    let dpf:Vec<_>=sample.readings.iter().filter(|r|r.id.starts_with("dpf")).collect();
    assert_eq!(dpf.len(),8);assert!(dpf.iter().all(|r|r.value.is_some()));
    c.inspect_vtg_status()?;
    export(&dir,"vtg-dpf-before",&c.session)?;
    let p=c.prepare_vtg_oil(&dir)?;
    let before=std::fs::read(&p.record_path).map_err(|e|e.to_string())?;
    let lifetime=c.session.vtg_status.as_ref().unwrap().raw_lt.clone();let mut n=0;
    c.apply_vtg_oil(&p.id,&p.confirmation,true,|s|{
        n+=1;std::fs::write(dir.join(format!("vtg-before-step-{n}.json")),serde_json::to_vec_pretty(s).map_err(|e|e.to_string())?).map_err(|e|e.to_string())
    })?;
    assert_eq!(n,2);assert_eq!(before,std::fs::read(&p.record_path).map_err(|e|e.to_string())?);
    assert_eq!(lifetime,c.session.vtg_status.as_ref().unwrap().raw_lt);
    assert_eq!(c.session.vtg_actions.last().unwrap().status,"acknowledged_read_back");
    export(&dir,"vtg-oil-after",&c.session)?;
    println!("SIMULATOR: matched E70 C13 tailgate and C03 cluster setting reads; supported OBD speed preserved as zero. No tailgate or cluster writes.");
    println!("SIMULATOR: eight DPF values recorded, VTG oil-service counters verified zero and lifetime counters unchanged. Two journaled commands; no vehicle I/O.");
    println!("SIMULATOR: English and exact original restoration survived synthetic cycles; original session {original_path}. No vehicle I/O.");
    Ok(())
}
