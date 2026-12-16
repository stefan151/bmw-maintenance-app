// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only comparison of observed working coding with an exact original.
//! A comparison never authorizes a write or establishes master-domain state.
use super::{identity, inspection::Capture, language::parse_hex};
use crate::transport::cic_language::{german_preserved, SLOT};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    OriginalCodingObserved,
    EnglishCodingObserved,
    OtherCodingObserved,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub block: u16,
    pub offset: usize,
    pub original: Option<u8>,
    pub observed: Option<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Check {
    pub timestamp_ms: u64,
    pub backup_id: String,
    pub backup_sha256: String,
    pub capture_started_at_ms: u64,
    pub state: State,
    pub message: String,
    pub differences: Vec<Difference>,
}
impl Check {
    pub fn valid(&self) -> bool {
        super::model::valid_id(&self.backup_id)
            && self.backup_sha256.len() == 64
            && self.backup_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && self.message.len() <= 2048
            && self.differences.len() <= 5 * 252
            && self.differences.iter().all(|d| {
                (0x3000..=0x3004).contains(&d.block) && d.offset < 252 && d.original != d.observed
            })
            && match self.state {
                State::OriginalCodingObserved => self.differences.is_empty(),
                State::EnglishCodingObserved => self.differences == english_difference(),
                State::OtherCodingObserved => {
                    !self.differences.is_empty() && self.differences != english_difference()
                }
            }
    }
}
fn english_difference() -> Vec<Difference> {
    vec![Difference {
        block: 0x3000,
        offset: SLOT,
        original: Some(6),
        observed: Some(2),
    }]
}

pub(super) fn compare(
    backup_id: &str,
    backup_sha256: &str,
    identity_raw: &str,
    original: &[Vec<u8>],
    capture: &Capture,
) -> Result<Check, String> {
    if !capture.valid() || !capture.finished || capture.address != 0x63 || !capture.coding_requested
    {
        return Err("A fresh, complete CIC coding capture is required; partial or failed reads cannot establish coding state".into());
    }
    if original.len() != 5
        || original.iter().any(|b| b.is_empty() || b.len() > 252)
        || !german_preserved(&original[0])
        || original[0][SLOT] != 6
    {
        return Err(
            "Comparison requires the saved original German pre-English configuration".into(),
        );
    }
    let read = |request: &str| -> Result<Vec<u8>, String> {
        let item = capture
            .items
            .iter()
            .find(|i| i.request == request)
            .ok_or_else(|| format!("Missing CIC evidence for {request}"))?;
        if item.error.is_some() {
            return Err(format!(
                "CIC read {request} failed; coding state is unavailable"
            ));
        }
        let raw = item.response.as_deref().ok_or("Missing raw CIC response")?;
        let request = super::inspection::requests(true)
            .into_iter()
            .find(|r| crate::transport::readonly::hex(&r.payload) == request)
            .ok_or("Unknown capture request")?;
        let decoded = super::inspection::decode(&request, Ok(parse_hex(raw)?));
        if decoded.error.is_some() || decoded.data != item.data {
            return Err(
                "CIC response and decoded capture bytes disagree; comparison refused".into(),
            );
        }
        parse_hex(decoded.data.as_deref().ok_or("Missing CIC bytes")?)
    };
    let live_identity = read("1A 80")?;
    let matched = identity::decode(0x63, &live_identity)
        .is_some_and(|i| i.profile.as_deref() == Some("CICR") && i.coding_index == 0x1A);
    if !matched || live_identity != parse_hex(identity_raw)? {
        return Err(
            "Live CIC identity does not match the selected original backup; comparison refused"
                .into(),
        );
    }
    let mut differences = Vec::new();
    for n in 0..5 {
        let observed = read(&format!("22 30 0{n}"))?;
        let original = &original[n];
        if observed.len() != original.len() {
            return Err(format!("CIC block {:04X} length differs from the original backup; comparison is incomplete", 0x3000 + n));
        }
        for offset in 0..original.len().max(observed.len()) {
            let (a, b) = (original.get(offset).copied(), observed.get(offset).copied());
            if a != b {
                differences.push(Difference {
                    block: 0x3000 + n as u16,
                    offset,
                    original: a,
                    observed: b,
                });
            }
        }
    }
    let (state, message) = if differences.is_empty() {
        (State::OriginalCodingObserved, "All five captured blocks match the original backup; the French slot value 06 is present. English coding is absent from this working-data read.")
    } else if differences == english_difference() {
        (State::EnglishCodingObserved, "The English slot value 02 is present; all other captured bytes match the original German backup. This read does not establish menu availability or protected master-memory contents.")
    } else {
        (State::OtherCodingObserved, "Captured coding differs beyond the proposed English slot change. Preserve these differences; no automatic restore or permanent save is permitted by this comparison.")
    };
    let result = Check {
        timestamp_ms: crate::transport::readonly::now_ms(),
        backup_id: backup_id.into(),
        backup_sha256: backup_sha256.into(),
        capture_started_at_ms: capture.started_at_ms,
        state,
        message: format!("{message} Read-only comparison; no coding, commit, reset or flash sent."),
        differences,
    };
    if !result.valid() {
        return Err("Invalid comparison evidence".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        transport::{readonly::hex, Transport},
        x5::{fixture::WorkshopSimulator, inspection},
    };

    fn fixture() -> (Vec<Vec<u8>>, String, Capture) {
        let mut sim = WorkshopSimulator::parked_service();
        let mut capture = Capture::new(0x63, true);
        for r in inspection::requests(true) {
            let response = sim.request(0x63, &r.payload);
            capture.items.push(inspection::decode(&r, response));
        }
        capture.finished = true;
        let blocks = capture
            .items
            .iter()
            .filter(|i| i.coding_block)
            .map(|i| parse_hex(i.data.as_deref().unwrap()).unwrap())
            .collect();
        let identity = capture.items[0].data.clone().unwrap();
        (blocks, identity, capture)
    }
    fn change(capture: &mut Capture, request: &str, f: impl FnOnce(&mut Vec<u8>)) {
        let r = inspection::requests(true)
            .into_iter()
            .find(|r| hex(&r.payload) == request)
            .unwrap();
        let item = capture
            .items
            .iter_mut()
            .find(|i| i.request == request)
            .unwrap();
        let mut raw = parse_hex(item.response.as_deref().unwrap()).unwrap();
        f(&mut raw);
        *item = inspection::decode(&r, Ok(raw));
    }
    fn check(blocks: &[Vec<u8>], identity: &str, capture: &Capture) -> Result<Check, String> {
        compare("123-1", &"a".repeat(64), identity, blocks, capture)
    }
    #[test]
    fn original_english_and_unrelated_changes_are_distinguished_without_claiming_master_state() {
        let (blocks, identity, mut capture) = fixture();
        let original = check(&blocks, &identity, &capture).unwrap();
        assert_eq!(original.state, State::OriginalCodingObserved);
        assert!(original.differences.is_empty());
        change(&mut capture, "22 30 00", |b| b[3 + SLOT] = 2);
        let english = check(&blocks, &identity, &capture).unwrap();
        assert_eq!(english.state, State::EnglishCodingObserved);
        assert_eq!(english.differences, english_difference());
        assert!(english.message.contains("does not establish"));
        change(&mut capture, "22 30 00", |b| {
            b[3 + crate::transport::cic_language::GERMAN_MASTER] = 2
        });
        let other = check(&blocks, &identity, &capture).unwrap();
        assert_eq!(other.state, State::OtherCodingObserved);
        assert_eq!(other.differences.len(), 2);
        assert!(other
            .message
            .contains("no automatic restore or permanent save"));
    }
    #[test]
    fn failed_partial_short_or_inconsistent_captures_and_other_identities_cannot_pass() {
        let (blocks, identity, capture) = fixture();
        let mut partial = capture.clone();
        partial.finished = false;
        assert!(check(&blocks, &identity, &partial).is_err());
        let mut failed = capture.clone();
        failed.items[10].error = Some("USB lost".into());
        assert!(check(&blocks, &identity, &failed).is_err());
        let mut short = capture.clone();
        change(&mut short, "22 30 00", |b| {
            b.pop();
        });
        assert!(check(&blocks, &identity, &short)
            .unwrap_err()
            .contains("length"));
        let mut inconsistent = capture.clone();
        inconsistent.items[9].data = Some("00".into());
        assert!(check(&blocks, &identity, &inconsistent)
            .unwrap_err()
            .contains("disagree"));
        let mut different = capture.clone();
        change(&mut different, "1A 80", |b| b[2 + 10] = b'Y');
        assert!(check(&blocks, &identity, &different)
            .unwrap_err()
            .contains("identity"));
    }
    #[test]
    fn imported_checks_retain_evidence_but_reject_invalid_status_and_record_sizes() {
        let (blocks, identity, capture) = fixture();
        let mut c = check(&blocks, &identity, &capture).unwrap();
        let round_trip: Check = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert!(round_trip.valid());
        c.state = State::EnglishCodingObserved;
        assert!(!c.valid());
        c.differences = english_difference();
        assert!(c.valid());
        c.backup_id = "../backup".into();
        assert!(!c.valid());
        c.backup_id = "123-1".into();
        c.differences[0].offset = 300;
        assert!(!c.valid());
    }
}
