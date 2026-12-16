// SPDX-License-Identifier: GPL-3.0-or-later
//! UI/workflow fixture only. All extra bytes below are synthetic, not BMW
//! coding values. Never used as defaults or fallbacks by a vehicle transport.
use crate::transport::{sim::SimTransport, Result, Transport, TransportError};
pub struct WorkshopSimulator {
    inner: SimTransport,
    service: bool,
    block: Vec<u8>,
    last_read: Option<(Vec<u8>, std::time::Instant)>,
    save_guard: crate::transport::cic_save::SaveGuard,
    saved_block: Vec<u8>,
    pending_master: Option<Vec<u8>>,
    vtg_guard: crate::transport::vtg_oil::OilGuard,
    vtg_ho: Vec<u8>,
    vtg_lt: Vec<u8>,
    comfort_guard: crate::transport::comfort_coding::Guard,
    cluster_coding: Vec<(u16,Vec<u8>)>,
    hkl_coding: Vec<(u16,Vec<u8>)>,
    fault_clear_guard: super::fault_clear::Guard,
    tailgate_fault: bool,
    battery_guard: super::workshop::Guard,
    battery_history: Vec<u8>,
    saved_cluster_coding: Vec<(u16,Vec<u8>)>,
    saved_hkl_coding: Vec<(u16,Vec<u8>)>,
}
impl Default for WorkshopSimulator {
    fn default() -> Self {
        use crate::transport::comfort_coding::Feature;
        let cluster_coding=synthetic_coding(Feature::DigitalSpeed);
        let hkl_coding=synthetic_coding(Feature::RemoteTailgateClosing);
        Self {
            inner: SimTransport::new(),
            service: false,
            block: (0u8..120).collect(),
            last_read: None,
            save_guard: Default::default(),
            saved_block: (0u8..120).collect(),
            pending_master: None,
            vtg_guard: Default::default(),
            vtg_ho: counter_reply(0x0A,&[4500000,9000000,1000000,2000000,3000,40000,3,4,5,800]),
            vtg_lt: counter_reply(9,&[90000000,180000000,20000000,40000000,60000,180000,9000]),
            comfort_guard:Default::default(),saved_cluster_coding:cluster_coding.clone(),saved_hkl_coding:hkl_coding.clone(),cluster_coding,hkl_coding,
            fault_clear_guard: Default::default(),
            tailgate_fault: true,
            battery_guard: Default::default(),
            battery_history: super::workshop::simulated_history(),
        }
    }
}
impl WorkshopSimulator {
    pub fn parked_service() -> Self {
        let mut s = Self::default();
        s.service = true;
        s.block[crate::transport::cic_language::SLOT] = 6;
        s.block[crate::transport::cic_language::GERMAN_SLOT] = 1;
        s.block[crate::transport::cic_language::GERMAN_MASTER] = 1;
        s.block[22] &= !0x10;
        s.saved_block = s.block.clone();
        s
    }
    /// Synthetic durability model only; never a vehicle command or claim
    /// about physical recovery from a failed CIC save.
    pub fn simulate_power_cycle(&mut self) {
        self.block = self.saved_block.clone();
        self.pending_master = None;
        self.last_read = None;
        self.save_guard.invalidate();
        self.cluster_coding=self.saved_cluster_coding.clone();self.hkl_coding=self.saved_hkl_coding.clone();
        self.comfort_guard=Default::default();
        self.battery_guard=Default::default();
    }
}
impl Transport for WorkshopSimulator {
    fn name(&self) -> &'static str {
        if self.service {"Simulator: synthetic E70/N57 parked workshop fixture"}
        else {"Simulator: E90 plus synthetic workshop modules"}
    }
    fn comfort_coding(&mut self,permit:&mut crate::transport::comfort_coding::Permit)->Result<Vec<u8>> {
        if !self.service{return Err(TransportError::Rejected("Choose the parked E70/N57 simulator".into()));}
        let packet=self.comfort_guard.consume(permit)?;let target=permit.target();
        let reply=match packet.as_slice() {
            [0x2E,hi,lo,data @ ..]=>{
                if target == 0x63 {
                    self.block = data.to_vec();
                    self.last_read = None;
                    self.save_guard.begin_cic_write();
                } else {
                    let id=u16::from_be_bytes([*hi,*lo]);let blocks=if target==0x60 {&mut self.cluster_coding}else{&mut self.hkl_coding};
                    blocks.iter_mut().find(|(b,_)|*b==id).ok_or_else(||TransportError::Rejected("Unknown simulator coding block".into()))?.1=data.to_vec();
                }
                vec![0x6E,*hi,*lo]
            },
            [0x11,1]=>{
                if target==0x60{self.saved_cluster_coding=self.cluster_coding.clone();}else{self.saved_hkl_coding=self.hkl_coding.clone();}
                vec![0x51,1]
            },
            _=>unreachable!("typed comfort capability"),
        };
        self.comfort_guard.complete(permit,Some(&reply));
        if target == 0x63 {
            self.save_guard.record_cic_write(permit, Some(&reply));
        }
        Ok(reply)
    }
    fn request(&mut self, target: u8, p: &[u8]) -> Result<Vec<u8>> {
        let result = self.request_fixture(target, p);
        self.comfort_guard.observe(target, p, result.as_ref().ok().map(Vec::as_slice));
        self.fault_clear_guard.observe(target, p, result.as_ref().ok().map(Vec::as_slice));
        self.battery_guard.observe(target, p, result.as_ref().ok().map(Vec::as_slice));
        result
    }
    fn register_battery(&mut self, permit: &mut super::workshop::Permit) -> Result<Vec<u8>> {
        if !self.service {
            return Err(TransportError::Rejected("Choose the parked E70 simulator".into()));
        }
        self.battery_guard.consume(permit)?;
        super::workshop::simulated_registration(&mut self.battery_history);
        Ok(vec![0x71, 0x30, 0x00])
    }
    fn clear_fault_memory(&mut self, permit: &mut super::fault_clear::Permit) -> Result<Vec<u8>> {
        if !self.service || permit.target() != 0x6b {
            return Err(TransportError::Rejected("Use the parked E70 simulator tailgate fault fixture".into()));
        }
        self.fault_clear_guard.consume(permit)?;
        self.tailgate_fault = false;
        Ok(vec![0x54])
    }
    fn cic_language_write(
        &mut self,
        permit: &mut crate::transport::cic_language::Permit,
    ) -> Result<Vec<u8>> {
        self.fixture_language_write(permit)
    }
    fn cic_language_save(
        &mut self,
        permit: &mut crate::transport::cic_save::SavePermit,
    ) -> Result<Vec<u8>> {
        self.fixture_language_save(permit)
    }
    fn vtg_oil_service(&mut self, permit: &mut crate::transport::vtg_oil::OilPermit) -> Result<Vec<u8>> {
        self.fixture_vtg_service(permit)
    }
    fn disconnect(&mut self) {
        self.inner.disconnect();
    }
}
impl WorkshopSimulator {
    fn request_fixture(&mut self, target: u8, p: &[u8]) -> Result<Vec<u8>> {
        if self.service {
            if let Some(reply)=super::powertrain::simulated_reply(target,p) {return Ok(reply);}
        }
        if self.service && matches!(target, 0x00 | 0x18 | 0x29 | 0x40 | 0x72) {
            if p == [0x1a, 0x80] {
                let mut reply = vec![0x5a, 0x80];
                reply.extend(super::factory::simulated_identity(target).unwrap());
                return Ok(reply);
            }
            if p == [0x18, 2, 0xff, 0xff] { return Ok(vec![0x58, 0]) }
            if p == [0x1a, 0x9b] {
                let coding = super::factory::profile(target).unwrap().coding_index();
                return Ok(vec![0x5a, 0x9b, coding]);
            }
            if let Some(len) = super::factory::body_block_length(target, p) {
                let mut reply = vec![0x62, p[1], p[2]];
                reply.resize(3 + len, 0);
                return Ok(reply);
            }
        }
        if self.service {
            if let Some(reply) = super::factory::simulated_reply(target, p) {
                return Ok(reply);
            }
        }
        if target==0x63&&p==[0x21,0x81] {
            if !self.service {return Ok(vec![0x7F,0x21,0x31]);}
            let mut b=vec![0x61,0x81];b.extend_from_slice(b"SIM HMI 01; SIM SVS 01; SIM TEXT 01");return Ok(b);
        }
        if self.service&&matches!(target,0x60|0x6B) {
            let result=match p {
                [0x1A, 0x80] => {
                    let mut reply = vec![0x5A, 0x80];
                    reply.extend(service_identity(target));
                    Ok(reply)
                }
                [0x1A, 0x9B] if target == 0x6B => Ok(super::upgrades::HKL_INDEX_UNSUPPORTED.to_vec()),
                [0x1A, 0x9B] => Ok(vec![0x5A, 0x9B, 3]),
                [0x18,2,0xFF,0xFF] if target == 0x6b && self.tailgate_fault =>
                    Ok(vec![0x58, 1, 0xA2, 0xC7, 0x64]),
                [0x18,2,0xFF,0xFF]=>Ok(vec![0x58,0]),
                [0x22,hi,lo]=> {
                    let blocks=if target==0x60 {&self.cluster_coding}else{&self.hkl_coding};
                    let id=u16::from_be_bytes([*hi,*lo]);
                    let data=&blocks.iter().find(|(b,_)|*b==id).ok_or_else(||TransportError::Rejected("Unknown fixture block".into()))?.1;
                    let mut b=vec![0x62,*hi,*lo];b.extend(data);Ok(b)
                },
                _=>Ok(vec![0x7F,p.first().copied().unwrap_or(0),0x31]),
            };
            return result;
        }
        if self.service && target == 0x12 {
            if p == super::workshop::BATTERY_READ {
                return Ok(self.battery_history.clone());
            }
            if p == super::workshop::CBS_READ {
                let mut reply = vec![0x62, 0x40, 0x50];
                reply.resize(64, 0);
                reply[3..9].copy_from_slice(&[0x22, 0x23, 6, 11, 0x07, 0xEA]);
                reply[38] = 1;
                return Ok(reply);
            }
            let response = match p {
                [0x1A,0x80] => {
                    let mut b=vec![0x5A,0x80];b.extend(service_identity(0x12));Some(b)
                },
                [0x1A,0x90] => {let mut b=vec![0x5A,0x90];b.extend_from_slice(b"WBA0000000X5000000");Some(b)},
                [0x22,0xF1,0x90] => {let mut b=vec![0x62,0xF1,0x90];b.extend_from_slice(b"WBA0000000X5000000");Some(b)},
                [0x18,2,0xFF,0xFF]=>Some(vec![0x58,0]),
                [1, 0] => Some(vec![0x41, 0, 0, 0x18, 0, 1]),
                [1, 0x20] => Some(vec![0x41, 0x20, 0, 0, 0, 1]),
                [1, 0x40] => Some(vec![0x41, 0x40, 0x40, 0, 0, 0]),
                [1, 0x0C] => Some(vec![0x41, 0x0C, 0, 0]),
                [1, 0x0D] => Some(vec![0x41, 0x0D, 0]),
                [1, 0x42] => Some(vec![0x41, 0x42, 0x36, 0xB0]),
                _ => None,
            };
            if let Some(b) = response {
                self.vtg_guard.observe(target,p,Some(&b));
                return Ok(b);
            }
            if p==super::dpf::PRESSURE {return Ok(vec![0x6C,0x10,0x55,0x55]);}
            if p==super::dpf::SOOT {return Ok(vec![0x6C,0x10,0x06,0]);}
            if p==super::dpf::TEMPERATURE {return Ok(vec![0x6C,0x10,0x09,0xC0]);}
            if p==super::dpf::REGEN {
                let mut b=vec![0x6C,0x10,0,0,0,0,0,0];
                b.extend(500000u32.to_be_bytes());b.extend(36000u32.to_be_bytes());return Ok(b);
            }
        }
        if !matches!(target, 0x19 | 0x63 | 0x00) {
            return self.inner.request(target, p);
        }
        if p == [0x1A, 0x80] {
            let mut b = vec![0x5A, 0x80];
            if matches!(target, 0x19 | 0x63) {
                let mut data = vec![0u8; 29];
                data[..6].copy_from_slice(&[0, 0, 0x09, 0, 0, 1]);
                data[6] = 1;
                data[7] = if target == 0x63 { 0x1A } else { 0 };
                let diagnostic = if target == 0x63 { 0x10F0u16 } else { 0x1230u16 };
                data[8..10].copy_from_slice(&diagnostic.to_be_bytes());
                data[10..12].copy_from_slice(b"ZZ");
                if self.service {data=super::factory::simulated_identity(target).unwrap();}
                b.extend(data);
                self.save_guard.observe(target, p, Some(&b));
                self.vtg_guard.observe(target,p,Some(&b));
                return Ok(b);
            }
            b.extend_from_slice(match target {
                0x63 => b"SYNTHETIC CIC WORKFLOW FIXTURE".as_slice(),
                0x19 => b"SYNTHETIC VTG WORKFLOW FIXTURE".as_slice(),
                _ => b"SYNTHETIC JBE WORKFLOW FIXTURE".as_slice(),
            });
            return Ok(b);
        }
        if p == [0x18, 0x02, 0xFF, 0xFF] {
            return Ok(vec![0x58, 0]);
        }
        if target==0x19&&super::vtg::permitted_read(target,p) {
            if !self.service {return Ok(vec![0x7F,0x22,0x31]);}
            let b=if p==super::vtg::HO {self.vtg_ho.clone()}
                else if p==super::vtg::LT {self.vtg_lt.clone()}
                else {vec![0x62,0x40,0,0x1C,0,0x1C,0]};
            self.vtg_guard.observe(target,p,Some(&b));return Ok(b);
        }
        if !crate::transport::readonly::permitted_for_vehicle(target, p) {
            return Err(TransportError::Rejected(
                "Simulator exposes read-only workshop fixtures".into(),
            ));
        }
        let mut b = p.to_vec();
        b[0] += 0x40;
        if p == [0x1A, 0x9B] {
            b.push(if target == 0x63 { 0x1A } else { 0 });
        } else if p.starts_with(&[0x22, 0x30]) {
            if p[2] == 0 {
                b.extend_from_slice(&self.block);
                self.last_read = Some((self.block.clone(), std::time::Instant::now()));
            } else {
                let length = if self.service { [120, 120, 120, 80, 100][usize::from(p[2])] } else { 120 };
                b.extend((0u8..length).map(|n| n.wrapping_add(p[2])));
            }
        } else {
            b.extend_from_slice(b"SYNTHETIC");
        }
        self.save_guard.observe(target, p, Some(&b));
        Ok(b)
    }
    fn fixture_language_write(
        &mut self,
        permit: &mut crate::transport::cic_language::Permit,
    ) -> Result<Vec<u8>> {
        if !self.service {
            return Err(TransportError::Rejected(
                "Choose the parked language-service simulator to exercise writes".into(),
            ));
        }
        let packet = permit.consume(self.last_read.as_ref())?;
        self.block = packet[3..].to_vec();
        self.last_read = None;
        self.save_guard.invalidate();
        Ok(vec![0x6E, 0x30, 0])
    }
    fn fixture_language_save(
        &mut self,
        permit: &mut crate::transport::cic_save::SavePermit,
    ) -> Result<Vec<u8>> {
        if !self.service {
            return Err(TransportError::Rejected(
                "Choose the parked service simulator".into(),
            ));
        }
        let packet = self.save_guard.consume(permit)?;
        match packet.as_slice() {
            [0x31, 0x62] => self.pending_master = Some(self.block.clone()),
            [0x31, 0x63] => {
                self.saved_block = self.pending_master.take().ok_or_else(|| {
                    TransportError::Rejected("Synthetic master copy missing".into())
                })?
            }
            _ => unreachable!("private save capability"),
        }
        let reply = vec![0x71, packet[1]];
        self.save_guard.complete(permit, Some(&reply));
        Ok(reply)
    }
    fn fixture_vtg_service(&mut self,permit:&mut crate::transport::vtg_oil::OilPermit)->Result<Vec<u8>> {
        if !self.service {return Err(TransportError::Rejected("Choose the parked E70/N57 service simulator".into()));}
        let packet=self.vtg_guard.consume(permit)?;
        let b=match packet.as_slice() {
            [0x31,0x20,0xF0,3]=> {self.vtg_ho=counter_reply(0x0A,&[0;10]);vec![0x71,0x20]},
            [0x11,1]=> vec![0x51],
            _=>unreachable!("private VTG oil-service capability"),
        };
        self.vtg_guard.complete(permit,Some(&b));Ok(b)
    }
}
fn counter_reply(id:u8,values:&[u32])->Vec<u8> {
    let mut b=vec![0x62,0x40,id];for value in values {b.extend(value.to_be_bytes());}b
}
pub(crate) fn service_identity(target:u8)->Vec<u8> {
    let mut data=vec![0u8;29];
    if target==0x12 {
        data[..6].copy_from_slice(&[0,0,0x08,0x51,0x70,0x15]);
        data[7]=2;data[8..10].copy_from_slice(&0x10u16.to_be_bytes());data[10..12].copy_from_slice(b"XY");
    } else if target==0x60 {
        data[..6].copy_from_slice(&[0,0,9,0x23,0x13,0x24]);data[6]=0x12;data[7]=3;
        data[8..10].copy_from_slice(&0x0CF0u16.to_be_bytes());data[10..12].copy_from_slice(b"NS");
    } else if target==0x6B {
        data[..12].copy_from_slice(&[0,0,7,0x31,0x74,0x19,0x10,0x13,0x0D,0x70,b'S',b'Q']);
    } else {
        data[..6].copy_from_slice(&[0,0,0x07,0x63,0x39,0x56]);data[6]=0x10;
        data[8..10].copy_from_slice(&0x1230u16.to_be_bytes());data[10..12].copy_from_slice(b"XB");
    }
    data
}
fn synthetic_coding(f:crate::transport::comfort_coding::Feature)->Vec<(u16,Vec<u8>)> {
    use crate::transport::comfort_coding::Feature;
    f.blocks().iter().map(|(id,len)| {
        let mut data=(0..*len).map(|i|(i as u8).wrapping_add(0x80)).collect::<Vec<_>>();
        if f==Feature::DigitalSpeed&&*id==0x3000 {data[1]&=!2;data[0]=data[1..].iter().fold(0,|a,b|a^b);}
        if f==Feature::RemoteTailgateClosing {
            if *id==0x3000 {data[0]=3;}
            if *id==0x3010 {data[0]&=!8;data[2]&=!8;}
        }
        (*id,data)
    }).collect()
}
