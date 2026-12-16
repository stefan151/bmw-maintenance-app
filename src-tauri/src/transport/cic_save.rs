// SPDX-License-Identifier: GPL-3.0-or-later
//! Narrow CICR coding finalization; no general routine executor.
//! Factual requests extracted offline from the supplied CICR.PRG, SHA-256
//! d52a4b3e41f33af822ccd017cf1eb6792c98d518719b7ebea620ad9d12a6ea0a.
//! See docs/X5-CIC-SAVE-EVIDENCE.md. The original BMW file is not bundled.
use super::{
    cic_language::{german_preserved, SLOT},
    comfort_coding::{self, Feature},
    Result, TransportError,
};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Master,
    Crc,
}
pub struct SavePermit {
    id: u64,
    stage: Stage,
    blocks: Vec<Vec<u8>>,
    identity: Vec<u8>,
    require_working_write: bool,
    created: Instant,
    used: bool,
}
impl SavePermit {
    pub(crate) fn master(
        original: &[Vec<u8>],
        expected: &[Vec<u8>],
        identity: &[u8],
    ) -> Result<Self> {
        let valid_blocks = original.len() == 5
            && expected.len() == 5
            && original.iter().all(|b| !b.is_empty() && b.len() <= 252)
            && german_preserved(&original[0])
            && german_preserved(&expected[0])
            && original[0][SLOT] == 6
            && matches!(expected[0][SLOT], 2 | 6)
            && original
                .iter()
                .zip(expected)
                .enumerate()
                .all(|(block, (a, b))| {
                    a.len() == b.len()
                        && a.iter()
                            .zip(b)
                            .enumerate()
                            .all(|(offset, (x, y))| (block == 0 && offset == SLOT) || x == y)
                });
        if !valid_blocks
            || !matches!(identity.len(), 29 | 58)
            || identity[7..10] != [0x1A, 0x10, 0xF0]
        {
            return Err(TransportError::Rejected("CIC save requires the exact original German configuration and only its reviewed slot-2 change".into()));
        }
        Ok(Self::new_master(expected, identity, false))
    }
    pub(crate) fn service_history(
        before: &[Vec<u8>],
        after: &[Vec<u8>],
        identity: &[u8],
    ) -> Result<Self> {
        let feature = Feature::CicServiceHistory;
        let valid = |data: &[Vec<u8>]| {
            data.len() == feature.blocks().len()
                && data
                    .iter()
                    .zip(feature.blocks())
                    .all(|(block, (id, _))| feature.valid_block(*id, block))
        };
        if !valid(before)
            || !valid(after)
            || before[1..] != after[1..]
            || !comfort_coding::valid_change(feature, &before[0], &after[0])
            || !crate::x5::identity::decode(feature.target(), identity)
                .is_some_and(|i| feature.matches(&i))
        {
            return Err(TransportError::Rejected("CIC service-history saving requires the exact C1A identity and a change confined to its menu bit".into()));
        }
        Ok(Self::new_master(after, identity, true))
    }
    fn new_master(expected: &[Vec<u8>], identity: &[u8], require_working_write: bool) -> Self {
        Self {
            id: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            stage: Stage::Master,
            blocks: expected.to_vec(),
            identity: identity.to_vec(),
            require_working_write,
            created: Instant::now(),
            used: false,
        }
    }
    pub(crate) fn crc(&self, master_reply: &[u8]) -> Result<Self> {
        if self.stage != Stage::Master
            || !self.used
            || self.created.elapsed() > Duration::from_secs(30)
        {
            return Err(TransportError::Rejected(
                "CRC save requires the preceding one-shot master-copy operation".into(),
            ));
        }
        acknowledged(master_reply)?;
        Ok(Self {
            id: self.id,
            stage: Stage::Crc,
            blocks: self.blocks.clone(),
            identity: self.identity.clone(),
            require_working_write: false,
            created: Instant::now(),
            used: false,
        })
    }
    pub(crate) fn packet(&self) -> Result<Vec<u8>> {
        if self.used || self.created.elapsed() > Duration::from_secs(2) {
            return Err(TransportError::Rejected(
                "CIC save permit is expired or already consumed".into(),
            ));
        }
        Ok(vec![
            0x31,
            match self.stage {
                Stage::Master => 0x62,
                Stage::Crc => 0x63,
            },
        ])
    }
}
/// The supplied jobs check complete frame length, reject negative responses,
/// and require the positive service ID (31 + 40 = 71). They do not decode a
/// routine-result byte, require a reset, or poll a separate completion job.
/// Do not invent a zero-status requirement or call this proof of durability.
pub(crate) fn acknowledged(reply: &[u8]) -> Result<()> {
    if reply.is_empty() || reply.len() > 252 || reply[0] != 0x71 {
        return Err(TransportError::Rejected(format!(
            "CIC save was not positively acknowledged: {}",
            super::readonly::hex(reply)
        )));
    }
    Ok(())
}

/// Independent physical-connection observations. Finalization must match a
/// fresh identity and every captured block on the SAME transport. CRC also
/// requires this transport's positive master-copy reply for the same permit.
#[derive(Default)]
pub(crate) struct SaveGuard {
    identity: Option<(Vec<u8>, Instant)>,
    blocks: [Option<(Vec<u8>, Instant)>; 5],
    master_ack: Option<(u64, Instant)>,
    service_history_write: Option<(Vec<u8>, Instant)>,
}
impl SaveGuard {
    pub(crate) fn invalidate(&mut self) {
        *self = Self::default();
    }
    pub(crate) fn begin_cic_write(&mut self) {
        self.blocks = Default::default();
        self.master_ack = None;
        self.service_history_write = None;
    }
    pub(crate) fn observe(&mut self, target: u8, request: &[u8], reply: Option<&[u8]>) {
        if target != 0x63 {
            return;
        }
        if request == [0x1A, 0x80] {
            let value = reply
                .filter(|b| b.starts_with(&[0x5A, 0x80]) && matches!(b.len(), 31 | 60))
                .map(|b| b[2..].to_vec());
            if self.identity.as_ref().map(|(b, _)| b) != value.as_ref() {
                self.master_ack = None;
                self.service_history_write = None;
            }
            self.identity = value.map(|b| (b, Instant::now()));
        }
        if let [0x22, 0x30, index @ 0..=4] = request {
            self.blocks[*index as usize] = reply
                .filter(|b| b.len() > 3 && b.len() <= 255 && b[..3] == [0x62, 0x30, *index])
                .map(|b| (b[3..].to_vec(), Instant::now()));
        }
    }
    pub(crate) fn record_cic_write(
        &mut self,
        permit: &comfort_coding::Permit,
        reply: Option<&[u8]>,
    ) {
        self.service_history_write = reply
            .and_then(|b| permit.acknowledged_cic_write(b))
            .map(|b| (b.to_vec(), Instant::now()));
    }
    pub(crate) fn consume(&mut self, permit: &mut SavePermit) -> Result<Vec<u8>> {
        let packet = permit.packet()?;
        let fresh = |value: &Option<(Vec<u8>, Instant)>, expected: &[u8]| {
            value
                .as_ref()
                .is_some_and(|(b, at)| b == expected && at.elapsed() <= Duration::from_secs(5))
        };
        if !fresh(&self.identity, &permit.identity)
            || self
                .blocks
                .iter()
                .zip(&permit.blocks)
                .any(|(a, b)| !fresh(a, b))
        {
            return Err(TransportError::Rejected("CIC save requires fresh matching identity and all five coding blocks on this connection".into()));
        }
        if permit.require_working_write
            && !self
                .service_history_write
                .as_ref()
                .is_some_and(|(bytes, at)| {
                    bytes == &permit.blocks[0] && at.elapsed() <= Duration::from_secs(30)
                })
        {
            return Err(TransportError::Rejected("CIC service-history save requires its acknowledged working write on this connection".into()));
        }
        if permit.stage == Stage::Crc
            && !self
                .master_ack
                .as_ref()
                .is_some_and(|(id, at)| *id == permit.id && at.elapsed() <= Duration::from_secs(30))
        {
            return Err(TransportError::Rejected(
                "CRC save cannot precede a positive master-copy reply on this connection".into(),
            ));
        }
        permit.used = true;
        self.master_ack = None;
        self.service_history_write = None;
        Ok(packet)
    }
    pub(crate) fn complete(&mut self, permit: &SavePermit, reply: Option<&[u8]>) {
        if permit.used
            && permit.stage == Stage::Master
            && reply.is_some_and(|b| acknowledged(b).is_ok())
        {
            self.master_ack = Some((permit.id, Instant::now()));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> (Vec<Vec<u8>>, Vec<Vec<u8>>, Vec<u8>) {
        let mut original = vec![vec![0u8; 120]; 5];
        original[0][0x0A] = 1;
        original[0][0x2A] = 1;
        original[0][SLOT] = 6;
        let mut expected = original.clone();
        expected[0][SLOT] = 2;
        let mut identity = vec![0; 29];
        identity[7..10].copy_from_slice(&[0x1A, 0x10, 0xF0]);
        (original, expected, identity)
    }
    fn observe(g: &mut SaveGuard, identity: &[u8], blocks: &[Vec<u8>]) {
        let mut id = vec![0x5A, 0x80];
        id.extend(identity);
        g.observe(0x63, &[0x1A, 0x80], Some(&id));
        for (n, b) in blocks.iter().enumerate() {
            let mut r = vec![0x62, 0x30, n as u8];
            r.extend(b);
            g.observe(0x63, &[0x22, 0x30, n as u8], Some(&r));
        }
    }
    #[test]
    fn only_two_fixed_jobs_in_order_on_the_same_fresh_connection() {
        let (a, b, id) = data();
        let mut g = SaveGuard::default();
        let mut p = SavePermit::master(&a, &b, &id).unwrap();
        assert_eq!(p.packet().unwrap(), [0x31, 0x62]);
        assert!(g.consume(&mut p).is_err());
        observe(&mut g, &id, &b);
        assert_eq!(g.consume(&mut p).unwrap(), [0x31, 0x62]);
        assert!(g.consume(&mut p).is_err());
        assert!(p.crc(&[0x7F, 0x31, 0x22]).is_err());
        let mut crc = p.crc(&[0x71, 0x62]).unwrap();
        assert!(g.consume(&mut crc).is_err());
        g.complete(&p, Some(&[0x71, 0x62]));
        assert_eq!(g.consume(&mut crc).unwrap(), [0x31, 0x63]);
        assert!(g.consume(&mut crc).is_err());
        let mut replay = p.crc(&[0x71, 0x62]).unwrap();
        assert!(g.consume(&mut replay).is_err());
    }
    #[test]
    fn changed_unread_stale_or_foreign_data_and_expired_tokens_cannot_be_saved() {
        let (a, b, id) = data();
        let mut g = SaveGuard::default();
        observe(&mut g, &id, &b);
        let mut p = SavePermit::master(&a, &b, &id).unwrap();
        g.blocks[3].as_mut().unwrap().0[0] ^= 1;
        assert!(g.consume(&mut p).is_err());
        observe(&mut g, &id, &b);
        g.blocks[1].as_mut().unwrap().1 = Instant::now() - Duration::from_secs(6);
        assert!(g.consume(&mut p).is_err());
        observe(&mut g, &id, &b);
        g.identity.as_mut().unwrap().0[0] ^= 1;
        assert!(g.consume(&mut p).is_err());
        observe(&mut g, &id, &b);
        p.created = Instant::now() - Duration::from_secs(3);
        assert!(g.consume(&mut p).is_err());
        let mut other = b.clone();
        other[4][1] = 7;
        assert!(SavePermit::master(&a, &other, &id).is_err());
        other = b.clone();
        other[0][0x2A] = 2;
        assert!(SavePermit::master(&a, &other, &id).is_err());
        assert!(SavePermit::master(&a[..4], &b, &id).is_err());
    }
    #[test]
    fn original_working_state_can_be_committed_for_recovery_but_negative_replies_never_advance() {
        let (a, _, id) = data();
        let mut g = SaveGuard::default();
        observe(&mut g, &id, &a);
        let mut p = SavePermit::master(&a, &a, &id).unwrap();
        g.consume(&mut p).unwrap();
        g.complete(&p, Some(&[0x7F, 0x31, 0x78]));
        let mut crc = p.crc(&[0x71]).unwrap();
        assert!(g.consume(&mut crc).is_err());
        assert!(acknowledged(&[]).is_err());
        assert!(acknowledged(&[0x6E]).is_err());
        assert!(acknowledged(&[0x71]).is_ok());
    }
}
