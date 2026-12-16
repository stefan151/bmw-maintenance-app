// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-module FS_LOESCHEN. The original fault report and the write intent
//! must be durable before the serial boundary can consume the permit.
use super::{core::Controller, factory, model::Session};
use crate::transport::{
    readonly::{hex, now_ms},
    Transport, TransportError,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

pub(crate) const PACKET: [u8; 3] = [0x14, 0xff, 0xff];
const READ_MEMORY: [u8; 4] = [0x18, 2, 0xff, 0xff];
const CONFIRM: &str = "CLEAR SELECTED MODULE FAULTS";
const REVIEW_LIFETIME: Duration = Duration::from_secs(120);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn valid_memory(reply: &[u8]) -> bool {
    reply.len() >= 2 && reply[0] == 0x58 && reply.len() == 2 + usize::from(reply[1]) * 3
}
fn matched_identity(address: u8, reply: &[u8]) -> bool {
    reply
        .strip_prefix(&[0x5a, 0x80])
        .and_then(|b| super::identity::decode(address, b))
        .is_some_and(|id| factory::profile(address).is_some_and(|p| p.matches(&id)))
}
fn reject(text: &str) -> TransportError {
    TransportError::Rejected(text.into())
}

pub struct Permit {
    target: u8,
    identity: Vec<u8>,
    before: Vec<u8>,
    created: Instant,
    used: bool,
}
impl Permit {
    pub(crate) fn packet(&self) -> crate::transport::Result<&'static [u8]> {
        if self.used || self.created.elapsed() >= Duration::from_secs(3) {
            return Err(reject("Fault clear permit expired or was already used"));
        }
        Ok(&PACKET)
    }
    pub(crate) fn target(&self) -> u8 {
        self.target
    }
}

#[derive(Default)]
pub(crate) struct Guard {
    identity: Option<(u8, Vec<u8>, Instant)>,
    memory: Option<(Vec<u8>, Instant)>,
}
impl Guard {
    pub(crate) fn observe(&mut self, address: u8, request: &[u8], reply: Option<&[u8]>) {
        if request == [0x1a, 0x80] {
            self.memory = None;
            self.identity = reply
                .filter(|b| matched_identity(address, b))
                .map(|b| (address, b.to_vec(), Instant::now()));
        } else if request == READ_MEMORY {
            self.memory = reply
                .filter(|b| valid_memory(b))
                .filter(|_| {
                    self.identity
                        .as_ref()
                        .is_some_and(|(target, _, _)| *target == address)
                })
                .map(|b| (b.to_vec(), Instant::now()));
        }
    }
    pub(crate) fn consume(
        &mut self,
        permit: &mut Permit,
    ) -> crate::transport::Result<&'static [u8]> {
        let packet = permit.packet()?;
        if !self.identity.as_ref().is_some_and(|(address, id, at)| {
            *address == permit.target
                && id == &permit.identity
                && at.elapsed() < Duration::from_secs(10)
        }) || !self.memory.as_ref().is_some_and(|(memory, at)| {
            memory == &permit.before && at.elapsed() < Duration::from_secs(3)
        }) {
            return Err(reject(
                "Fault clear requires exact fresh physical identity and matching fault memory",
            ));
        }
        self.memory = None;
        permit.used = true;
        Ok(packet)
    }
}

#[derive(Clone, Serialize)]
pub struct Review {
    pub id: String,
    pub address: u8,
    pub confirmation: &'static str,
    pub fault_codes: Vec<String>,
    pub report_path: String,
    pub report_sha256: String,
    pub expires_at_ms: u64,
    pub ecu_supply_v: f64,
}
pub(crate) struct Plan {
    pub review: Review,
    identity: Vec<u8>,
    before: Vec<u8>,
    created: Instant,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub address: u8,
    pub at_ms: u64,
    pub status: String,
    pub before: String,
    pub acknowledgement: Option<String>,
    pub after: Option<String>,
    pub report_path: String,
    pub report_sha256: String,
    pub detail: Option<String>,
}
impl Action {
    pub fn valid(&self) -> bool {
        factory::profile(self.address).is_some()
            && matches!(
                self.status.as_str(),
                "intent_saved" | "cleared" | "faults_reported" | "uncertain"
            )
            && self.before.len() <= 756
            && self.acknowledgement.as_ref().is_none_or(|s| s.len() <= 756)
            && self.after.as_ref().is_none_or(|s| s.len() <= 756)
            && self.report_path.len() <= 2048
            && self.report_sha256.len() == 64
            && self.report_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && self.detail.as_ref().is_none_or(|s| s.len() <= 2048)
    }
}

impl Controller {
    fn clear_evidence(&mut self, address: u8) -> Result<(Vec<u8>, Vec<u8>), String> {
        let identity = self.checked_request(address, &[0x1a, 0x80])?;
        if !matched_identity(address, &identity) {
            return Err("Fault clearing requires the exact reviewed ECU identity".into());
        }
        let memory = self.checked_request(address, &READ_MEMORY)?;
        if !valid_memory(&memory) || memory.len() > 252 {
            return Err("Fault clearing requires a complete fault-memory response".into());
        }
        Ok((identity, memory))
    }

    pub(super) fn prepare_fault_clear(
        &mut self,
        reports: &Path,
        address: u8,
    ) -> Result<(), String> {
        self.clear_pending_writes();
        if !self
            .session
            .modules
            .iter()
            .any(|m| m.address == address && m.detected)
        {
            return Err("Scan the vehicle to identify the selected module first".into());
        }
        if self.session.fault_clear_actions.len() >= 32 {
            return Err("Start a new diagnostic session before further clears".into());
        }
        let (voltage, _) = self.parked_preflight()?;
        let (identity, before) = self.clear_evidence(address)?;
        if before[1] == 0 {
            return Err("The selected module reported no stored faults to clear".into());
        }
        self.sync();
        let stamp = now_ms();
        let id = format!(
            "{}-{stamp}-{address}-{}",
            self.session.id,
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let folder = reports.join("before-fault-clear");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let path = folder.join(format!("{id}.json"));
        let document = serde_json::json!({
            "schema": "bmw-x5-before-fault-clear/1", "session": self.session.id,
            "mode": self.session.mode, "address": address, "timestamp_ms": stamp,
            "identity": hex(&identity), "fault_memory": hex(&before),
        });
        let bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("Cannot save before-clear report: {e}"))?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("Cannot flush before-clear report: {e}"))?;
        self.clear_plan = Some(Plan {
            review: Review {
                id,
                address,
                confirmation: CONFIRM,
                fault_codes: before[2..]
                    .chunks_exact(3)
                    .map(|r| format!("{:02X}{:02X}", r[0], r[1]))
                    .collect(),
                report_path: path.to_string_lossy().into(),
                report_sha256: format!("{:x}", Sha256::digest(&bytes)),
                expires_at_ms: stamp + REVIEW_LIFETIME.as_millis() as u64,
                ecu_supply_v: voltage,
            },
            identity,
            before,
            created: Instant::now(),
        });
        Ok(())
    }

    pub(super) fn apply_fault_clear(
        &mut self,
        id: &str,
        confirmation: &str,
        conditions_confirmed: bool,
        mut journal: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let plan = self
            .clear_plan
            .take()
            .ok_or("Prepare the fault clear first")?;
        if plan.review.id != id
            || confirmation != CONFIRM
            || !conditions_confirmed
            || plan.created.elapsed() >= REVIEW_LIFETIME
        {
            return Err("The review has expired or the required confirmation is incomplete".into());
        }
        let saved = fs::read(&plan.review.report_path)
            .map_err(|e| format!("Before-clear report unavailable: {e}"))?;
        if format!("{:x}", Sha256::digest(&saved)) != plan.review.report_sha256 {
            return Err("The saved before-clear report changed".into());
        }
        self.parked_preflight()?;
        let target = plan.review.address;
        let (identity, before) = self.clear_evidence(target)?;
        if plan.created.elapsed() >= REVIEW_LIFETIME
            || identity != plan.identity
            || before != plan.before
        {
            return Err(
                "Identity or fault memory changed, or review expired. Prepare a new review.".into(),
            );
        }
        let mut permit = Permit {
            target,
            identity,
            before,
            created: Instant::now(),
            used: false,
        };
        let index = self.session.fault_clear_actions.len();
        self.session.fault_clear_actions.push(Action {
            address: target,
            at_ms: now_ms(),
            status: "intent_saved".into(),
            before: hex(&permit.before),
            acknowledgement: None,
            after: None,
            report_path: plan.review.report_path,
            report_sha256: plan.review.report_sha256,
            detail: None,
        });
        self.sync();
        journal(&self.session)?;
        let result = (|| -> Result<(), String> {
            let reply = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .clear_fault_memory(&mut permit)
                .map_err(|e| e.to_string())?;
            self.session.fault_clear_actions[index].acknowledgement = Some(hex(&reply));
            if !matches!(reply.as_slice(), [0x54] | [0x54, 0xff, 0xff]) {
                return Err("Clear acknowledgement was rejected or unexpected".into());
            }
            let after = self.checked_request(target, &READ_MEMORY)?;
            self.session.fault_clear_actions[index].after = Some(hex(&after));
            if !valid_memory(&after) {
                return Err("Post-clear fault read was unavailable or malformed".into());
            }
            self.session.fault_clear_actions[index].status = if after[1] == 0 {
                "cleared"
            } else {
                "faults_reported"
            }
            .into();
            if let Some(module) = self
                .session
                .modules
                .iter_mut()
                .find(|m| m.address == target)
            {
                module.faults = Some(super::core::faults_from_memory(&after)?);
                module.checked_at_ms = Some(now_ms());
                module.error = None;
            }
            Ok(())
        })();
        if let Err(error) = &result {
            self.session.fault_clear_actions[index].status = "uncertain".into();
            self.session.fault_clear_actions[index].detail =
                Some(error.chars().take(500).collect());
            if let Some(module) = self
                .session
                .modules
                .iter_mut()
                .find(|m| m.address == target)
            {
                module.faults = None;
                module.error = Some(
                    "Clear outcome uncertain. Read fault memory again after reconnecting.".into(),
                );
            }
            self.disconnect();
        }
        self.sync();
        journal(&self.session)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{transport::readonly::ReadOnlyTransport, x5::fixture::WorkshopSimulator};
    use std::sync::{atomic::AtomicBool, Arc};

    #[test]
    fn selected_fault_clear_journals_before_sending_and_rereads_the_same_module() {
        let root =
            std::env::temp_dir().join(format!("x5-clear-{}-{}", std::process::id(), now_ms()));
        let mut controller = Controller::new(Arc::new(AtomicBool::new(false)));
        controller.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            WorkshopSimulator::parked_service(),
        )));
        controller.scan(|_, _, _| {}).unwrap();
        controller.prepare_fault_clear(&root, 0x6b).unwrap();
        let first = controller.clear_plan.as_ref().unwrap().review.clone();
        assert_eq!(first.fault_codes, ["A2C7"]);
        assert!(Path::new(&first.report_path).is_file());
        assert!(controller
            .apply_fault_clear(&first.id, CONFIRM, true, |_| Err("disk full".into()))
            .is_err());
        assert!(!controller
            .session
            .traffic
            .iter()
            .any(|e| e.request == "14 FF FF"));

        controller.prepare_fault_clear(&root, 0x6b).unwrap();
        let review = controller.clear_plan.as_ref().unwrap().review.clone();
        let mut states = Vec::new();
        controller
            .apply_fault_clear(&review.id, CONFIRM, true, |s| {
                s.validate()?;
                states.push(s.fault_clear_actions.last().unwrap().status.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(states, ["intent_saved", "cleared"]);
        assert_eq!(
            controller
                .session
                .traffic
                .iter()
                .filter(|e| e.request == "14 FF FF")
                .count(),
            1
        );
        let action = controller.session.fault_clear_actions.last().unwrap();
        assert_eq!(action.after.as_deref(), Some("58 00"));
        assert!(controller
            .apply_fault_clear(&review.id, CONFIRM, true, |_| Ok(()))
            .is_err());
    }
}
