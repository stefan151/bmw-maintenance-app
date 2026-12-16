// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed measurement selections replayed against the owner's D73N57D0 and
//! GSB233 definitions. Rust owns acquisition and retains each response.
use super::{core::Controller, factory, identity, model::Reading};
use crate::transport::readonly::{hex, now_ms};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

pub const DDE_SOURCE: &str = "D73N57D0.PRG c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679, MESSWERTETAB and STATUS_MESSWERTBLOCK_LESEN; fixed inline measurement selection verified by offline replay. Vehicle validation pending.";
pub const EGS_SOURCE: &str = "GSB233.PRG a4ff338c786ac883384866e8649760b30809dd565fdd21372882e3d20fdeb5a6, STATUS_* speed/gear/temperature/converter jobs and STATUS_ADAPTIONSWERTE_KPF; offline replay verified. Vehicle validation pending.";
pub(crate) const ENGINE: &[u8] = &[
    0x2C, 0x10, 0x06, 0x72, 0x06, 0x41, 0x07, 0x6D, 0x01, 0xF4, 0x07, 0x09, 0x07, 0x9E, 0x00, 0x2C,
    0x00, 0x2D,
];
pub(crate) const ADAPTATIONS: &[u8] = &[0x22, 0x41, 0x3A];
const EGS_IDS: [u8; 6] = [6, 5, 4, 1, 10, 11];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    #[default]
    Standard,
    Engine,
    ColdDrivetrain,
}
impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Engine => "engine",
            Self::ColdDrivetrain => "cold_drivetrain",
        }
    }
    pub(crate) fn obd(self, pid: u8) -> bool {
        self != Self::ColdDrivetrain || matches!(pid, 0x0C | 0x0D | 0x05)
    }
}

const ENGINE_CHANNELS: &[(&str, &str, &str)] = &[
    ("dde_rail_actual", "Rail pressure actual (DDE)", "bar"),
    ("dde_rail_target", "Rail pressure target (DDE)", "bar"),
    ("dde_charge_actual", "Charge pressure actual (DDE)", "hPa"),
    ("dde_charge_target", "Charge pressure target (DDE)", "hPa"),
    ("dde_air_actual", "Air mass actual (DDE)", "mg/stroke"),
    ("dde_air_target", "Air mass target (DDE)", "mg/stroke"),
    ("dde_egr_command", "EGR command (DDE)", "%"),
    ("dde_egr_error", "EGR reported control deviation", "%"),
];
const EGS_CHANNELS: &[(&str, &str, &str)] = &[
    ("egs_engine_rpm", "Engine speed reported by EGS", "rpm"),
    ("egs_turbine_rpm", "Transmission turbine speed", "rpm"),
    ("egs_output_rpm", "Transmission output speed", "rpm"),
    ("egs_oil_temp", "Transmission oil temperature", "°C"),
    ("egs_gear", "Actual transmission gear", ""),
    ("egs_converter", "Torque-converter clutch state", ""),
];

pub(crate) fn permitted(target: u8, request: &[u8]) -> bool {
    target == 0x12 && request == ENGINE
        || target == 0x18
            && (request == ADAPTATIONS || matches!(request,[0x21,id] if EGS_IDS.contains(id)))
}

fn reading(
    channel: (&str, &str, &str),
    at: u64,
    raw: Option<&str>,
    value: Option<f64>,
    reason: &str,
) -> Reading {
    Reading {
        id: channel.0.into(),
        label: channel.1.into(),
        unit: channel.2.into(),
        pid: None,
        value,
        raw: raw.map(str::to_owned),
        reason: Some(reason.into()),
        timestamp_ms: at,
    }
}

pub(crate) fn decode_engine(result: Result<Vec<u8>, String>, at: u64) -> Vec<Reading> {
    let raw = result.as_ref().ok().map(|b| hex(b));
    let decoded = result.and_then(|b| {
        if b.len()!=16 || b[..2] != [0x6C,0x10] {
            return Err("DDE measurement response header or length differs from the fixed eight-field selection".into());
        }
        let scales = [0.045777,0.045777,0.091554,0.091554,0.024414,0.030518];
        let mut values = Vec::new();
        for (bytes,scale) in b[2..14].chunks_exact(2).zip(scales) {
            let n=u16::from_be_bytes([bytes[0],bytes[1]]);
            if n==u16::MAX { return Err("DDE returned an ambiguous all-ones measurement".into()); }
            values.push(f64::from(n)*scale);
        }
        values.push(f64::from(b[14])*0.392157);
        values.push(f64::from(b[15])*0.781255-100.);
        Ok(values)
    });
    ENGINE_CHANNELS
        .iter()
        .enumerate()
        .map(|(index, &channel)| {
            let (value, reason) = match &decoded {
                Ok(values) => (Some(values[index]), DDE_SOURCE),
                Err(e) => (None, e.as_str()),
            };
            reading(channel, at, raw.as_deref(), value, reason)
        })
        .collect()
}

fn decode_egs(index: usize, result: Result<Vec<u8>, String>, at: u64) -> Reading {
    let raw = result.as_ref().ok().map(|b| hex(b));
    let decoded = result.and_then(|b| {
        if b.len() != 4 || b[..2] != [0x61, EGS_IDS[index]] {
            return Err(
                "EGS measurement header or length differs from the matched factory read".into(),
            );
        }
        let value = match index {
            0..=2 if b[2..] != [0xFF, 0xFF] => f64::from(u16::from_be_bytes([b[2], b[3]])),
            3 => f64::from(i16::from_be_bytes([b[2], b[3]])) - 48.,
            4 if matches!(b[3], 0..=8 | 10) => f64::from(b[3]),
            5 if b[3] <= 2 => f64::from(b[3]),
            _ => return Err("EGS returned an unavailable or unrecognized measurement code".into()),
        };
        if index == 3 && !(-40. ..=210.).contains(&value) {
            return Err("EGS oil temperature is outside the documented measurement range".into());
        }
        Ok(value)
    });
    match decoded {
        Ok(value) => reading(
            EGS_CHANNELS[index],
            at,
            raw.as_deref(),
            Some(value),
            EGS_SOURCE,
        ),
        Err(e) => reading(EGS_CHANNELS[index], at, raw.as_deref(), None, &e),
    }
}

fn sampled_speed_difference(readings: &[Reading]) -> Reading {
    let a = readings.iter().find(|r| r.id == "egs_engine_rpm");
    let b = readings.iter().find(|r| r.id == "egs_turbine_rpm");
    let pair = a
        .zip(b)
        .filter(|(a, b)| a.timestamp_ms.abs_diff(b.timestamp_ms) <= 750);
    let value = pair
        .and_then(|(a, b)| a.value.zip(b.value))
        .map(|(a, b)| a - b);
    let at = pair.map_or_else(now_ms, |(a, b)| a.timestamp_ms.max(b.timestamp_ms));
    reading(("egs_sampled_slip","Engine − turbine speed (sampled)","rpm"),at,None,value,
        "Derived from adjacent EGS reads within 750 ms. Converter state and operating conditions are needed for interpretation. Polling cannot resolve rapid shudder vibration.")
}

#[derive(Default)]
pub(crate) struct State {
    identified: HashMap<u8, Instant>,
    rejected_identities: HashSet<u8>,
    failed: HashSet<(u8, u8)>,
    adaptations_at: Option<Instant>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Adaptations {
    pub at_ms: u64,
    pub raw: String,
    pub readings: Vec<Reading>,
}
impl Adaptations {
    pub fn valid(&self) -> bool {
        if self.raw.len() != 38 {
            return false;
        }
        let Ok(bytes) = self
            .raw
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16))
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        let Ok(expected) = decode_adaptations(&bytes, self.at_ms) else {
            return false;
        };
        self.raw == expected.raw
            && self.readings.len() == 5
            && self.readings.iter().zip(expected.readings).all(|(a, b)| {
                a.id == b.id
                    && a.unit == b.unit
                    && a.value == b.value
                    && a.raw == b.raw
                    && a.timestamp_ms == b.timestamp_ms
            })
    }
}

pub(crate) fn decode_adaptations(b: &[u8], at: u64) -> Result<Adaptations, String> {
    if b.len() != 13 || b[..3] != [0x62, 0x41, 0x3A] {
        return Err(
            "Clutch pressure adaptation response differs from the matched GSB233 layout".into(),
        );
    }
    let raw = hex(b);
    let readings=b[3..].chunks_exact(2).enumerate().map(|(n,bytes)|{
        let id=format!("egs_fill_pressure_{}",(b'a'+n as u8) as char);
        let label=format!("Clutch {} learned filling-pressure correction",(b'A'+n as u8) as char);
        reading((&id,&label,"mbar"),at,Some(&raw),Some(f64::from(i16::from_be_bytes([bytes[0],bytes[1]]))),
            "GSB233 STATUS_ADAPTIONSWERTE_KPF. Learned pressure correction; interpretation requires the matching gearbox procedure.")
    }).collect();
    Ok(Adaptations {
        at_ms: at,
        raw,
        readings,
    })
}

impl Controller {
    fn verify_powertrain_identity(&mut self, target: u8) -> Result<(), String> {
        if self.powertrain.rejected_identities.contains(&target) {
            return Err("Identity verification failed; scan or reconnect before retrying manufacturer measurements".into());
        }
        if self
            .powertrain
            .identified
            .get(&target)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(90))
        {
            return Ok(());
        }
        let raw = match self.checked_request(target, &[0x1A, 0x80]) {
            Ok(raw) => raw,
            Err(e) => {
                self.powertrain.rejected_identities.insert(target);
                return Err(e);
            }
        };
        let valid = raw
            .strip_prefix(&[0x5A, 0x80])
            .and_then(|b| identity::decode(target, b))
            .is_some_and(|i| factory::profile(target).is_some_and(|p| p.matches(&i)));
        if !valid {
            self.powertrain.rejected_identities.insert(target);
            return Err(
                "Fresh ECU identity differs from the reviewed powertrain definition".into(),
            );
        }
        self.powertrain.identified.insert(target, Instant::now());
        Ok(())
    }
    pub(super) fn sample_powertrain(&mut self, preset: Preset) -> Result<Vec<Reading>, String> {
        let targets = if preset == Preset::ColdDrivetrain {
            &[0x12, 0x18][..]
        } else {
            &[0x12][..]
        };
        let mut out = Vec::new();
        for &target in targets {
            let matched = self
                .session
                .identities
                .iter()
                .any(|i| factory::profile(target).is_some_and(|p| p.matches(i)));
            let identity = if matched {
                self.verify_powertrain_identity(target)
            } else {
                Err("Scan and match the supported ECU before manufacturer measurements".into())
            };
            if self.transport.is_none() {
                return Err("Powertrain recording stopped after disconnection".into());
            }
            let count = if target == 0x12 { 1 } else { EGS_IDS.len() };
            for index in 0..count {
                if self.cancel.load(std::sync::atomic::Ordering::Acquire) {
                    return Err("Measurements stopped".into());
                }
                let key = (target, index as u8);
                let result = if let Err(e) = &identity {
                    Err(e.clone())
                } else if self.powertrain.failed.contains(&key) {
                    Err(
                        "Request disabled after an unsuccessful read; scan or reconnect to retry"
                            .into(),
                    )
                } else {
                    let request = if target == 0x12 {
                        ENGINE.to_vec()
                    } else {
                        vec![0x21, EGS_IDS[index]]
                    };
                    self.checked_request(target, &request)
                };
                let values = if target == 0x12 {
                    decode_engine(result, now_ms())
                } else {
                    vec![decode_egs(index, result, now_ms())]
                };
                if matched && values.iter().any(|r| r.value.is_none()) {
                    self.powertrain.failed.insert(key);
                }
                out.extend(values);
                if self.transport.is_none() {
                    return Err("Powertrain recording stopped after disconnection".into());
                }
            }
        }
        if preset == Preset::ColdDrivetrain {
            out.push(sampled_speed_difference(&out));
        }
        Ok(out)
    }
    pub(super) fn read_transmission_adaptations(&mut self) -> Result<(), String> {
        if self
            .powertrain
            .adaptations_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return Err("Allow thirty seconds between adaptation reads".into());
        }
        self.powertrain.adaptations_at = Some(Instant::now());
        self.session.transmission_adaptations = None;
        self.powertrain.identified.remove(&0x18);
        self.verify_powertrain_identity(0x18)?;
        let reply = self.checked_request(0x18, ADAPTATIONS)?;
        self.session.transmission_adaptations = Some(decode_adaptations(&reply, now_ms())?);
        self.sync();
        Ok(())
    }
}

pub(super) fn simulated_reply(target: u8, p: &[u8]) -> Option<Vec<u8>> {
    if target == 0x12 && p == ENGINE {
        let mut b = vec![0x6C, 0x10];
        for value in [7600u16, 7650, 11000, 11050, 17500, 14500] {
            b.extend(value.to_be_bytes());
        }
        b.extend([90, 128]);
        return Some(b);
    }
    if target != 0x18 {
        return None;
    }
    if p == ADAPTATIONS {
        let mut b = vec![0x62, 0x41, 0x3A];
        for value in [35i16, -20, 45, 10, -5] {
            b.extend(value.to_be_bytes());
        }
        return Some(b);
    }
    let [0x21, id] = p else {
        return None;
    };
    let value = match id {
        6 => 1500u16,
        5 => 1460,
        4 => 650,
        1 => 92,
        10 => 5,
        11 => 1,
        _ => return None,
    };
    let mut b = vec![0x61, *id];
    b.extend(value.to_be_bytes());
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        transport::{readonly::ReadOnlyTransport, Transport, TransportError},
        x5::{fixture::WorkshopSimulator, model},
    };
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    };

    fn controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            WorkshopSimulator::parked_service(),
        )));
        c.connection = "connected".into();
        c.session.modules.push(model::Module {
            address: 0x12,
            name: "DDE".into(),
            description: "Synthetic engine".into(),
            detected: true,
            identification: None,
            faults: None,
            error: None,
            checked_at_ms: None,
        });
        for target in [0x12, 0x18] {
            c.session.identities.push(
                identity::decode(target, &factory::simulated_identity(target).unwrap()).unwrap(),
            );
        }
        c.supported.extend([0x0C, 0x0D, 0x05]);
        c
    }
    #[test]
    fn inline_selection_scales_rail_air_charge_and_egr_using_definition_values() {
        let r = decode_engine(Ok(simulated_reply(0x12, ENGINE).unwrap()), 123);
        for (value, expected) in r.iter().zip([
            347.9052, 350.19405, 1007.094, 1011.6717, 427.245, 442.511, 35.29413, 0.00064,
        ]) {
            assert!(
                (value.value.unwrap() - expected).abs() < 0.000001,
                "{} {:?}",
                value.id,
                value.value
            );
            assert_eq!(value.timestamp_ms, 123);
            assert!(value.raw.is_some());
        }
        assert_eq!(r[0].unit, "bar");
        assert_eq!(r[2].unit, "hPa");
        assert_eq!(r[4].unit, "mg/stroke");
    }
    #[test]
    fn incomplete_wrong_or_all_ones_engine_data_has_no_fabricated_values() {
        let good = simulated_reply(0x12, ENGINE).unwrap();
        for length in 0..good.len() {
            assert!(decode_engine(Ok(good[..length].to_vec()), 0)
                .iter()
                .all(|r| r.value.is_none()));
        }
        let mut wrong = good.clone();
        wrong[1] = 0x11;
        assert!(decode_engine(Ok(wrong), 0)
            .iter()
            .all(|r| r.value.is_none()));
        let mut all_ones = good;
        all_ones[2..4].fill(0xFF);
        assert!(decode_engine(Ok(all_ones), 0)
            .iter()
            .all(|r| r.value.is_none()));
        assert!(decode_engine(Err("Read rejected".into()), 0)
            .iter()
            .all(|r| r.value.is_none() && r.raw.is_none()));
    }
    #[test]
    fn gearbox_state_flags_signed_temperature_and_invalid_codes_remain_distinct() {
        assert_eq!(decode_egs(3, Ok(vec![0x61, 1, 0, 92]), 0).value, Some(44.));
        assert_eq!(decode_egs(3, Ok(vec![0x61, 1, 0xFF, 0xFF]), 0).value, None);
        assert_eq!(
            decode_egs(4, Ok(vec![0x61, 10, 0xAF, 5]), 0).value,
            Some(5.)
        );
        assert_eq!(decode_egs(4, Ok(vec![0x61, 10, 0, 10]), 0).value, Some(10.));
        assert_eq!(decode_egs(5, Ok(vec![0x61, 11, 0, 1]), 0).value, Some(1.));
        for index in 0..EGS_IDS.len() {
            assert!(
                decode_egs(index, Ok(vec![0x61, EGS_IDS[index], 0xFF, 0xFF]), 0)
                    .value
                    .is_none()
            );
        }
        assert!(decode_egs(0, Ok(vec![0x61, 5, 0, 0]), 0).value.is_none());
    }
    #[test]
    fn derived_speed_difference_requires_adjacent_valid_acquisitions() {
        let mut r = vec![
            decode_egs(0, Ok(vec![0x61, 6, 5, 220]), 1000),
            decode_egs(1, Ok(vec![0x61, 5, 5, 180]), 1200),
        ];
        assert_eq!(sampled_speed_difference(&r).value, Some(40.));
        r[1].timestamp_ms = 1800;
        assert!(sampled_speed_difference(&r).value.is_none());
        r[1].timestamp_ms = 1100;
        r[1].value = None;
        assert!(sampled_speed_difference(&r).value.is_none());
    }
    #[test]
    fn pressure_adaptations_keep_signed_minus_one_and_imported_evidence_must_match_raw() {
        let mut reply = simulated_reply(0x18, ADAPTATIONS).unwrap();
        reply[3..5].fill(0xFF);
        let mut a = decode_adaptations(&reply, 100).unwrap();
        assert_eq!(a.readings[0].value, Some(-1.));
        assert!(a.valid());
        a.readings[0].value = Some(0.);
        assert!(!a.valid());
        assert!(decode_adaptations(&reply[..12], 100).is_err());
    }
    #[test]
    fn policy_allows_only_fixed_measurement_requests() {
        assert!(!permitted(0x18, ENGINE));
        assert!(!permitted(0x12, &[0x2C, 0x10]));
        assert!(!permitted(0x18, &[0x21, 0xFF]));
        assert!(!permitted(0x18, &[0x31, 0x41, 0x3A]));
        let mut arbitrary = ENGINE.to_vec();
        arbitrary[3] ^= 1;
        assert!(!crate::transport::readonly::permitted_for_vehicle(
            0x12, &arbitrary
        ));
    }
    #[test]
    fn cold_recording_collects_context_and_adaptations_without_service_commands() {
        let mut c = controller();
        let sample = c.sample_with_preset(Preset::ColdDrivetrain).unwrap();
        assert_eq!(sample.readings.len(), 18);
        assert!(sample.readings.iter().all(|r| r.value.is_some()));
        assert!(!sample.readings.iter().any(|r| r.id.starts_with("dpf_")));
        c.read_transmission_adaptations().unwrap();
        assert!(c.session.transmission_adaptations.as_ref().unwrap().valid());
        c.session.symptom_marks.push(model::SymptomMark {
            timestamp_ms: now_ms(),
            kind: model::SymptomKind::Jerk,
        });
        c.sync();
        c.session.validate().unwrap();
        let csv = model::csv(&c.session);
        assert!(csv.contains("EGS 0x18"));
        assert!(csv.contains("user_event"));
        assert!(csv.contains("learned_adaptation"));
        let report: model::Session =
            serde_json::from_slice(&serde_json::to_vec(&c.session).unwrap()).unwrap();
        report.validate().unwrap();
        assert!(model::text_report(&report).contains("not measured line pressure"));
        assert!(c
            .read_transmission_adaptations()
            .unwrap_err()
            .contains("thirty seconds"));
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| !e.request.starts_with("31")
                && !e.request.starts_with("2E")
                && !e.request.starts_with("11")));
    }
    struct RejectEngine {
        inner: WorkshopSimulator,
        calls: Arc<AtomicUsize>,
    }
    impl Transport for RejectEngine {
        fn name(&self) -> &'static str {
            "Rejected measurement test"
        }
        fn request(&mut self, target: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
            if target == 0x12 && p == ENGINE {
                self.calls.fetch_add(1, Ordering::Relaxed);
                return Err(TransportError::Rejected(
                    "Unsupported measurement selection".into(),
                ));
            }
            self.inner.request(target, p)
        }
    }
    #[test]
    fn failed_group_is_disabled_until_rescan_and_missing_profile_sends_no_measurement() {
        let mut c = controller();
        let calls = Arc::new(AtomicUsize::new(0));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(RejectEngine {
            inner: WorkshopSimulator::parked_service(),
            calls: calls.clone(),
        })));
        for _ in 0..2 {
            assert!(c
                .sample_powertrain(Preset::Engine)
                .unwrap()
                .iter()
                .all(|r| r.value.is_none()));
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        c.powertrain = Default::default();
        c.session.identities.clear();
        assert!(c
            .sample_powertrain(Preset::Engine)
            .unwrap()
            .iter()
            .all(|r| r.value.is_none()));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
