// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed capabilities for matched E70 factory settings.
//! DATEN masks and PRG/IPO workflow provenance: docs/X5-COMFORT-CODING.md.
use super::{Result, TransportError};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    DigitalSpeed,
    DigitalSpeedCorrection,
    EmptyBcPage,
    RemoteTailgateClosing,
    CicServiceHistory,
}
pub const CLUSTER_BLOCKS: &[(u16, usize)] = &[
    (0x3000, 18),
    (0x3001, 64),
    (0x3002, 9),
    (0x3003, 7),
    (0x3004, 19),
    (0x3005, 19),
    (0x3006, 30),
    (0x3007, 6),
    (0x3008, 20),
    (0x3009, 32),
    (0x3B02, 16),
    (0x3C03, 5),
    (0x3C04, 4),
    (0x3C0F, 4),
];
pub const TAILGATE_BLOCKS: &[(u16, usize)] = &[
    (0x3000, 2),
    (0x3010, 10),
    (0x3020, 32),
    (0x3030, 19),
    (0x3040, 12),
    (0x3050, 3),
    (0x3060, 37),
    (0x3070, 36),
];
const CIC_BLOCKS: &[(u16, usize)] = &[
    (0x3000, 120),
    (0x3001, 120),
    (0x3002, 120),
    (0x3003, 80),
    (0x3004, 100),
];
impl Feature {
    fn masks(self) -> &'static [(usize, u8)] {
        match self {
            Self::DigitalSpeed => &[(1, 0x02)],
            Self::DigitalSpeedCorrection => &[(1, 0x40)],
            Self::EmptyBcPage => &[(1, 0x04)],
            Self::RemoteTailgateClosing => &[(0, 0x08), (2, 0x08)],
            Self::CicServiceHistory => &[(22, 0x10)],
        }
    }
    pub fn target(self) -> u8 {
        match self {
            Self::RemoteTailgateClosing => 0x6B,
            Self::CicServiceHistory => 0x63,
            _ => 0x60,
        }
    }
    pub fn block(self) -> u16 {
        match self {
            Self::RemoteTailgateClosing => 0x3010,
            _ => 0x3000,
        }
    }
    pub fn ci(self) -> u8 {
        match self {
            Self::RemoteTailgateClosing => 0x13,
            Self::CicServiceHistory => 0x1A,
            _ => 3,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::DigitalSpeed => "Digital speed in the BC display",
            Self::DigitalSpeedCorrection => "Digital speed correction",
            Self::EmptyBcPage => "Empty board-computer page",
            Self::RemoteTailgateClosing => "Tailgate closing from the key",
            Self::CicServiceHistory => "iDrive service-history menu",
        }
    }
    pub fn confirmation(self) -> &'static str {
        match self {
            Self::DigitalSpeed => "ENABLE DIGITAL SPEED",
            Self::DigitalSpeedCorrection => "ENABLE DIGITAL SPEED CORRECTION",
            Self::EmptyBcPage => "ENABLE EMPTY BC PAGE",
            Self::RemoteTailgateClosing => "ENABLE REMOTE CLOSE",
            Self::CicServiceHistory => "ENABLE IDRIVE SERVICE HISTORY",
        }
    }
    pub fn definition(self) -> &'static str {
        match self {
            Self::RemoteTailgateClosing => "HKL_70.C13",
            Self::CicServiceHistory => "CIC.C1A",
            _ => "KMBI_E70.C03",
        }
    }
    pub fn definition_sha(self) -> &'static str {
        match self {
            Self::RemoteTailgateClosing => {
                "fdc19971078052a3632624ab9ba0c7aff10f38ad0c316ff01a05758cc1d269ae"
            }
            Self::CicServiceHistory => {
                "ef0660d4a9d945c15aad783156b1883fd03169a36dda017ae94ac7e3b058159c"
            }
            _ => "86ef7f847969ce3fea1910cc9c80bcae7a0dd1b665b50edf230177c3a07b17b3",
        }
    }
    pub fn blocks(self) -> &'static [(u16, usize)] {
        match self {
            Self::RemoteTailgateClosing => TAILGATE_BLOCKS,
            Self::CicServiceHistory => CIC_BLOCKS,
            _ => CLUSTER_BLOCKS,
        }
    }
    pub fn matches(self, i: &crate::x5::identity::Identity) -> bool {
        match self {
            Self::RemoteTailgateClosing => {
                i.coding_index == self.ci() && crate::x5::upgrades::hkl_matches(i)
            }
            Self::CicServiceHistory => {
                crate::x5::factory::profile(self.target()).is_some_and(|profile| profile.matches(i))
            }
            _ => crate::x5::cluster::matches(i),
        }
    }
    pub(crate) fn matches_index_reply(self, reply: &[u8]) -> bool {
        match self {
            Self::RemoteTailgateClosing => crate::x5::upgrades::hkl_index_matches(self.ci(), reply),
            _ => reply == [0x5A, 0x9B, self.ci()],
        }
    }
    pub fn valid_block(self, id: u16, data: &[u8]) -> bool {
        if !self.blocks().contains(&(id, data.len())) {
            return false;
        }
        if id != 0x3000 {
            return true;
        }
        match self {
            Self::RemoteTailgateClosing => data.first() == Some(&3),
            Self::CicServiceHistory => super::cic_language::german_preserved(data),
            _ => data.iter().fold(0, |a, b| a ^ b) == 0,
        }
    }
    pub fn enabled(self, b: &[u8]) -> Option<bool> {
        if !self.valid_block(self.block(), b) {
            return None;
        }
        Some(
            self.masks()
                .iter()
                .all(|(offset, mask)| b[*offset] & mask == *mask),
        )
    }
    pub(crate) fn draft_bytes(self, b: &[u8]) -> Result<Vec<u8>> {
        if !self.valid_block(self.block(), b) {
            return Err(refused("Coding block length, chassis or checksum differs"));
        }
        let mut after = b.to_vec();
        for (offset, mask) in self.masks() {
            after[*offset] |= mask;
        }
        Ok(after)
    }
    pub(crate) fn enabled_bytes(self, b: &[u8]) -> Result<Vec<u8>> {
        let mut after = self.draft_bytes(b)?;
        if self.target() == 0x60 {
            after[0] = after[1..].iter().fold(0, |a, b| a ^ b);
        }
        Ok(after)
    }
}
pub fn cluster_read(target: u8, p: &[u8]) -> bool {
    target == 0x60
        && p.len() == 3
        && p[0] == 0x22
        && CLUSTER_BLOCKS
            .iter()
            .any(|(b, _)| b.to_be_bytes() == p[1..])
}
fn refused(message: &str) -> TransportError {
    TransportError::Rejected(message.into())
}
pub(crate) fn valid_change(f: Feature, before: &[u8], after: &[u8]) -> bool {
    if !f.valid_block(f.block(), before) || !f.valid_block(f.block(), after) || before == after {
        return false;
    }
    before
        .iter()
        .zip(after)
        .enumerate()
        .all(|(offset, (a, b))| {
            let mask = if f.target() == 0x60 && offset == 0 {
                u8::MAX
            } else {
                f.masks()
                    .iter()
                    .find(|(n, _)| *n == offset)
                    .map_or(0, |(_, mask)| *mask)
            };
            (a ^ b) & !mask == 0
        })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Write,
    Restart,
}
pub struct Permit {
    feature: Feature,
    kind: Kind,
    before: Vec<u8>,
    after: Vec<u8>,
    created: Instant,
    used: bool,
}
impl Permit {
    pub(crate) fn write(feature: Feature, before: &[u8], after: &[u8]) -> Result<Self> {
        if !valid_change(feature, before, after) {
            return Err(refused(
                "Coding differs beyond the selected comfort flags and required checksum",
            ));
        }
        Ok(Self {
            feature,
            kind: Kind::Write,
            before: before.into(),
            after: after.into(),
            created: Instant::now(),
            used: false,
        })
    }
    pub(crate) fn restart(feature: Feature) -> Self {
        Self {
            feature,
            kind: Kind::Restart,
            before: vec![],
            after: vec![],
            created: Instant::now(),
            used: false,
        }
    }
    pub(crate) fn target(&self) -> u8 {
        self.feature.target()
    }
    pub(crate) fn acknowledged_cic_write(&self, reply: &[u8]) -> Option<&[u8]> {
        (self.used
            && self.kind == Kind::Write
            && self.feature == Feature::CicServiceHistory
            && reply == [0x6E, 0x30, 0x00])
        .then_some(&self.after)
    }
    pub(crate) fn packet(&self) -> Result<Vec<u8>> {
        if self.used || self.created.elapsed() > Duration::from_secs(3) {
            return Err(refused("Coding capability expired or already consumed"));
        }
        Ok(match self.kind {
            Kind::Write => {
                let mut p = vec![0x2E];
                p.extend(self.feature.block().to_be_bytes());
                p.extend(&self.after);
                p
            }
            Kind::Restart if self.feature != Feature::CicServiceHistory => vec![0x11, 1],
            Kind::Restart => return Err(refused("CIC service history requires master/CRC saving")),
        })
    }
}
struct Pending {
    feature: Feature,
    after: Vec<u8>,
    at: Instant,
    verified: bool,
}
#[derive(Default)]
pub(crate) struct Guard {
    identity: Option<(Feature, Instant)>,
    ci: Option<Instant>,
    last: Option<(Vec<u8>, Instant)>,
    pending: Option<Pending>,
}
impl Guard {
    fn invalidate(&mut self) {
        self.identity = None;
        self.ci = None;
        self.last = None;
        self.pending = None;
    }
    pub fn observe(&mut self, t: u8, p: &[u8], response: Option<&[u8]>) {
        let Some(f) = [
            Feature::DigitalSpeed,
            Feature::RemoteTailgateClosing,
            Feature::CicServiceHistory,
        ]
        .into_iter()
        .find(|f| f.target() == t) else {
            return;
        };
        if p == [0x1A, 0x80] {
            self.invalidate();
            self.identity = response
                .filter(|b| b.starts_with(&[0x5A, 0x80]))
                .and_then(|b| crate::x5::identity::decode(t, &b[2..]))
                .filter(|i| f.matches(i))
                .map(|_| (f, Instant::now()));
        } else if p == [0x1A, 0x9B] {
            self.ci =
                (self.identity.as_ref().is_some_and(|(found, at)| {
                    *found == f && at.elapsed() < Duration::from_secs(120)
                }) && response.is_some_and(|reply| f.matches_index_reply(reply)))
                .then(Instant::now);
            if self.ci.is_none() {
                self.last = None;
                self.pending = None;
            }
        } else if p.len() == 3 && p[0] == 0x22 && p[1..] == f.block().to_be_bytes() {
            self.last = response
                .filter(|b| {
                    b.len() >= 3
                        && b[0] == 0x62
                        && b[1..3] == p[1..]
                        && f.valid_block(f.block(), &b[3..])
                })
                .map(|b| (b[3..].to_vec(), Instant::now()));
            if let Some(pending) = self.pending.as_mut() {
                pending.verified = pending.feature.target() == f.target()
                    && pending.at.elapsed() < Duration::from_secs(10)
                    && self.last.as_ref().is_some_and(|(b, _)| b == &pending.after);
            }
        }
    }
    pub fn consume(&mut self, p: &mut Permit) -> Result<Vec<u8>> {
        let packet = p.packet()?;
        if !self.identity.as_ref().is_some_and(|(f, at)| {
            f.target() == p.feature.target() && at.elapsed() < Duration::from_secs(120)
        }) || !self
            .ci
            .is_some_and(|at| at.elapsed() < Duration::from_secs(120))
        {
            return Err(refused(
                "Physical connection lacks fresh matching module identity and coding index",
            ));
        }
        match p.kind {
            Kind::Write => {
                if !self
                    .last
                    .as_ref()
                    .is_some_and(|(b, at)| b == &p.before && at.elapsed() < Duration::from_secs(3))
                {
                    return Err(refused(
                        "Coding block changed or its physical read is stale",
                    ));
                }
                self.last = None;
                self.pending = None;
            }
            Kind::Restart => {
                if !self.pending.as_ref().is_some_and(|s| {
                    s.feature == p.feature && s.verified && s.at.elapsed() < Duration::from_secs(10)
                }) || !self
                    .last
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(3))
                {
                    return Err(refused("Module restart requires this operation's acknowledged write and exact fresh read-back"));
                }
                self.pending = None;
                self.last = None;
            }
        }
        p.used = true;
        Ok(packet)
    }
    pub fn complete(&mut self, p: &Permit, response: Option<&[u8]>) {
        let mut expected = vec![0x6E];
        expected.extend(p.feature.block().to_be_bytes());
        match p.kind {
            Kind::Write if response == Some(expected.as_slice()) => {
                self.pending = Some(Pending {
                    feature: p.feature,
                    after: p.after.clone(),
                    at: Instant::now(),
                    verified: false,
                })
            }
            _ => self.invalidate(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cluster() -> Vec<u8> {
        vec![
            5, 0xAD, 10, 4, 128, 15, 0, 50, 10, 30, 10, 30, 0, 0, 0, 20, 0, 15,
        ]
    }
    #[test]
    fn cluster_patch_matches_manufacturer_checksum_probe_and_preserves_every_other_bit() {
        let before = cluster();
        let after = Feature::DigitalSpeed.enabled_bytes(&before).unwrap();
        assert_eq!(&after[..2], &[7, 0xAF]);
        assert_eq!(&before[2..], &after[2..]);
        assert!(Permit::write(Feature::DigitalSpeed, &before, &after).is_ok());
        let mut wrong = after.clone();
        wrong[2] ^= 1;
        wrong[0] ^= 1;
        assert!(Permit::write(Feature::DigitalSpeed, &before, &wrong).is_err());
        assert!(Permit::write(Feature::RemoteTailgateClosing, &before, &after).is_err());
    }
    #[test]
    fn tailgate_only_changes_the_two_remote_close_flags() {
        let before = vec![0x91, 0x23, 0x74, 5, 6, 7, 8, 9, 10, 11];
        let after = Feature::RemoteTailgateClosing
            .enabled_bytes(&before)
            .unwrap();
        assert_eq!(after[0], 0x99);
        assert_eq!(after[2], 0x7C);
        assert!(Permit::write(Feature::RemoteTailgateClosing, &before, &after).is_ok());
        assert!(Permit::write(Feature::RemoteTailgateClosing, &after, &before).is_ok());
        let mut unsafe_after = after.clone();
        unsafe_after[0] ^= 2;
        assert!(Permit::write(Feature::RemoteTailgateClosing, &before, &unsafe_after).is_err());
    }
    #[test]
    fn fresh_identity_index_and_readback_gate_the_one_shot_write_and_restart() {
        let f = Feature::DigitalSpeed;
        let before = cluster();
        let after = f.enabled_bytes(&before).unwrap();
        let mut g = Guard::default();
        let mut p = Permit::write(f, &before, &after).unwrap();
        assert!(g.consume(&mut p).is_err());
        let mut id = vec![0x5A, 0x80];
        id.extend(crate::x5::fixture::service_identity(0x60));
        g.observe(0x60, &[0x1A, 0x80], Some(&id));
        g.observe(0x60, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 3]));
        let mut response = vec![0x62, 0x30, 0];
        response.extend(&before);
        g.observe(0x60, &[0x22, 0x30, 0], Some(&response));
        assert!(g.consume(&mut p).is_ok());
        assert!(g.consume(&mut p).is_err());
        g.complete(&p, Some(&[0x6E, 0x30, 0]));
        let mut restart = Permit::restart(f);
        assert!(g.consume(&mut restart).is_err());
        response.truncate(3);
        response.extend(&after);
        g.observe(0x60, &[0x22, 0x30, 0], Some(&response));
        assert_eq!(g.consume(&mut restart).unwrap(), [0x11, 1]);
        assert!(g.consume(&mut restart).is_err());
    }
    #[test]
    fn expired_capabilities_and_stale_or_invalid_physical_evidence_never_authorize() {
        for case in 0..5 {
            let f = Feature::DigitalSpeed;
            let before = cluster();
            let after = f.enabled_bytes(&before).unwrap();
            let mut g = Guard::default();
            let mut id = vec![0x5A, 0x80];
            id.extend(crate::x5::fixture::service_identity(0x60));
            g.observe(0x60, &[0x1A, 0x80], Some(&id));
            g.observe(0x60, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 3]));
            let mut reply = vec![0x62, 0x30, 0];
            reply.extend(&before);
            g.observe(0x60, &[0x22, 0x30, 0], Some(&reply));
            let mut p = Permit::write(f, &before, &after).unwrap();
            match case {
                0 => p.created = Instant::now() - Duration::from_secs(4),
                1 => g.last.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(4),
                2 => g.ci = Some(Instant::now() - Duration::from_secs(121)),
                3 => g.identity = Some((f, Instant::now() - Duration::from_secs(121))),
                _ => g.observe(0x60, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 4])),
            }
            assert!(g.consume(&mut p).is_err());
        }
    }
}
