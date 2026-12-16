// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    data::freeze::FreezeItem,
    transport::readonly::{now_ms, Exchange},
};
use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 2;
pub const MAX_SAMPLES: usize = 1200;
pub const MAX_REPORT_BYTES: u64 = 16 * 1024 * 1024;
fn iso(ms: u64) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_else(|| format!("Invalid timestamp ({ms})"))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fault {
    pub code: String,
    pub status_raw: u8,
    pub status: String,
    pub description: String,
    pub description_source: String,
    pub raw_record: String,
    pub freeze_raw: Option<String>,
    pub freeze_values: Vec<FreezeItem>,
    pub freeze_note: String,
    pub possible_causes: Vec<String>,
    pub inspection_steps: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Module {
    pub address: u8,
    pub name: String,
    pub description: String,
    pub detected: bool,
    pub identification: Option<String>,
    pub faults: Option<Vec<Fault>>,
    pub error: Option<String>,
    pub checked_at_ms: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reading {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub pid: Option<u8>,
    pub value: Option<f64>,
    pub raw: Option<String>,
    pub reason: Option<String>,
    pub timestamp_ms: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub timestamp_ms: u64,
    pub readings: Vec<Reading>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymptomKind { Jerk, Smooth }
impl SymptomKind {
    pub fn label(self) -> &'static str {
        match self { Self::Jerk => "Jerking reported by user", Self::Smooth => "Smooth operation reported by user" }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SymptomMark {
    pub timestamp_ms: u64,
    pub kind: SymptomKind,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub schema: u32,
    pub id: String,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub mode: String,
    pub requested_vehicle: String,
    pub vin: Option<String>,
    #[serde(default)]
    pub vin_suffix: Option<String>,
    #[serde(default)]
    pub detected_chassis: Option<String>,
    #[serde(default)]
    pub engine_identification: Option<String>,
    pub identification_note: String,
    pub modules: Vec<Module>,
    #[serde(default)]
    pub identities: Vec<super::identity::Identity>,
    #[serde(default)]
    pub language_actions: Vec<super::language::Action>,
    #[serde(default)]
    pub language_checks: Vec<super::persistence::Check>,
    #[serde(default)]
    pub module_details: Vec<super::inspection::Capture>,
    #[serde(default)]
    pub cic_software: Option<super::upgrades::CicSoftware>,
    #[serde(default)]
    pub vtg_status: Option<super::vtg::Capture>,
    #[serde(default)]
    pub vtg_actions: Vec<super::vtg::Action>,
    #[serde(default)]
    pub coding_actions: Vec<super::coding::Action>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub factory_reads: Vec<super::factory::Capture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fault_clear_actions: Vec<super::fault_clear::Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workshop: Option<super::workshop::Capture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub battery_actions: Vec<super::workshop::Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transmission_adaptations: Option<super::powertrain::Adaptations>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symptom_marks: Vec<SymptomMark>,
    pub samples: Vec<Sample>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub archived_samples: u64,
    pub traffic: Vec<Exchange>,
    pub notes: Vec<String>,
}
impl Session {
    pub fn new(mode: &str) -> Self {
        let now = now_ms();
        Self {
            schema: SCHEMA,
            id: format!("{now}-{}", std::process::id()),
            started_at_ms: now,
            updated_at_ms: now,
            mode: mode.into(),
            requested_vehicle: "BMW X5 xDrive30d · 2012 · E70 LCI (owner supplied)".into(),
            vin: None,
            vin_suffix: None,
            detected_chassis: None,
            engine_identification: None,
            identification_note:
                "Chassis, engine and ECU software variant have not been confirmed by the vehicle."
                    .into(),
            modules: vec![],
            identities: vec![],
            language_actions: vec![],
            language_checks: vec![],
            module_details: vec![],
            cic_software: None,
            vtg_status: None,
            vtg_actions: vec![],
            coding_actions: vec![],
            factory_reads: vec![],
            fault_clear_actions: vec![],
            workshop: None,
            battery_actions: vec![],
            transmission_adaptations: None,
            symptom_marks: vec![],
            samples: vec![],
            archived_samples: 0,
            traffic: vec![],
            notes: vec![],
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.transmission_adaptations.as_ref().is_some_and(|a| !a.valid())
            || self.symptom_marks.len() > 128
            || self.symptom_marks.iter().any(|m| m.timestamp_ms < self.started_at_ms || m.timestamp_ms > self.updated_at_ms) {
            return Err("Invalid powertrain recording evidence".into());
        }
        if self.cic_software.as_ref().is_some_and(|c|!c.valid()){return Err("Invalid CIC software reference".into());}
        if !matches!(self.schema, 1 | SCHEMA) {
            return Err("Unsupported report schema".into());
        }
        if !valid_id(&self.id) {
            return Err("Invalid session identifier".into());
        }
        if !["vehicle", "simulator"].contains(&self.mode.as_str()) {
            return Err("Invalid report provenance".into());
        }
        if self.vtg_status.as_ref().is_some_and(|s|!s.valid())
            || self.vtg_actions.len()>32 || self.vtg_actions.iter().any(|a|!a.valid()) {
            return Err("Invalid VTG service evidence".into());
        }
        if self.coding_actions.len()>32||self.coding_actions.iter().any(|a|!a.valid()) {
            return Err("Invalid comfort-coding evidence".into());
        }
        if self.factory_reads.len() > 10 || self.factory_reads.iter().any(|capture| !capture.valid()) {
            return Err("Invalid factory diagnostic evidence".into());
        }
        if self.fault_clear_actions.len() > 32 || self.fault_clear_actions.iter().any(|a| !a.valid()) {
            return Err("Invalid fault clearing evidence".into());
        }
        if self.workshop.as_ref().is_some_and(|capture| !capture.valid())
            || self.battery_actions.len() > 1 || self.battery_actions.iter().any(|a| !a.valid()) {
            return Err("Invalid workshop service evidence".into());
        }
        if self.language_actions.len() > 32
            || self.language_actions.iter().any(|a| a.steps.len() > 3 || a.steps.iter().any(|step|
                !matches!(step.name.as_str(), "working_write"|"master_copy"|"reference_crc")
                || !matches!(step.status.as_str(), "intent_logged"|"acknowledged"|"rejected_or_unexpected")
                || step.response.as_ref().is_some_and(|s| s.len()>3*252)))
            || self.language_checks.len() > 32
            || self.language_checks.iter().any(|c| !c.valid())
            || self.modules.len() > 32
            || self.identities.len() > 32
            || self.samples.len() > MAX_SAMPLES
            || self.traffic.len() > 4096
        {
            return Err("Report exceeds record limits".into());
        }
        for m in &self.modules {
            if m.faults.as_ref().is_some_and(|fs| fs.len() > 255) {
                return Err("Too many faults".into());
            }
        }
        if self.identities.iter().any(|i| {
            i.raw_record.len() > 3 * 58
                || i.part_number.len() > 12
                || i.variant.len() > 2
                || i.source.len() > 1024
        }) {
            return Err("Invalid identity-table record".into());
        }
        if self.module_details.len() > 7
            || self.module_details.iter().any(|c| !c.valid())
            || self.module_details.iter().map(|c|c.address).collect::<std::collections::HashSet<_>>().len()!=self.module_details.len()
        {
            return Err("Invalid or oversized module detail capture".into());
        }
        for s in &self.samples {
            if s.readings.len() > 32
                || s.readings
                    .iter()
                    .any(|r| r.value.is_some_and(|v| !v.is_finite()))
            {
                return Err("Invalid sensor sample".into());
            }
        }
        Ok(())
    }
}
fn is_zero(value: &u64) -> bool { *value == 0 }
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.bytes().all(|c| c.is_ascii_digit() || c == b'-')
}
pub fn csv_cell(s: &str) -> String {
    // Prevent formula execution when opening reports in spreadsheet software.
    let trimmed = s.trim_start();
    let safe = if matches!(trimmed.chars().next(), Some('=' | '+' | '-' | '@'))
        || (s.starts_with('\t') || s.starts_with('\r'))
    {
        format!("'{s}")
    } else {
        s.into()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}
pub fn csv(s: &Session) -> String {
    let mut out = "type,session,provenance,timestamp_utc_ms,ecu,code_or_channel,value,unit,status_or_reason,description_or_raw\r\n".to_string();
    let mut row = |v: Vec<String>| {
        out.push_str(&v.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    };
    row(vec![
        "vehicle".into(),
        s.id.clone(),
        s.mode.clone(),
        s.started_at_ms.to_string(),
        String::new(),
        "VIN".into(),
        s.vin.clone().unwrap_or_default(),
        String::new(),
        s.identification_note.clone(),
        s.requested_vehicle.clone(),
    ]);
    for m in &s.modules {
        row(vec![
            "module".into(),
            s.id.clone(),
            s.mode.clone(),
            m.checked_at_ms.unwrap_or(s.updated_at_ms).to_string(),
            format!("{} 0x{:02X}", m.name, m.address),
            String::new(),
            m.detected.to_string(),
            String::new(),
            m.error.clone().unwrap_or_default(),
            m.identification.clone().unwrap_or_default(),
        ]);
        for f in m.faults.iter().flatten() {
            row(vec![
                "fault".into(),
                s.id.clone(),
                s.mode.clone(),
                m.checked_at_ms.unwrap_or(s.updated_at_ms).to_string(),
                m.name.clone(),
                f.code.clone(),
                format!("0x{:02X}", f.status_raw),
                String::new(),
                f.status.clone(),
                format!(
                    "{} [{}]; record {}; freeze {}",
                    f.description,
                    f.description_source,
                    f.raw_record,
                    f.freeze_raw.as_deref().unwrap_or("unavailable")
                ),
            ]);
        }
    }
    if let Some(c)=&s.cic_software {
        row(vec!["cic_software".into(),s.id.clone(),s.mode.clone(),c.version.timestamp_ms.to_string(),"CIC 0x63".into(),c.version.request.clone(),c.version.value.clone().unwrap_or_default(),String::new(),c.version.error.clone().unwrap_or_default(),format!("{}; RX {}",super::identity::summary(&c.identity),c.version.response.as_deref().unwrap_or("No response"))]);
    }
    for i in &s.identities {
        row(vec![
            "identity".into(),
            s.id.clone(),
            s.mode.clone(),
            s.updated_at_ms.to_string(),
            format!("0x{:02X}", i.address),
            i.profile.clone().unwrap_or_default(),
            i.part_number.clone(),
            String::new(),
            super::identity::summary(i),
            i.raw_record.clone(),
        ]);
    }
    if let Some(c)=&s.vtg_status {
        for r in &c.readings {
            row(vec!["vtg_status".into(),s.id.clone(),s.mode.clone(),r.timestamp_ms.to_string(),
                "VTG 0x19".into(),r.id.clone(),r.value.map(|v|v.to_string()).unwrap_or_default(),
                r.unit.clone(),r.reason.clone().unwrap_or_default(),r.raw.clone().unwrap_or_default()]);
        }
    }
    for a in &s.vtg_actions {
        row(vec!["vtg_oil_service".into(),s.id.clone(),s.mode.clone(),a.timestamp_ms.to_string(),
            "VTG 0x19".into(),a.id.clone(),a.status.clone(),String::new(),a.message.clone(),
            format!("Pre-service record {} SHA256 {}",a.record_path,a.record_sha256)]);
        for step in &a.steps {
            row(vec!["vtg_oil_step".into(),s.id.clone(),s.mode.clone(),step.timestamp_ms.to_string(),
                "VTG 0x19".into(),step.name.clone(),step.status.clone(),String::new(),String::new(),step.response.clone().unwrap_or_default()]);
        }
    }
    for a in &s.coding_actions {
        row(vec!["comfort_coding".into(),s.id.clone(),s.mode.clone(),a.timestamp_ms.to_string(),
            a.feature.label().into(),a.id.clone(),a.status.clone(),String::new(),a.message.clone(),format!("Original coding backup {}",a.backup_path)]);
        for step in &a.steps {
            row(vec!["comfort_coding_step".into(),s.id.clone(),s.mode.clone(),step.timestamp_ms.to_string(),a.feature.label().into(),
                step.name.clone(),step.status.clone(),String::new(),String::new(),step.response.clone().unwrap_or_default()]);
        }
    }
    for a in &s.language_actions {
        row(vec![
            "language_action".into(),
            s.id.clone(),
            s.mode.clone(),
            a.timestamp_ms.to_string(),
            "CIC 0x63".into(),
            a.id.clone(),
            format!("{:?}", a.direction),
            String::new(),
            a.status.clone(),
            format!(
                "{}; before-change snapshot {}; restore source {}",
                a.message,
                a.backup_path,
                a.restore_source_id.as_deref().unwrap_or("Not a restore")
            ),
        ]);
        for step in &a.steps {
            row(vec!["language_step".into(), s.id.clone(), s.mode.clone(), step.timestamp_ms.to_string(),
                "CIC 0x63".into(), a.id.clone(), step.name.clone(), String::new(),
                step.status.clone(), step.response.clone().unwrap_or_else(|| "No acknowledgement recorded".into())]);
        }
    }
    for c in &s.language_checks {
        row(vec![
            "language_check".into(), s.id.clone(), s.mode.clone(),
            c.timestamp_ms.to_string(), "CIC 0x63".into(), c.backup_id.clone(),
            c.differences.len().to_string(), "changed bytes".into(),
            format!("{:?}", c.state), format!("{}; original SHA-256 {}", c.message, c.backup_sha256),
        ]);
    }
    for capture in &s.module_details {
        for item in &capture.items {
            row(vec![
                "module_detail".into(),
                s.id.clone(),
                s.mode.clone(),
                item.timestamp_ms.to_string(),
                format!("0x{:02X}", capture.address),
                item.request.clone(),
                item.value.clone().unwrap_or_default(),
                String::new(),
                item.error.clone().unwrap_or_default(),
                format!(
                    "{}; RX {}",
                    item.label,
                    item.response.as_deref().unwrap_or("No response")
                ),
            ]);
        }
    }
    for action in &s.fault_clear_actions {
        row(vec![
            "fault_clear".into(), s.id.clone(), s.mode.clone(), action.at_ms.to_string(),
            format!("0x{:02X}", action.address), "FS_LOESCHEN".into(), action.after.clone().unwrap_or_default(),
            String::new(), action.status.clone(), format!("Before {}; reply {}; saved SHA-256 {}",
                action.before, action.acknowledgement.as_deref().unwrap_or("Unavailable"), action.report_sha256),
        ]);
    }
    for capture in &s.factory_reads {
        for observation in &capture.observations {
            row(vec![
                "factory_diagnostic".into(), s.id.clone(), s.mode.clone(),
                observation.timestamp_ms.to_string(), format!("0x{:02X}", capture.address),
                observation.job.clone(), serde_json::to_string(&observation.results).unwrap_or_default(),
                String::new(), observation.error.clone().unwrap_or_default(),
                format!("{}; TX {}; RX {}", observation.label, observation.request,
                    observation.response.as_deref().unwrap_or("No response")),
            ]);
        }
    }
    if let Some(workshop) = &s.workshop {
        for (job, response, error) in [
            ("Battery history", workshop.battery.as_ref().map(|r| r.raw.as_str()), workshop.battery_error.as_deref()),
            ("CBS pre-reset evidence", workshop.cbs.as_ref().map(|r| r.raw.as_str()), workshop.cbs_error.as_deref()),
        ] {
            row(vec!["workshop_read".into(), s.id.clone(), s.mode.clone(), workshop.at_ms.to_string(),
                "0x12".into(), job.into(), String::new(), String::new(), error.unwrap_or_default().into(),
                response.unwrap_or_default().into()]);
        }
    }
    for action in &s.battery_actions {
        row(vec!["battery_registration".into(), s.id.clone(), s.mode.clone(), action.at_ms.to_string(),
            "0x12".into(), "STEUERN_BATTERIETAUSCH_REGISTRIEREN".into(),
            action.after.as_ref().map(|h| h.registrations_km[0].to_string()).unwrap_or_default(),
            "km".into(), action.status.label().into(), action.message.clone()]);
    }
    if let Some(a) = &s.transmission_adaptations {
        for r in &a.readings {
            row(vec!["learned_adaptation".into(), s.id.clone(), s.mode.clone(), a.at_ms.to_string(),
                "EGS 0x18".into(), r.id.clone(), r.value.map(|v|v.to_string()).unwrap_or_default(),
                r.unit.clone(), r.reason.clone().unwrap_or_default(), a.raw.clone()]);
        }
    }
    for mark in &s.symptom_marks {
        row(vec!["user_event".into(), s.id.clone(), s.mode.clone(), mark.timestamp_ms.to_string(),
            String::new(), "symptom_marker".into(), String::new(), String::new(),
            "User observation; not ECU evidence".into(), mark.kind.label().into()]);
    }
    for sample in &s.samples {
        for r in &sample.readings {
            row(vec![
                "sensor".into(),
                s.id.clone(),
                s.mode.clone(),
                r.timestamp_ms.to_string(),
                if r.id.starts_with("egs_") { "EGS 0x18".into() } else { "engine 0x12".into() },
                r.id.clone(),
                r.value.map(|v| v.to_string()).unwrap_or_default(),
                r.unit.clone(),
                r.reason.clone().unwrap_or_default(),
                r.raw.clone().unwrap_or_default(),
            ]);
        }
    }
    out
}
pub fn text_report(s: &Session) -> String {
    let mut out = format!("BMW X5 Diagnostic Center\nDIAGNOSTIC AND GUARDED LANGUAGE-SERVICE REPORT\nSession: {}\nProvenance: {}\nStarted (UTC): {}\nUpdated (UTC): {}\nTarget: {}\nVIN: {}\n{}\n\n",s.id,s.mode,iso(s.started_at_ms),iso(s.updated_at_ms),s.requested_vehicle,s.vin.as_deref().unwrap_or("Unavailable"),s.identification_note);
    if let Some(suffix) = &s.vin_suffix {
        out.push_str(&format!(
            "ECU-reported partial VIN: {suffix} (last 7 only; full VIN unconfirmed)\n\n"
        ));
    }
    out.push_str(&format!(
        "ECU chassis: {}\nEngine ECU identification: {}\n\n",
        s.detected_chassis.as_deref().unwrap_or("Unavailable"),
        s.engine_identification.as_deref().unwrap_or("Unavailable")
    ));
    for m in &s.modules {
        out.push_str(&format!(
            "{} [0x{:02X}]: {}\nIdentification: {}\n",
            m.name,
            m.address,
            if m.detected {
                "Responded"
            } else {
                "Not detected"
            },
            m.identification.as_deref().unwrap_or("Unavailable")
        ));
        if let Some(i) = s.identities.iter().find(|i| i.address == m.address) {
            out.push_str(&format!(
                "Identity source: {}\nRaw identity table: {}\n",
                i.source, i.raw_record
            ));
        }
        if let Some(e) = &m.error {
            out.push_str(&format!("Note: {e}\n"));
        }
        if let Some(fs) = &m.faults {
            out.push_str(&format!("Faults read: {}\n", fs.len()));
            for f in fs {
                out.push_str(&format!(
                    "  {} — {} [{}]\n  Status: {}; record: {}\n  Freeze: {}\n",
                    f.code,
                    f.description,
                    f.description_source,
                    f.status,
                    f.raw_record,
                    f.freeze_raw.as_deref().unwrap_or(&f.freeze_note)
                ));
                for v in &f.freeze_values {
                    out.push_str(&format!("    {}: {}\n", v.label, v.value));
                }
                for v in &f.possible_causes {
                    out.push_str(&format!("  Hypothesis: {v}\n"));
                }
                for v in &f.inspection_steps {
                    out.push_str(&format!("  Inspection: {v}\n"));
                }
            }
        } else {
            out.push_str("Fault count unavailable (not read successfully).\n");
        }
        out.push('\n');
    }
    for sample in &s.samples {
        out.push_str(&format!("Sample UTC {}\n", iso(sample.timestamp_ms)));
        for r in &sample.readings {
            out.push_str(&format!(
                "  {}: {} {} ({})\n",
                r.label,
                r.value
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or("Unavailable".into()),
                r.unit,
                r.reason.as_deref().unwrap_or("standard OBD-II")
            ));
        }
    }
    if let Some(c)=&s.cic_software {
        out.push_str(&format!("CIC software reference at UTC {}\n{}\nTX 21 81\nRX {}\n{}\n",iso(c.version.timestamp_ms),super::identity::summary(&c.identity),c.version.response.as_deref().unwrap_or("No response"),c.version.error.as_deref().unwrap_or("Read reference only; does not establish map entitlement or a UI upgrade.")));
    }
    for capture in &s.module_details {
        out.push_str(&format!(
            "Module detail capture 0x{:02X}, UTC {}: {}\n{}\n",
            capture.address,
            iso(capture.started_at_ms),
            if capture.finished {
                "sequence finished; review individual fields"
            } else {
                "INCOMPLETE"
            },
            capture.note
        ));
        for item in &capture.items {
            out.push_str(&format!(
                "  {}: {}\n  TX {}\n  RX {}\n",
                item.label,
                item.error
                    .as_deref()
                    .or(item.value.as_deref())
                    .unwrap_or("Unavailable"),
                item.request,
                item.response.as_deref().unwrap_or("No response")
            ));
        }
        if let Some(reason) = &capture.stop_reason {
            out.push_str(&format!("  Stopped: {reason}\n"));
        }
    }
    for capture in &s.factory_reads {
        out.push_str(&format!("Factory diagnostics 0x{:02X} ({}) at UTC {} · {}\n",
            capture.address, capture.profile, iso(capture.at_ms),
            if capture.complete { "read finished" } else { "partial" }));
        for observation in &capture.observations {
            out.push_str(&format!("  {}: TX {}; RX {}\n", observation.label, observation.request,
                observation.response.as_deref().unwrap_or("No response")));
            if let Some(error) = &observation.error {
                out.push_str(&format!("  {error}\n"));
            }
            for row in &observation.results {
                for (key, value) in row {
                    out.push_str(&format!("    {key}: {value}\n"));
                }
            }
        }
    }
    if let Some(c)=&s.vtg_status {
        out.push_str(&format!("VTG status at UTC {}\n{}\n",iso(c.timestamp_ms),c.source));
        for r in &c.readings {
            out.push_str(&format!("  {}: {} {} (UTC {})\n",r.label,r.value.map(|v|format!("{v:.4}")).unwrap_or("Unavailable".into()),r.unit,iso(r.timestamp_ms)));
        }
        out.push_str(&format!("HO raw: {}\nLifetime raw: {}\nTerminal raw: {}\n",crate::transport::readonly::hex(&c.raw_ho),crate::transport::readonly::hex(&c.raw_lt),crate::transport::readonly::hex(&c.raw_voltage)));
    }
    for a in &s.vtg_actions {
        out.push_str(&format!("VTG oil service {} at UTC {}: {}\n{}\nPre-service record: {} SHA256 {}\n",a.id,iso(a.timestamp_ms),a.status,a.message,a.record_path,a.record_sha256));
        for step in &a.steps {
            out.push_str(&format!("  {} at UTC {}: {}; RX {}\n",step.name,iso(step.timestamp_ms),step.status,step.response.as_deref().unwrap_or("No acknowledgement recorded")));
        }
    }
    for a in &s.coding_actions {
        out.push_str(&format!("Comfort coding {} at UTC {}: {}\n{}\nOriginal coding backup: {}\n",a.feature.label(),iso(a.timestamp_ms),a.status,a.message,a.backup_path));
        for step in &a.steps {out.push_str(&format!("  {}: {}; RX {}\n",step.name,step.status,step.response.as_deref().unwrap_or("No acknowledgement recorded")));}
    }
    for action in &s.fault_clear_actions {
        out.push_str(&format!("Fault clear on ECU 0x{:02X} at UTC {}: {}\n  Before {}\n  Acknowledgement {}\n  After {}\n  Saved report: {} · SHA-256 {}\n",
            action.address, iso(action.at_ms), action.status, action.before,
            action.acknowledgement.as_deref().unwrap_or("Unavailable"),
            action.after.as_deref().unwrap_or("Unavailable"), action.report_path, action.report_sha256));
    }
    if let Some(workshop) = &s.workshop {
        out.push_str(&format!("DDE workshop evidence at UTC {}\n", iso(workshop.at_ms)));
        if let Some(history) = &workshop.battery {
            out.push_str(&format!("  Odometer {} km, battery entries {:?} km\n  Battery RX {}\n",
                history.odometer_km, history.registrations_km, history.raw));
        } else if let Some(error) = &workshop.battery_error {
            out.push_str(&format!("  Battery history unavailable: {error}\n"));
        }
        if let Some(cbs) = &workshop.cbs {
            out.push_str(&format!("  CBS date fields {} / {} / {}, clock {:02X}, NVRAM {:02X}, oil {:02X}\n  CBS RX {}\n",
                cbs.display_day, cbs.display_month, cbs.display_year, cbs.clock_status_raw,
                cbs.nvram_invalid_raw, cbs.oil_availability_raw, cbs.raw));
        } else if let Some(error) = &workshop.cbs_error {
            out.push_str(&format!("  CBS evidence unavailable: {error}\n"));
        }
    }
    for action in &s.battery_actions {
        out.push_str(&format!("Battery registration at UTC {}: {}\n  {}\n  Before {:?} km\n  After {:?} km\n  Acknowledgement {}\n  Before evidence {} · SHA-256 {}\n",
            iso(action.at_ms), action.status.label(), action.message, action.before.registrations_km,
            action.after.as_ref().map(|h| h.registrations_km), action.acknowledgement.as_deref().unwrap_or("Unavailable"),
            action.evidence_path, action.evidence_sha256));
    }
    for a in &s.language_actions {
        out.push_str(&format!(
            "Language operation {} at UTC {}: {}\n{}\nBefore-change coding snapshot: {}\nRestore source: {}\n",
            a.id,
            iso(a.timestamp_ms),
            a.status,
            a.message,
            a.backup_path,
            a.restore_source_id.as_deref().unwrap_or("Not a restore")
        ));
        for step in &a.steps {
            out.push_str(&format!("  {} at UTC {}: {}; RX {}\n", step.name, iso(step.timestamp_ms), step.status,
                step.response.as_deref().unwrap_or("No acknowledgement recorded")));
        }
    }
    for c in &s.language_checks {
        out.push_str(&format!(
            "Read-only CIC coding comparison at UTC {}: {:?}\n{}\nOriginal backup: {} (SHA-256 {})\nDifferences from original: {}\n",
            iso(c.timestamp_ms), c.state, c.message, c.backup_id, c.backup_sha256, c.differences.len()
        ));
        for d in &c.differences {
            out.push_str(&format!("  Block {:04X}, offset {:02X}: {:?} -> {:?}\n", d.block, d.offset, d.original, d.observed));
        }
    }
    if let Some(a) = &s.transmission_adaptations {
        out.push_str(&format!("\nTransmission learned filling-pressure corrections at UTC {} (not measured line pressure)\nRaw: {}\n", iso(a.at_ms), a.raw));
        for r in &a.readings {
            out.push_str(&format!("  {}: {} {}\n", r.label, r.value.map(|v|v.to_string()).unwrap_or_else(||"Unavailable".into()), r.unit));
        }
    }
    for mark in &s.symptom_marks {
        out.push_str(&format!("User observation at UTC {}: {}\n", iso(mark.timestamp_ms), mark.kind.label()));
    }
    for note in &s.notes {
        out.push_str(&format!("Note: {note}\n"));
    }
    out.push_str("\nDerived from BeeEmUu. GPL-3.0-or-later. No AI or cloud service used.\n");
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_rejects_traversal_and_future_schemas() {
        let mut s = Session::new("simulator");
        s.id = "../bad".into();
        assert!(s.validate().is_err());
        s.id = "123-1".into();
        s.schema = 9;
        assert!(s.validate().is_err());
    }
    #[test]
    fn csv_neutralizes_formulas_and_quotes() {
        assert_eq!(csv_cell("=1+1"), "\"'=1+1\"");
        assert_eq!(csv_cell("a\"b,c"), "\"a\"\"b,c\"");
    }
    #[test]
    fn reports_roundtrip_preserves_provenance() {
        let s = Session::new("simulator");
        let s2: Session = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s2.mode, "simulator");
        assert!(text_report(&s2).contains("simulator"));
    }
}
