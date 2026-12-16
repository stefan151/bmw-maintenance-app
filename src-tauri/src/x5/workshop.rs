// SPDX-License-Identifier: GPL-3.0-or-later
//! Reviewed D73N57D0 power-management and CBS evidence. The fixed battery
//! replacement job is separate from battery class coding and from CBS resets.
use super::{core::Controller, factory, language, model::Session};
use crate::transport::{
    readonly::{hex, now_ms},
    Result as WireResult, Transport, TransportError,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

pub(crate) const TARGET: u8 = 0x12;
pub(crate) const BATTERY_READ: [u8; 3] = [0x22, 0x40, 0x22];
pub(crate) const CBS_READ: [u8; 3] = [0x22, 0x40, 0x50];
const REGISTER: [u8; 5] = [0x31, 0x30, 0x00, 0x10, 0x00];
const IDENTITY: [u8; 2] = [0x1A, 0x80];
const CONFIRM: &str = "REGISTER SAME SPEC BATTERY";
const REVIEW_LIFETIME: Duration = Duration::from_secs(120);
const MAX_REPLY: usize = 252;

pub(crate) fn is_read(target: u8, request: &[u8]) -> bool {
    target == TARGET && (request == BATTERY_READ || request == CBS_READ)
}

fn matches_identity(reply: &[u8]) -> bool {
    reply
        .strip_prefix(&[0x5A, 0x80])
        .and_then(|raw| super::identity::decode(TARGET, raw))
        .is_some_and(|i| factory::profile(TARGET).is_some_and(|p| p.matches(&i)))
}

fn payload(reply: &[u8], identifier: u8, min_data: usize) -> Result<&[u8], String> {
    if let [0x7F, 0x22, nrc] = reply {
        return Err(format!("DDE rejected the workshop read (NRC {nrc:02X})"));
    }
    reply
        .strip_prefix(&[0x62, 0x40, identifier])
        .filter(|data| data.len() >= min_data && reply.len() <= MAX_REPLY)
        .ok_or_else(|| {
            "Workshop response header or length differs from the matched definition".into()
        })
}

fn word(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryHistory {
    pub odometer_km: u32,
    pub registrations_km: [u32; 5],
    pub raw: String,
}
impl BatteryHistory {
    fn decode(reply: &[u8]) -> Result<Self, String> {
        // STATUS_SYSTEMCHECK_PM_INFO_1 reads 16-bit BE values in 10 km units.
        let data = payload(reply, BATTERY_READ[2], 46)?;
        let km = |offset| u32::from(word(data, offset)) * 10;
        Ok(Self {
            odometer_km: km(24),
            registrations_km: [36, 38, 40, 42, 44].map(km),
            raw: hex(reply),
        })
    }
    fn valid(&self) -> bool {
        self.raw.len() <= MAX_REPLY * 3
            && language::parse_hex(&self.raw)
                .and_then(|b| Self::decode(&b))
                .is_ok_and(|h| h == *self)
    }
    fn can_register(&self) -> bool {
        (10..655_350).contains(&self.odometer_km)
            && self.registrations_km[0] < self.odometer_km
            && self
                .registrations_km
                .windows(2)
                .all(|pair| pair[0] >= pair[1])
    }
    fn same_history(&self, other: &Self) -> bool {
        self.odometer_km == other.odometer_km && self.registrations_km == other.registrations_km
    }
    fn recorded_after(&self, before: &Self) -> bool {
        self.odometer_km == before.odometer_km
            && self.registrations_km[0] == self.odometer_km
            && self.registrations_km[1..] == before.registrations_km[..4]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CbsEvidence {
    pub absolute_day_counter: u16,
    pub display_day: u8,
    pub display_month: u8,
    pub display_year: u16,
    pub clock_status_raw: u8,
    pub nvram_invalid_raw: u8,
    pub oil_availability_raw: u8,
    pub raw: String,
}
impl CbsEvidence {
    fn decode(reply: &[u8]) -> Result<Self, String> {
        // CBS_RESET_DATEN_LESEN. Status bytes are retained without guessing flags.
        let data = payload(reply, CBS_READ[2], 36)?;
        Ok(Self {
            absolute_day_counter: word(data, 0),
            display_day: data[2],
            display_month: data[3],
            display_year: word(data, 4),
            clock_status_raw: data[6],
            nvram_invalid_raw: data[17],
            oil_availability_raw: data[35],
            raw: hex(reply),
        })
    }
    fn valid(&self) -> bool {
        self.raw.len() <= MAX_REPLY * 3
            && language::parse_hex(&self.raw)
                .and_then(|b| Self::decode(&b))
                .is_ok_and(|e| e == *self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capture {
    pub at_ms: u64,
    pub battery: Option<BatteryHistory>,
    pub cbs: Option<CbsEvidence>,
    pub battery_error: Option<String>,
    pub cbs_error: Option<String>,
}
impl Capture {
    pub fn valid(&self) -> bool {
        self.battery.as_ref().is_none_or(BatteryHistory::valid)
            && self.cbs.as_ref().is_none_or(CbsEvidence::valid)
            && self.battery_error.as_ref().is_none_or(|e| e.len() <= 1024)
            && self.cbs_error.as_ref().is_none_or(|e| e.len() <= 1024)
    }
}

#[derive(Clone, Serialize)]
pub struct Review {
    pub id: String,
    pub expires_at_ms: u64,
    pub confirmation: &'static str,
    pub before: BatteryHistory,
    pub evidence_path: String,
    pub evidence_sha256: String,
    pub ecu_supply_v: f64,
}
pub(crate) struct Plan {
    pub review: Review,
    session: String,
    identity: Vec<u8>,
    created: Instant,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    IntentSaved,
    VerifiedHistory,
    AcknowledgedUnconfirmed,
    Rejected,
    Uncertain,
}
impl Status {
    pub fn label(&self) -> &'static str {
        match self {
            Self::IntentSaved => "Intent saved",
            Self::VerifiedHistory => "Replacement verified in DDE history",
            Self::AcknowledgedUnconfirmed => "Acknowledged, history unconfirmed",
            Self::Rejected => "Rejected",
            Self::Uncertain => "Outcome uncertain",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub at_ms: u64,
    pub status: Status,
    pub before: BatteryHistory,
    pub after: Option<BatteryHistory>,
    pub acknowledgement: Option<String>,
    pub evidence_path: String,
    pub evidence_sha256: String,
    pub message: String,
}
impl Action {
    pub fn valid(&self) -> bool {
        self.before.valid()
            && self.after.as_ref().is_none_or(BatteryHistory::valid)
            && self
                .acknowledgement
                .as_ref()
                .is_none_or(|s| s.len() <= 255 * 3)
            && self.evidence_path.len() <= 4096
            && self.evidence_sha256.len() == 64
            && self.evidence_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && self.message.len() <= 2048
            && (self.status != Status::VerifiedHistory
                || self
                    .after
                    .as_ref()
                    .is_some_and(|h| h.recorded_after(&self.before)))
    }
}

fn refused(reason: &str) -> TransportError {
    TransportError::Rejected(reason.into())
}

/// The renderer can request a review only. This capability binds a single
/// factory routine to the exact DDE and history seen by the Rust controller.
pub struct Permit {
    identity: Vec<u8>,
    history: Vec<u8>,
    created: Instant,
    used: bool,
}
impl Permit {
    fn new(identity: Vec<u8>, history: &BatteryHistory) -> Result<Self, String> {
        if !matches_identity(&identity) || !history.valid() || !history.can_register() {
            return Err("DDE identity and battery history cannot authorize registration".into());
        }
        Ok(Self {
            identity,
            history: language::parse_hex(&history.raw)?,
            created: Instant::now(),
            used: false,
        })
    }
    pub(crate) fn packet(&self) -> WireResult<&'static [u8]> {
        if self.used || self.created.elapsed() > Duration::from_secs(3) {
            return Err(refused(
                "Battery registration permit expired or already used",
            ));
        }
        Ok(&REGISTER)
    }
}

#[derive(Default)]
pub(crate) struct Guard {
    identity: Option<(Vec<u8>, Instant)>,
    history: Option<(Vec<u8>, Instant)>,
}
impl Guard {
    pub(crate) fn observe(&mut self, target: u8, request: &[u8], reply: Option<&[u8]>) {
        if target != TARGET {
            return;
        }
        if request == IDENTITY {
            self.history = None;
            self.identity = reply
                .filter(|r| matches_identity(r))
                .map(|r| (r.to_vec(), Instant::now()));
        } else if request == BATTERY_READ {
            self.history = reply
                .filter(|r| BatteryHistory::decode(r).is_ok_and(|h| h.can_register()))
                .map(|r| (r.to_vec(), Instant::now()));
        }
    }
    pub(crate) fn consume(&mut self, permit: &mut Permit) -> WireResult<&'static [u8]> {
        let packet = permit.packet()?;
        let matches = |observation: &Option<(Vec<u8>, Instant)>, bytes: &[u8]| {
            observation
                .as_ref()
                .is_some_and(|(r, at)| r == bytes && at.elapsed() <= Duration::from_secs(3))
        };
        if !matches(&self.identity, &permit.identity) || !matches(&self.history, &permit.history) {
            return Err(refused(
                "Registration requires exact fresh DDE identity and history from this connection",
            ));
        }
        self.history = None;
        permit.used = true;
        Ok(packet)
    }
}

impl Controller {
    fn workshop_identity(&mut self) -> Result<Vec<u8>, String> {
        let reply = self.checked_request(TARGET, &IDENTITY)?;
        if !matches_identity(&reply) {
            return Err(
                "The DDE identity differs from the reviewed D73N57D0 workshop profile".into(),
            );
        }
        Ok(reply)
    }
    fn battery_history(&mut self) -> Result<BatteryHistory, String> {
        BatteryHistory::decode(&self.checked_request(TARGET, &BATTERY_READ)?)
    }
    pub(super) fn capture_workshop(&mut self) -> Result<(), String> {
        if self
            .workshop_read_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(5))
        {
            return Err("Allow five seconds before repeating the workshop read".into());
        }
        self.workshop_read_at = Some(Instant::now());
        if let Err(error) = self.workshop_identity() {
            self.session.workshop = Some(Capture {
                at_ms: now_ms(),
                battery: None,
                cbs: None,
                battery_error: Some(error.clone()),
                cbs_error: Some(error.clone()),
            });
            self.sync();
            return Err(error);
        }
        let battery = self.battery_history();
        let cbs = if self.transport.is_some()
            && !self.cancel.load(std::sync::atomic::Ordering::Acquire)
        {
            self.checked_request(TARGET, &CBS_READ)
                .and_then(|r| CbsEvidence::decode(&r))
        } else {
            Err("Capture stopped before the CBS read".into())
        };
        self.session.workshop = Some(Capture {
            at_ms: now_ms(),
            battery: battery.clone().ok(),
            cbs: cbs.clone().ok(),
            battery_error: battery.err(),
            cbs_error: cbs.err(),
        });
        self.sync();
        if self.transport.is_none() || self.cancel.load(std::sync::atomic::Ordering::Acquire) {
            return Err("Workshop capture stopped. Partial evidence was retained.".into());
        }
        Ok(())
    }

    pub(super) fn prepare_battery(&mut self, reports: &Path) -> Result<(), String> {
        self.clear_pending_writes();
        if !self.session.battery_actions.is_empty() {
            return Err("This session already has a battery registration attempt. Review the saved outcome.".into());
        }
        if self
            .battery_prepare_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return Err("Allow thirty seconds between battery registration reviews".into());
        }
        self.battery_prepare_at = Some(Instant::now());
        let identity = self.workshop_identity()?;
        let before = self.battery_history()?;
        if !before.can_register() {
            return Err("Registration needs a valid odometer and older ordered history. A registration at this mileage requires review before any further action.".into());
        }
        let (ecu_supply_v, _) = self.parked_preflight()?;
        let at_ms = now_ms();
        let id = format!("{}-{at_ms}", self.session.id);
        let dir = reports.join("before-battery-registration");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{id}.json"));
        let evidence = serde_json::to_vec_pretty(&serde_json::json!({
            "schema":"bmw-x5-before-battery/1", "mode":self.session.mode, "session":self.session.id,
            "at_ms":at_ms, "dde_identity":hex(&identity), "history":before,
        }))
        .map_err(|e| e.to_string())?;
        language::write_backup_files(&path, &evidence)?;
        self.battery_plan = Some(Plan {
            review: Review {
                id,
                expires_at_ms: at_ms + REVIEW_LIFETIME.as_millis() as u64,
                confirmation: CONFIRM,
                before,
                evidence_path: path.to_string_lossy().into_owned(),
                evidence_sha256: format!("{:x}", Sha256::digest(evidence)),
                ecu_supply_v,
            },
            session: self.session.id.clone(),
            identity,
            created: Instant::now(),
        });
        Ok(())
    }

    pub(super) fn apply_battery(
        &mut self,
        id: &str,
        confirmation: &str,
        replacement_confirmed: bool,
        mut journal: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let plan = self
            .battery_plan
            .take()
            .ok_or("Prepare a current battery registration review first")?;
        if plan.review.id != id
            || confirmation != CONFIRM
            || !replacement_confirmed
            || plan.session != self.session.id
            || plan.created.elapsed() > REVIEW_LIFETIME
        {
            return Err(
                "Current review, same-spec replacement and parked/power confirmation are required"
                    .into(),
            );
        }
        let mut evidence = Vec::new();
        fs::File::open(&plan.review.evidence_path)
            .and_then(|f| f.take(65537).read_to_end(&mut evidence))
            .map_err(|e| format!("Before-registration evidence could not be read: {e}"))?;
        if evidence.len() > 65536
            || format!("{:x}", Sha256::digest(&evidence)) != plan.review.evidence_sha256
        {
            return Err("Before-registration evidence changed; registration is blocked".into());
        }
        let (voltage, _) = self.parked_preflight()?;
        if (voltage - plan.review.ecu_supply_v).abs() > 0.3 {
            return Err("Supply voltage changed since review; prepare again".into());
        }
        let identity = self.workshop_identity()?;
        let before = self.battery_history()?;
        if identity != plan.identity || !before.same_history(&plan.review.before) {
            return Err("DDE identity or battery history changed since review".into());
        }
        self.session.battery_actions.push(Action {
            at_ms: now_ms(), status: Status::IntentSaved, before: before.clone(), after: None,
            acknowledgement: None, evidence_path: plan.review.evidence_path,
            evidence_sha256: plan.review.evidence_sha256,
            message: "Registration intent saved. Confirm the outcome before considering another operation.".into(),
        });
        self.sync();
        journal(&self.session)?;
        let mut permit = Permit::new(identity, &before)?;
        let reply = self
            .transport
            .as_mut()
            .ok_or("Cable disconnected")?
            .register_battery(&mut permit);
        let (status, message, after, raw) = match reply {
            Ok(reply) if matches!(reply.as_slice(), [0x7F, 0x31, _]) =>
                (Status::Rejected, format!("DDE rejected registration (NRC {:02X})", reply[2]), None, Some(hex(&reply))),
            Ok(reply) if reply == [0x71] || reply == [0x71, 0x30] || reply.starts_with(&[0x71, 0x30, 0x00]) => {
                let after = self.battery_history();
                let (status, message) = match &after {
                    Ok(h) if h.recorded_after(&before) => (Status::VerifiedHistory, "DDE acknowledged registration and recorded the new replacement at the current odometer".into()),
                    Ok(_) => (Status::AcknowledgedUnconfirmed, "DDE acknowledged registration. The expected history change is still unconfirmed. Recheck the read-only history before considering any further action.".into()),
                    Err(e) => (Status::AcknowledgedUnconfirmed, format!("DDE acknowledged registration. Read-back is unavailable: {e}")),
                };
                (status, message, after.ok(), Some(hex(&reply)))
            }
            Ok(reply) => (Status::Uncertain, "Unexpected registration response. Read the battery history before considering another operation.".into(), None, Some(hex(&reply))),
            Err(error) => {
                self.disconnect();
                (Status::Uncertain, format!("Registration outcome is uncertain: {error}. Reconnect and read the history."), None, None)
            }
        };
        let action = self
            .session
            .battery_actions
            .last_mut()
            .expect("battery intent recorded");
        action.status = status;
        action.message = message;
        action.acknowledgement = raw;
        action.after = after;
        self.sync();
        journal(&self.session)
    }
}

pub(super) fn simulated_history() -> Vec<u8> {
    let mut reply = vec![0x62, 0x40, 0x22];
    reply.resize(49, 0);
    reply[27..29].copy_from_slice(&21_050u16.to_be_bytes());
    reply[39..41].copy_from_slice(&17_500u16.to_be_bytes());
    reply[41..43].copy_from_slice(&10_500u16.to_be_bytes());
    reply
}

pub(super) fn simulated_registration(history: &mut [u8]) {
    history.copy_within(39..47, 41);
    let current = [history[27], history[28]];
    history[39..41].copy_from_slice(&current);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::readonly::{permitted_for_vehicle, ReadOnlyTransport};
    use std::sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    };

    fn controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.attach(
            Box::new(super::super::fixture::WorkshopSimulator::parked_service()),
            true,
        )
        .unwrap();
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::parked_service(),
        )));
        c
    }

    #[test]
    fn only_exact_workshop_reads_and_complete_history_are_accepted() {
        assert!(permitted_for_vehicle(TARGET, &BATTERY_READ));
        assert!(permitted_for_vehicle(TARGET, &CBS_READ));
        assert!(!permitted_for_vehicle(TARGET, &REGISTER));
        assert!(!permitted_for_vehicle(0x18, &BATTERY_READ));
        assert!(!permitted_for_vehicle(TARGET, &[0x22, 0x40, 0x51]));
        let data = simulated_history();
        assert!(BatteryHistory::decode(&data[..48]).is_err());
        assert!(CbsEvidence::decode(&data).is_err());
        let before = BatteryHistory::decode(&data).unwrap();
        assert_eq!(before.odometer_km, 210_500);
        assert_eq!(before.registrations_km, [175_000, 105_000, 0, 0, 0]);
        let mut altered = before.clone();
        altered.odometer_km += 10;
        assert!(!altered.valid());
        let mut c = controller();
        c.capture_workshop().unwrap();
        assert_eq!(
            c.session.workshop.as_ref().unwrap().battery.as_ref(),
            Some(&before)
        );
        assert_eq!(
            c.session
                .workshop
                .as_ref()
                .unwrap()
                .cbs
                .as_ref()
                .unwrap()
                .display_year,
            2026
        );
        assert!(c.session.validate().is_ok());
    }

    #[test]
    fn permit_requires_recent_exact_same_connection_evidence_and_is_single_use() {
        let mut c = controller();
        let identity = c.workshop_identity().unwrap();
        let before = c.battery_history().unwrap();
        let mut permit = Permit::new(identity.clone(), &before).unwrap();
        let mut guard = Guard::default();
        guard.observe(TARGET, &BATTERY_READ, Some(&simulated_history()));
        assert!(guard.consume(&mut permit).is_err());
        guard.observe(TARGET, &IDENTITY, Some(&identity));
        guard.observe(TARGET, &BATTERY_READ, Some(&simulated_history()[..48]));
        assert!(guard.consume(&mut permit).is_err());
        guard.observe(TARGET, &BATTERY_READ, Some(&simulated_history()));
        assert_eq!(guard.consume(&mut permit).unwrap(), REGISTER);
        assert!(guard.consume(&mut permit).is_err());
    }

    #[test]
    fn registration_saves_intent_and_reads_history_once_and_blocks_duplicates() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir();
        let dir = root.join(format!(
            "x5-battery-test-{}-{}-{}",
            std::process::id(),
            now_ms(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut c = controller();
        c.prepare_battery(&dir).unwrap();
        let review = c.battery_plan.as_ref().unwrap().review.clone();
        let saved = fs::read(&review.evidence_path).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&saved)),
            review.evidence_sha256
        );
        let mut journals = Vec::new();
        c.apply_battery(&review.id, CONFIRM, true, |s| {
            s.validate()?;
            journals.push((
                s.battery_actions[0].status.clone(),
                s.traffic
                    .iter()
                    .filter(|e| e.request == hex(&REGISTER))
                    .count(),
            ));
            Ok(())
        })
        .unwrap();
        assert_eq!(
            journals,
            [(Status::IntentSaved, 0), (Status::VerifiedHistory, 1)]
        );
        assert!(c.session.battery_actions[0]
            .after
            .as_ref()
            .unwrap()
            .recorded_after(&review.before));
        assert_eq!(fs::read(&review.evidence_path).unwrap(), saved);
        assert!(c
            .apply_battery(&review.id, CONFIRM, true, |_| Ok(()))
            .is_err());
        assert!(c.prepare_battery(&dir).is_err());
        assert!(super::super::model::text_report(&c.session).contains("Battery registration"));
        let target = dir.canonicalize().unwrap();
        assert_eq!(
            target.parent(),
            Some(root.canonicalize().unwrap().as_path())
        );
        fs::remove_dir_all(target).unwrap();
    }
}
