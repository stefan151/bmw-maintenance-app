// SPDX-License-Identifier: GPL-3.0-or-later
//! Fail-closed boundary: target, service, identifier AND request length.
use super::{Result, Transport, TransportError};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

// E-series address mappings: T_GRTB (D_VGSG / D_MMI / D_ZGM).
// Provenance and limits: docs/X5-MODULE-PROFILES.md. No address-range sweep.
pub const TARGETS: &[u8] = &[0x12, 0x18, 0x29, 0x40, 0x60, 0x72, 0x19, 0x63, 0x00, 0x6B];
pub const PIDS: &[u8] = &[
    0x00, 0x20, 0x40, 0x05, 0x0B, 0x0C, 0x0D, 0x0F, 0x23, 0x33, 0x42, 0x5C,
];
pub fn permitted(target: u8, bytes: &[u8]) -> bool {
    if !TARGETS.contains(&target) {
        return crate::x5::core::BASELINE_CANDIDATES.iter().any(|(address, _, _)| *address == target)
            && matches!(bytes, [0x1A, 0x80] | [0x18, 0x02, 0xFF, 0xFF]);
    }
    if crate::x5::dpf::permitted(target,bytes) || crate::x5::vtg::permitted_read(target,bytes) { return true; }
    if crate::x5::upgrades::hkl_read(target,bytes)||crate::x5::upgrades::cic_read(target,bytes) {return true;}
    if super::comfort_coding::cluster_read(target,bytes) {return true;}
    if crate::x5::factory::fixed_read(target, bytes) {return true;}
    if crate::x5::workshop::is_read(target, bytes) {return true;}
    if crate::x5::powertrain::permitted(target, bytes) {return true;}
    if crate::x5::factory::body_block_length(target, bytes).is_some() {return true;}
    match bytes {
        [0x1A, 0x80] | [0x18, 0x02, 0xFF, 0xFF] => true,
        [0x1A, 0x9B] => matches!(target,0x00|0x19|0x40|0x60|0x63|0x6B|0x72),
        [0x1A, 0x87 | 0x89 | 0x91] => matches!(target, 0x19 | 0x63),
        [0x22, 0x25, 0x02 | 0x03 | 0x04] | [0x22, 0x3F, 0xFF] => matches!(target, 0x19 | 0x63),
        // Five documented CIC coding blocks, read only; never a full DID sweep.
        [0x22, 0x30, 0x00] if target==0x60 => true,
        [0x22, 0x30, 0x00..=0x04] => target == 0x63,
        [0x1A, 0x90] | [0x22, 0xF1, 0x90] => matches!(target, 0x12 | 0x40),
        [0x01, pid] => target == 0x12 && PIDS.contains(pid),
        [0x12, _, _] => true,
        _ => false,
    }
}
/// No real-ECU freeze layout/request has been validated in this fork.
pub fn permitted_for_vehicle(target: u8, bytes: &[u8]) -> bool {
    permitted(target, bytes) && bytes.first() != Some(&0x12)
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Exchange {
    pub timestamp_ms: u64,
    pub target: u8,
    pub request: String,
    pub response: Option<String>,
    pub error: Option<String>,
}
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub struct ReadOnlyTransport {
    inner: Box<dyn Transport>,
    cancel: Arc<AtomicBool>,
    last: Option<Instant>,
    pub traffic: Vec<Exchange>,
    interval: Duration,
    halted: bool,
}
impl ReadOnlyTransport {
    pub fn new(inner: Box<dyn Transport>, cancel: Arc<AtomicBool>) -> Self {
        Self {
            inner,
            cancel,
            last: None,
            traffic: vec![],
            interval: Duration::from_millis(150),
            halted: false,
        }
    }
    #[cfg(test)]
    pub fn unpaced(inner: Box<dyn Transport>) -> Self {
        Self::unpaced_with_cancel(inner, Arc::new(AtomicBool::new(false)))
    }
    #[cfg(test)]
    pub(crate) fn unpaced_with_cancel(inner: Box<dyn Transport>, cancel: Arc<AtomicBool>) -> Self {
        let mut t = Self::new(inner, cancel);
        t.interval = Duration::ZERO;
        t
    }
}
impl Transport for ReadOnlyTransport {
    fn name(&self) -> &'static str {
        self.inner.name()
    }
    fn register_battery(&mut self, permit: &mut crate::x5::workshop::Permit) -> Result<Vec<u8>> {
        if self.halted { return Err(TransportError::NotConnected); }
        let packet = permit.packet()?;
        let target = crate::x5::workshop::TARGET;
        if let Some(last) = self.last {
            std::thread::sleep(self.interval.saturating_sub(last.elapsed()));
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected("Cancelled before registering the battery".into()));
        }
        self.last = Some(Instant::now());
        let result = self.inner.register_battery(permit);
        for response in self.inner.take_interim_responses() {
            self.traffic.push(Exchange { timestamp_ms: now_ms(), target, request: String::new(),
                response: Some(hex(&response)), error: None });
        }
        self.traffic.push(Exchange { timestamp_ms: now_ms(), target, request: hex(packet),
            response: result.as_ref().ok().map(|r| hex(r)), error: result.as_ref().err().map(ToString::to_string) });
        if self.traffic.len() > 4096 { self.traffic.drain(..self.traffic.len() - 4096); }
        if result.is_err() { self.halted = true; }
        result
    }
    fn clear_fault_memory(&mut self, permit: &mut crate::x5::fault_clear::Permit) -> Result<Vec<u8>> {
        if self.halted { return Err(TransportError::NotConnected) }
        let packet = permit.packet()?;
        let target = permit.target();
        if let Some(last) = self.last {
            std::thread::sleep(self.interval.saturating_sub(last.elapsed()));
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected("Cancelled before clearing faults".into()));
        }
        self.last = Some(Instant::now());
        let result = self.inner.clear_fault_memory(permit);
        for response in self.inner.take_interim_responses() {
            self.traffic.push(Exchange { timestamp_ms: now_ms(), target, request: String::new(),
                response: Some(hex(&response)), error: None });
        }
        self.traffic.push(Exchange { timestamp_ms: now_ms(), target, request: hex(packet),
            response: result.as_ref().ok().map(|p| hex(p)),
            error: result.as_ref().err().map(ToString::to_string) });
        if self.traffic.len() > 4096 {
            self.traffic.drain(..self.traffic.len() - 4096);
        }
        if result.is_err() { self.halted = true; }
        result
    }
    fn comfort_coding(&mut self, permit: &mut super::comfort_coding::Permit) -> Result<Vec<u8>> {
        if self.halted {return Err(TransportError::NotConnected);}
        let packet=permit.packet()?;let target=permit.target();
        if self.cancel.load(Ordering::Acquire) {return Err(TransportError::Rejected("Cancelled before comfort coding".into()));}
        if let Some(last)=self.last {std::thread::sleep(self.interval.saturating_sub(last.elapsed()));}
        if self.cancel.load(Ordering::Acquire) {return Err(TransportError::Rejected("Cancelled before comfort coding".into()));}
        self.last=Some(Instant::now());
        let result=self.inner.comfort_coding(permit);
        for response in self.inner.take_interim_responses() {
            self.traffic.push(Exchange {timestamp_ms:now_ms(),target,request:String::new(),response:Some(hex(&response)),error:None});
        }
        self.traffic.push(Exchange {timestamp_ms:now_ms(),target,request:hex(&packet),response:result.as_ref().ok().map(|b|hex(b)),error:result.as_ref().err().map(ToString::to_string)});
        if self.traffic.len()>4096 {self.traffic.drain(..self.traffic.len()-4096);}
        if result.is_err(){self.halted=true;}result
    }
    fn vtg_oil_service(&mut self,permit:&mut super::vtg_oil::OilPermit)->Result<Vec<u8>> {
        if self.halted {return Err(TransportError::NotConnected);}
        let packet=permit.packet()?;
        if self.cancel.load(Ordering::Acquire) {return Err(TransportError::Rejected("Cancelled before VTG service".into()));}
        if let Some(last)=self.last {std::thread::sleep(self.interval.saturating_sub(last.elapsed()));}
        if self.cancel.load(Ordering::Acquire) {return Err(TransportError::Rejected("Cancelled before VTG service".into()));}
        self.last=Some(Instant::now());
        let result=self.inner.vtg_oil_service(permit);
        for p in self.inner.take_interim_responses() {
            self.traffic.push(Exchange {timestamp_ms:now_ms(),target:0x19,request:String::new(),response:Some(hex(&p)),error:None});
        }
        self.traffic.push(Exchange {timestamp_ms:now_ms(),target:0x19,request:hex(&packet),
            response:result.as_ref().ok().map(|b|hex(b)),error:result.as_ref().err().map(ToString::to_string)});
        if self.traffic.len()>4096 {self.traffic.drain(..self.traffic.len()-4096);}
        if result.is_err() {self.halted=true;}
        result
    }
    fn cic_language_save(&mut self, permit: &mut super::cic_save::SavePermit) -> Result<Vec<u8>> {
        if self.halted { return Err(TransportError::NotConnected); }
        let packet = permit.packet()?;
        if self.cancel.load(Ordering::Acquire) { return Err(TransportError::Rejected("Cancelled before CIC save".into())); }
        if let Some(last) = self.last { std::thread::sleep(self.interval.saturating_sub(last.elapsed())); }
        if self.cancel.load(Ordering::Acquire) { return Err(TransportError::Rejected("Cancelled before CIC save".into())); }
        self.last = Some(Instant::now());
        let result = self.inner.cic_language_save(permit);
        for p in self.inner.take_interim_responses() {
            self.traffic.push(Exchange { timestamp_ms: now_ms(), target: 0x63,
                request: String::new(), response: Some(hex(&p)), error: None });
        }
        self.traffic.push(Exchange { timestamp_ms: now_ms(), target: 0x63,
            request: hex(&packet), response: result.as_ref().ok().map(|b| hex(b)),
            error: result.as_ref().err().map(ToString::to_string) });
        if self.traffic.len() > 4096 { self.traffic.drain(..self.traffic.len()-4096); }
        if result.is_err() { self.halted = true; }
        result
    }
    fn cic_language_write(&mut self, permit: &mut super::cic_language::Permit) -> Result<Vec<u8>> {
        if self.halted {
            return Err(TransportError::NotConnected);
        }
        let packet = permit.packet()?;
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected(
                "Operation cancelled before write".into(),
            ));
        }
        if let Some(last) = self.last {
            std::thread::sleep(self.interval.saturating_sub(last.elapsed()));
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected(
                "Operation cancelled before write".into(),
            ));
        }
        self.last = Some(Instant::now());
        let result = self.inner.cic_language_write(permit);
        for p in self.inner.take_interim_responses() {
            self.traffic.push(Exchange {
                timestamp_ms: now_ms(),
                target: 0x63,
                request: String::new(),
                response: Some(hex(&p)),
                error: None,
            });
        }
        self.traffic.push(Exchange {
            timestamp_ms: now_ms(),
            target: 0x63,
            request: hex(&packet),
            response: result.as_ref().ok().map(|b| hex(b)),
            error: result.as_ref().err().map(ToString::to_string),
        });
        if self.traffic.len() > 4096 {
            self.traffic.drain(..self.traffic.len() - 4096);
        }
        if result.is_err() {
            self.halted = true;
        }
        result
    }
    fn request(&mut self, target: u8, payload: &[u8]) -> Result<Vec<u8>> {
        if self.halted {
            return Err(TransportError::NotConnected);
        }
        if !permitted(target, payload) {
            return Err(TransportError::Rejected(
                "Read-only policy blocked this request before transmission".into(),
            ));
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected("Operation cancelled".into()));
        }
        if let Some(last) = self.last {
            std::thread::sleep(self.interval.saturating_sub(last.elapsed()));
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err(TransportError::Rejected("Operation cancelled".into()));
        }
        self.last = Some(Instant::now());
        let result = self.inner.request(target, payload);
        if matches!(
            &result,
            Err(TransportError::Io(_))
                | Err(TransportError::NotConnected)
                | Err(TransportError::Incomplete(_))
                | Err(TransportError::BadFrame(_))
        ) {
            self.halted = true;
        }
        for payload in self.inner.take_interim_responses() {
            self.traffic.push(Exchange {
                timestamp_ms: now_ms(),
                target,
                request: String::new(),
                response: Some(hex(&payload)),
                error: None,
            });
        }
        self.traffic.push(Exchange {
            timestamp_ms: now_ms(),
            target,
            request: hex(payload),
            response: result.as_ref().ok().map(|b| hex(b)),
            error: result.as_ref().err().map(ToString::to_string),
        });
        if self.traffic.len() > 4096 {
            self.traffic.drain(..self.traffic.len() - 4096);
        }
        result
    }
    fn disconnect(&mut self) {
        self.inner.disconnect();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct PanicTransport;
    impl Transport for PanicTransport {
        fn name(&self) -> &'static str {
            "must never be called"
        }
        fn request(&mut self, _: u8, _: &[u8]) -> Result<Vec<u8>> {
            panic!("Unsafe request reached wire")
        }
    }
    #[test]
    fn state_changing_services_and_unknown_identifiers_never_reach_wire() {
        let mut t = ReadOnlyTransport::unpaced(Box::new(PanicTransport));
        for sid in 0u8..=255 {
            if [0x01, 0x12, 0x18, 0x1A, 0x22].contains(&sid) {
                continue;
            }
            for req in [vec![sid], vec![sid, 0], vec![sid, 1, 0, 0]] {
                assert!(t.request(0x12, &req).is_err());
            }
        }
        for req in [
            vec![0x22, 0x40, 0x38],
            vec![0x21, 0x10],
            vec![0x01, 0xFF],
            vec![0x1A, 0x80, 0],
            vec![],
        ] {
            assert!(t.request(0x12, &req).is_err());
        }
        assert!(t.request(0xFF, &[0x1A, 0x80]).is_err());
        assert!(t.request(0x18, &[0x01, 0x0C]).is_err());
        assert!(t.request(0x63, &[0x31, 0x62]).is_err());
        assert!(t.request(0x63, &[0x31, 0x63]).is_err());
    }
    #[test]
    fn cancellation_prevents_transmission() {
        let mut t =
            ReadOnlyTransport::new(Box::new(PanicTransport), Arc::new(AtomicBool::new(true)));
        assert!(t.request(0x12, &[0x1A, 0x80]).is_err());
    }
    #[test]
    fn unfinished_pending_response_halts_all_subsequent_requests() {
        struct Pending(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl Transport for Pending {
            fn name(&self) -> &'static str {
                "test"
            }
            fn request(&mut self, _: u8, _: &[u8]) -> Result<Vec<u8>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Err(TransportError::Incomplete("pending reply timed out".into()))
            }
            fn take_interim_responses(&mut self) -> Vec<Vec<u8>> {
                vec![vec![0x7F, 0x18, 0x78]]
            }
        }
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut t = ReadOnlyTransport::unpaced(Box::new(Pending(calls.clone())));
        assert!(t.request(0x18, &[0x18, 2, 255, 255]).is_err());
        assert!(t.request(0x29, &[0x1A, 0x80]).is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(t.traffic[0].request, "");
        assert_eq!(t.traffic[0].response.as_deref(), Some("7F 18 78"));
    }
    #[test]
    fn unvalidated_freeze_requests_are_simulator_only() {
        assert!(permitted(0x12, &[0x12, 0x30, 0xFF]));
        assert!(!permitted_for_vehicle(0x12, &[0x12, 0x30, 0xFF]));
    }
}
