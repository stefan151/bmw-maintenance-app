// SPDX-License-Identifier: GPL-3.0-or-later
//! One-use capability for LMV_84's HO integrator service and its required restart.
//! No generic routine/reset API. Lifetime F005 and calibration remain blocked.
use super::{Result, TransportError};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static SEQ: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Integrators,
    Restart,
}
pub struct OilPermit {
    identity: Vec<u8>,
    ho: Vec<u8>,
    lt: Vec<u8>,
    stage: Stage,
    workflow: u64,
    created: Instant,
    used: bool,
}
fn reject(s: &str) -> TransportError {
    TransportError::Rejected(s.into())
}
pub fn acknowledged(stage: Stage, reply: &[u8]) -> bool {
    reply
        == match stage {
            Stage::Integrators => &[0x71, 0x20][..],
            Stage::Restart => &[0x51][..],
        }
}
pub(crate) fn identity_ok(raw: &[u8]) -> bool {
    crate::x5::identity::decode(0x19, raw).is_some_and(|i| crate::x5::vtg::matches(&i))
}
impl OilPermit {
    pub(crate) fn begin(identity: &[u8], ho: &[u8], lt: &[u8]) -> Result<Self> {
        if !identity_ok(identity)
            || crate::x5::vtg::decode_counters(ho, false).is_err()
            || crate::x5::vtg::decode_counters(lt, true).is_err()
        {
            return Err(reject(
                "VTG identity/counter layout does not match the reviewed oil service",
            ));
        }
        Ok(Self {
            identity: identity.to_vec(),
            ho: ho.to_vec(),
            lt: lt.to_vec(),
            stage: Stage::Integrators,
            workflow: SEQ.fetch_add(1, Ordering::Relaxed),
            created: Instant::now(),
            used: false,
        })
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn packet(&self) -> Result<Vec<u8>> {
        if self.used || self.created.elapsed() > Duration::from_secs(2) {
            return Err(reject("VTG oil-service permit used or expired"));
        }
        Ok(match self.stage {
            Stage::Integrators => vec![0x31, 0x20, 0xF0, 0x03],
            Stage::Restart => vec![0x11, 0x01],
        })
    }
    pub(crate) fn restart(&self, reply: &[u8]) -> Result<Self> {
        if !self.used
            || self.stage != Stage::Integrators
            || !acknowledged(self.stage, reply)
            || self.created.elapsed() > Duration::from_secs(30)
        {
            return Err(reject("No acknowledged one-shot VTG oil service to finish"));
        }
        Ok(Self {
            identity: self.identity.clone(),
            ho: self.ho.clone(),
            lt: self.lt.clone(),
            stage: Stage::Restart,
            workflow: self.workflow,
            created: Instant::now(),
            used: false,
        })
    }
}
#[derive(Default)]
pub(crate) struct OilGuard {
    identity: Option<(Vec<u8>, Instant)>,
    ho: Option<(Vec<u8>, Instant)>,
    lt: Option<(Vec<u8>, Instant)>,
    volts: Vec<(f64, f64, Instant)>,
    obd_volts: Vec<(f64, Instant)>,
    rpm: Option<(bool, Instant)>,
    speed: Option<(bool, Instant)>,
    receipt: Option<(u64, Instant)>,
}
fn fresh<T>(x: &Option<(T, Instant)>) -> Option<&T> {
    x.as_ref()
        .filter(|(_, t)| t.elapsed() <= Duration::from_secs(5))
        .map(|(v, _)| v)
}
impl OilGuard {
    pub fn observe(&mut self, target: u8, p: &[u8], reply: Option<&[u8]>) {
        let now = Instant::now();
        match (target, p) {
            (0x19, [0x1A, 0x80]) => {
                let valid = reply.filter(|b| b.starts_with(&[0x5A, 0x80]) && identity_ok(&b[2..]));
                if valid.is_none()
                    || self
                        .identity
                        .as_ref()
                        .is_some_and(|(b, _)| Some(b.as_slice()) != valid.map(|b| &b[2..]))
                {
                    *self = Self::default();
                }
                self.identity = valid.map(|b| (b[2..].to_vec(), now));
            }
            (0x19, [0x22, 0x40, 0x0A | 0x09]) => {
                let lt = p[2] == 9;
                let valid = reply
                    .filter(|b| crate::x5::vtg::decode_counters(b, lt).is_ok())
                    .map(|b| (b.to_vec(), now));
                if lt {
                    self.lt = valid
                } else {
                    self.ho = valid
                }
            }
            (0x19, [0x22, 0x40, 0]) => {
                if let Some((a, b)) = reply.and_then(|b| crate::x5::vtg::decode_voltage(b).ok()) {
                    self.volts.push((a, b, now));
                    if self.volts.len() > 2 {
                        self.volts.remove(0);
                    }
                } else {
                    self.volts.clear();
                }
            }
            (0x12, [1, 0x0C]) => {
                self.rpm = reply
                    .filter(|b| b.len() == 4 && b[..2] == [0x41, 0x0C])
                    .map(|b| (b[2..] == [0, 0], now))
            }
            (0x12, [1, 0x0D]) => {
                self.speed = reply
                    .filter(|b| b.len() == 3 && b[..2] == [0x41, 0x0D])
                    .map(|b| (b[2] == 0, now))
            }
            (0x12, [1, 0x42]) => {
                if let Some(b) = reply.filter(|b| b.len() == 4 && b[..2] == [0x41, 0x42]) {
                    self.obd_volts
                        .push((u16::from_be_bytes([b[2], b[3]]) as f64 / 1000., now));
                    if self.obd_volts.len() > 2 {
                        self.obd_volts.remove(0);
                    }
                } else {
                    self.obd_volts.clear();
                }
            }
            _ => {}
        }
    }
    pub fn consume(&mut self, p: &mut OilPermit) -> Result<Vec<u8>> {
        let packet = p.packet()?;
        let ho = fresh(&self.ho);
        let current_ok = if p.stage == Stage::Integrators {
            ho == Some(&p.ho)
        } else {
            ho.is_some_and(|current| crate::x5::vtg::counters_unchanged_or_zero(&p.ho, current))
        };
        let power_ok = self.volts.len() == 2
            && self.volts.iter().all(|(a, b, t)| {
                t.elapsed() <= Duration::from_secs(5)
                    && (12.4..=14.9).contains(a)
                    && (12.4..=14.9).contains(b)
            })
            && (self.volts[0].0 - self.volts[1].0).abs() <= 0.3
            && (self.volts[0].1 - self.volts[1].1).abs() <= 0.3
            && self.obd_volts.len() == 2
            && self
                .obd_volts
                .iter()
                .all(|(v, t)| t.elapsed() <= Duration::from_secs(5) && (12.4..=14.9).contains(v))
            && (self.obd_volts[0].0 - self.obd_volts[1].0).abs() <= 0.3;
        let receipt_ok = p.stage == Stage::Integrators
            || self
                .receipt
                .as_ref()
                .is_some_and(|(id, t)| *id == p.workflow && t.elapsed() <= Duration::from_secs(30));
        if fresh(&self.identity) != Some(&p.identity)
            || fresh(&self.lt) != Some(&p.lt)
            || !current_ok
            || !power_ok
            || fresh(&self.rpm) != Some(&true)
            || fresh(&self.speed) != Some(&true)
            || !receipt_ok
        {
            return Err(reject("Physical transport lacks fresh matching identity, counters, stable voltage, stationary/engine-off evidence or ordered VTG receipt"));
        }
        p.used = true;
        self.receipt = None;
        Ok(packet)
    }
    pub fn complete(&mut self, p: &OilPermit, reply: Option<&[u8]>) {
        if p.used
            && p.stage == Stage::Integrators
            && reply.is_some_and(|b| acknowledged(p.stage, b))
        {
            self.receipt = Some((p.workflow, Instant::now()));
        } else if p.stage == Stage::Restart {
            *self = Self::default();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reply(id: u8, n: usize) -> Vec<u8> {
        let mut b = vec![0x62, 0x40, id];
        for _ in 0..n {
            b.extend(10u32.to_be_bytes());
        }
        b
    }
    fn identity() -> Vec<u8> {
        let mut b = crate::x5::identity::fixture(0x19, 0x1230, 0, b"XB");
        b[..6].copy_from_slice(&[0, 0, 7, 0x63, 0x39, 0x56]);
        b[6] = 0x10;
        b
    }
    fn permit() -> OilPermit {
        OilPermit::begin(&identity(), &reply(10, 10), &reply(9, 7)).unwrap()
    }
    fn populate(g: &mut OilGuard) {
        let mut id = vec![0x5A, 0x80];
        id.extend(identity());
        g.observe(0x19, &[0x1A, 0x80], Some(&id));
        g.observe(0x19, &[0x22, 0x40, 10], Some(&reply(10, 10)));
        g.observe(0x19, &[0x22, 0x40, 9], Some(&reply(9, 7)));
        for _ in 0..2 {
            g.observe(
                0x19,
                &[0x22, 0x40, 0],
                Some(&[0x62, 0x40, 0, 0x1C, 0, 0x1C, 0]),
            );
            g.observe(0x12, &[1, 0x42], Some(&[0x41, 0x42, 0x36, 0xB0]));
        }
        g.observe(0x12, &[1, 0x0C], Some(&[0x41, 0x0C, 0, 0]));
        g.observe(0x12, &[1, 0x0D], Some(&[0x41, 0x0D, 0]));
    }
    #[test]
    fn tokens_cannot_skip_independent_evidence_or_be_reused() {
        let mut p = permit();
        assert!(OilGuard::default().consume(&mut p).is_err());
        assert!(p.restart(&[0x71, 0x20]).is_err());
        let mut g = OilGuard::default();
        populate(&mut g);
        assert_eq!(g.consume(&mut p).unwrap(), [0x31, 0x20, 0xF0, 3]);
        assert!(g.consume(&mut p).is_err());
        assert!(p.packet().is_err());
        let mut reset = p.restart(&[0x71, 0x20]).unwrap();
        assert!(g.consume(&mut reset).is_err()); // No independent wire receipt.
        g.complete(&p, Some(&[0x71, 0x20]));
        populate(&mut g);
        assert_eq!(g.consume(&mut reset).unwrap(), [0x11, 1]);
        assert!(g.consume(&mut reset).is_err());
        g.complete(&reset, Some(&[0x51]));
        assert!(g.identity.is_none());
    }
    #[test]
    fn fresh_live_voltage_vehicle_state_and_original_lifetime_are_required() {
        for bad in 0..7 {
            let mut g = OilGuard::default();
            populate(&mut g);
            match bad {
                0 => g.rpm = Some((false, Instant::now())),
                1 => g.speed = Some((false, Instant::now())),
                2 => g.volts[1].0 = 12.,
                3 => g.obd_volts[1].0 = 12.,
                4 => g.volts[0].2 = Instant::now() - Duration::from_secs(6),
                5 => g.lt.as_mut().unwrap().0[6] = 1,
                6 => g.identity.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(6),
                _ => {}
            }
            assert!(g.consume(&mut permit()).is_err(), "gate {bad}");
        }
        let mut p = permit();
        p.created = Instant::now() - Duration::from_secs(3);
        assert!(p.packet().is_err());
    }
    #[test]
    fn wrong_hardware_old_layouts_and_acknowledgements_cannot_authorize_a_reset() {
        let mut id = identity();
        id[6] = 0x20;
        assert!(OilPermit::begin(&id, &reply(10, 10), &reply(9, 7)).is_err());
        assert!(OilPermit::begin(&identity(), &reply(10, 9), &reply(9, 7)).is_err());
        for b in [
            vec![0x71],
            vec![0x71, 0x20, 0],
            vec![0x7F, 0x31, 0],
            vec![0x71, 0x21],
        ] {
            assert!(!acknowledged(Stage::Integrators, &b));
        }
        assert!(!acknowledged(Stage::Restart, &[0x51, 1]));
    }
}
