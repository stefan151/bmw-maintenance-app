//! Transport layer — pluggable physical interfaces to the car.
//!
//! Every transport moves raw diagnostic payloads (KWP2000 or UDS service
//! bytes) to/from a target ECU address. Framing (KWP checksums, HSFZ
//! headers) is the transport's job; service-level logic lives in `protocol`.

pub mod cic_language;
pub mod cic_save;
pub mod comfort_coding;
pub mod vtg_oil;
mod profile_reads;
#[cfg(test)]
pub mod enet;
#[cfg(test)]
pub mod isotp;
pub mod kdcan;
pub mod readonly;
#[cfg(test)]
pub mod record;
pub mod sim;

use std::fmt;

#[derive(Debug)]
pub enum TransportError {
    Io(String),
    Timeout,
    /// A pending reply never completed; stop traffic until reconnect.
    Incomplete(String),
    BadFrame(String),
    NotConnected,
    /// The vehicle gateway understood the request and refused to route it
    /// (HSFZ rejection control word, issue #248). Distinct from `Timeout`
    /// on purpose: "the car said no, and here is why" must not look like
    /// "the car was quiet".
    Rejected(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::Io(e) => write!(f, "I/O error: {e}"),
            TransportError::Timeout => write!(f, "Timeout waiting for ECU response"),
            TransportError::Incomplete(e) => write!(f, "Incomplete response: {e}"),
            TransportError::BadFrame(e) => write!(f, "Malformed frame: {e}"),
            TransportError::NotConnected => write!(f, "Not connected"),
            TransportError::Rejected(e) => write!(f, "Gateway rejected the request: {e}"),
        }
    }
}

impl std::error::Error for TransportError {}

pub type Result<T> = std::result::Result<T, TransportError>;

/// A connected diagnostic interface.
///
/// `request` sends one service payload to `target` (ECU address) and returns
/// the raw response payload (service bytes, framing stripped).
pub trait Transport: Send {
    fn name(&self) -> &'static str;
    fn request(&mut self, target: u8, payload: &[u8]) -> Result<Vec<u8>>;
    fn register_battery(&mut self, _permit: &mut crate::x5::workshop::Permit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected("This transport does not support reviewed DDE battery registration".into()))
    }
    fn clear_fault_memory(&mut self, _permit: &mut crate::x5::fault_clear::Permit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected("This transport does not support reviewed fault clearing".into()))
    }
    fn comfort_coding(&mut self, _permit: &mut comfort_coding::Permit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected("This transport does not support the guarded E70 comfort workflow".into()))
    }
    fn vtg_oil_service(&mut self, _permit: &mut vtg_oil::OilPermit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected("This transport does not implement the guarded VTG oil service".into()))
    }
    fn cic_language_save(&mut self, _permit: &mut cic_save::SavePermit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected("This transport does not support the guarded CIC save workflow".into()))
    }
    fn cic_language_write(&mut self, _permit: &mut cic_language::Permit) -> Result<Vec<u8>> {
        Err(TransportError::Rejected(
            "This transport does not implement the guarded CIC language operation".into(),
        ))
    }
    /// Receive-only interim messages from the last request, if any.
    fn take_interim_responses(&mut self) -> Vec<Vec<u8>> {
        vec![]
    }
    fn disconnect(&mut self) {}
}

/// Which physical interface to open.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg(test)]
pub enum TransportConfig {
    /// K+DCAN USB cable (FTDI COM port). `port` e.g. "COM3" or "/dev/ttyUSB0".
    Kdcan { port: String, dcan: bool },
    /// K+DCAN with auto-detect: tries D-CAN first, then K-line.
    KdcanAuto { port: String },
    /// ENET cable. `addr` e.g. "169.254.16.11:6801" (HSFZ port). When
    /// `auto_discover` is set, DoIP discovery (UDP 13400) runs first and
    /// the discovered car's IP is used; `addr` is the manual fallback.
    Enet {
        addr: String,
        #[serde(default)]
        auto_discover: bool,
    },
    /// Built-in simulated E90 — no hardware required.
    Sim {},
}

/// Lets the app's shared `Arc<Mutex<Option<Box<dyn Transport>>>>` slot be
/// used directly as a `Transport` — needed so the Tester Present keep-alive
/// worker can hold the same lock as every command. `None` (not connected)
/// answers `NotConnected`, which tells the worker to stop itself.
impl Transport for Option<Box<dyn Transport>> {
    fn name(&self) -> &'static str {
        self.as_ref().map(|t| t.name()).unwrap_or("none")
    }
    fn request(&mut self, target: u8, payload: &[u8]) -> Result<Vec<u8>> {
        self.as_mut()
            .ok_or(TransportError::NotConnected)?
            .request(target, payload)
    }
    fn disconnect(&mut self) {
        if let Some(t) = self.as_mut() {
            t.disconnect();
        }
    }
}

#[cfg(test)]
pub fn open(config: &TransportConfig) -> Result<Box<dyn Transport>> {
    match config {
        TransportConfig::Kdcan { port, dcan } => {
            Ok(Box::new(kdcan::KdcanTransport::open(port, *dcan)?))
        }
        TransportConfig::KdcanAuto { port } => {
            Ok(Box::new(kdcan::KdcanTransport::auto_detect(port)?))
        }
        TransportConfig::Enet {
            addr,
            auto_discover,
        } => Ok(Box::new(enet::EnetTransport::open(&enet::resolve_addr(
            addr,
            *auto_discover,
        )?)?)),
        TransportConfig::Sim {} => Ok(Box::new(sim::SimTransport::new())),
    }
}

/// List available serial ports (for UI dropdown).
pub fn list_serial_ports() -> Vec<String> {
    serialport::available_ports()
        .map(|ports| ports.iter().map(|p| p.port_name.clone()).collect())
        .unwrap_or_default()
}
