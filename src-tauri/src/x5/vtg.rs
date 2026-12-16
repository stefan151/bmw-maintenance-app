// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed, reviewed oil-service workflow for the owner's identified LMV_84.
use super::{
    core::Controller,
    identity, language,
    model::{Reading, Session},
};
use crate::transport::{
    readonly::{hex, now_ms},
    vtg_oil::{acknowledged, OilPermit, Stage},
    Transport,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static SEQ: AtomicU64 = AtomicU64::new(0);
pub const SOURCE:&str="Owner-supplied LMV_84.PRG SHA256 492d7368084a7d6001d3c07f68b26168009d71b4a4c0cbd6a452c8fda3a5d817; STATUS_INTEGRATOREN, STATUS_LT_INTEGRATOREN, STATUS_KLEMMENSPANNUNG and STEUERN_INTEGRATOREN_LOESCHEN. Service/HO integrators only, not lifetime F005, calibration or classification. Static definition verification; real-car service validation pending.";
pub const HO: &[u8] = &[0x22, 0x40, 0x0A];
pub const LT: &[u8] = &[0x22, 0x40, 0x09];
pub const VOLTAGE: &[u8] = &[0x22, 0x40, 0];
pub fn permitted_read(target: u8, p: &[u8]) -> bool {
    target == 0x19 && [HO, LT, VOLTAGE].contains(&p)
}
pub fn matches(i: &identity::Identity) -> bool {
    i.address == 0x19
        && i.part_number == "7633956"
        && i.hardware_index == 0x10
        && i.coding_index == 0
        && i.diagnostic_index == 0x1230
        && i.variant == "XB"
}
pub fn decode_counters(b: &[u8], lifetime: bool) -> Result<Vec<u32>, String> {
    let (id, n) = if lifetime { (9, 7) } else { (0x0A, 10) };
    if b.len() != 3 + 4 * n || b[..3] != [0x62, 0x40, id] {
        return Err(format!("VTG {} counter response is not the reviewed {}-byte LMV_84 layout; H200/H300 layouts are not substituted",if lifetime {"lifetime"} else {"service"},3+4*n));
    }
    let values: Vec<_> = b[3..]
        .chunks_exact(4)
        .map(|x| u32::from_be_bytes(x.try_into().unwrap()))
        .collect();
    if values.contains(&u32::MAX) {
        return Err(
            "An all-ones VTG counter is ambiguous; interpretation/service unavailable".into(),
        );
    }
    Ok(values)
}
pub fn decode_voltage(b: &[u8]) -> Result<(f64, f64), String> {
    if b.len() != 7 || b[..3] != [0x62, 0x40, 0] {
        return Err(
            "VTG terminal voltage response does not match the reviewed seven-byte layout".into(),
        );
    }
    Ok((
        u16::from_be_bytes([b[3], b[4]]) as f64 / 512.,
        u16::from_be_bytes([b[5], b[6]]) as f64 / 512.,
    ))
}
pub(crate) fn counters_unchanged_or_zero(before: &[u8], now: &[u8]) -> bool {
    decode_counters(before, false)
        .ok()
        .zip(decode_counters(now, false).ok())
        .is_some_and(|(a, b)| a.iter().zip(b).all(|(a, b)| b == *a || b == 0))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capture {
    pub timestamp_ms: u64,
    pub identity: identity::Identity,
    pub raw_ho: Vec<u8>,
    pub raw_lt: Vec<u8>,
    pub raw_voltage: Vec<u8>,
    pub readings: Vec<Reading>,
    pub source: String,
}
impl Capture {
    pub fn valid(&self) -> bool {
        matches(&self.identity)
            && decode_counters(&self.raw_ho, false).is_ok()
            && decode_counters(&self.raw_lt, true).is_ok()
            && decode_voltage(&self.raw_voltage).is_ok()
            && self.readings.len() == 19
            && self.source.len() < 2048
            && self.readings.iter().all(|r| {
                r.value.is_none_or(f64::is_finite)
                    && r.id.len() < 100
                    && r.label.len() < 200
                    && r.raw.as_ref().is_none_or(|b| b.len() < 200)
                    && r.reason.as_ref().is_none_or(|b| b.len() < 2048)
            })
    }
}
fn reading(id: &str, label: &str, unit: &str, value: f64, raw: &[u8], ts: u64) -> Reading {
    Reading {
        id: id.into(),
        label: label.into(),
        unit: unit.into(),
        pid: None,
        value: Some(value),
        raw: Some(hex(raw)),
        reason: Some("LMV_84 static driver definition; real-car channel validation pending".into()),
        timestamp_ms: ts,
    }
}
fn measurements(ho: &[u8], lt: &[u8], voltage: &[u8]) -> Result<Vec<Reading>, String> {
    let h = decode_counters(ho, false)?;
    let l = decode_counters(lt, true)?;
    let (v, g) = decode_voltage(voltage)?;
    let ts = now_ms();
    let mut out = vec![];
    for (values, raw, prefix, label) in [
        (&h, ho, "vtg_ho", "Service"),
        (&l, lt, "vtg_lt", "Lifetime"),
    ] {
        for (n, &value) in values.iter().enumerate() {
            let (name, unit, factor) = match n {
                0 => ("gear wear 1", "kWh", 5.555556e-7 * 4.),
                1 => ("gear wear 2", "kWh", 5.555556e-7 * 4.),
                2 => ("clutch wear 1", "kWh", 5.555556e-7),
                3 => ("clutch wear 2", "kWh", 5.555556e-7),
                4 => ("clutch wear 3", "kWh", 5.555556e-7),
                5 => (
                    if prefix == "vtg_ho" {
                        "distance since oil change"
                    } else {
                        "distance"
                    },
                    "km",
                    1.,
                ),
                6 if prefix == "vtg_lt" => ("oil wear", "kWh", 0.0625),
                6 => ("run-in counter 1", "", 1.),
                7 => ("run-in counter 2", "", 1.),
                8 => ("run-in counter 3", "", 1.),
                9 => ("oil wear", "kWh", 0.0625),
                _ => unreachable!(),
            };
            out.push(reading(
                &format!("{prefix}_{n}"),
                &format!("{label} {name}"),
                unit,
                value as f64 * factor,
                raw,
                ts,
            ));
        }
    }
    out.push(reading("vtg_30", "VTG terminal 30", "V", v, voltage, ts));
    out.push(reading("vtg_30g", "VTG terminal 30g", "V", g, voltage, ts));
    Ok(out)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub id: String,
    pub summary: String,
    pub confirmation: String,
    pub record_path: String,
    pub record_sha256: String,
    pub expires_at_ms: u64,
    pub ecu_supply_v: f64,
    pub source: String,
}
pub struct Plan {
    pub review: Review,
    before: Capture,
    session: String,
    mode: String,
    created: Instant,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub timestamp_ms: u64,
    pub status: String,
    pub response: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub timestamp_ms: u64,
    pub status: String,
    pub message: String,
    pub record_path: String,
    pub record_sha256: String,
    pub steps: Vec<Step>,
}
impl Action {
    pub fn valid(&self) -> bool {
        super::model::valid_id(&self.id)
            && self.steps.len() <= 2
            && self.message.len() < 4096
            && self.record_path.len() < 4096
            && self.record_sha256.len() == 64
            && self.steps.iter().all(|s| {
                matches!(s.name.as_str(), "ho_integrators" | "service_restart")
                    && matches!(
                        s.status.as_str(),
                        "intent_logged" | "acknowledged" | "rejected_or_unexpected"
                    )
                    && s.response.as_ref().is_none_or(|s| s.len() <= 3 * 252)
            })
    }
}
impl Controller {
    fn vtg_capture(&mut self) -> Result<Capture, String> {
        self.session.vtg_status = None;
        let b = self.checked_request(0x19, &[0x1A, 0x80])?;
        if !b.starts_with(&[0x5A, 0x80]) {
            return Err("VTG did not return identification".into());
        }
        let i=identity::decode(0x19,&b[2..]).filter(matches)
            .ok_or("VTG identity does not match this vehicle's reviewed LMV_84 profile; no service command sent")?;
        let same = self
            .session
            .identities
            .iter()
            .any(|old| old.address == 0x19 && old.raw_record == i.raw_record);
        if let Some(m) = self.session.modules.iter_mut().find(|m| m.address == 0x19) {
            if !same {
                m.faults = None;
            }
            m.detected = true;
            m.identification = Some(identity::summary(&i));
            m.checked_at_ms = Some(now_ms());
            m.error = None;
        } else {
            self.session.modules.push(super::model::Module {
                address: 0x19,
                name: "VTG (LMV_84)".into(),
                description: "Transfer-case controller".into(),
                detected: true,
                identification: Some(identity::summary(&i)),
                faults: None,
                error: None,
                checked_at_ms: Some(now_ms()),
            });
        }
        let ho = self.checked_request(0x19, HO)?;
        decode_counters(&ho, false)?;
        let lt = self.checked_request(0x19, LT)?;
        decode_counters(&lt, true)?;
        let v = self.checked_request(0x19, VOLTAGE)?;
        let (a, b) = decode_voltage(&v)?;
        let v2 = self.checked_request(0x19, VOLTAGE)?;
        let (c, d) = decode_voltage(&v2)?;
        if (a - c).abs() > 0.3 || (b - d).abs() > 0.3 {
            return Err("VTG terminal supply is unstable".into());
        }
        let cap = Capture {
            timestamp_ms: now_ms(),
            identity: i,
            readings: measurements(&ho, &lt, &v2)?,
            raw_ho: ho,
            raw_lt: lt,
            raw_voltage: v2,
            source: SOURCE.into(),
        };
        self.session.vtg_status = Some(cap.clone());
        self.sync();
        Ok(cap)
    }
    pub fn inspect_vtg_status(&mut self) -> Result<(), String> {
        if self
            .vtg_read_at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return Err("Allow ten seconds between VTG status captures".into());
        }
        self.vtg_read_at = Some(Instant::now());
        self.vtg_plan = None;
        let result = self.vtg_capture();
        self.sync();
        result.map(|_| ())
    }
    pub fn prepare_vtg_oil(&mut self, dir: &Path) -> Result<Review, String> {
        self.clear_pending_writes();
        if self
            .vtg_prepare_at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
        {
            return Err("Allow 30 seconds between oil-service preparations".into());
        }
        self.vtg_prepare_at = Some(Instant::now());
        self.vtg_plan = None;
        self.language_plan = None;
        let (volts, _) = self.parked_preflight()?;
        let before = self.vtg_capture()?;
        let (a, b) = decode_voltage(&before.raw_voltage)?;
        if !(12.4..=14.9).contains(&a) || !(12.4..=14.9).contains(&b) {
            return Err(format!(
                "VTG terminal supply is {a:.2}/{b:.2} V; stable 12.4–14.9 V is required"
            ));
        }
        let id = format!(
            "{}-{}-{}",
            self.session.id,
            now_ms(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let folder = dir.join("vtg-oil-service-records");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let path = folder.join(format!("{id}-before.json"));
        let bytes=serde_json::to_vec_pretty(&serde_json::json!({"format":"lmv84-oil-service-before-v1",
            "mode":self.session.mode,"session":self.session.id,"before":before,
            "scope":"Recorded counters and identity, not a restorable software/coding backup. Service reset is not automatically reversible."})).map_err(|e|e.to_string())?;
        language::write_backup_files(&path, &bytes)?;
        let review=Review {id,summary:"After physically changing transfer-case oil: reset the HO service gear/clutch/oil integrators, then perform the single VTG restart required by this driver. Read back oil/service counters and verify lifetime counters are unchanged.".into(),
            confirmation:"RESET VTG OIL".into(),record_path:path.to_string_lossy().into(),
            record_sha256:format!("{:x}",Sha256::digest(&bytes)),expires_at_ms:now_ms()+120000,
            ecu_supply_v:volts,source:SOURCE.into()};
        self.vtg_plan = Some(Plan {
            review: review.clone(),
            before,
            session: self.session.id.clone(),
            mode: self.session.mode.clone(),
            created: Instant::now(),
        });
        self.sync();
        Ok(review)
    }
    fn vtg_recheck(&mut self, plan: &Plan, restarting: bool) -> Result<(), String> {
        self.parked_preflight()?;
        let live = self.vtg_capture()?;
        if live.identity.raw_record != plan.before.identity.raw_record
            || live.raw_lt != plan.before.raw_lt
            || (!restarting && live.raw_ho != plan.before.raw_ho)
            || (restarting && !counters_unchanged_or_zero(&plan.before.raw_ho, &live.raw_ho))
        {
            return Err("VTG identity or recorded counters changed unexpectedly; no further service command sent".into());
        }
        Ok(())
    }
    pub fn apply_vtg_oil(
        &mut self,
        id: &str,
        confirmation: &str,
        oil_changed_and_power_confirmed: bool,
        mut journal: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let pending = self
            .vtg_plan
            .as_ref()
            .ok_or("Prepare and review an oil-service plan first")?;
        if pending.review.id != id
            || confirmation != pending.review.confirmation
            || !oil_changed_and_power_confirmed
        {
            return Err("Confirm the exact oil-service plan, completed oil change, ignition on, engine off, vehicle parked and stable external power".into());
        }
        let plan = self.vtg_plan.take().unwrap();
        if plan.created.elapsed() > Duration::from_secs(120)
            || plan.session != self.session.id
            || plan.mode != self.session.mode
        {
            return Err("Oil-service plan expired or belongs to another connection".into());
        }
        let path = PathBuf::from(&plan.review.record_path);
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > super::model::MAX_REPORT_BYTES {
            return Err("Pre-service record exceeds size limit".into());
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let sha = format!("{:x}", Sha256::digest(&bytes));
        let sidecar =
            std::fs::read_to_string(path.with_extension("sha256")).map_err(|e| e.to_string())?;
        if sha != plan.review.record_sha256 || sidecar.trim() != sha {
            return Err("Pre-service record checksum changed; reset blocked".into());
        }
        self.vtg_recheck(&plan, false)?;
        if self.cancel.load(Ordering::Acquire) {
            return Err("Cancelled before VTG service".into());
        }
        if self.session.vtg_actions.len() == 32 {
            self.session.vtg_actions.remove(0);
        }
        self.session.vtg_actions.push(Action {
            id: plan.review.id.clone(),
            timestamp_ms: now_ms(),
            status: "intent_logged".into(),
            message: plan.review.summary.clone(),
            record_path: plan.review.record_path.clone(),
            record_sha256: sha,
            steps: vec![],
        });
        let outcome = (|| -> Result<(), String> {
            self.vtg_intent("ho_integrators", &mut journal)?;
            let raw_id = language::parse_hex(&plan.before.identity.raw_record)?;
            let mut first = OilPermit::begin(&raw_id, &plan.before.raw_ho, &plan.before.raw_lt)
                .map_err(|e| e.to_string())?;
            let reply = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .vtg_oil_service(&mut first)
                .map_err(|e| e.to_string())?;
            self.vtg_reply(Stage::Integrators, &reply);
            if !acknowledged(Stage::Integrators, &reply) {
                return Err(format!("VTG service not acknowledged: {}", hex(&reply)));
            }
            self.vtg_recheck(&plan, true)?;
            self.vtg_intent("service_restart", &mut journal)?;
            let mut restart = first.restart(&reply).map_err(|e| e.to_string())?;
            let reply = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .vtg_oil_service(&mut restart)
                .map_err(|e| e.to_string())?;
            self.vtg_reply(Stage::Restart, &reply);
            if !acknowledged(Stage::Restart, &reply) {
                return Err(format!("VTG restart not acknowledged: {}", hex(&reply)));
            }
            // Bounded recovery pause; one post-service capture, no retry/reset.
            for _ in 0..20 {
                if self.cancel.load(Ordering::Acquire) {
                    return Err("Post-service read cancelled; service may have completed".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let after = self.vtg_capture()?;
            let counters = decode_counters(&after.raw_ho, false)?;
            if after.identity.raw_record != plan.before.identity.raw_record
                || after.raw_lt != plan.before.raw_lt
            {
                return Err("Post-service identity/lifetime counters differ; outcome needs investigation, no automatic rollback".into());
            }
            if ![0, 1, 2, 3, 4, 5, 9].iter().all(|&i| counters[i] == 0) {
                return Err("Service was acknowledged but oil/service wear counters are not zero; no success claimed and no retry sent".into());
            }
            Ok(())
        })();
        let action = self.session.vtg_actions.last_mut().unwrap();
        match &outcome {
            Ok(()) => {
                action.status = "acknowledged_read_back".into();
                action.message="VTG HO oil-service reset and its required module restart acknowledged. Oil/service gear/clutch wear and distance counters read back as zero; lifetime counters are unchanged. No clutch calibration, lifetime reset, differential reset, fault clearing or firmware flash was sent.".into();
            }
            Err(e) => {
                action.status = "unverified_attempt".into();
                action.message=format!("{e}. Check the recorded steps: integrators may have changed. No automatic retry, reset or rollback. Reconnect and read VTG status before reviewing further action.");
            }
        }
        self.sync();
        if outcome.is_err() {
            self.disconnect();
        }
        outcome
    }
    fn vtg_intent(
        &mut self,
        name: &str,
        journal: &mut impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.cancel.load(Ordering::Acquire) {
            return Err("Cancelled before next VTG step".into());
        }
        let action = self.session.vtg_actions.last_mut().unwrap();
        action.status = format!("{name}_intent");
        action.steps.push(Step {
            name: name.into(),
            timestamp_ms: now_ms(),
            status: "intent_logged".into(),
            response: None,
        });
        self.sync();
        journal(&self.session).map_err(|e| {
            format!("Cannot save intent for {name}; no further service command sent: {e}")
        })
    }
    fn vtg_reply(&mut self, stage: Stage, b: &[u8]) {
        let s = self
            .session
            .vtg_actions
            .last_mut()
            .unwrap()
            .steps
            .last_mut()
            .unwrap();
        s.response = Some(hex(b));
        s.status = if acknowledged(stage, b) {
            "acknowledged"
        } else {
            "rejected_or_unexpected"
        }
        .into();
        self.sync();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{readonly::ReadOnlyTransport, TransportError};
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize},
        Arc, Mutex,
    };
    struct Controlled {
        sim: super::super::fixture::WorkshopSimulator,
        fault: Arc<AtomicUsize>,
        calls: Arc<Mutex<Vec<Vec<u8>>>>,
    }
    impl Transport for Controlled {
        fn name(&self) -> &'static str {
            "Controlled simulator"
        }
        fn request(&mut self, t: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
            let mut b = self.sim.request(t, p)?;
            let f = self.fault.load(Ordering::Acquire);
            if t == 0x12 && p == [1, 0x42] && f == 1 {
                return Ok(vec![0x41, 0x42, 0x2E, 0xE0]);
            }
            if t == 0x12 && p == [1, 0x0C] && f == 6 {
                return Ok(vec![0x41, 0x0C, 0, 4]);
            }
            if t == 0x19 && p == HO && f == 4 {
                b[6] = 1;
            }
            if t == 0x19 && p == LT && f == 5 && self.calls.lock().unwrap().len() == 2 {
                b[6] = 1;
            }
            Ok(b)
        }
        fn vtg_oil_service(&mut self, p: &mut OilPermit) -> crate::transport::Result<Vec<u8>> {
            self.calls.lock().unwrap().push(p.packet()?);
            let b = self.sim.vtg_oil_service(p)?;
            match self.fault.load(Ordering::Acquire) {
                2 => Err(TransportError::Timeout),
                3 => {
                    self.fault.store(1, Ordering::Release);
                    Ok(b)
                }
                _ => Ok(b),
            }
        }
    }
    fn setup() -> (
        Controller,
        Arc<AtomicUsize>,
        Arc<Mutex<Vec<Vec<u8>>>>,
        PathBuf,
    ) {
        let fault = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(Mutex::new(vec![]));
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Controlled {
            sim: super::super::fixture::WorkshopSimulator::parked_service(),
            fault: fault.clone(),
            calls: calls.clone(),
        })));
        c.connection = "connected".into();
        let dir = std::env::temp_dir().join(format!(
            "x5-vtg-test-{}-{}",
            now_ms(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        (c, fault, calls, dir)
    }
    #[test]
    fn completed_oil_service_preserves_lifetime_and_immutable_before_record_and_exports() {
        let (mut c, _, calls, dir) = setup();
        let p = c.prepare_vtg_oil(&dir).unwrap();
        let path = Path::new(&p.record_path);
        let original = std::fs::read(path).unwrap();
        let before = c.session.vtg_status.clone().unwrap();
        let mut intents = vec![];
        c.apply_vtg_oil(&p.id, &p.confirmation, true, |s| {
            intents.push(s.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            vec![vec![0x31, 0x20, 0xF0, 3], vec![0x11, 1]]
        );
        assert_eq!(intents.len(), 2);
        assert_eq!(intents[0].vtg_actions[0].steps.len(), 1);
        assert_eq!(intents[1].vtg_actions[0].steps[0].status, "acknowledged");
        assert_eq!(std::fs::read(path).unwrap(), original);
        let after = c.session.vtg_status.as_ref().unwrap();
        assert_eq!(before.raw_lt, after.raw_lt);
        assert!(decode_counters(&after.raw_ho, false)
            .unwrap()
            .iter()
            .all(|v| *v == 0));
        assert_eq!(c.session.vtg_actions[0].status, "acknowledged_read_back");
        c.session.validate().unwrap();
        let restored: Session =
            serde_json::from_slice(&serde_json::to_vec(&c.session).unwrap()).unwrap();
        restored.validate().unwrap();
        assert!(super::super::model::csv(&restored).contains("vtg_oil_step"));
        assert!(super::super::model::text_report(&restored).contains("Lifetime raw:"));
    }
    #[test]
    fn low_power_running_engine_changed_counters_or_modified_record_prevent_every_write() {
        for fault in [1, 4, 6, 7] {
            let (mut c, f, calls, dir) = setup();
            let p = c.prepare_vtg_oil(&dir).unwrap();
            if fault == 7 {
                std::fs::write(&p.record_path, b"changed").unwrap();
            } else {
                f.store(fault, Ordering::Release);
            }
            assert!(c
                .apply_vtg_oil(&p.id, &p.confirmation, true, |_| Ok(()))
                .is_err());
            assert!(calls.lock().unwrap().is_empty());
        }
    }
    #[test]
    fn acknowledgement_loss_voltage_drop_and_lifetime_change_never_retry_or_claim_success() {
        for fault in [2, 3, 5] {
            let (mut c, f, calls, dir) = setup();
            let p = c.prepare_vtg_oil(&dir).unwrap();
            f.store(fault, Ordering::Release);
            assert!(c
                .apply_vtg_oil(&p.id, &p.confirmation, true, |_| Ok(()))
                .is_err());
            assert_eq!(calls.lock().unwrap().len(), if fault == 5 { 2 } else { 1 });
            assert_eq!(c.session.vtg_actions[0].status, "unverified_attempt");
            assert!(c.transport.is_none());
            c.session.validate().unwrap();
        }
    }
    #[test]
    fn storage_failure_prevents_the_next_command_and_typed_review_is_mandatory() {
        for stop_at in [1, 2] {
            let (mut c, _, calls, dir) = setup();
            let p = c.prepare_vtg_oil(&dir).unwrap();
            assert!(c
                .apply_vtg_oil(&p.id, &p.confirmation, false, |_| Ok(()))
                .is_err());
            assert!(c.apply_vtg_oil(&p.id, "RESET", true, |_| Ok(())).is_err());
            let mut n = 0;
            assert!(c
                .apply_vtg_oil(&p.id, &p.confirmation, true, |_| {
                    n += 1;
                    if n == stop_at {
                        Err("disk full".into())
                    } else {
                        Ok(())
                    }
                })
                .is_err());
            assert_eq!(calls.lock().unwrap().len(), stop_at - 1);
            assert!(c.transport.is_none());
        }
    }
    #[test]
    fn real_formats_are_distinct_and_unknown_layouts_do_not_get_substituted() {
        let mut ho = vec![0x62, 0x40, 0x0A];
        for n in 0..10u32 {
            ho.extend(n.to_be_bytes());
        }
        let mut lt = vec![0x62, 0x40, 9];
        for n in 0..7u32 {
            lt.extend(n.to_be_bytes());
        }
        let values = measurements(&ho, &lt, &[0x62, 0x40, 0, 0x1C, 0, 0x1C, 0]).unwrap();
        assert_eq!(values.len(), 19);
        assert_eq!(values[9].value, Some(9. * 0.0625));
        assert_eq!(values[17].value, Some(14.));
        assert!(decode_counters(&ho[..39], false).is_err());
        assert!(decode_counters(&ho, true).is_err());
        assert!(!permitted_read(0x12, HO));
        for p in [
            vec![0x31, 0x20, 0xF0, 3],
            vec![0x31, 0x20, 0xF0, 5],
            vec![0x11, 1],
            vec![0x14],
        ] {
            assert!(!crate::transport::readonly::permitted_for_vehicle(0x19, &p));
        }
    }
}
