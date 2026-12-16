// SPDX-License-Identifier: GPL-3.0-or-later
//! Independent physical-transport identity gate for the new manufacturer reads.
use std::time::{Duration, Instant};
#[derive(Default)]
pub(crate) struct ProfileReads {
    dde: Option<Instant>,
    vtg: Option<Instant>,
    cluster: Option<Instant>,
    cluster_ci: Option<Instant>,
    hkl: Option<(Instant, u8)>,
    hkl_ci: Option<Instant>,
    cic: Option<Instant>,
    factory: crate::x5::factory::Gate,
}
impl ProfileReads {
    pub fn observe(&mut self, target: u8, request: &[u8], response: Option<&[u8]>) {
        self.factory.observe(target, request, response);
        if target==0x6B&&request==[0x1A,0x9B] {
            self.hkl_ci = self.hkl.is_some_and(|(time, ci)| {
                time.elapsed() <= Duration::from_secs(120)
                    && response.is_some_and(|reply| crate::x5::upgrades::hkl_index_matches(ci, reply))
            }).then(Instant::now);
            return;
        }
        if matches!(target,0x6B|0x63)&&request==[0x1A,0x80] {
            let id=response.filter(|b|b.starts_with(&[0x5A,0x80])).and_then(|b|crate::x5::identity::decode(target,&b[2..]));
            if target == 0x6B {
                self.hkl_ci = None;
                self.hkl = id.as_ref().filter(|i| crate::x5::upgrades::hkl_matches(i))
                    .map(|i| (Instant::now(), i.coding_index));
            }
            else {self.cic=id.as_ref().is_some_and(crate::x5::upgrades::cic_matches).then(Instant::now);}
            return;
        }
        if target==0x60 && request==[0x1A,0x9B] {
            self.cluster_ci=(self.cluster.is_some_and(|t|t.elapsed()<=Duration::from_secs(120))
                &&response==Some(&[0x5A,0x9B,3])).then(Instant::now);
            return;
        }
        if target==0x60 && request==[0x1A,0x80] {
            self.cluster_ci=None;
            self.cluster=response.filter(|b|b.starts_with(&[0x5A,0x80]))
                .and_then(|b|crate::x5::identity::decode(target,&b[2..]))
                .is_some_and(|i|crate::x5::cluster::matches(&i)).then(Instant::now);
            return;
        }
        if request != [0x1A, 0x80] || !matches!(target, 0x12 | 0x19) {
            return;
        }
        let matched = response
            .filter(|b| b.starts_with(&[0x5A, 0x80]))
            .and_then(|b| crate::x5::identity::decode(target, &b[2..]))
            .is_some_and(|i| {
                if target == 0x12 {
                    crate::x5::dpf::matches(&i)
                } else {
                    crate::x5::vtg::matches(&i)
                }
            });
        let slot = if target == 0x12 {
            &mut self.dde
        } else {
            &mut self.vtg
        };
        *slot = matched.then(Instant::now);
    }
    pub fn allows(&self, target: u8, request: &[u8]) -> bool {
        if crate::x5::factory::fixed_read(target, request)
            || crate::x5::factory::body_block_length(target, request).is_some() {
            return self.factory.allows(target, request);
        }
        if crate::x5::workshop::is_read(target, request) || crate::x5::powertrain::permitted(target, request) {
            return self.factory.fresh(target);
        }
        if crate::x5::upgrades::hkl_read(target,request) {
            return self.hkl.is_some_and(|(time, _)| time.elapsed() <= Duration::from_secs(120))
                && self.hkl_ci.is_some_and(|time| time.elapsed() <= Duration::from_secs(120));
        }
        if crate::x5::upgrades::cic_read(target,request) {return self.cic.is_some_and(|t|t.elapsed()<=Duration::from_secs(120));}
        if crate::x5::cluster::coding_read(target,request) {
            return self.cluster.is_some_and(|t|t.elapsed()<=Duration::from_secs(120))
                &&self.cluster_ci.is_some_and(|t|t.elapsed()<=Duration::from_secs(120));
        }
        let at = if crate::x5::dpf::permitted(target, request) {
            &self.dde
        } else if crate::x5::vtg::permitted_read(target, request) {
            &self.vtg
        } else {
            return true;
        };
        at.is_some_and(|t| t.elapsed() <= Duration::from_secs(120))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn powertrain_measurements_require_the_independent_exact_identity_gate(){
        let mut gate=ProfileReads::default();
        for target in [0x12,0x18] {
            let request=if target==0x12{crate::x5::powertrain::ENGINE}else{crate::x5::powertrain::ADAPTATIONS};
            assert!(!gate.allows(target,request));let mut reply=vec![0x5A,0x80];
            let mut record=if target==0x12 {
                let mut r=crate::x5::identity::fixture(target,0x0010,2,b"XY");r[..7].copy_from_slice(&[0,0,8,0x51,0x70,0x15,0]);r
            }else{
                let mut r=crate::x5::identity::fixture(target,0x1220,8,b"QO");r[..7].copy_from_slice(&[0,0,7,0x63,0x04,0x61,0x55]);r
            };
            reply.append(&mut record);
            gate.observe(target,&[0x1A,0x80],Some(&reply));assert!(gate.allows(target,request));
            reply[8]^=1;gate.observe(target,&[0x1A,0x80],Some(&reply));assert!(!gate.allows(target,request));
        }
    }
    #[test]
    fn upgrade_reads_need_independent_fresh_identity_and_tailgate_index() {
        let mut g=ProfileReads::default();let hkl=&[0x22,0x30,0x10];let cic=&[0x21,0x81];
        assert!(!g.allows(0x6B,hkl));assert!(!g.allows(0x63,cic));
        let mut b=vec![0x5A,0x80];b.extend(crate::x5::identity::fixture(0x6B,0x0D70,3,b"ZZ"));
        g.observe(0x6B,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));assert!(!g.allows(0x6B,hkl));
        g.observe(0x6B,&[0x1A,0x80],Some(&b));assert!(!g.allows(0x6B,hkl));
        g.observe(0x6B,&[0x1A,0x9B],Some(&[0x7F,0x1A,0x12]));assert!(!g.allows(0x6B,hkl));
        g.observe(0x6B,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));assert!(g.allows(0x6B,hkl));
        g.observe(0x6B,&[0x1A,0x9B],Some(&[0x5A,0x9B,4]));assert!(!g.allows(0x6B,hkl));
        g.observe(0x6B,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));g.hkl=Some((Instant::now()-Duration::from_secs(121), 3));assert!(!g.allows(0x6B,hkl));
        let mut b=vec![0x5A,0x80];b.extend(crate::x5::identity::fixture(0x63,0x10F0,0x1A,b"UU"));
        g.observe(0x63,&[0x1A,0x80],Some(&b));assert!(g.allows(0x63,cic));
        g.cic=Some(Instant::now()-Duration::from_secs(121));assert!(!g.allows(0x63,cic));
        b[9]=0x1B;g.observe(0x63,&[0x1A,0x80],Some(&b));assert!(!g.allows(0x63,cic));
    }
    #[test]
    fn cluster_read_needs_matching_identity_and_independent_coding_index_on_this_connection() {
        let mut g=ProfileReads::default();let p=&[0x22,0x30,0];
        assert!(!g.allows(0x60,p));
        let mut b=vec![0x5A,0x80];let mut id=crate::x5::identity::fixture(0x60,0x0CF0,3,b"NS");
        id[..6].copy_from_slice(&[0,0,9,0x23,0x13,0x24]);id[6]=0x12;b.extend(id);
        g.observe(0x60,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));assert!(!g.allows(0x60,p));
        g.observe(0x60,&[0x1A,0x80],Some(&b));assert!(!g.allows(0x60,p));
        g.observe(0x60,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));assert!(g.allows(0x60,p));
        g.observe(0x60,&[0x1A,0x9B],Some(&[0x5A,0x9B,4]));assert!(!g.allows(0x60,p));
        g.observe(0x60,&[0x1A,0x9B],Some(&[0x5A,0x9B,3]));
        g.cluster_ci=Some(Instant::now()-Duration::from_secs(121));assert!(!g.allows(0x60,p));
    }
    #[test]
    fn c13_tailgate_requires_the_observed_hardware_and_independent_index() {
        let mut gate = ProfileReads::default();
        let mut id = vec![0x5A, 0x80];
        let mut record = crate::x5::identity::fixture(0x6B, 0x0D70, 0x13, b"SQ");
        record[..7].copy_from_slice(&[0, 0, 7, 0x31, 0x74, 0x19, 0x10]);
        id.extend(record);
        gate.observe(0x6B, &[0x1A, 0x80], Some(&id));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 0x03]));
        assert!(!gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 0x13]));
        assert!(gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x7F, 0x1A, 0x31]));
        assert!(!gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x7F, 0x1A, 0x12]));
        assert!(gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        gate.hkl = Some((Instant::now() - Duration::from_secs(121), 0x13));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x7F, 0x1A, 0x12]));
        assert!(!gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        id[8] = 0x11;
        gate.observe(0x6B, &[0x1A, 0x80], Some(&id));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x5A, 0x9B, 0x13]));
        assert!(!gate.allows(0x6B, &[0x22, 0x30, 0x10]));
        gate.observe(0x6B, &[0x1A, 0x9B], Some(&[0x7F, 0x1A, 0x12]));
        assert!(!gate.allows(0x6B, &[0x22, 0x30, 0x10]));
    }
    #[test]
    fn physical_manufacturer_reads_need_a_recent_exact_profile_on_this_connection() {
        let mut g = ProfileReads::default();
        let p = crate::x5::dpf::PRESSURE;
        assert!(!g.allows(0x12, p));
        let mut b = vec![0x5A, 0x80];
        let mut data = crate::x5::identity::fixture(0x12, 0x10, 2, b"XY");
        data[..6].copy_from_slice(&[0, 0, 8, 0x51, 0x70, 0x15]);
        data[6] = 0;
        b.extend(data);
        g.observe(0x12, &[0x1A, 0x80], Some(&b));
        assert!(g.allows(0x12, p));
        g.dde = Some(Instant::now() - Duration::from_secs(121));
        assert!(!g.allows(0x12, p));
        g.observe(0x12, &[0x1A, 0x80], Some(&b));
        b[9] = 3;
        g.observe(0x12, &[0x1A, 0x80], Some(&b));
        assert!(!g.allows(0x12, p));
        assert!(g.allows(0x12, &[0x1A, 0x80]));
        assert!(!g.allows(0x19, crate::x5::vtg::HO));
    }
}
