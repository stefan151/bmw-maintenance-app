// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed reference reads for owner-requested E70 upgrades. No coding or actuation.
use super::{identity::Identity, inspection::Item};
use serde::{Deserialize, Serialize};

pub const HKL_SHA256: &str = "68d1209550fb08993085a9c70a807d1207ea98ad8d2eb4d44e497706c096a871";
pub const HKL_SOURCE: &str = "Owner-supplied HKL_70.PRG and E70 HKL_70.C03/C13 coding definitions. The matched C13 identity supplies the coding index if the separate query is unsupported. Eight fixed block reads report the original coding and remote-closing settings.";
pub(crate) const HKL_INDEX_UNSUPPORTED: [u8; 3] = [0x7F, 0x1A, 0x12];
pub const HKL_BLOCKS: &[(u8, usize)] = &[
    (0x00, 2),
    (0x10, 10),
    (0x20, 32),
    (0x30, 19),
    (0x40, 12),
    (0x50, 3),
    (0x60, 37),
    (0x70, 32),
];
pub fn hkl_matches(i: &Identity) -> bool {
    i.address == 0x6B
        && i.diagnostic_index == 0x0D70
        && (i.coding_index == 0x03
            || (i.coding_index == 0x13
                && i.part_number == "7317419"
                && i.hardware_index == 0x10
                && i.variant == "SQ"))
}
/// Call only after a fresh, matching identity table. HKL C_CI_LESEN can use
/// the index from 1A 80 when the dedicated 1A 9B subfunction is unsupported.
pub(crate) fn hkl_index_matches(ci: u8, reply: &[u8]) -> bool {
    reply == [0x5A, 0x9B, ci] || (ci == 0x13 && reply == HKL_INDEX_UNSUPPORTED)
}
pub fn hkl_read(target: u8, p: &[u8]) -> bool {
    target == 0x6B
        && p.len() == 3
        && p[..2] == [0x22, 0x30]
        && HKL_BLOCKS.iter().any(|(n, _)| *n == p[2])
}
pub fn hkl_block_len(ci: u8, block: u8) -> Option<usize> {
    match (ci, block) {
        (0x13, 0x70) => Some(36),
        (0x03 | 0x13, _) => HKL_BLOCKS.iter().find(|(id, _)| *id == block).map(|(_, len)| *len),
        _ => None,
    }
}
pub fn hkl_layout(ci: u8, block: u8, bytes: &[u8]) -> bool {
    hkl_block_len(ci, block) == Some(bytes.len()) && (block != 0 || bytes.first() == Some(&3))
}
pub fn hkl_remote_closing(bytes: &[u8]) -> Option<bool> {
    // HKL_70.C03/C13: TASTER_FBD byte 0 and SCH_FBD byte 2, bit 3.
    (bytes.len() == 10).then(|| bytes[0] & 0x08 != 0 && bytes[2] & 0x08 != 0)
}
pub fn cic_matches(i: &Identity) -> bool {
    i.address == 0x63 && i.diagnostic_index == 0x10F0 && i.coding_index == 0x1A
}
pub fn cic_read(target: u8, p: &[u8]) -> bool {
    target == 0x63 && p == [0x21, 0x81]
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CicSoftware {
    pub identity: Identity,
    pub version: Item,
}
impl CicSoftware {
    pub fn valid(&self) -> bool {
        cic_matches(&self.identity)
            && self.identity.raw_record.len() <= 3 * 58
            && self.identity.part_number.len() <= 12
            && self.identity.variant.len() <= 2
            && self.identity.source.len() <= 1024
            && self.version.request == "21 81"
            && !self.version.coding_block
            && self.version.valid_limits()
    }
}

#[cfg(test)]
mod tests {
    use super::{hkl_layout, hkl_remote_closing};
    use crate::{
        transport::{readonly::ReadOnlyTransport, Transport},
        x5::{core::Controller, fixture::WorkshopSimulator, model},
    };
    use std::sync::{atomic::AtomicBool, Arc};
    fn controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            WorkshopSimulator::parked_service(),
        )));
        c
    }
    #[test]
    fn tailgate_capture_retains_all_fixed_blocks_but_never_actuates_or_claims_coding_support() {
        let mut c = controller();
        c.inspect_module(0x6B, true).unwrap();
        c.session.validate().unwrap();
        let cap = &c.session.module_details[0];
        assert!(cap.finished);
        assert_eq!(cap.items.len(), 10);
        assert_eq!(c.session.identities[0].coding_index, 0x13);
        assert_eq!(cap.items[1].response.as_deref(), Some("7F 1A 12"));
        assert!(cap.items[1].error.is_none());
        assert!(cap.items[1].value.as_deref().unwrap().contains("from ECU identification"));
        assert_eq!(
            cap.items[3].value.as_deref(),
            Some("Remote tailgate closing: Disabled (TASTER_FBD + SCH_FBD)")
        );
        assert_eq!(cap.items[9].data.as_ref().unwrap().split_whitespace().count(), 36);
        assert_eq!(c.session.identities[0].profile.as_deref(), Some("HKL_70"));
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| e.request.starts_with("1A ") || e.request.starts_with("22 ")));
        assert!(model::csv(&c.session).contains("Tailgate coding block 3070"));
        for p in [
            vec![0x30, 1],
            vec![0x31, 1],
            vec![0x11, 1],
            vec![0x2E, 0x30, 0x10, 0],
            vec![0x22, 0x30, 0x80],
        ] {
            assert!(!crate::transport::readonly::permitted_for_vehicle(0x6B, &p));
        }
    }
    #[test]
    fn hkl_layout_and_remote_flag_distinguish_variants_and_neighbouring_bits() {
        assert!(hkl_layout(0x03, 0x70, &[0; 32]));
        assert!(!hkl_layout(0x13, 0x70, &[0; 32]));
        assert!(hkl_layout(0x13, 0x70, &[0; 36]));
        assert!(hkl_layout(0x13, 0, &[3, 1]));
        assert!(!hkl_layout(0x13, 0, &[0x13, 1]));
        let mut block = [0; 10];
        block[0] = 0x02;
        block[2] = 0x04;
        assert_eq!(hkl_remote_closing(&block), Some(false));
        block[0] |= 0x08;
        assert_eq!(hkl_remote_closing(&block), Some(false));
        block[2] |= 0x08;
        assert_eq!(hkl_remote_closing(&block), Some(true));
        assert_eq!(hkl_remote_closing(&block[..9]), None);
    }
    #[test]
    fn different_tailgate_index_or_block_layout_stops_without_retry() {
        struct Bad {
            inner: WorkshopSimulator,
            index: bool,
        }
        impl Transport for Bad {
            fn name(&self) -> &'static str {
                "mismatched HKL fixture"
            }
            fn request(&mut self, t: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
                let mut b = self.inner.request(t, p)?;
                if p == [0x1A, 0x9B] && self.index {
                    b = vec![0x5A, 0x9B, 0x03];
                }
                if p == [0x22, 0x30, 0] && !self.index {
                    b.push(0);
                }
                Ok(b)
            }
        }
        for index in [true, false] {
            let mut c = controller();
            c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Bad {
                inner: WorkshopSimulator::parked_service(),
                index,
            })));
            assert!(c.inspect_module(0x6B, true).is_err());
            c.session.validate().unwrap();
            assert_eq!(c.session.traffic.len(), if index { 2 } else { 3 });
            assert!(!c.session.module_details[0].finished);
        }
    }
    #[test]
    fn cic_version_is_a_read_only_exportable_reference_and_old_reports_remain_compatible() {
        let mut c = controller();
        c.inspect_cic_software().unwrap();
        c.session.validate().unwrap();
        let info = c.session.cic_software.as_ref().unwrap();
        assert!(info.valid());
        assert_eq!(info.version.request, "21 81");
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| ["1A 80", "21 81"].contains(&e.request.as_str())));
        assert!(model::csv(&c.session).contains("cic_software"));
        assert!(model::text_report(&c.session).contains("21 81"));
        assert!(c.inspect_cic_software().is_err());
        let mut json = serde_json::to_value(&c.session).unwrap();
        json.as_object_mut().unwrap().remove("cic_software");
        serde_json::from_value::<model::Session>(json)
            .unwrap()
            .validate()
            .unwrap();
    }
    #[test]
    fn wrong_cic_identity_never_gets_version_query_and_negative_reply_is_preserved() {
        struct Bad {
            inner: WorkshopSimulator,
            id: bool,
        }
        impl Transport for Bad {
            fn name(&self) -> &'static str {
                "CIC software failure fixture"
            }
            fn request(&mut self, t: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
                if p == [0x21, 0x81] {
                    assert!(!self.id);
                    return Ok(vec![0x7F, 0x21, 0x31]);
                }
                let mut b = self.inner.request(t, p)?;
                if p == [0x1A, 0x80] && self.id {
                    b[9] = 0x1B;
                }
                Ok(b)
            }
        }
        for id in [true, false] {
            let mut c = controller();
            c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Bad {
                inner: WorkshopSimulator::parked_service(),
                id,
            })));
            assert!(c.inspect_cic_software().is_err());
            c.session.validate().unwrap();
            assert_eq!(c.session.traffic.len(), if id { 1 } else { 2 });
            if !id {
                assert_eq!(
                    c.session.cic_software.unwrap().version.response.as_deref(),
                    Some("7F 21 31")
                );
            }
        }
    }
}
