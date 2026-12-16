//! K+DCAN USB cable transport.
//!
//! The cable is a dumb FTDI serial bridge wired to OBD pin 7 (K-line) and
//! pins 6/14 (D-CAN). The PC speaks BMW-flavoured KWP2000 frames directly:
//!
//!   [FMT] [TGT] [SRC] [payload...] [CS]
//!
//! FMT = 0x80 | payload_len (for len <= 0x3F), or 0x80 with an extra length
//! byte after TGT/SRC for longer payloads. SRC is the tester address 0xF1. CS is the
//! 8-bit sum of all preceding bytes. Sending raw payload_len as FMT
//! (e.g. 0x05 for `1A 80`) is rejected; use 0x80 | len (`0x82`).
//!
//! D-CAN cars (E9x and later E-series, ~2007+): 115200 baud, 8N1 (BMW-FAST).
//! This fork excludes K-line, automatic probing and StartCommunication.
//! (8E1 belongs to the older DS2 protocol at 9600 baud — not used here.)
//!
//! The cable echoes every transmitted byte (K-line loopback), so we read
//! back and discard our own frame before reading the response.
//!
//! ISO-TP note (issue #88): no FF/CF/FC reassembly lives here on purpose.
//! The cable's CAN side (ISO 15765-2) is terminated in its own hardware —
//! the PC only ever sees the complete length-prefixed messages above, on
//! both D-CAN and K-line. Long responses (VIN, full fault memory) arrive as
//! single KWP messages; the framing carries up to 252 payload bytes. Raw
//! CAN-class transports that DO expose 8-byte frames use
//! `transport::isotp::IsoTpTransport` instead.

use super::{Result, Transport, TransportError};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const TESTER: u8 = 0xF1;

pub struct KdcanTransport {
    port: Box<dyn serialport::SerialPort>,
    dcan: bool,
    interim_responses: Vec<Vec<u8>>,
    last_cic_block: Option<(Vec<u8>, Instant)>,
    cic_save_guard: super::cic_save::SaveGuard,
    vtg_oil_guard: super::vtg_oil::OilGuard,
    profile_reads: super::profile_reads::ProfileReads,
    comfort_guard: super::comfort_coding::Guard,
    fault_clear_guard: crate::x5::fault_clear::Guard,
    battery_guard: crate::x5::workshop::Guard,
    /// Module addresses that need the raised `SLOW_RESPONSE_DEADLINE`
    /// instead of `DEFAULT_RESPONSE_DEADLINE`. Populated from
    /// `default_slow_modules()` in `open()` / `auto_detect()`; mutating
    /// it directly is a v0.13.0-era hook for a future UI to add more
    /// entries as users discover new slow modules.
    slow_modules: std::collections::HashSet<u8>,
}

/// Default response deadline for KWP requests on the K+DCAN cable.
///
/// 1 second matches the historical hardcoded value (v0.1.0..v0.12.0)
/// and is well above any healthy BMW ECU's first-response time.
const DEFAULT_RESPONSE_DEADLINE: Duration = Duration::from_millis(1000);

/// Raised deadline for KWP requests to modules known to be slow on E-series.
///
/// CAS (0x40) retains the inherited 3-second first-response deadline.
/// This application performs no fast-init. CIC is at 0x63 and uses the
/// normal bounded deadline; the upstream claim that 0x01 was CIC was wrong.
const SLOW_RESPONSE_DEADLINE: Duration = Duration::from_millis(3000);

/// KWP2000 target addresses that are known to need a longer response deadline
/// on real E-series cars. Add new entries here as more slow modules are
/// discovered — but only after a real-car timeout on the default 1 s.
fn default_slow_modules() -> std::collections::HashSet<u8> {
    [0x40 /* CAS */].into_iter().collect()
}

impl KdcanTransport {
    /// Response deadline for a given KWP target address.
    ///
    /// CAS uses `SLOW_RESPONSE_DEADLINE`; other targets use
    /// `DEFAULT_RESPONSE_DEADLINE`. Pending replies have a separate total cap.
    ///
    /// Exposed (not just inlined) so a test or future UI can introspect or
    /// override the deadline on a per-target basis.
    pub fn deadline_for(&self, target: u8) -> Duration {
        if self.slow_modules.contains(&target) {
            SLOW_RESPONSE_DEADLINE
        } else {
            DEFAULT_RESPONSE_DEADLINE
        }
    }

    /// Add or remove a target address from the slow-modules list. Returns
    /// `true` if the address is now in the slow list, `false` otherwise.
    ///
    /// The intended caller is a future Settings UI that lets users add their
    /// own discovered slow modules — for now the list is fixed at `open()`
    /// time from `default_slow_modules()`. KWP2000's address space is
    /// 0x00..=0xFF, so every address is a valid argument.
    pub fn set_slow_module(&mut self, target: u8, slow: bool) -> bool {
        if slow {
            self.slow_modules.insert(target);
        } else {
            self.slow_modules.remove(&target);
        }
        self.slow_modules.contains(&target)
    }

    /// Response deadline resolution, factored out so the lookup can be
    /// unit-tested without constructing a full `KdcanTransport` (which
    /// needs a real `SerialPort`).
    fn resolve_deadline(slow_modules: &std::collections::HashSet<u8>, target: u8) -> Duration {
        if slow_modules.contains(&target) {
            SLOW_RESPONSE_DEADLINE
        } else {
            DEFAULT_RESPONSE_DEADLINE
        }
    }

    pub fn open(port_name: &str, dcan: bool) -> Result<Self> {
        if !dcan {
            return Err(TransportError::Rejected(
                "This E70 application supports D-CAN only".into(),
            ));
        }
        let baud = 115_200;
        let port = serialport::new(port_name, baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| TransportError::Io(format!("open {port_name}: {e}")))?;
        Ok(Self {
            port,
            dcan,
            interim_responses: vec![],
            last_cic_block: None,
            cic_save_guard: Default::default(),
            vtg_oil_guard: Default::default(),
            profile_reads: Default::default(),
            comfort_guard: Default::default(),
            fault_clear_guard: Default::default(),
            battery_guard: Default::default(),
            slow_modules: default_slow_modules(),
        })
    }

    /// Legacy configuration compatibility for unit-test helpers only.
    #[cfg(test)]
    pub fn auto_detect(_port_name: &str) -> Result<Self> {
        Err(TransportError::Rejected(
            "Automatic probing and K-line are excluded from this product".into(),
        ))
    }

    /// BMW-FAST / ISO 14230 request frame.
    ///
    /// FMT is `0x80 | payload_len` when `payload_len <= 0x3F`, matching the
    /// file header and what INPA / Android K+DCAN apps put on the wire.
    /// (The previous implementation sent a raw `payload+3` length byte —
    /// `0x05` for `1A 80` — which real E90 D-CAN modules ignore. The FTDI
    /// still echoes TX, so traffic showed `Malformed frame: short` after
    /// the full 1 s / 3 s deadline.)
    fn build_frame(target: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = if payload.len() <= 0x3F {
            vec![0x80 | payload.len() as u8, target, TESTER]
        } else {
            vec![0x80, target, TESTER, payload.len() as u8]
        };
        frame.extend_from_slice(payload);
        let sum: u8 = frame.iter().fold(0, |a, &b| a.wrapping_add(b));
        frame.push(sum);
        frame
    }

    /// On-wire size of a frame whose header is already in `buf`.
    ///
    /// BMW-FAST: first byte `0x80 | n` → `n + 4` (FMT, TGT, SRC, n bytes, CS).
    /// Extended: first byte `0x80`, second byte `n` → `n + 5`.
    /// Legacy Beemuu length-prefix (first byte `< 0x80`): `first + 1`.
    fn expected_frame_len(buf: &[u8]) -> Option<usize> {
        let b0 = *buf.first()?;
        if b0 & 0xC0 == 0x80 {
            let indicated = (b0 & 0x3F) as usize;
            if indicated == 0 {
                let n = *buf.get(3)? as usize;
                Some(n + 5)
            } else {
                Some(indicated + 4)
            }
        } else {
            Some(b0 as usize + 1)
        }
    }

    /// Strip FMT/TGT/SRC (and optional extended length) plus the checksum,
    /// leaving the KWP/UDS service payload.
    fn payload_from_frame(resp: &[u8]) -> Result<Vec<u8>> {
        if resp.len() < 5 || resp[0] & 0xC0 != 0x80 {
            return Err(TransportError::BadFrame("Invalid BMW-FAST header".into()));
        }
        let expected = Self::expected_frame_len(resp)
            .ok_or_else(|| TransportError::BadFrame("Incomplete header".into()))?;
        if resp.len() != expected {
            return Err(TransportError::BadFrame(
                "Truncated or trailing frame bytes".into(),
            ));
        }
        let checksum = resp[..resp.len() - 1]
            .iter()
            .fold(0u8, |a, &b| a.wrapping_add(b));
        if resp.last() != Some(&checksum) {
            return Err(TransportError::BadFrame("Checksum mismatch".into()));
        }
        let start = if resp[0] == 0x80 { 4 } else { 3 };
        if resp.len() <= start + 1 {
            return Err(TransportError::BadFrame("Empty payload".into()));
        }
        Ok(resp[start..resp.len() - 1].to_vec())
    }

    fn read_frame(&mut self, deadline: Instant) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; 260];
        let mut pos = 0;
        while Instant::now() < deadline {
            if let Some(need) = Self::expected_frame_len(&buf[..pos]) {
                if need > buf.len() {
                    return Err(TransportError::BadFrame(format!("oversize {need}")));
                }
                if pos >= need {
                    return Ok(buf[..need].to_vec());
                }
            }
            match self.port.read(&mut buf[pos..pos + 1]) {
                Ok(0) => return Err(TransportError::Io("eof".into())),
                Ok(n) => pos += n,
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                Err(e) => return Err(TransportError::Io(e.to_string())),
            }
        }
        Err(TransportError::Timeout)
    }

    fn read_exact_timeout(&mut self, buf: &mut [u8], deadline: Instant) -> Result<()> {
        let mut pos = 0;
        while pos < buf.len() && Instant::now() < deadline {
            match self.port.read(&mut buf[pos..]) {
                Ok(0) => return Err(TransportError::Io("eof".into())),
                Ok(n) => pos += n,
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                Err(e) => return Err(TransportError::Io(e.to_string())),
            }
        }
        if pos < buf.len() {
            Err(TransportError::Timeout)
        } else {
            Ok(())
        }
    }

    // Receive additional frames for NRC 78, never resend the request. The
    // absolute five-second cap is not extended by repeated pending messages.
    // Reference: EdiabasLib EdInterfaceObd.TransKwp2000, NR78 receive loop.
    fn receive_complete(
        target: u8,
        sid: u8,
        first_deadline: Instant,
        final_deadline: Instant,
        interim: &mut Vec<Vec<u8>>,
        mut receive: impl FnMut(Instant) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let mut deadline = first_deadline;
        loop {
            let frame = receive(deadline).map_err(|e| {
                if !interim.is_empty() && matches!(e, TransportError::Timeout) {
                    TransportError::Incomplete("ECU reported response pending (NRC 78), but no final reply arrived within the fixed 5-second limit. Reconnect before scanning again.".into())
                } else { e }
            })?;
            if frame.get(1) != Some(&TESTER) || frame.get(2) != Some(&target) {
                return Err(TransportError::BadFrame(
                    "Response source/target does not match request".into(),
                ));
            }
            let payload = Self::payload_from_frame(&frame)?;
            if payload == [0x7F, sid, 0x78] {
                interim.push(payload);
                if interim.len() >= 8 || Instant::now() >= final_deadline {
                    return Err(TransportError::Incomplete("Repeated response-pending messages exceeded the fixed receive limit. Reconnect before scanning again.".into()));
                }
                deadline = final_deadline;
                continue;
            }
            if payload.first() == Some(&0x7F) {
                if payload.len() != 3 || payload.get(1) != Some(&sid) {
                    return Err(TransportError::BadFrame(
                        "Negative response service does not match request".into(),
                    ));
                }
            } else if payload.first() != Some(&sid.wrapping_add(0x40)) {
                return Err(TransportError::BadFrame(
                    "Response service does not match request".into(),
                ));
            }
            return Ok(payload);
        }
    }
}

enum ReviewedWrite<'a> {
    Language(&'a mut super::cic_language::Permit),
    CicSave(&'a mut super::cic_save::SavePermit),
    Oil(&'a mut super::vtg_oil::OilPermit),
    Comfort(&'a mut super::comfort_coding::Permit),
    FaultClear(&'a mut crate::x5::fault_clear::Permit),
    Battery(&'a mut crate::x5::workshop::Permit),
}

impl KdcanTransport {
    fn exchange(
        &mut self,
        target: u8,
        payload: &[u8],
        mut write: Option<ReviewedWrite<'_>>,
    ) -> Result<Vec<u8>> {
        self.interim_responses.clear();
        let read = super::readonly::permitted_for_vehicle(target, payload)
            && self.profile_reads.allows(target,payload);
        if !self.dcan || (!read && write.is_none()) {
            return Err(TransportError::Rejected(
                "Request is outside the read allowlist and guarded reviewed service operations".into(),
            ));
        }
        self.port
            .clear(serialport::ClearBuffer::Input)
            .map_err(|e| TransportError::Io(e.to_string()))?;
        let frame = Self::build_frame(target, payload);
        // Consume the one-shot capability at the final serial-write boundary.
        if let Some(write) = write.as_mut() {
            let approved = match write {
                ReviewedWrite::Language(p) if target == 0x63 => {
                    let packet = p.consume(self.last_cic_block.as_ref())?;
                    self.cic_save_guard.invalidate();
                    packet
                }
                ReviewedWrite::CicSave(p) if target == 0x63 => self.cic_save_guard.consume(p)?,
                ReviewedWrite::Oil(p) if target == 0x19 => self.vtg_oil_guard.consume(p)?,
                ReviewedWrite::Comfort(p) if target == p.target() => {
                    let packet = self.comfort_guard.consume(p)?;
                    if target == 0x63 {
                        self.cic_save_guard.begin_cic_write();
                    }
                    packet
                }
                ReviewedWrite::FaultClear(p) if target == p.target() => self.fault_clear_guard.consume(p)?.to_vec(),
                ReviewedWrite::Battery(p) if target == crate::x5::workshop::TARGET => self.battery_guard.consume(p)?.to_vec(),
                _ => return Err(TransportError::Rejected("Service permit does not match the ECU".into())),
            };
            if approved != payload {
                return Err(TransportError::Rejected(
                    "Service permit does not match request".into(),
                ));
            }
            self.last_cic_block = None;
        }
        self.port
            .write_all(&frame)
            .map_err(|e| TransportError::Io(e.to_string()))?;
        self.port
            .flush()
            .map_err(|e| TransportError::Io(e.to_string()))?;
        let started = Instant::now();
        let deadline = started + Self::resolve_deadline(&self.slow_modules, target);
        let mut echo = vec![0u8; frame.len()];
        self.read_exact_timeout(&mut echo, deadline)?;
        if echo != frame {
            return Err(TransportError::BadFrame(
                "Adapter echo mismatch; reconnect before retrying".into(),
            ));
        }
        let mut interim = vec![];
        let result = Self::receive_complete(
            target,
            payload[0],
            deadline,
            started + Duration::from_secs(5),
            &mut interim,
            |d| self.read_frame(d),
        );
        self.interim_responses = interim;
        let reply = result.as_ref().ok().map(Vec::as_slice);
        self.profile_reads.observe(target, payload, reply);
        self.fault_clear_guard.observe(target, payload, reply);
        self.battery_guard.observe(target, payload, reply);
        self.comfort_guard.observe(target, payload, reply);
        self.vtg_oil_guard.observe(target, payload, reply);
        self.cic_save_guard.observe(target, payload, reply);
        match write {
            Some(ReviewedWrite::Comfort(p)) => {
                self.comfort_guard.complete(p, reply);
                if target == 0x63 {
                    self.cic_save_guard.record_cic_write(p, reply);
                }
            }
            Some(ReviewedWrite::Oil(p)) => self.vtg_oil_guard.complete(p, reply),
            Some(ReviewedWrite::CicSave(p)) => self.cic_save_guard.complete(p, reply),
            _ => {}
        }
        if target == 0x63 && payload == [0x22, 0x30, 0] {
            self.last_cic_block = result
                .as_ref()
                .ok()
                .filter(|b| {
                    b.starts_with(&[0x62, 0x30, 0]) && b.len() == 3 + super::cic_language::BLOCK_LEN
                })
                .map(|b| (b[3..].to_vec(), Instant::now()));
        }
        result
    }
}
impl Transport for KdcanTransport {
    fn name(&self) -> &'static str {
        "K+DCAN"
    }
    fn request(&mut self, target: u8, payload: &[u8]) -> Result<Vec<u8>> {
        self.exchange(target, payload, None)
    }
    fn cic_language_write(&mut self, permit: &mut super::cic_language::Permit) -> Result<Vec<u8>> {
        let packet = permit.packet()?;
        self.exchange(0x63, &packet, Some(ReviewedWrite::Language(permit)))
    }
    fn cic_language_save(&mut self, permit: &mut super::cic_save::SavePermit) -> Result<Vec<u8>> {
        let packet = permit.packet()?;
        self.exchange(0x63, &packet, Some(ReviewedWrite::CicSave(permit)))
    }
    fn vtg_oil_service(&mut self, permit: &mut super::vtg_oil::OilPermit) -> Result<Vec<u8>> {
        let packet=permit.packet()?;
        self.exchange(0x19, &packet, Some(ReviewedWrite::Oil(permit)))
    }
    fn comfort_coding(&mut self, permit:&mut super::comfort_coding::Permit)->Result<Vec<u8>> {
        let packet = permit.packet()?;
        self.exchange(permit.target(), &packet, Some(ReviewedWrite::Comfort(permit)))
    }
    fn clear_fault_memory(&mut self, permit: &mut crate::x5::fault_clear::Permit) -> Result<Vec<u8>> {
        let packet = permit.packet()?;
        self.exchange(permit.target(), packet, Some(ReviewedWrite::FaultClear(permit)))
    }
    fn register_battery(&mut self, permit: &mut crate::x5::workshop::Permit) -> Result<Vec<u8>> {
        let packet = permit.packet()?;
        self.exchange(crate::x5::workshop::TARGET, packet, Some(ReviewedWrite::Battery(permit)))
    }
    fn take_interim_responses(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.interim_responses)
    }
    fn disconnect(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cic_save_frames_use_the_extracted_fixed_requests_and_bmw_fast_checksum() {
        assert_eq!(KdcanTransport::build_frame(0x63,&[0x31,0x62]),[0x82,0x63,0xF1,0x31,0x62,0x69]);
        assert_eq!(KdcanTransport::build_frame(0x63,&[0x31,0x63]),[0x82,0x63,0xF1,0x31,0x63,0x6A]);
    }

    fn reply(target: u8, payload: &[u8]) -> Vec<u8> {
        let mut f = KdcanTransport::build_frame(TESTER, payload);
        f[2] = target;
        let checksum = f[..f.len() - 1].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        *f.last_mut().unwrap() = checksum;
        f
    }
    #[test]
    fn pending_reply_waits_receive_only_and_keeps_a_fixed_deadline() {
        let now = Instant::now();
        let final_deadline = now + Duration::from_secs(5);
        let mut frames = std::collections::VecDeque::from([
            reply(0x18, &[0x7F, 0x18, 0x78]),
            reply(0x18, &[0x7F, 0x18, 0x78]),
            reply(0x18, &[0x58, 0x00]),
        ]);
        let mut reads = vec![];
        let mut interim = vec![];
        let response = KdcanTransport::receive_complete(
            0x18,
            0x18,
            now + Duration::from_secs(1),
            final_deadline,
            &mut interim,
            |d| {
                reads.push(d);
                Ok(frames.pop_front().unwrap())
            },
        )
        .unwrap();
        assert_eq!(response, [0x58, 0]);
        assert_eq!(interim, vec![vec![0x7F, 0x18, 0x78]; 2]);
        assert_eq!(&reads[1..], &[final_deadline, final_deadline]);
    }
    #[test]
    fn pending_timeout_or_flood_stops_the_exchange() {
        let now = Instant::now();
        let mut interim = vec![];
        let mut reads = 0;
        let result = KdcanTransport::receive_complete(
            0x18,
            0x18,
            now,
            now + Duration::from_secs(5),
            &mut interim,
            |_| {
                reads += 1;
                if reads == 1 {
                    Ok(reply(0x18, &[0x7F, 0x18, 0x78]))
                } else {
                    Err(TransportError::Timeout)
                }
            },
        );
        assert!(matches!(result, Err(TransportError::Incomplete(_))));
        assert_eq!(reads, 2);
        interim.clear();
        let result = KdcanTransport::receive_complete(
            0x18,
            0x18,
            now,
            now + Duration::from_secs(5),
            &mut interim,
            |_| Ok(reply(0x18, &[0x7F, 0x18, 0x78])),
        );
        assert!(matches!(result, Err(TransportError::Incomplete(_))));
        assert_eq!(interim.len(), 8);
    }
    #[test]
    fn pending_receiver_validates_addresses_checksums_and_services() {
        for f in [
            reply(0x29, &[0x58, 0]),
            reply(0x18, &[0x7F, 0x22, 0x78]),
            reply(0x18, &[0x5A, 0x80]),
        ] {
            let now = Instant::now();
            assert!(
                KdcanTransport::receive_complete(0x18, 0x18, now, now, &mut vec![], |_| Ok(
                    f.clone()
                ))
                .is_err()
            );
        }
        let mut f = reply(0x18, &[0x58, 0]);
        *f.last_mut().unwrap() ^= 1;
        let now = Instant::now();
        assert!(
            KdcanTransport::receive_complete(0x18, 0x18, now, now, &mut vec![], |_| Ok(f.clone()))
                .is_err()
        );
    }

    /// CAS retains the inherited deadline. CIC is 0x63, not 0x01.
    #[test]
    fn default_slow_modules_preserves_cas_without_misidentifying_cic() {
        let slow = default_slow_modules();
        assert!(!slow.contains(&0x01), "0x01 is not the E70 CIC address");
        assert!(
            slow.contains(&0x40),
            "CAS (0x40) should be in the default slow-modules list"
        );
        // DME (0x12) is fast — must NOT be in the default list, otherwise
        // every healthy DME read would wait the full 3 seconds.
        assert!(
            !slow.contains(&0x12),
            "DME (0x12) should NOT be in the default slow-modules list"
        );
    }

    /// Slow modules get the raised deadline; everything else gets the
    /// historical 1 s default.
    #[test]
    fn resolve_deadline_picks_slow_for_known_targets() {
        let slow = default_slow_modules();
        assert_eq!(
            KdcanTransport::resolve_deadline(&slow, 0x63),
            DEFAULT_RESPONSE_DEADLINE,
            "CIC uses a bounded first-response deadline; it is not 0x01"
        );
        assert_eq!(
            KdcanTransport::resolve_deadline(&slow, 0x40),
            SLOW_RESPONSE_DEADLINE,
            "CAS (0x40) must use the raised 3 s deadline"
        );
        assert_eq!(
            KdcanTransport::resolve_deadline(&slow, 0x12),
            DEFAULT_RESPONSE_DEADLINE,
            "DME (0x12) must use the 1 s default deadline"
        );
        assert_eq!(
            KdcanTransport::resolve_deadline(&slow, 0xFF),
            DEFAULT_RESPONSE_DEADLINE,
            "Unknown modules must use the 1 s default deadline"
        );
    }

    /// Empty slow-modules set means every address gets the default deadline
    /// — the safe fallback if a future caller wants to opt out entirely.
    #[test]
    fn resolve_deadline_with_empty_set_uses_default_for_all() {
        let empty = std::collections::HashSet::new();
        assert_eq!(
            KdcanTransport::resolve_deadline(&empty, 0x01),
            DEFAULT_RESPONSE_DEADLINE,
            "empty slow-modules list must fall back to the default deadline for every target"
        );
        assert_eq!(
            KdcanTransport::resolve_deadline(&empty, 0x40),
            DEFAULT_RESPONSE_DEADLINE
        );
    }

    /// The deadline constants are what we expect: 1 s default, 3 s slow.
    /// This is the regression test that catches a silent change to the
    /// slow-module timeout — the bug we're fixing is "default deadline
    /// too short for E-series CIC/CAS", so the values themselves are the
    /// contract.
    #[test]
    fn deadline_constants_are_what_e_series_needs() {
        assert_eq!(DEFAULT_RESPONSE_DEADLINE, Duration::from_millis(1000));
        assert_eq!(SLOW_RESPONSE_DEADLINE, Duration::from_millis(3000));
        // Slow deadline must be strictly greater than the default — otherwise
        // the per-target override has no effect.
        assert!(SLOW_RESPONSE_DEADLINE > DEFAULT_RESPONSE_DEADLINE);
    }

    #[test]
    fn build_frame_uses_bmw_fast_fmt_not_raw_length() {
        let frame = KdcanTransport::build_frame(0x12, &[0x1A, 0x80]);
        // 1A 80 → payload_len 2 → FMT 0x82. The old code sent 0x05.
        assert_eq!(frame[0], 0x82, "FMT must be 0x80 | payload_len");
        assert_eq!(frame[1], 0x12);
        assert_eq!(frame[2], TESTER);
        assert_eq!(&frame[3..5], &[0x1A, 0x80]);
        let cs = frame[..5].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        assert_eq!(*frame.last().unwrap(), cs);
        assert_eq!(frame.len(), 6);
    }

    #[test]
    fn build_frame_tester_present_is_six_bytes() {
        let frame = KdcanTransport::build_frame(0x12, &[0x3E, 0x00]);
        assert_eq!(frame[0], 0x82);
        assert_eq!(&frame[3..5], &[0x3E, 0x00]);
    }

    #[test]
    fn expected_frame_len_bmw_fast_and_legacy() {
        assert_eq!(KdcanTransport::expected_frame_len(&[0x82]), Some(6));
        assert_eq!(
            KdcanTransport::expected_frame_len(&[0x81, 0x12, 0xF1, 0x7E, 0x00]),
            Some(5)
        );
        // Extended: 0x80, len=10 → 10 + 5
        assert_eq!(KdcanTransport::expected_frame_len(&[0x80]), None);
        assert_eq!(
            KdcanTransport::expected_frame_len(&[0x80, 0xF1, 0x12, 10]),
            Some(15)
        );
        // Legacy Beemuu length-prefix (first byte < 0x80)
        assert_eq!(KdcanTransport::expected_frame_len(&[0x05]), Some(6));
    }

    #[test]
    fn payload_from_frame_strips_bmw_fast_header() {
        let frame = KdcanTransport::build_frame(0x12, &[0x1A, 0x80]);
        // Fake a 5A 80 reply with the same header shape.
        let mut resp = vec![0x82, 0xF1, 0x12, 0x5A, 0x80];
        let cs = resp.iter().fold(0u8, |a, &b| a.wrapping_add(b));
        resp.push(cs);
        assert_eq!(
            KdcanTransport::payload_from_frame(&resp).unwrap(),
            vec![0x5A, 0x80]
        );
        assert!(KdcanTransport::payload_from_frame(&frame[..2]).is_err());
    }
    #[test]
    fn corrupted_and_truncated_frames_are_rejected() {
        let mut r = vec![0x82, 0xF1, 0x12, 0x5A, 0x80];
        let sum = r.iter().fold(0u8, |a, &b| a.wrapping_add(b));
        r.push(sum);
        assert!(KdcanTransport::payload_from_frame(&r).is_ok());
        r[3] ^= 1;
        assert!(KdcanTransport::payload_from_frame(&r).is_err());
        r.pop();
        assert!(KdcanTransport::payload_from_frame(&r).is_err());
    }
    #[test]
    fn extended_length_follows_addresses() {
        let payload = vec![0x5A; 70];
        let f = KdcanTransport::build_frame(0x12, &payload);
        assert_eq!(&f[..4], &[0x80, 0x12, TESTER, 70]);
        assert_eq!(KdcanTransport::expected_frame_len(&f), Some(75));
        assert_eq!(KdcanTransport::payload_from_frame(&f).unwrap(), payload);
    }
}
