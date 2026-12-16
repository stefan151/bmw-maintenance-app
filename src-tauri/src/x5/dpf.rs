// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed D73N57D0 measurements, reconstructed from the owner's definition.
//! 2C 10 is BMW's measurement-block read in this driver, NOT a general 2C API.
//! The four exact requests below are the entire manufacturer-data surface.
use super::{identity, model::Reading};
use crate::transport::readonly::{hex, now_ms};

pub const SOURCE: &str = "Owner-supplied D73N57D0.PRG SHA256 c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679; MesswerteTab, STATUS_MESSWERTBLOCK_LESEN, STATUS_DIFFERENZDRUCK_CSF and STATUS_REGENERATION_CSF. Static definition verification; real-car channel validation pending.";
pub const PRESSURE: &[u8] = &[0x2C, 0x10, 0x04, 0x24];
pub const SOOT: &[u8] = &[0x2C, 0x10, 0x03, 0xEA];
pub const TEMPERATURE: &[u8] = &[0x2C, 0x10, 0x04, 0x2E];
pub const REGEN: &[u8] = &[
    0x2C, 0x10, 0x04, 0x04, 0x05, 0xAA, 0x03, 0xEE, 0x03, 0xEB, 0x04, 0x08,
];
pub const REQUESTS: &[&[u8]] = &[PRESSURE, SOOT, TEMPERATURE, REGEN];
pub const CHANNELS: &[(&str, &str, &str)] = &[
    ("dpf_pressure", "DPF differential pressure", "kPa"),
    ("dpf_soot", "DPF calculated soot mass", "g"),
    ("dpf_temperature", "Exhaust temperature before DPF", "°C"),
    ("dpf_regen", "DPF regeneration active", ""),
    ("dpf_requested", "DPF regeneration requested", ""),
    ("dpf_blocked", "DPF regeneration blocked", ""),
    (
        "dpf_distance",
        "Distance since successful regeneration",
        "km",
    ),
    (
        "dpf_elapsed",
        "Engine operation since successful regeneration",
        "h",
    ),
];
pub fn matches(i: &identity::Identity) -> bool {
    i.address == 0x12
        && i.part_number == "8517015"
        && i.hardware_index == 0
        && i.coding_index == 2
        && i.diagnostic_index == 0x0010
        && i.variant == "XY"
}
pub fn permitted(target: u8, payload: &[u8]) -> bool {
    target == 0x12 && REQUESTS.contains(&payload)
}
pub fn unavailable(reason: &str) -> Vec<Reading> {
    CHANNELS
        .iter()
        .map(|&(id, label, unit)| Reading {
            id: id.into(),
            label: label.into(),
            unit: unit.into(),
            pid: None,
            value: None,
            raw: None,
            reason: Some(reason.into()),
            timestamp_ms: now_ms(),
        })
        .collect()
}
pub fn decode(request: &[u8], result: Result<Vec<u8>, String>) -> Vec<Reading> {
    let ids: &[usize] = if request == PRESSURE {
        &[0]
    } else if request == SOOT {
        &[1]
    } else if request == TEMPERATURE {
        &[2]
    } else if request == REGEN {
        &[3, 4, 5, 6, 7]
    } else {
        return vec![];
    };
    let mut readings: Vec<_> = ids.iter().map(|&i| unavailable("").remove(i)).collect();
    let value = (|| -> Result<Vec<f64>, String> {
        let b = result?;
        for r in &mut readings {
            r.raw = Some(hex(&b));
        }
        let expected = if request == REGEN { 16 } else { 4 };
        if b.len() != expected || b[..2] != [0x6C, 0x10] {
            return Err(if b.len() == 3 && b[..2] == [0x7F, 0x2C] {
                format!("DDE rejected this measurement (NRC {:02X}: {}); disabled until next scan/reconnect", b[2], crate::protocol::nrc_text(b[2]))
            } else {
                "DPF response length/service/local identifier does not match; no value decoded"
                    .into()
            });
        }
        if request == REGEN {
            // Exact five-field order from STATUS_REGENERATION_CSF. The active
            // flag is bit 1 of the low byte of the four-byte 05AA operation mode.
            // NumRgn 4..6 means requested; undefined codes are not called 'off'.
            if b[2] > 7
                || b[3..7] == [0xFF; 4]
                || b[7] == 0xFF
                || b[8..12] == [0xFF; 4]
                || b[12..16] == [0xFF; 4]
            {
                return Err("Unrecognized/all-ones DPF status data; raw response retained without an on/off interpretation".into());
            }
            Ok(vec![
                f64::from(b[6] & 2 == 2),
                f64::from((4..7).contains(&b[2])),
                f64::from(b[7] > 0),
                u32::from_be_bytes(b[8..12].try_into().unwrap()) as f64 / 1000.,
                u32::from_be_bytes(b[12..16].try_into().unwrap()) as f64 / 3600.,
            ])
        } else {
            let raw = u16::from_be_bytes([b[2], b[3]]);
            if raw == u16::MAX {
                return Err(
                    "All-ones measurement is ambiguous; raw response retained, value unavailable"
                        .into(),
                );
            }
            Ok(vec![if request == PRESSURE {
                (raw as f64 * 0.045777 - 1000.) / 10.
            } else if request == SOOT {
                raw as f64 * 0.015259
            } else {
                raw as f64 * 0.031281 - 50.
            }])
        }
    })();
    match value {
        Ok(values) => {
            for (r, v) in readings.iter_mut().zip(values) {
                r.value = Some(v);
                r.reason = Some(format!(
                    "D73N57D0 · request {} · definition verified; vehicle validation pending",
                    hex(request)
                ));
            }
        }
        Err(e) => {
            for r in &mut readings {
                r.reason = Some(e.clone());
            }
        }
    }
    readings
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn driver_scaling_and_multi_field_status_are_not_generic_obd_formulas() {
        let p = decode(PRESSURE, Ok(vec![0x6C, 0x10, 0x58, 0x00]));
        assert!((p[0].value.unwrap() - 3.1264256).abs() < 0.00001);
        let soot = decode(SOOT, Ok(vec![0x6C, 0x10, 0x04, 0]));
        assert!((soot[0].value.unwrap() - 15.625216).abs() < 0.000001);
        let mut b = vec![0x6C, 0x10, 4, 0, 0, 0, 2, 1];
        b.extend(12000u32.to_be_bytes());
        b.extend(7200u32.to_be_bytes());
        let r = decode(REGEN, Ok(b));
        assert_eq!(
            r.iter().map(|r| r.value.unwrap()).collect::<Vec<_>>(),
            vec![1., 1., 1., 12., 2.]
        );
    }
    #[test]
    fn malformed_or_unrecognized_response_is_never_zero_or_false() {
        for b in [
            vec![0x6C, 0x10],
            vec![0x62, 0x10, 0, 0],
            vec![0x6C, 0x11, 0, 0],
            vec![0x6C, 0x10, 0xFF, 0xFF],
            vec![0x7F, 0x2C, 0x31],
        ] {
            let r = decode(SOOT, Ok(b));
            assert!(r[0].value.is_none());
            assert!(r[0].reason.is_some());
        }
        let mut b = vec![0x6C, 0x10, 0xFF];
        b.extend([0; 13]);
        assert!(decode(REGEN, Ok(b)).iter().all(|r| r.value.is_none()));
        assert!(!permitted(0x12, &[0x2C, 0x10, 0x04, 0x25]));
        assert!(!permitted(0x18, PRESSURE));
    }
}
