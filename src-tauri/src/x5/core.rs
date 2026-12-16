// SPDX-License-Identifier: GPL-3.0-or-later
use super::model::*;
use crate::{
    protocol,
    transport::{
        readonly::{hex, now_ms, ReadOnlyTransport},
        Transport,
    },
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

// Catalog roles are candidates, never assertions that a module is installed.
const CATALOG: &[(u8, &str, &str)] = &[
    (
        0x12,
        "DDE / DME",
        "Engine electronics; variant determined by returned identification",
    ),
    (0x18, "EGS", "Automatic transmission"),
    (0x29, "DSC", "Stability and braking"),
    (0x40, "CAS", "Vehicle access"),
    (0x60, "KOMBI", "Instrument cluster"),
    (0x72, "FRM", "Footwell electronics"),
    (0x6B, "HKL / tailgate", "Powered tailgate; variant requires ECU identification"),
    (
        0x19,
        "VTG",
        "Transfer case; variant requires ECU identification",
    ),
    (
        0x63,
        "CIC / head unit",
        "iDrive head unit; family requires ECU identification",
    ),
    (
        0x00,
        "JBE / JBBF",
        "Junction-box electronics / diagnostic gateway",
    ),
];
pub(crate) const BASELINE_CANDIDATES: &[(u8, &str, &str)] = &[
    (0x06, "Surround view", "Camera controller candidate"),
    (0x37, "Amplifier", "Optional audio amplifier"),
    (0x38, "EHC", "Optional ride-height controller"),
    (0x56, "FZD", "Roof function controller"),
    (0x64, "PDC", "Parking distance controller"),
    (0x77, "Rear camera", "Rear-view camera controller"),
    (0x78, "IHKA", "Climate control"),
];
pub const SENSORS: &[(u8, &str, &str, &str)] = &[
    (0x0C, "rpm", "Engine speed", "rpm"),
    (0x0D, "speed", "Vehicle speed (OBD)", "km/h"),
    (0x05, "coolant", "Coolant temperature", "°C"),
    (0x5C, "oil", "Engine oil temperature", "°C"),
    (0x42, "voltage", "ECU supply voltage", "V"),
    (0x0B, "map", "Manifold absolute pressure", "kPa"),
    (0x33, "baro", "Barometric pressure", "kPa"),
    (0x23, "rail", "Common-rail pressure", "kPa"),
    (0x0F, "iat", "Intake air temperature", "°C"),
];
pub fn decode(pid: u8, b: &[u8]) -> Result<f64, String> {
    let n = if [0x0C, 0x42, 0x23].contains(&pid) {
        2
    } else {
        1
    };
    if b.len() != n {
        return Err(format!(
            "Expected {n} data bytes for PID {pid:02X}, received {}",
            b.len()
        ));
    }
    Ok(match pid {
        0x0C => u16::from_be_bytes([b[0], b[1]]) as f64 / 4.,
        0x42 => u16::from_be_bytes([b[0], b[1]]) as f64 / 1000.,
        0x23 => u16::from_be_bytes([b[0], b[1]]) as f64 * 10.,
        0x05 | 0x0F | 0x5C => b[0] as f64 - 40.,
        0x0B | 0x33 | 0x0D => b[0] as f64,
        _ => return Err("Unverified decoder".into()),
    })
}
fn in_mask(mask: &[u8], base: u8, pid: u8) -> bool {
    if mask.len() != 4 || pid <= base || (pid as u16) > (base as u16 + 32) {
        return false;
    }
    let bit = (pid - base - 1) as usize;
    mask[bit / 8] & (1 << (7 - bit % 8)) != 0
}
pub struct Controller {
    pub transport: Option<ReadOnlyTransport>,
    pub session: Session,
    pub supported: HashSet<u8>,
    failed_pids: HashSet<u8>,
    last_sample: Option<Instant>,
    last_scan: Option<Instant>,
    last_inspection: HashMap<u8, Instant>,
    last_cic_software: Option<Instant>,
    pub cancel: Arc<AtomicBool>,
    pub connection: String,
    pub(crate) language_plan: Option<super::language::Plan>,
    pub(crate) language_prepare_at: Option<Instant>,
    pub(crate) vtg_plan: Option<super::vtg::Plan>,
    pub(crate) vtg_read_at: Option<Instant>,
    pub(crate) vtg_prepare_at: Option<Instant>,
    pub(crate) coding_plan: Option<super::coding::Plan>,
    pub(crate) coding_prepare_at: Option<Instant>,
    pub(crate) clear_plan: Option<super::fault_clear::Plan>,
    pub(crate) battery_plan: Option<super::workshop::Plan>,
    pub(crate) battery_prepare_at: Option<Instant>,
    pub(crate) workshop_read_at: Option<Instant>,
    pub(crate) powertrain: super::powertrain::State,
    last_dpf: Option<Instant>,
    dpf_identity_at: Option<Instant>,
    dpf_cache: Vec<Reading>,
    failed_dpf: HashSet<usize>,
}
impl Controller {
    pub fn new(cancel: Arc<AtomicBool>) -> Self {
        Self {
            transport: None,
            session: Session::new("simulator"),
            supported: HashSet::new(),
            failed_pids: HashSet::new(),
            last_sample: None,
            last_scan: None,
            last_inspection: HashMap::new(),
            last_cic_software: None,
            cancel,
            connection: "disconnected".into(),
            language_plan: None,
            language_prepare_at: None,
            vtg_plan: None, vtg_read_at: None, vtg_prepare_at: None,
            coding_plan: None, coding_prepare_at: None, clear_plan: None,
            battery_plan: None, battery_prepare_at: None, workshop_read_at: None,
            powertrain: Default::default(),
            last_dpf: None, dpf_identity_at: None, dpf_cache: vec![], failed_dpf: HashSet::new(),
        }
    }
    pub fn attach(&mut self, inner: Box<dyn Transport>, sim: bool) -> Result<(), String> {
        if self.transport.is_some() {
            return Err("Disconnect the current session first".into());
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err("Connection cancelled".into());
        }
        self.session = Session::new(if sim { "simulator" } else { "vehicle" });
        self.clear_pending_writes();
        self.coding_prepare_at = None;
        self.battery_prepare_at = None;
        self.workshop_read_at = None;
        self.powertrain = Default::default();
        self.supported.clear();
        self.last_dpf=None; self.dpf_identity_at=None; self.dpf_cache.clear(); self.failed_dpf.clear();
        self.failed_pids.clear();
        self.last_sample = None;
        self.last_scan = None;
        self.last_inspection.clear();
        self.last_cic_software=None;
        self.language_prepare_at = None;
        self.vtg_read_at=None; self.vtg_prepare_at=None;
        let parked_fixture=inner.name().contains("E70/N57");
        self.transport = Some(ReadOnlyTransport::new(inner, Arc::clone(&self.cancel)));
        self.connection = "connected".into();
        let result = protocol::read_vin(self.transport.as_mut().unwrap());
        match result {
            Ok(v) => self.session.vin = Some(v),
            Err(e) => self.session.notes.push(e),
        }
        self.session.identification_note=if sim && parked_fixture {"SIMULATED E70/N57 workshop fixture. All identities, counters, measurements and language data are synthetic; this is not validation on your vehicle."} else if sim {"SIMULATED E90 / N52 petrol vehicle; the desktop simulator also includes synthetic CIC, VTG and JBE workflow fixtures. This is not E70/N57 validation or your vehicle VIN."} else {"VIN is read from the ECU when available. E70 LCI / N57 is owner supplied; exact chassis, engine and software remain unconfirmed until supported identification is obtained."}.into();
        self.session.notes.push("No automatic retries. Manual reconnect/re-scan is available. No diagnostic session changes or Tester Present worker.".into());
        if !sim {
            self.session.notes.push("FTDI latency cannot be read portably. Check Device Manager → USB Serial Port → Advanced → Latency Timer = 1 ms; set the cable switch to D-CAN per its documentation.".into());
        }
        self.check_io()?;
        self.sync();
        Ok(())
    }
    pub fn sync(&mut self) {
        if let Some(t) = &self.transport {
            self.session.traffic = t.traffic.clone();
        }
        super::annotations::enrich(&mut self.session);
        self.session.updated_at_ms = self
            .session
            .traffic
            .last()
            .map(|e| e.timestamp_ms)
            .into_iter()
            .chain(self.session.samples.last().map(|s| s.timestamp_ms))
            .chain(self.session.modules.iter().filter_map(|m| m.checked_at_ms))
            .chain(self.session.symptom_marks.iter().map(|m|m.timestamp_ms))
            .chain(self.session.transmission_adaptations.as_ref().map(|a|a.at_ms))
            .max()
            .unwrap_or(self.session.started_at_ms);
    }
    pub(super) fn check_io(&mut self) -> Result<(), String> {
        let e = self
            .transport
            .as_ref()
            .and_then(|t| t.traffic.last())
            .and_then(|x| x.error.clone());
        if e.as_deref().is_some_and(|e| {
            e.starts_with("I/O error")
                || e == "Not connected"
                || e.starts_with("Incomplete response")
                || e.starts_with("Malformed frame")
        }) {
            self.sync();
            self.transport.take();
            self.clear_pending_writes();
            self.connection = "disconnected".into();
            return Err(format!("Communication stopped: {}. Check USB/ignition and reconnect. Recorded data is retained.",e.unwrap()));
        }
        Ok(())
    }
    pub(super) fn clear_pending_writes(&mut self) {
        self.language_plan = None;
        self.vtg_plan = None;
        self.coding_plan = None;
        self.clear_plan = None;
        self.battery_plan = None;
    }
    pub fn disconnect(&mut self) {
        self.clear_pending_writes();
        self.sync();
        if let Some(mut t) = self.transport.take() {
            t.disconnect();
        }
        self.connection = "disconnected".into();
    }
    pub fn scan(&mut self, progress: impl FnMut(&Module, usize, usize)) -> Result<(), String> {
        self.scan_catalog(progress, false, &mut |_| Ok(()))
    }
    fn scan_catalog(
        &mut self,
        mut progress: impl FnMut(&Module, usize, usize),
        baseline: bool,
        checkpoint: &mut impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.transport.is_none() {
            return Err("Connect a cable or simulator first".into());
        }
        if self
            .last_scan
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return Err(
                "Allow at least 10 seconds between scans; automatic retries are disabled".into(),
            );
        }
        self.last_scan = Some(Instant::now());
        self.clear_pending_writes();
        self.session.modules.clear();
        self.powertrain = Default::default();
        self.session.identities.clear();
        self.session.module_details.clear();
        self.session.cic_software=None;
        self.session.vtg_status=None;
        self.session.detected_chassis = None;
        self.session.engine_identification = None;
        self.supported.clear();
        self.last_dpf=None; self.dpf_identity_at=None; self.dpf_cache.clear(); self.failed_dpf.clear();
        self.failed_pids.clear();
        let additional = if baseline { BASELINE_CANDIDATES } else { &[] };
        let total = CATALOG.len() + additional.len();
        for (i, &(address, name, description)) in CATALOG.iter().chain(additional).enumerate() {
            if self.cancel.load(Ordering::Acquire) {
                self.sync();
                return Err("Scan cancelled; partial results retained".into());
            }
            let mut module = Module {
                address,
                name: name.into(),
                description: description.into(),
                detected: false,
                identification: None,
                faults: None,
                error: None,
                checked_at_ms: Some(now_ms()),
            };
            let t = self.transport.as_mut().ok_or("Cable disconnected")?;
            match protocol::identify(t, address) {
                Ok(ident) => {
                    module.detected = true;
                    if ident
                        .to_ascii_uppercase()
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|part| part == "E70")
                    {
                        self.session.detected_chassis =
                            Some("E70 (returned in ECU identification text)".into());
                    }
                    if address == 0x12 {
                        self.session.engine_identification = Some(ident.clone());
                        module.name = if ident.to_ascii_uppercase().contains("DDE") {
                            "DDE"
                        } else if ident.to_ascii_uppercase().contains("DME") {
                            "DME"
                        } else {
                            "Engine ECU"
                        }
                        .into();
                    }
                    module.identification = Some(ident);
                    match protocol::read_dtcs(t, address) {
                        Ok(dtcs) => {
                            let mut faults = vec![];
                            for d in dtcs {
                                let mut f = fault_from_dtc(d);
                                if self.session.mode == "simulator" && faults.len() < 16 {
                                    if let Ok(code) = u16::from_str_radix(&f.code, 16) {
                                        let b = code.to_be_bytes();
                                        if let Ok(raw) = t.request(address, &[0x12, b[0], b[1]]) {
                                            if raw.len() >= 3 && raw[..3] == [0x52, b[0], b[1]] {
                                                f.freeze_raw = Some(hex(&raw));
                                                f.freeze_values = crate::data::freeze::registry()
                                                    .decode(address, &raw[3..]);
                                                f.freeze_note="Simulated data decoded using the upstream simulator schema".into();
                                            }
                                        }
                                    }
                                }
                                explain(&mut f);
                                faults.push(f);
                            }
                            module.faults = Some(faults);
                        }
                        Err(e) => {
                            module.error = Some(format!(
                                "Identification succeeded; fault memory unavailable: {e}"
                            ))
                        }
                    }
                }
                Err(e) => module.error = Some(format!("No valid identification response: {e}")),
            }
            progress(&module, i + 1, total);
            self.session.modules.push(module);
            self.check_io()?;
            if baseline {
                self.sync();
                checkpoint(&self.session)?;
            }
        }
        let note = "Fixed E-series candidates include VTG 0x19, head unit 0x63 and JBE 0x00. Module names describe address roles; exact variants require identification. Unanswered candidates remain unknown.";
        if !self.session.notes.iter().any(|n| n == note) {
            self.session.notes.push(note.into());
        }
        if self
            .session
            .modules
            .iter()
            .any(|m| m.address == 0x12 && m.detected)
            && !self.cancel.load(Ordering::Acquire)
        {
            self.discover_pids();
        }
        self.check_io()?;
        self.sync();
        Ok(())
    }
    /// Full scan followed by bounded read captures for matched module profiles.
    pub fn scan_with_details(
        &mut self,
        progress: impl FnMut(&Module, usize, usize),
        stage: impl FnMut(&str),
    ) -> Result<(), String> {
        self.scan_profiles(progress, stage, false, |_| Ok(()))
    }
    pub fn capture_baseline(
        &mut self,
        progress: impl FnMut(&Module, usize, usize),
        stage: impl FnMut(&str),
        checkpoint: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        self.scan_profiles(progress, stage, true, checkpoint)
    }
    fn scan_profiles(
        &mut self,
        progress: impl FnMut(&Module, usize, usize),
        mut stage: impl FnMut(&str),
        baseline: bool,
        mut checkpoint: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        self.scan_catalog(progress, baseline, &mut checkpoint)?;
        checkpoint(&self.session)?;
        for (address, profile, ci, coding, label) in [
            (
                0x63,
                "CICR",
                Some(0x1A),
                true,
                "Reading CIC identification and coding blocks…",
            ),
            (0x19, "LMV_84", None, false, "Reading VTG module details…"),
            (0x60, "KOMB70", Some(3), true, "Reading E70 instrument-cluster coding reference…"),
            (0x6B, "HKL_70", None, true, "Reading E70 tailgate coding references…"),
            (0x40, "CAS", Some(0x09), true, "Reading CAS convenience settings…"),
            (0x00, "JBBF70", Some(0x40), true, "Reading junction-box coding…"),
            (0x72, "FRM_70", Some(0x32), true, "Reading FRM coding…"),
        ] {
            if !baseline && !super::factory::body_blocks(address).is_empty() {
                continue;
            }
            if !super::identity::has_profile(&self.session.identities, address, profile, ci)
                || (address == 0x6B && !self.session.identities.iter().any(super::upgrades::hkl_matches))
            {
                continue;
            }
            stage(label);
            let result = self.inspect_capture(address, coding, None, baseline && address == 0x60);
            if let Err(e) = result {
                let note = format!("Module evidence capture 0x{address:02X} incomplete: {e}");
                if !self.session.notes.contains(&note) {
                    self.session.notes.push(note);
                }
                if self.transport.is_none() {
                    return Err(e);
                }
                if self.cancel.load(Ordering::Acquire) {
                    self.sync();
                    return Err(e);
                }
            }
            self.sync();
            checkpoint(&self.session)?;
        }
        self.sync();
        Ok(())
    }
    /// Explicit user-requested read capture. Only built-in requests are possible.
    pub fn inspect_module(&mut self, address: u8, coding: bool) -> Result<(), String> {
        self.inspect_module_matching(address, coding, None)
    }
    pub(super) fn inspect_module_matching(
        &mut self,
        address: u8,
        coding: bool,
        expected_identity: Option<&str>,
    ) -> Result<(), String> {
        self.inspect_capture(address, coding, expected_identity, false)
    }
    fn inspect_capture(
        &mut self,
        address: u8,
        coding: bool,
        expected_identity: Option<&str>,
        full_cluster: bool,
    ) -> Result<(), String> {
        if self.transport.is_none() {
            return Err("Connect the cable or simulator first".into());
        }
        if !matches!(address, 0x00 | 0x19 | 0x40 | 0x60 | 0x63 | 0x6B | 0x72) || (coding && address == 0x19) {
            return Err(
                "No coding reference procedure for the selected module".into(),
            );
        }
        if self
            .last_inspection
            .get(&address)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
        {
            return Err("Allow 30 seconds before repeating a capture of the same module; no automatic retries".into());
        }
        self.last_inspection.insert(address, Instant::now());
        // Replace only this module's capture. A cancelled/failed capture remains
        // explicitly incomplete, never represented as a completed backup.
        self.session.module_details.retain(|d| d.address != address);
        self.session
            .module_details
            .push(super::inspection::Capture::new(address, coding));
        let index = self.session.module_details.len() - 1;
        if full_cluster {
            self.session.module_details[index].full_cluster = true;
            self.session.module_details[index].note =
                "Read-only capture of all 14 KMBI_E70.C03 coding blocks".into();
        }
        let mut hkl_index = None;
        let body_profile = super::factory::profile(address)
            .filter(|_| !super::factory::body_blocks(address).is_empty());
        let mut body_matched = false;
        for request in self.session.module_details[index].plan() {
            if self.cancel.load(Ordering::Acquire) {
                self.session.module_details[index].stop_reason =
                    Some("Cancelled; partial capture retained".into());
                self.sync();
                return Err("Capture cancelled; partial evidence saved".into());
            }
            let response = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .request(address, &request.payload);
            let ident = if request.payload == [0x1A, 0x80] {
                response
                    .as_ref()
                    .ok()
                    .filter(|r| r.len() > 2 && r[..2] == [0x5A, 0x80])
                    .map(|r| protocol::format_identification(&r[2..]))
            } else {
                None
            };
            let raw_ident = if request.payload == [0x1A, 0x80] {
                response
                    .as_ref()
                    .ok()
                    .filter(|r| r.len() > 2 && r[..2] == [0x5A, 0x80])
                    .map(|r| hex(&r[2..]))
            } else {
                None
            };
            let cluster_match=address!=0x60 || request.payload!=[0x1A,0x80] || response.as_ref().ok()
                .filter(|b|b.starts_with(&[0x5A,0x80]))
                .and_then(|b|super::identity::decode(0x60,&b[2..]))
                .is_some_and(|i|super::cluster::matches(&i));
            if let Some(profile) = body_profile {
                if request.payload == [0x1a, 0x80] {
                    body_matched = response.as_ref().ok().and_then(|b| b.strip_prefix(&[0x5a, 0x80]))
                        .and_then(|b| super::identity::decode(address, b))
                        .is_some_and(|id| profile.matches(&id));
                }
            }
            let cluster_ci=address!=0x60 || request.payload!=[0x1A,0x9B]
                ||response.as_ref().is_ok_and(|b|b==&[0x5A,0x9B,3]);
            if address == 0x6B && request.payload == [0x1A, 0x80] {
                hkl_index = response.as_ref().ok().filter(|b| b.starts_with(&[0x5A, 0x80]))
                    .and_then(|b| super::identity::decode(address, &b[2..]))
                    .filter(super::upgrades::hkl_matches).map(|id| id.coding_index);
            }
            let hkl_index_request = address == 0x6B && request.payload == [0x1A, 0x9B];
            let hkl_ci = !hkl_index_request || hkl_index.is_some_and(|ci| {
                response.as_ref().is_ok_and(|reply| super::upgrades::hkl_index_matches(ci, reply))
            });
            let coding_data = response.as_ref().ok().and_then(|b| b.get(3..));
            let body_index_request = body_profile.is_some() && request.payload == [0x1a, 0x9b];
            let body_index_ok = !body_index_request || (body_matched && response.as_ref().is_ok_and(|r| {
                super::factory::body_index_matches(address, r)
            }));
            let body_block_ok = super::factory::body_block_length(address, &request.payload)
                .is_none_or(|len| body_matched && coding_data.is_some_and(|b| b.len() == len));
            let hkl_block_ok = address != 0x6B || !request.coding_block || hkl_index.is_some_and(|ci|
                coding_data.is_some_and(|b| super::upgrades::hkl_layout(ci, request.payload[2], b)));
            let cluster_block_ok = address != 0x60 || !request.coding_block || coding_data.is_some_and(|b| {
                if full_cluster {
                    let id = u16::from_be_bytes([request.payload[1], request.payload[2]]);
                    crate::transport::comfort_coding::Feature::DigitalSpeed.valid_block(id, b)
                } else {
                    super::cluster::digital_speed(b).is_some()
                }
            });
            let setting = match (address, request.payload.as_slice(), coding_data) {
                (0x60, [0x22, 0x30, 0x00], Some(b)) =>
                    super::cluster::digital_speed(b).map(|enabled| ("Digital speed page", "BC_DIGITAL_V", enabled)),
                (0x6B, [0x22, 0x30, 0x10], Some(b)) =>
                    super::upgrades::hkl_remote_closing(b).map(|enabled| ("Remote tailgate closing", "TASTER_FBD + SCH_FBD", enabled)),
                _ => None,
            };
            let mut item = super::inspection::decode(&request, response);
            if hkl_index_request && hkl_ci && item.error.is_some() {
                // The raw NRC stays in the report. The value comes from the
                // preceding matched identity, not from the rejected request.
                item.value = Some("0x13 from ECU identification (1A 80); separate query unsupported".into());
                item.error = None;
            }
            if body_index_request && body_index_ok && item.error.is_some() {
                item.value = body_profile.map(|p| format!("0x{:02X} from ECU identity; separate query unsupported", p.coding_index()));
                item.error = None;
            }
            if item.error.is_none() {
                if !hkl_block_ok || !cluster_block_ok || !body_block_ok {
                    item.value = None;
                    item.error = Some("Coding block layout differs from the matched E70 definition".into());
                } else if let Some((name, key, enabled)) = setting {
                    let state = if enabled { "Enabled" } else { "Disabled" };
                    item.value = Some(format!("{name}: {state} ({key})"));
                }
            }
            let failed = item.error.is_some();
            let mismatched = item.error.as_deref().is_some_and(|e| {
                e.starts_with("Response header") || e.starts_with("Malformed or unrelated")
            });
            if request.payload == [0x1A, 0x80] {
                let existing = self
                    .session
                    .modules
                    .iter()
                    .position(|m| m.address == address);
                let (_, name, description) = CATALOG.iter().find(|c| c.0 == address).unwrap();
                let retained_faults = existing.and_then(|i| {
                    let old = &self.session.modules[i];
                    let same = old.identification == ident
                        || self.session.identities.iter().any(|id| {
                            id.address == address && Some(&id.raw_record) == raw_ident.as_ref()
                        });
                    (same && !failed).then(|| old.faults.clone()).flatten()
                });
                let module = Module {
                    address,
                    name: (*name).into(),
                    description: (*description).into(),
                    detected: !failed,
                    identification: if failed { None } else { ident },
                    faults: retained_faults,
                    error: item.error.clone(),
                    checked_at_ms: Some(item.timestamp_ms),
                };
                if let Some(i) = existing {
                    self.session.modules[i] = module;
                } else {
                    self.session.modules.push(module);
                }
            }
            self.session.module_details[index].items.push(item);
            if let Err(e) = self.check_io() {
                self.session.module_details[index].stop_reason = Some(e.clone());
                return Err(e);
            }
            if address==0x60 && (failed||!cluster_match||!cluster_ci) {
                self.session.module_details[index].stop_reason=Some("E70 cluster identity, coding index or read did not match; remaining requests skipped. No write or reset was sent.".into());
                self.sync();
                return Err("Instrument-cluster capture stopped; review the recorded identity/index/response".into());
            }
            if body_profile.is_some() && (!body_matched || !body_index_ok || failed) {
                self.session.module_details[index].stop_reason =
                    Some("Body-module identity, index or block did not match the selected read profile".into());
                self.sync();
                return Err("Body module capture stopped at the first unverified result".into());
            }
            if address == 0x6B && (failed || hkl_index.is_none() || !hkl_ci) {
                let detail = &self.session.module_details[index].items.last().unwrap();
                let reason = detail.error.as_deref().unwrap_or("Response does not match the E70 tailgate profile");
                let message = format!("Tailgate capture stopped at {}. {reason}", detail.label);
                self.session.module_details[index].stop_reason = Some(message.clone());
                self.sync();
                return Err(message);
            }
            if request.payload == [0x1A, 0x80] && !failed
                && expected_identity.is_some_and(|expected| raw_ident.as_deref() != Some(expected))
            {
                self.session.module_details[index].stop_reason = Some(
                    "Live module identity differs from the original backup; remaining reads skipped".into()
                );
                self.sync();
                return Err("Live CIC identity does not match the selected original backup".into());
            }
            // No continued coding-range probing after a rejected/malformed block.
            // Identification failure also invalidates this attempt immediately.
            if failed && (mismatched || request.payload == [0x1A, 0x80] || request.coding_block) {
                self.session.module_details[index].stop_reason = Some(
                    "Read failed; remaining requests skipped. No retries or writes were sent."
                        .into(),
                );
                self.sync();
                return Err("Capture incomplete; see the recorded response and error".into());
            }
        }
        self.session.module_details[index].finished = true;
        self.sync();
        Ok(())
    }
    pub fn inspect_cic_software(&mut self)->Result<(),String> {
        if self.transport.is_none(){return Err("Connect the cable or simulator first".into());}
        if self.last_cic_software.is_some_and(|t|t.elapsed()<Duration::from_secs(30)){return Err("Allow 30 seconds before repeating the CIC software read".into());}
        self.last_cic_software=Some(Instant::now());self.session.cic_software=None;
        let raw=self.checked_request(0x63,&[0x1A,0x80])?;
        self.sync();
        let id=raw.strip_prefix(&[0x5A,0x80]).and_then(|b|super::identity::decode(0x63,b))
            .filter(super::upgrades::cic_matches).ok_or("CIC software read requires the matched CICR/C1A identity")?;
        if self.cancel.load(Ordering::Acquire){self.sync();return Err("CIC software read cancelled".into());}
        let request=super::inspection::Request {label:"CIC HMI / speech / text version reference",payload:vec![0x21,0x81],coding_block:false};
        let response=self.transport.as_mut().ok_or("Cable disconnected")?.request(0x63,&request.payload);
        let item=super::inspection::decode(&request,response);let error=item.error.clone();
        self.session.cic_software=Some(super::upgrades::CicSoftware {identity:id,version:item});self.sync();self.check_io()?;
        if let Some(error)=error{return Err(error);}Ok(())
    }
    fn discover_pids(&mut self) {
        let Some(t) = self.transport.as_mut() else {
            return;
        };
        for base in [0x00u8, 0x20, 0x40] {
            let data = match protocol::read_obd_pid(t, 0x12, base) {
                Ok(b) if b.len() == 4 => b,
                _ => break,
            };
            for &(pid, _, _, _) in SENSORS {
                if in_mask(&data, base, pid) {
                    self.supported.insert(pid);
                }
            }
            if !in_mask(&data, base, base + 0x20) {
                break;
            }
        }
    }
    fn sample_dpf(&mut self) -> Result<Vec<Reading>,String> {
        use super::dpf;
        if !self.session.identities.iter().any(dpf::matches) {
            return Ok(dpf::unavailable("Requires the reviewed live D73N57D0 identity (part 8517015, HW00, CI02, diagnostic 0010, variant XY); no manufacturer requests sent"));
        }
        if self.last_dpf.is_some_and(|t|t.elapsed()<Duration::from_secs(10))
            ||self.failed_dpf.len()==dpf::REQUESTS.len() {
            // Keep the actual acquisition timestamp; cached values are never
            // recorded as new measurements. The chart deduplicates timestamps.
            return Ok(self.dpf_cache.clone());
        }
        self.last_dpf=Some(Instant::now());
        if self.dpf_identity_at.is_none_or(|t|t.elapsed()>Duration::from_secs(90)) {
            self.dpf_identity_at=Some(Instant::now());
            let raw=self.checked_request(0x12,&[0x1A,0x80]);
            if self.transport.is_none() {return Err(raw.err().unwrap_or_else(||"Cable disconnected".into()));}
            let valid=raw.as_ref().ok().filter(|b|b.starts_with(&[0x5A,0x80]))
                .and_then(|b|super::identity::decode(0x12,&b[2..])).is_some_and(|i|dpf::matches(&i));
            if !valid {
                self.failed_dpf.extend(0..dpf::REQUESTS.len());
                self.dpf_cache=dpf::unavailable("Fresh DDE identity verification failed; DPF disabled until scan/reconnect. No measurement request sent.");
                self.check_io()?;
                return Ok(self.dpf_cache.clone());
            }
        }
        let mut next=vec![];
        for (n,p) in dpf::REQUESTS.iter().enumerate() {
            if self.cancel.load(Ordering::Acquire) {return Err("Measurements stopped".into());}
            if self.failed_dpf.contains(&n) {
                next.extend(dpf::decode(p,Err("DPF request disabled after a failed read; scan/reconnect to retry".into())));
                continue;
            }
            let result=self.checked_request(0x12,p);
            if self.transport.is_none() {return Err(result.err().unwrap_or_else(||"Cable disconnected".into()));}
            let values=dpf::decode(p,result);
            if values.iter().any(|r|r.value.is_none()) {self.failed_dpf.insert(n);}
            next.extend(values);
            self.check_io()?;
        }
        self.dpf_cache=next.clone();Ok(next)
    }
    pub fn sample(&mut self) -> Result<Sample, String> {
        self.sample_with_preset(super::powertrain::Preset::Standard)
    }
    pub fn sample_with_preset(&mut self,preset:super::powertrain::Preset) -> Result<Sample,String> {
        if self.transport.is_none() {
            return Err("Cable or simulator is disconnected".into());
        }
        if !self
            .session
            .modules
            .iter()
            .any(|m| m.address == 0x12 && m.detected)
        {
            return Err("Scan and identify the engine ECU before reading measurements".into());
        }
        if self
            .last_sample
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return Err("Polling limited to one sweep every 2 seconds".into());
        }
        self.last_sample = Some(Instant::now());
        let mut readings = vec![];
        for &(pid, id, label, unit) in SENSORS {
            if !preset.obd(pid) {continue;}
            if self.cancel.load(Ordering::Acquire) {
                return Err("Measurements stopped".into());
            }
            let mut r = Reading {
                id: id.into(),
                label: label.into(),
                unit: unit.into(),
                pid: Some(pid),
                value: None,
                raw: None,
                reason: None,
                timestamp_ms: now_ms(),
            };
            if !self.supported.contains(&pid) {
                r.reason =
                    Some("Not advertised by the ECU's standard OBD-II support bitmap".into());
            } else if self.failed_pids.contains(&pid) {
                r.reason =
                    Some("Disabled after a failed read; reconnect or re-scan to retry".into());
            } else {
                match protocol::read_obd_pid(self.transport.as_mut().unwrap(), 0x12, pid) {
                    Ok(b) => {
                        r.raw = Some(hex(&b));
                        match decode(pid, &b) {
                            Ok(v) => r.value = Some(v),
                            Err(e) => r.reason = Some(e),
                        }
                    }
                    Err(e) => r.reason = Some(e),
                }
                r.timestamp_ms = now_ms();
                self.check_io()?;
                if self.cancel.load(Ordering::Acquire) {
                    return Err("Measurements stopped".into());
                }
                if r.value.is_none() {
                    self.failed_pids.insert(pid);
                }
            }
            readings.push(r);
        }
        let map = readings
            .iter()
            .find(|r| r.id == "map")
            .and_then(|r| r.value);
        let baro = readings
            .iter()
            .find(|r| r.id == "baro")
            .and_then(|r| r.value);
        let boost = map.zip(baro).map(|(m, b)| m - b);
        if preset!=super::powertrain::Preset::ColdDrivetrain {readings.push(Reading {
            id: "boost".into(),
            label: "Boost (MAP − barometric)".into(),
            unit: "kPa".into(),
            pid: None,
            value: boost,
            raw: None,
            reason: Some(
                if boost.is_some() {
                    "Derived from standard absolute pressure readings"
                } else {
                    "Requires both MAP and barometric pressure"
                }
                .into(),
            ),
            timestamp_ms: now_ms(),
        });}
        if preset!=super::powertrain::Preset::Standard {readings.extend(self.sample_powertrain(preset)?);}
        if preset!=super::powertrain::Preset::ColdDrivetrain {readings.extend(self.sample_dpf()?);}
        let sample = Sample {
            timestamp_ms: now_ms(),
            readings,
        };
        if self.session.samples.len() == MAX_SAMPLES {
            self.session.samples.remove(0);
        }
        self.session.samples.push(sample.clone());
        self.sync();
        Ok(sample)
    }
}
fn explain(f: &mut Fault) {
    if f.description.starts_with("Unknown") || f.description.contains("not in") {
        f.description_source = "No verified description available; original code retained".into();
    }
    f.inspection_steps.push("Confirm the exact ECU identification and obtain the matching documented fault definition before replacing parts.".into());
    // Deterministic, source-tagged suggestions; never a diagnosis.
    match f.code.as_str() {
        "30FF" => {
            f.possible_causes.push("If the community definition matches this ECU: intake/charge-air leakage, a sensor or boost-control issue may be involved.".into());
            f.inspection_steps.push("Inspect accessible charge-air hoses and connectors with the engine off; compare supported pressure readings with documented specifications.".into());
        }
        "5DF0" => {
            f.possible_causes.push("If the definition matches: DSC power supply, wiring or hydraulic pump may require inspection.".into());
            f.inspection_steps.push("Have a qualified technician inspect the braking/DSC fault; preserve the complete report.".into());
        }
        "9CBA" => {
            f.possible_causes.push(
                "If the definition matches: a lamp, connector or wiring circuit may be open."
                    .into(),
            );
            f.inspection_steps.push("Visually check the corresponding lamp and accessible connector against the correct wiring diagram.".into());
        }
        _ => {
            f.possible_causes
                .push("No ECU-specific cause has been established from this code alone.".into());
        }
    }
}
fn fault_from_dtc(d: protocol::Dtc) -> Fault {
    Fault {
        raw_record: format!("{} {} {:02X}", &d.code[0..2], &d.code[2..4], d.status),
        code: d.code,
        status_raw: d.status,
        status: d.status_text,
        description: d.text,
        description_source: "BeeEmUu community text; ECU/variant applicability unverified".into(),
        freeze_raw: None,
        freeze_values: vec![],
        freeze_note: "Open this module’s factory diagnostics for supported environmental records".into(),
        possible_causes: vec![],
        inspection_steps: vec![],
    }
}
pub(super) fn faults_from_memory(response: &[u8]) -> Result<Vec<Fault>, String> {
    Ok(protocol::decode_kwp_dtcs(response)?.into_iter().map(|dtc| {
        let mut fault = fault_from_dtc(dtc);
        explain(&mut fault);
        fault
    }).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::sim::SimTransport;
    #[test]
    fn obd_speed_requires_advertised_support_and_preserves_zero_and_raw_response() {
        assert_eq!(decode(0x0D,&[80]).unwrap(),80.);
        assert_eq!(decode(0x0D,&[0]).unwrap(),0.);
        assert!(decode(0x0D,&[]).is_err());
        let mut c=Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport=Some(ReadOnlyTransport::unpaced(Box::new(super::super::fixture::WorkshopSimulator::parked_service())));
        c.scan(|_,_,_|{}).unwrap();
        let first=c.sample().unwrap();let speed=first.readings.iter().find(|r|r.id=="speed").unwrap();
        assert_eq!(speed.value,Some(0.));assert_eq!(speed.unit,"km/h");assert_eq!(speed.pid,Some(13));
        assert!(speed.raw.is_some());
        let count=c.transport.as_ref().unwrap().traffic.iter().filter(|t|t.request=="01 0D").count();
        c.supported.remove(&13);c.last_sample=None;
        let next=c.sample().unwrap();assert!(next.readings.iter().find(|r|r.id=="speed").unwrap().value.is_none());
        assert_eq!(c.transport.as_ref().unwrap().traffic.iter().filter(|t|t.request=="01 0D").count(),count);
    }
    #[test]
    fn n57_fixture_dpf_reads_are_throttled_and_cached_with_original_acquisition_times() {
        let mut c=Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport=Some(ReadOnlyTransport::unpaced(Box::new(super::super::fixture::WorkshopSimulator::parked_service())));
        c.connection="connected".into();c.scan(|_,_,_|{}).unwrap();
        assert!(c.session.identities.iter().any(super::super::dpf::matches));
        let first=c.sample().unwrap();
        let count=|c:&Controller|c.transport.as_ref().unwrap().traffic.iter().filter(|t|t.request.starts_with("2C ")).count();
        assert_eq!(count(&c),4);
        assert!(first.readings.iter().filter(|r|r.id.starts_with("dpf")).all(|r|r.value.is_some()));
        c.last_sample=None;let second=c.sample().unwrap();assert_eq!(count(&c),4);
        let times=|s:Sample|s.readings.into_iter().filter(|r|r.id.starts_with("dpf")).map(|r|(r.id,r.timestamp_ms,r.value)).collect::<Vec<_>>();
        assert_eq!(times(first),times(second));
        c.last_sample=None;c.last_dpf=Some(Instant::now()-Duration::from_secs(11));
        c.sample().unwrap();assert_eq!(count(&c),8);
    }
    #[test]
    fn unmatched_engine_never_gets_manufacturer_requests_and_rejected_channels_are_not_retried() {
        let mut c=workshop_controller();let s=c.sample().unwrap();
        assert!(s.readings.iter().filter(|r|r.id.starts_with("dpf")).all(|r|r.value.is_none()));
        assert!(!c.transport.as_ref().unwrap().traffic.iter().any(|t|t.request.starts_with("2C ")));
        struct RejectPressure(super::super::fixture::WorkshopSimulator);
        impl Transport for RejectPressure {
            fn name(&self)->&'static str {"DPF negative-response fixture"}
            fn request(&mut self,t:u8,p:&[u8])->crate::transport::Result<Vec<u8>> {
                if p==super::super::dpf::PRESSURE {Ok(vec![0x7F,0x2C,0x31])}else{self.0.request(t,p)}
            }
        }
        let mut c=Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport=Some(ReadOnlyTransport::unpaced(Box::new(RejectPressure(super::super::fixture::WorkshopSimulator::parked_service()))));
        c.scan(|_,_,_|{}).unwrap();let first=c.sample().unwrap();
        let p=first.readings.iter().find(|r|r.id=="dpf_pressure").unwrap();
        assert!(p.value.is_none());assert_eq!(p.raw.as_deref(),Some("7F 2C 31"));
        assert!(first.readings.iter().find(|r|r.id=="dpf_soot").unwrap().value.is_some());
        c.last_sample=None;c.last_dpf=Some(Instant::now()-Duration::from_secs(11));c.sample().unwrap();
        assert_eq!(c.transport.as_ref().unwrap().traffic.iter().filter(|t|t.request=="2C 10 04 24").count(),1);
    }
    fn workshop_controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::default(),
        )));
        c.connection = "connected".into();
        c.scan(|_, _, _| {}).unwrap();
        c
    }
    #[test]
    fn workshop_capture_is_exportable_and_never_unlocks_writes() {
        let mut c = workshop_controller();
        assert_eq!(c.session.modules.iter().filter(|m| m.detected).count(), 9);
        c.inspect_module(0x63, true).unwrap();
        assert_eq!(c.session.module_details[0].items.len(), 14);
        assert!(c.session.module_details[0].finished);
        assert_eq!(
            c.session.module_details[0]
                .items
                .iter()
                .filter(|i| i.coding_block)
                .count(),
            5
        );
        c.session.validate().unwrap();
        let json = serde_json::to_string(&c.session).unwrap();
        let imported: Session = serde_json::from_str(&json).unwrap();
        imported.validate().unwrap();
        assert!(crate::x5::model::csv(&imported).contains("module_detail"));
        assert!(crate::x5::model::text_report(&imported).contains("Coding block 3004"));
        assert!(c
            .inspect_module(0x63, false)
            .unwrap_err()
            .contains("30 seconds"));
        c.inspect_module(0x19, false).unwrap();
        assert_eq!(c.session.module_details.len(), 2);
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| !e.request.starts_with("2E") && !e.request.starts_with("31")));
        // Inspection data survives in history, but a fresh scan invalidates it.
        c.last_scan = None;
        c.scan(|_, _, _| {}).unwrap();
        assert!(c.session.module_details.is_empty());
    }
    #[test]
    fn normal_scan_collects_matching_coding_evidence_and_keeps_fault_counts() {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::default(),
        )));
        c.scan_with_details(|_, _, _| {}, |_| {}).unwrap();
        assert_eq!(c.session.module_details.len(), 2);
        assert!(c.session.module_details.iter().all(|d| d.finished));
        assert_eq!(c.session.identities.len(), 2);
        for address in [0x63, 0x19] {
            assert!(c
                .session
                .modules
                .iter()
                .find(|m| m.address == address)
                .unwrap()
                .faults
                .as_ref()
                .is_some_and(|f| f.is_empty()));
        }
        assert_eq!(
            c.session.module_details[0]
                .items
                .iter()
                .filter(|i| i.coding_block && i.error.is_none())
                .count(),
            5
        );
    }
    #[test]
    fn normal_scan_does_not_apply_c1a_block_plan_to_another_coding_index() {
        struct OtherIndex(super::super::fixture::WorkshopSimulator);
        impl Transport for OtherIndex {
            fn name(&self) -> &'static str {
                "other coding index fixture"
            }
            fn request(&mut self, a: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
                let mut b = self.0.request(a, p)?;
                if a == 0x63 && p == [0x1A, 0x80] {
                    b[2 + 7] = 0x1B;
                }
                assert!(!(a == 0x63 && p.starts_with(&[0x22, 0x30])));
                Ok(b)
            }
        }
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(OtherIndex(
            super::super::fixture::WorkshopSimulator::default(),
        ))));
        c.scan_with_details(|_, _, _| {}, |_| {}).unwrap();
        assert_eq!(c.session.module_details.len(), 1);
        assert_eq!(c.session.module_details[0].address, 0x19);
    }
    #[test]
    fn direct_capture_identifies_first_without_needing_a_full_scan() {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::default(),
        )));
        c.connection = "connected".into();
        assert!(c.inspect_module(0x12, false).is_err());
        assert!(c.inspect_module(0x19, true).is_err());
        c.inspect_module(0x63, true).unwrap();
        assert_eq!(c.session.modules.len(), 1);
        assert!(c.session.modules[0].detected);
        assert!(c.session.modules[0].faults.is_none());
        assert_eq!(c.session.traffic[0].request, "1A 80");
        assert!(c.session.traffic.iter().all(|e| e.target == 0x63));
        c.disconnect();
        assert!(c.inspect_module(0x19, false).is_err());
    }
    #[test]
    fn rejected_direct_identification_never_reads_coding_or_marks_module_detected() {
        struct NoIdent;
        impl Transport for NoIdent {
            fn name(&self) -> &'static str {
                "No identification"
            }
            fn request(&mut self, _: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
                assert_eq!(p, [0x1A, 0x80]);
                Ok(vec![0x7F, 0x1A, 0x12])
            }
        }
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(NoIdent)));
        assert!(c.inspect_module(0x63, true).is_err());
        assert!(!c.session.modules[0].detected);
        assert!(c.session.modules[0].faults.is_none());
        assert_eq!(c.session.module_details[0].items.len(), 1);
        assert_eq!(c.session.traffic.len(), 1);
    }
    #[test]
    fn coding_failure_stops_without_retry_and_preserves_prior_blocks() {
        struct RejectBlock;
        impl Transport for RejectBlock {
            fn name(&self) -> &'static str {
                "reject-block fixture"
            }
            fn request(&mut self, address: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
                if p == [0x22, 0x30, 1] {
                    return Ok(vec![0x7F, 0x22, 0x31]);
                }
                super::super::fixture::WorkshopSimulator::default().request(address, p)
            }
        }
        let mut c = workshop_controller();
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(RejectBlock)));
        assert!(c.inspect_module(0x63, true).is_err());
        let d = &c.session.module_details[0];
        assert!(!d.finished);
        assert_eq!(d.items.len(), 11);
        assert!(d.items[9].data.is_some());
        assert!(d.items[10].error.is_some());
        assert_eq!(
            c.session
                .traffic
                .iter()
                .filter(|e| e.request == "22 30 01")
                .count(),
            1
        );
        assert!(!c.session.traffic.iter().any(|e| e.request == "22 30 02"));
        c.session.validate().unwrap();
    }
    #[test]
    fn cancellation_and_disconnect_retain_partial_capture() {
        struct Unplug;
        impl Transport for Unplug {
            fn name(&self) -> &'static str {
                "unplug"
            }
            fn request(&mut self, _: u8, _: &[u8]) -> crate::transport::Result<Vec<u8>> {
                Err(crate::transport::TransportError::Io("USB unplugged".into()))
            }
        }
        let mut c = workshop_controller();
        c.cancel.store(true, Ordering::Release);
        assert!(c
            .inspect_module(0x63, false)
            .unwrap_err()
            .contains("cancelled"));
        assert!(c.session.module_details[0].items.is_empty());
        c.last_inspection.clear();
        c.cancel.store(false, Ordering::Release);
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Unplug)));
        assert!(c
            .inspect_module(0x63, false)
            .unwrap_err()
            .contains("USB unplugged"));
        assert_eq!(c.connection, "disconnected");
        assert_eq!(c.session.module_details[0].items.len(), 1);
        assert!(!c.session.module_details[0].finished);
    }
    #[test]
    fn standard_decoders_require_correct_lengths() {
        assert_eq!(decode(0x0C, &[0x0B, 0xB8]).unwrap(), 750.);
        assert_eq!(decode(0x42, &[0x36, 0xB0]).unwrap(), 14.);
        assert_eq!(decode(0x23, &[0x0D, 0xAC]).unwrap(), 35000.);
        assert!(decode(0x0C, &[0]).is_err());
    }
    #[test]
    fn bitmap_uses_all_32_bits() {
        assert!(in_mask(&[0, 0, 0, 1], 0, 0x20));
        assert!(in_mask(&[0x80, 0, 0, 0], 0x20, 0x21));
        assert!(!in_mask(&[0, 0, 0, 1], 0, 0x05));
    }
    #[test]
    fn simulator_scan_never_invents_e70_or_dde() {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut c = Controller::new(cancel.clone());
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::default(),
        )));
        c.connection = "connected".into();
        c.scan(|_, _, _| {}).unwrap();
        assert_eq!(c.session.modules.iter().filter(|m| m.detected).count(), 9);
        assert_eq!(c.session.modules[0].name, "DME");
        assert_eq!(
            c.session.modules[0].faults.as_ref().unwrap()[0].code,
            "2A82"
        );
        let s = c.sample().unwrap();
        assert!(s
            .readings
            .iter()
            .find(|r| r.id == "rpm")
            .unwrap()
            .value
            .is_some());
        assert!(s
            .readings
            .iter()
            .filter(|r| r.id.starts_with("dpf"))
            .all(|r| r.value.is_none()));
        assert!(c.sample().is_err());
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| crate::transport::readonly::TARGETS.contains(&e.target)));
    }
    #[test]
    fn scan_failures_and_usb_errors_do_not_invent_modules_or_retry() {
        struct Broken(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl Transport for Broken {
            fn name(&self) -> &'static str {
                "broken USB"
            }
            fn request(&mut self, _: u8, _: &[u8]) -> crate::transport::Result<Vec<u8>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Err(crate::transport::TransportError::Io("USB unplugged".into()))
            }
        }
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Broken(count.clone()))));
        assert!(c.scan(|_, _, _| {}).is_err());
        assert!(c.transport.is_none());
        assert!(c
            .session
            .modules
            .iter()
            .all(|m| !m.detected && m.faults.is_none()));
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn realistic_retention_window_fits_import_limit() {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(SimTransport::new())));
        c.scan(|_, _, _| {}).unwrap();
        let sample = c.sample().unwrap();
        c.session.samples = vec![sample; MAX_SAMPLES];
        let exchange = crate::transport::readonly::Exchange {
            timestamp_ms: now_ms(),
            target: 0x12,
            request: "18 02 FF FF".into(),
            response: Some("FF ".repeat(260)),
            error: None,
        };
        c.session.traffic = vec![exchange; 4096];
        assert!((serde_json::to_vec_pretty(&c.session).unwrap().len() as u64) < MAX_REPORT_BYTES);
        assert!(c.scan(|_, _, _| {}).unwrap_err().contains("10 seconds"));
    }
    #[test]
    fn cancellation_during_read_does_not_disable_a_supported_channel() {
        struct CancelOnRead {
            inner: SimTransport,
            cancel: Arc<AtomicBool>,
        }
        impl Transport for CancelOnRead {
            fn name(&self) -> &'static str {
                "Simulator"
            }
            fn request(&mut self, target: u8, payload: &[u8]) -> crate::transport::Result<Vec<u8>> {
                let response = self.inner.request(target, payload);
                self.cancel.store(true, Ordering::Release);
                response
            }
        }
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(SimTransport::new())));
        c.scan(|_, _, _| {}).unwrap();
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(CancelOnRead {
            inner: SimTransport::new(),
            cancel: c.cancel.clone(),
        })));
        assert!(c.sample().unwrap_err().contains("stopped"));
        assert!(c.failed_pids.is_empty());
        c.cancel.store(false, Ordering::Release);
        c.last_sample = None;
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(SimTransport::new())));
        assert!(c
            .sample()
            .unwrap()
            .readings
            .iter()
            .find(|r| r.id == "rpm")
            .unwrap()
            .value
            .is_some());
    }
}
