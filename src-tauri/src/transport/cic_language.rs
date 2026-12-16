// SPDX-License-Identifier: GPL-3.0-or-later
//! One-shot capability for precisely one CIC.C1A language-slot change.
//! It cannot authorize a target, service, block, offset or value supplied by IPC.
use super::{Result, TransportError};
use std::time::{Duration, Instant};
pub const BLOCK_LEN: usize = 120;
pub const SLOT: usize = 0x0B;
pub const GERMAN_SLOT: usize = 0x0A;
pub const GERMAN_MASTER: usize = 0x2A;
pub(crate) fn german_preserved(block: &[u8]) -> bool {
    block.len() == BLOCK_LEN && block[GERMAN_SLOT] == 1 && block[GERMAN_MASTER] == 1
}
pub struct Permit {
    before: Vec<u8>,
    after: Vec<u8>,
    created: Instant,
    used: bool,
}
impl Permit {
    pub(crate) fn new(before: &[u8], after: &[u8]) -> Result<Self> {
        if before.len() != BLOCK_LEN
            || after.len() != BLOCK_LEN
            || !german_preserved(before)
            || !german_preserved(after)
            || !matches!((before[SLOT], after[SLOT]), (6, 2) | (2, 6))
            || before
                .iter()
                .zip(after)
                .enumerate()
                .any(|(n, (a, b))| n != SLOT && a != b)
        {
            return Err(TransportError::Rejected(
                "Only the CIC.C1A slot-2 change with German slot 1 and master preserved is permitted".into(),
            ));
        }
        Ok(Self {
            before: before.to_vec(),
            after: after.to_vec(),
            created: Instant::now(),
            used: false,
        })
    }
    pub(crate) fn packet(&self) -> Result<Vec<u8>> {
        self.check()?;
        let mut p = vec![0x2E, 0x30, 0];
        p.extend_from_slice(&self.after);
        Ok(p)
    }
    fn check(&self) -> Result<()> {
        if self.used || self.created.elapsed() > Duration::from_secs(2) {
            return Err(TransportError::Rejected(
                "CIC language permit is expired or already consumed".into(),
            ));
        }
        Ok(())
    }
    /// Each concrete writer must compare the fresh block read on its own
    /// connection before consuming the capability immediately before TX.
    pub(crate) fn consume(&mut self, last_read: Option<&(Vec<u8>, Instant)>) -> Result<Vec<u8>> {
        self.check()?;
        let (bytes, at) = last_read.ok_or_else(|| {
            TransportError::Rejected("No fresh CIC block read on this transport".into())
        })?;
        if bytes != &self.before || at.elapsed() > Duration::from_secs(2) {
            return Err(TransportError::Rejected(
                "CIC block changed or its read is stale".into(),
            ));
        }
        let p = self.packet()?;
        self.used = true;
        Ok(p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capability_only_allows_one_slot_and_is_consumed_once() {
        let mut a = vec![0; BLOCK_LEN];
        a[GERMAN_SLOT] = 1;
        a[GERMAN_MASTER] = 1;
        a[SLOT] = 6;
        let mut b = a.clone();
        b[SLOT] = 2;
        let mut p = Permit::new(&a, &b).unwrap();
        assert!(p.consume(None).is_err());
        let fresh = (a.clone(), Instant::now());
        let packet = p.consume(Some(&fresh)).unwrap();
        assert_eq!(&packet[..3], &[0x2E, 0x30, 0]);
        assert_eq!(packet.len(), 123);
        assert!(p.consume(Some(&fresh)).is_err());
        b[0] = 1;
        assert!(Permit::new(&a, &b).is_err());
        b[0] = 0;
        b[SLOT] = 3;
        assert!(Permit::new(&a, &b).is_err());
    }
    #[test]
    fn stale_or_different_read_cannot_be_written() {
        let mut a = vec![0; BLOCK_LEN];
        a[GERMAN_SLOT] = 1;
        a[GERMAN_MASTER] = 1;
        a[SLOT] = 6;
        let mut b = a.clone();
        b[SLOT] = 2;
        let mut p = Permit::new(&a, &b).unwrap();
        let stale = (a.clone(), Instant::now() - Duration::from_secs(3));
        assert!(p.consume(Some(&stale)).is_err());
        a[2] = 1;
        assert!(p.consume(Some(&(a, Instant::now()))).is_err());
    }
    #[test]
    fn missing_or_changed_german_settings_cannot_authorize_a_write() {
        let mut a = vec![0; BLOCK_LEN];
        a[GERMAN_SLOT] = 1;
        a[GERMAN_MASTER] = 1;
        a[SLOT] = 6;
        for offset in [GERMAN_SLOT, GERMAN_MASTER] {
            let mut b = a.clone();
            b[SLOT] = 2;
            b[offset] = 2;
            assert!(Permit::new(&a, &b).is_err());
            let mut wrong = a.clone();
            wrong[offset] = 2;
            b[offset] = 2;
            assert!(Permit::new(&wrong, &b).is_err());
        }
    }
}
