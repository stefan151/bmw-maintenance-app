// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline, source-qualified interpretation of already recorded evidence.
//! This module has no transport handle and cannot initiate vehicle operations.
use super::model::{Fault, Session};
use crate::protocol::format_identification;

pub const LIN_REFERENCE: &str = "Reference scan: Autel MaxiSys / DEKRA, BMW N57 DDE, 0049A6 (page 2). Exact ECU/software applicability unconfirmed.";
pub const CIC_REFERENCE: &str = "English translation of CICR fault definition, matched by E-series diagnostic index 10F0. https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/CICR.md#table-forttexte";
pub const DDE_REFERENCE: &str = "English translation of D73N57D0 fault definition, matched by address 12, variant XY and diagnostic index 0010. https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/d73n57d0.md";
const HKL_REFERENCE: &str = "English translation of FORTTEXTE A2C7 in the E70 HKL_70 reference definition, matched to the C13 controller family. The supplied HKL_70.PRG decoded the recorded status 0x64 as present and stored. See X5-VALIDATION.md for provenance.";

fn bytes(text: &str) -> Option<Vec<u8>> {
    if text.len() > 1024 {
        return None;
    }
    text.split_whitespace()
        .map(|b| {
            if b.len() == 2 {
                u8::from_str_radix(b, 16).ok()
            } else {
                None
            }
        })
        .collect()
}

// Apply only to the exact profile and fault bytes replayed through FS_LESEN.
fn annotate_presence(fault: &mut Fault, record: [u8; 3], presence: &str) {
    if fault.status_raw == record[2] && bytes(&fault.raw_record).as_deref() == Some(&record) {
        fault.status = format!("{presence} at scan time (raw status 0x{:02X})", record[2]);
    }
}

pub fn enrich(s: &mut Session) {
    // Seven bytes are a partial identifier. Never manufacture the other ten
    // VIN characters or treat this suffix as a unique/full VIN for comparison.
    let suffixes: std::collections::BTreeSet<String> = s
        .traffic
        .iter()
        .filter(|e| matches!(e.target, 0x12 | 0x40) && e.request == "1A 90")
        .filter_map(|e| bytes(e.response.as_deref()?))
        .filter(|b| b.len() == 9 && b[..2] == [0x5A, 0x90])
        .filter(|b| {
            b[2..]
                .iter()
                .all(|c| (c.is_ascii_uppercase() || c.is_ascii_digit()) && !b"IOQ".contains(c))
        })
        .map(|b| String::from_utf8_lossy(&b[2..]).into_owned())
        .collect();
    if suffixes.len() == 1 {
        s.vin_suffix = suffixes.into_iter().next();
    } else if suffixes.len() > 1 {
        s.vin_suffix = None;
    }
    let previous = std::mem::take(&mut s.identities);
    for m in &mut s.modules {
        if !m.detected {
            continue;
        }
        let raw = s
            .traffic
            .iter()
            .rev()
            .filter(|e| e.target == m.address && e.request == "1A 80")
            .filter_map(|e| bytes(e.response.as_deref()?))
            .find(|b| b.len() > 2 && b[..2] == [0x5A, 0x80]);
        let decoded = if let Some(raw) = &raw {
            super::identity::decode(m.address, &raw[2..])
        } else {
            previous
                .iter()
                .find(|i| i.address == m.address)
                .and_then(|i| bytes(&i.raw_record))
                .and_then(|r| super::identity::decode(m.address, &r))
        };
        let cic = decoded
            .as_ref()
            .is_some_and(|i| i.profile.as_deref() == Some("CICR"));
        let dde = decoded
            .as_ref()
            .is_some_and(|i| i.profile.as_deref() == Some("D73N57D0"));
        let hkl = decoded
            .as_ref()
            .is_some_and(|i| i.coding_index == 0x13 && super::upgrades::hkl_matches(i));
        if let Some(i) = decoded {
            m.identification = Some(super::identity::summary(&i));
            if dde {
                m.name = "DDE".into();
            }
            if cic {
                m.name = "CIC (CICR)".into();
            }
            if i.profile.as_deref() == Some("LMV_84") {
                m.name = "VTG (LMV_84)".into();
            }
            if i.profile.as_deref()==Some("KOMB70") {m.name="KOMBI (KOMB70)".into();}
            s.identities.push(i);
        } else if let Some(raw) = raw {
            m.identification = Some(format_identification(&raw[2..]));
        }
        if m.address == 0x12 {
            s.engine_identification = m.identification.clone();
        }
        for f in m.faults.iter_mut().flatten() {
            if s.mode == "vehicle" && m.address == 0x12 && f.code == "49A6" {
                f.description = "LIN bus communication fault (diesel DDE reference; exact ECU variant unconfirmed)".into();
                f.description_source = LIN_REFERENCE.into();
                f.possible_causes = vec![
                    "If the reference applies: a LIN-connected component may have lost power/ground or communication; the component is not identified by this code alone.".into(),
                    "Possible wiring/connector damage, an open/shorted LIN line, a connected controller fault, or the engine ECU interface. These are hypotheses, not confirmed failures.".into(),
                ];
                f.inspection_steps = vec![
                    "Identify the exact DDE software and obtain its matching fault test plan and wiring diagram.".into(),
                    "Check power supply, grounds, relevant fuses and connectors for that circuit before replacing components. Electrical measurements and LIN waveform checks require the correct wiring information.".into(),
                    "Confirm the affected LIN branch and connected devices using the matched BMW test plan. Do not replace the glow-plug controller, IBS, alternator or DDE based on 49A6 alone; clearing/resetting does not repair a communication fault.".into(),
                ];
                if dde {
                    f.description = "LIN bus communication fault".into();
                    f.description_source = DDE_REFERENCE.into();
                    annotate_presence(f, [0x49, 0xA6, 0x61], "Present and stored");
                }
            } else if s.mode == "vehicle" && hkl && f.code == "A2C7" {
                f.description = "Tailgate close-button illumination: open circuit".into();
                f.description_source = HKL_REFERENCE.into();
                annotate_presence(f, [0xA2, 0xC7, 0x64], "Present and stored");
                f.possible_causes = vec![
                    "An open circuit can come from the lamp or switch assembly, its connector, or the wiring to it.".into(),
                ];
                f.inspection_steps = vec![
                    "Check whether the close button on the inside of the raised tailgate lights when it should. Check the connector and hinge-area wiring if the light is out or intermittent.".into(),
                ];
            } else if s.mode == "vehicle" && cic && matches!(f.code.as_str(), "E1CD" | "E1CF") {
                f.description_source = CIC_REFERENCE.into();
                if f.code == "E1CD" {
                    f.description = "Network wake-up failed after three attempts".into();
                    annotate_presence(f, [0xE1, 0xCD, 0x20], "Stored, inactive");
                    f.possible_causes = vec!["A connected network device may lack power or fail to wake; wiring, optical links or the device itself may need inspection. The code does not identify the failed component.".into()];
                    f.inspection_steps = vec!["Record which iDrive/audio/telephone functions are affected. Check the relevant devices' power supplies, fuses and connectors using the vehicle's wiring information.".into(),"Use a matched MOST/network diagnostic procedure if the fault persists. Preserve the original configuration and fault evidence before changing coding.".into()];
                } else {
                    f.description =
                        "Central network registry differs from the expected configuration".into();
                    annotate_presence(f, [0xE1, 0xCF, 0x20], "Stored, inactive");
                    f.possible_causes = vec!["The current network-device inventory may differ from the saved configuration; missing/offline devices, replacements or earlier configuration changes are possible causes.".into()];
                    f.inspection_steps = vec!["Compare the installed iDrive/network devices with the vehicle's documented equipment and existing coding. Check for an offline or recently replaced device.".into(),"Investigate the network wake-up fault as well. This code alone does not prove that a head-unit flash or an English-language change is required.".into()];
                }
            } else if f
                .description
                .starts_with("No description in local database")
            {
                f.description_source = "Unknown: no matching sourced fault definition is bundled; original code and status retained".into();
            }
        }
        // Historical NRC 78 is an incomplete read, not a transmission DTC.
        if m.faults.is_none()
            && m.error
                .as_deref()
                .is_some_and(|e| e.contains("ECU rejected service 18: Response pending (NRC 78)"))
        {
            m.error = Some("Incomplete fault read: ECU reported response pending (NRC 78). This is a communication status, not a stored fault. This report contains no final reply; a new scan with pending-response handling is required.".into());
        }
    }
    s.notes.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tailgate_illumination_definition_is_scoped_and_preserves_the_record() {
        let mut s = Session::new("vehicle");
        let fault = serde_json::from_value(serde_json::json!({
            "code":"A2C7", "status_raw":100, "status":"Unverified KWP status", "description":"Unknown",
            "description_source":"unknown", "raw_record":"A2 C7 64", "freeze_raw":null,
            "freeze_values":[], "freeze_note":"Unavailable", "possible_causes":[], "inspection_steps":[]
        })).unwrap();
        s.modules.push(super::super::model::Module {
            address: 0x6B, name: "Tailgate".into(), description: "Candidate".into(),
            detected: true, identification: None, faults: Some(vec![fault]), error: None,
            checked_at_ms: None,
        });
        enrich(&mut s);
        assert_eq!(s.modules[0].faults.as_ref().unwrap()[0].description, "Unknown");
        let mut response = vec![0x5A, 0x80];
        response.extend(super::super::fixture::service_identity(0x6B));
        s.traffic.push(crate::transport::readonly::Exchange {
            timestamp_ms: 1, target: 0x6B, request: "1A 80".into(),
            response: Some(crate::transport::readonly::hex(&response)), error: None,
        });
        enrich(&mut s);
        let fault = &s.modules[0].faults.as_ref().unwrap()[0];
        assert!(fault.description.contains("illumination: open circuit"));
        assert!(fault.status.contains("Present and stored"));
        assert_eq!(fault.raw_record, "A2 C7 64");
        assert_eq!(fault.status_raw, 0x64);
    }
    #[test]
    fn cic_descriptions_require_matching_identity_and_keep_raw_fault_evidence() {
        let mut s = Session::new("vehicle");
        let fault:super::super::model::Fault=serde_json::from_value(serde_json::json!({
            "code":"E1CD","status_raw":32,"status":"Unverified KWP status", "description":"No description in local database", "description_source":"unknown", "raw_record":"E1 CD 20", "freeze_raw":null,"freeze_values":[],"freeze_note":"Unavailable", "possible_causes":[],"inspection_steps":[]
        })).unwrap();
        s.modules.push(super::super::model::Module {
            address: 0x63,
            name: "Head unit".into(),
            description: "Candidate".into(),
            detected: true,
            identification: None,
            faults: Some(vec![fault]),
            error: None,
            checked_at_ms: None,
        });
        let mut response = vec![0x5A, 0x80];
        response.extend(super::super::identity::fixture(0x63, 0x10F0, 0x1A, b"UU"));
        s.traffic.push(crate::transport::readonly::Exchange {
            timestamp_ms: 1,
            target: 0x63,
            request: "1A 80".into(),
            response: Some(crate::transport::readonly::hex(&response)),
            error: None,
        });
        enrich(&mut s);
        let f = &s.modules[0].faults.as_ref().unwrap()[0];
        assert!(f.description.contains("wake-up"));
        assert!(f.status.contains("Stored, inactive"));
        assert_eq!(f.raw_record, "E1 CD 20");
        assert_eq!(f.status_raw, 32);
        let first = serde_json::to_value(&s).unwrap();
        enrich(&mut s);
        assert_eq!(first, serde_json::to_value(&s).unwrap());
        s.traffic[0].response = Some("5A 80 01 02 03".into());
        enrich(&mut s);
        assert!(s.identities.is_empty());
    }
    #[test]
    fn diesel_reference_is_scoped_preserves_evidence_and_enriches_old_reports() {
        let mut s = Session::new("vehicle");
        let f: super::super::model::Fault = serde_json::from_value(serde_json::json!({
            "code":"49A6", "status_raw":97, "status":"Raw KWP status 0x61; bit meanings unverified",
            "description":"No description in local database", "description_source":"community",
            "raw_record":"49 A6 61", "freeze_raw":null, "freeze_values":[], "freeze_note":"Unavailable",
            "possible_causes":[], "inspection_steps":[]
        })).unwrap();
        s.modules.push(super::super::model::Module {
            address: 0x12,
            name: "Engine ECU".into(),
            description: "Unconfirmed variant".into(),
            detected: true,
            identification: None,
            faults: Some(vec![f.clone()]),
            error: None,
            checked_at_ms: None,
        });
        enrich(&mut s);
        let first = serde_json::to_value(&s).unwrap();
        enrich(&mut s);
        assert_eq!(first, serde_json::to_value(&s).unwrap());
        let explained = &s.modules[0].faults.as_ref().unwrap()[0];
        assert!(explained.description.contains("LIN bus communication"));
        assert!(explained
            .description_source
            .contains("applicability unconfirmed"));
        assert_eq!(explained.raw_record, "49 A6 61");
        assert_eq!(explained.status_raw, 0x61);
        assert_eq!(explained.status, f.status);
        s.modules[0].address = 0x18;
        s.modules[0].faults = Some(vec![f.clone()]);
        enrich(&mut s);
        assert!(!s.modules[0].faults.as_ref().unwrap()[0]
            .description
            .contains("LIN bus"));
        s.mode = "simulator".into();
        s.modules[0].address = 0x12;
        s.modules[0].faults = Some(vec![f]);
        enrich(&mut s);
        assert!(!s.modules[0].faults.as_ref().unwrap()[0]
            .description
            .contains("LIN bus"));
    }
    #[test]
    fn partial_identifier_and_reference_do_not_invent_a_vin_or_diagnosis() {
        let mut s = Session::new("vehicle");
        s.traffic = vec![crate::transport::readonly::Exchange {
            timestamp_ms: 1,
            target: 0x40,
            request: "1A 90".into(),
            response: Some("5A 90 5A 31 32 33 34 35 36".into()),
            error: None,
        }];
        enrich(&mut s);
        assert_eq!(s.vin_suffix.as_deref(), Some("Z123456"));
        assert!(s.vin.is_none());
        let binary = format_identification(&[0, 1, b'A', b'B']);
        assert!(binary.contains("Binary ECU identification"));
        assert!(binary.contains("00 01 41 42"));
    }
    #[test]
    fn a_current_pending_timeout_keeps_its_actual_reason() {
        let mut s = Session::new("vehicle");
        let timeout = "Incomplete response: ECU reported response pending (NRC 78), fixed 5-second limit expired";
        s.modules.push(super::super::model::Module {
            address: 0x18,
            name: "EGS".into(),
            description: "Transmission".into(),
            detected: true,
            identification: None,
            faults: None,
            error: Some(timeout.into()),
            checked_at_ms: None,
        });
        enrich(&mut s);
        assert_eq!(s.modules[0].error.as_deref(), Some(timeout));
        s.modules[0].error = Some("Identification succeeded; fault memory unavailable: ECU rejected service 18: Response pending (NRC 78)".into());
        enrich(&mut s);
        assert!(s.modules[0]
            .error
            .as_deref()
            .unwrap()
            .contains("Incomplete fault read"));
    }
}
