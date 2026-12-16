// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed, read-only E-series module capture; no caller-supplied request bytes.
//! Sources: docs/X5-MODULE-PROFILES.md. These requests do not establish that
//! any coding write, calibration or oil-service procedure is implemented.
use crate::transport::{
    readonly::{hex, now_ms},
    Result,
};
use serde::{Deserialize, Serialize};

pub struct Request {
    pub label: &'static str,
    pub payload: Vec<u8>,
    pub coding_block: bool,
}
pub fn requests(coding: bool) -> Vec<Request> {
    let mut out = vec![];
    for (label, payload) in [
        ("ECU identification", vec![0x1A, 0x80]),
        ("Coding index", vec![0x1A, 0x9B]),
        ("Manufacturer hardware identification", vec![0x1A, 0x91]),
        ("Physical hardware identification", vec![0x1A, 0x87]),
        ("Supplier serial number", vec![0x1A, 0x89]),
        ("Hardware reference", vec![0x22, 0x25, 0x02]),
        ("Program reference", vec![0x22, 0x25, 0x03]),
        ("Data reference", vec![0x22, 0x25, 0x04]),
        ("Coding change index", vec![0x22, 0x3F, 0xFF]),
    ] {
        out.push(Request {
            label,
            payload,
            coding_block: false,
        });
    }
    if coding {
        for (id, label) in [
            (0, "Coding block 3000"),
            (1, "Coding block 3001"),
            (2, "Coding block 3002"),
            (3, "Coding block 3003"),
            (4, "Coding block 3004"),
        ] {
            out.push(Request {
                label,
                payload: vec![0x22, 0x30, id],
                coding_block: true,
            });
        }
    }
    out
}
pub fn requests_for(address: u8, coding: bool) -> Vec<Request> {
    if !super::factory::body_blocks(address).is_empty() {
        let mut plan = vec![
            Request { label: "ECU identification", payload: vec![0x1a, 0x80], coding_block: false },
            Request { label: "Coding index", payload: vec![0x1a, 0x9b], coding_block: false },
        ];
        if coding {
            plan.extend(super::factory::body_blocks(address).iter().map(|(id, _)| {
                let [hi, lo] = id.to_be_bytes();
                Request { label: "Body module coding block", payload: vec![0x22, hi, lo], coding_block: true }
            }));
        }
        return plan;
    }
    if !matches!(address,0x60|0x6B) { return requests(coding); }
    let mut out = vec![
        Request {label:"ECU identification",payload:vec![0x1A,0x80],coding_block:false},
        Request {label:"Coding index",payload:vec![0x1A,0x9B],coding_block:false},
    ];
    if coding&&address==0x60 {out.push(Request {label:"Instrument-cluster coding block 3000",payload:vec![0x22,0x30,0],coding_block:true});}
    if coding&&address==0x6B {
        for (id,label) in [(0,"Tailgate coding block 3000"),(0x10,"Tailgate coding block 3010"),(0x20,"Tailgate coding block 3020"),(0x30,"Tailgate coding block 3030"),(0x40,"Tailgate coding block 3040"),(0x50,"Tailgate coding block 3050"),(0x60,"Tailgate coding block 3060"),(0x70,"Tailgate coding block 3070")] {
            out.push(Request {label,payload:vec![0x22,0x30,id],coding_block:true});
        }
    }
    out
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub label: String,
    pub request: String,
    pub response: Option<String>,
    pub data: Option<String>,
    pub value: Option<String>,
    pub error: Option<String>,
    pub timestamp_ms: u64,
    pub coding_block: bool,
}
impl Item {
    pub fn valid_limits(&self)->bool {self.label.len()<=200&&self.value.as_ref().is_none_or(|s|s.len()<=1024)&&self.error.as_ref().is_none_or(|s|s.len()<=2048)&&self.response.as_ref().is_none_or(|s|s.len()<=3*255)&&self.data.as_ref().is_none_or(|s|s.len()<=3*255)}
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capture {
    pub address: u8,
    pub started_at_ms: u64,
    pub coding_requested: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_cluster: bool,
    pub finished: bool,
    pub stop_reason: Option<String>,
    pub note: String,
    pub items: Vec<Item>,
}
impl Capture {
    pub fn new(address: u8, coding: bool) -> Self {
        let mut capture=Self { address, started_at_ms: now_ms(), coding_requested: coding, full_cluster: false, finished: false,
            stop_reason: None, items: vec![],
            note: "Read-only evidence capture. Unsupported fields stay unavailable. Coding blocks 3000–3004 are a fixed reference set, not a verified complete backup or permission to write. Module-specific interpretation and service procedures must match the returned identity.".into() };
        if address==0x60 {capture.note=super::cluster::SOURCE.into();}
        if address==0x6B {capture.note=super::upgrades::HKL_SOURCE.into();}
        if !super::factory::body_blocks(address).is_empty() {
            capture.note = "Read-only factory coding regions for the exact matched body module".into();
        }
        capture
    }
    pub fn plan(&self) -> Vec<Request> {
        let mut requests = requests_for(self.address, self.coding_requested);
        if self.full_cluster {
            for (block, _) in &crate::transport::comfort_coding::CLUSTER_BLOCKS[1..] {
                let [hi, lo] = block.to_be_bytes();
                requests.push(Request {
                    label: "Instrument-cluster coding block",
                    payload: vec![0x22, hi, lo],
                    coding_block: true,
                });
            }
        }
        requests
    }
    pub fn valid(&self) -> bool {
        if !matches!(self.address, 0x00 | 0x19 | 0x40 | 0x60 | 0x63 | 0x6B | 0x72) || (self.coding_requested && self.address == 0x19) {
            return false;
        }
        if self.full_cluster && (self.address != 0x60 || !self.coding_requested) {
            return false;
        }
        let plan = self.plan();
        self.items.len() <= plan.len()
            && self.items.iter().zip(plan.iter()).all(|(i, r)| {
                i.request == hex(&r.payload)
                    && i.coding_block == r.coding_block
                    && i.label.len() <= 200
                    && i.value.as_ref().is_none_or(|s| s.len() <= 1024)
                    && i.error.as_ref().is_none_or(|s| s.len() <= 2048)
                    && i.response.as_ref().is_none_or(|s| s.len() <= 3 * 255)
                    && i.data.as_ref().is_none_or(|s| s.len() <= 3 * 255)
            })
            && (!self.finished || (self.items.len() == plan.len() && self.stop_reason.is_none()))
    }
}
pub fn decode(request: &Request, response: Result<Vec<u8>>) -> Item {
    let mut item = Item {
        label: request.label.into(),
        request: hex(&request.payload),
        response: None,
        data: None,
        value: None,
        error: None,
        timestamp_ms: now_ms(),
        coding_block: request.coding_block,
    };
    match response {
        Err(e) => item.error = Some(e.to_string()),
        Ok(bytes) => {
            item.response = Some(hex(&bytes));
            let mut expected = request.payload.clone();
            expected[0] += 0x40;
            if bytes.first() == Some(&0x7F) {
                item.error = Some(if bytes.len() == 3 && bytes[1] == request.payload[0] {
                    format!("ECU response NRC {:02X}: {}. This field is unavailable; no write or retry performed.", bytes[2], crate::protocol::nrc_text(bytes[2]))
                } else {
                    "Malformed or unrelated negative response".into()
                });
            } else if bytes.len() <= expected.len()
                || bytes.len() > 255
                || !bytes.starts_with(&expected)
            {
                item.error = Some(
                    "Response header/identifier or length does not match the requested field"
                        .into(),
                );
            } else {
                let data = &bytes[expected.len()..];
                item.data = Some(hex(data));
                item.value = Some(if request.payload == [0x1A, 0x9B] && data.len() == 1 {
                    format!("0x{:02X} (decimal {})", data[0], data[0])
                } else if !request.coding_block && data.iter().all(|b| (0x20..=0x7e).contains(b)) {
                    String::from_utf8_lossy(data).to_string()
                } else {
                    format!("{} bytes · {}", data.len(), hex(data))
                });
            }
        }
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captures_reject_wrong_identifiers_and_keep_exact_evidence() {
        let request = &requests(false)[1];
        let ok = decode(request, Ok(vec![0x5A, 0x9B, 0x1A]));
        assert_eq!(ok.value.as_deref(), Some("0x1A (decimal 26)"));
        assert_eq!(ok.response.as_deref(), Some("5A 9B 1A"));
        for b in [
            vec![0x5A, 0x91, 0x1A],
            vec![0x5A, 0x9B],
            vec![0x7F, 0x22, 0x12],
            vec![],
        ] {
            let bad = decode(request, Ok(b));
            assert!(bad.error.is_some());
            assert!(bad.data.is_none());
        }
    }
    #[test]
    fn fixed_plans_fit_both_transport_boundaries() {
        for address in [0x19, 0x63] {
            for r in requests(address == 0x63) {
                assert!(crate::transport::readonly::permitted_for_vehicle(
                    address, &r.payload
                ));
                assert!(
                    !crate::transport::readonly::permitted_for_vehicle(0x18, &r.payload)
                        || r.payload == [0x1A, 0x80]
                );
            }
        }
        assert!(!crate::transport::readonly::permitted_for_vehicle(
            0x19,
            &[0x22, 0x30, 0]
        ));
        assert!(!crate::transport::readonly::permitted_for_vehicle(
            0x63,
            &[0x22, 0x30, 5]
        ));
        assert!(!crate::transport::readonly::permitted_for_vehicle(
            0x63,
            &[0x2E, 0x30, 0, 1]
        ));
    }
    #[test]
    fn imported_captures_are_bounded_and_cannot_supply_requests() {
        let mut c = Capture::new(0x63, false);
        assert!(c.valid());
        c.finished = true;
        assert!(!c.valid());
        c.finished = false;
        let r = requests(false).remove(0);
        c.items.push(decode(&r, Ok(vec![0x5A, 0x80, 0])));
        assert!(c.valid());
        c.items[0].request = "2E 30 00".into();
        assert!(!c.valid());
    }
}
