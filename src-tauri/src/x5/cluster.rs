// SPDX-License-Identifier: GPL-3.0-or-later
//! E70-specific KOMB70 reference reads. No gauge actuation or coding writes.
use super::identity::Identity;
pub const DEFINITION_SHA256: &str = "eee7b30207d9b05a7b5e5d8ff1bfacf2a5c7c328b3cebb2da0e31200b8d11aa6";
pub const SOURCE: &str = "Owner-supplied KOMB70.PRG and E70 KMBI_E70.C03 coding definition. BC_DIGITAL_V reports the cluster's digital speed page. The first block is a read-only reference.";
pub const BLOCK_LEN: usize = 18;
pub fn matches(i: &Identity) -> bool {
    i.address == 0x60 && i.part_number == "9231324" && i.hardware_index == 0x12
        && i.coding_index == 3 && i.diagnostic_index == 0x0CF0 && i.variant == "NS"
}
pub fn coding_read(target: u8, p: &[u8]) -> bool { crate::transport::comfort_coding::cluster_read(target,p) }
pub fn digital_speed(bytes: &[u8]) -> Option<bool> {
    // KMBI_E70.C03 BC_DIGITAL_V: block 3000, byte 1, bit 1.
    (bytes.len() == BLOCK_LEN).then(|| bytes[1] & 0x02 != 0)
}
#[cfg(test)]
mod tests {
    use crate::{transport::{Transport,readonly::ReadOnlyTransport},x5::{core::Controller,fixture::WorkshopSimulator,model}};
    use std::sync::{Arc,atomic::AtomicBool};
    #[test]
    fn e70_capture_is_bounded_exportable_and_does_not_write_or_assume_a_setting_bit() {
        let mut c=Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport=Some(ReadOnlyTransport::unpaced(Box::new(WorkshopSimulator::parked_service())));
        c.inspect_module(0x60,true).unwrap();c.session.validate().unwrap();
        assert_eq!(c.session.module_details[0].items.len(),3);
        assert!(c.session.module_details[0].finished);
        assert_eq!(c.session.module_details[0].items[2].request,"22 30 00");
        assert_eq!(c.session.module_details[0].items[2].value.as_deref(),Some("Digital speed page: Disabled (BC_DIGITAL_V)"));
        assert_eq!(c.session.identities[0].profile.as_deref(),Some("KOMB70"));
        assert!(c.session.traffic.iter().all(|e|matches!(e.request.as_str(),"1A 80"|"1A 9B"|"22 30 00")));
        assert!(model::csv(&c.session).contains("Instrument-cluster coding block 3000"));
        assert!(model::text_report(&c.session).contains("BC_DIGITAL_V"));
        assert!(c.inspect_module(0x60,true).is_err());
    }
    #[test]
    fn digital_speed_ignores_other_display_bits_and_requires_the_c03_length() {
        let mut data = [0; super::BLOCK_LEN];
        data[1] = 0xFD;
        assert_eq!(super::digital_speed(&data), Some(false));
        data[1] |= 0x02;
        assert_eq!(super::digital_speed(&data), Some(true));
        assert_eq!(super::digital_speed(&data[..17]), None);
    }
    #[test]
    fn different_cluster_identity_or_index_stops_before_coding_read() {
        struct Wrong {sim:WorkshopSimulator,wrong_ci:bool,calls:Arc<std::sync::Mutex<Vec<Vec<u8>>>>}
        impl Transport for Wrong {
            fn name(&self)->&'static str {"wrong cluster fixture"}
            fn request(&mut self,t:u8,p:&[u8])->crate::transport::Result<Vec<u8>> {
                self.calls.lock().unwrap().push(p.to_vec());let mut b=self.sim.request(t,p)?;
                if p==[0x1A,0x80]&&!self.wrong_ci {b[8]=0xFF;}
                if p==[0x1A,0x9B]&&self.wrong_ci {b[2]=4;}
                Ok(b)
            }
        }
        for wrong_ci in [false,true] {
            let calls=Arc::new(std::sync::Mutex::new(vec![]));let mut c=Controller::new(Arc::new(AtomicBool::new(false)));
            c.transport=Some(ReadOnlyTransport::unpaced(Box::new(Wrong {sim:WorkshopSimulator::parked_service(),wrong_ci,calls:calls.clone()})));
            assert!(c.inspect_module(0x60,true).is_err());
            assert!(!c.session.module_details[0].finished);
            assert_eq!(calls.lock().unwrap().len(),if wrong_ci {2}else{1});
            assert!(!calls.lock().unwrap().iter().any(|p|p==&[0x22,0x30,0]));
            c.session.validate().unwrap();
        }
    }
    #[test]
    fn fixed_full_backup_reads_are_allowed_but_raw_writes_and_unknown_blocks_are_blocked() {
        for p in [vec![0x2E,0x30,0,0],vec![0x31,0x62],vec![0x11,1],vec![0x22,0x30,0x0A],vec![0x21,5]] {
            assert!(!crate::transport::readonly::permitted_for_vehicle(0x60,&p));
        }
        assert!(crate::transport::readonly::permitted_for_vehicle(0x60,&[0x22,0x30,0]));
        for (id,_) in crate::transport::comfort_coding::CLUSTER_BLOCKS {
            let [hi,lo]=id.to_be_bytes();assert!(crate::transport::readonly::permitted_for_vehicle(0x60,&[0x22,hi,lo]));
            assert!(!crate::transport::readonly::permitted_for_vehicle(0x18,&[0x22,hi,lo]));
        }
    }
}
