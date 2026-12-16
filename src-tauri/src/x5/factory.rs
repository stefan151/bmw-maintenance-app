// SPDX-License-Identifier: GPL-3.0-or-later
//! Exact-profile factory reads. Rust owns the cable and selects every
//! telegram. BEST/2 decodes only exchanges already captured by Rust.
use super::{core::Controller, helpers, identity::Identity};
use crate::transport::readonly::{hex, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const FAULT_MEMORY: &[u8] = &[0x18, 2, 0xff, 0xff];
const FRESH: Duration = Duration::from_secs(120);
const MAX_PROGRAM: u64 = 24 * 1024 * 1024;

#[derive(Deserialize)]
pub(crate) struct Profile {
    name: String,
    address: u8,
    part: String,
    hardware: u8,
    coding: u8,
    diagnostic: u16,
    variant: String,
    sha256: String,
    jobs: Vec<Job>,
}
#[derive(Deserialize)]
struct Job {
    name: String,
    label: String,
    request: Vec<u8>,
    min_reply: usize,
}
static PROFILES: LazyLock<Vec<Profile>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../scripts/factory_profiles.json"))
        .expect("checked-in E70 factory read profiles")
});
pub(crate) fn profile(address: u8) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.address == address)
}
impl Profile {
    pub(crate) fn coding_index(&self) -> u8 {
        self.coding
    }
    pub(crate) fn matches(&self, identity: &Identity) -> bool {
        self.address == identity.address
            && identity.profile.as_deref() == Some(self.name.as_str())
            && self.part == identity.part_number
            && self.hardware == identity.hardware_index
            && self.coding == identity.coding_index
            && self.diagnostic == identity.diagnostic_index
            && self.variant == identity.variant
    }
}
pub(super) fn simulated_identity(address: u8) -> Option<Vec<u8>> {
    let profile = profile(address)?;
    let bcd = format!("{:0>12}", profile.part);
    let mut body = vec![0; 29];
    for (byte, pair) in body.iter_mut().zip(bcd.as_bytes().chunks_exact(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    body[6] = profile.hardware;
    body[7] = profile.coding;
    body[8..10].copy_from_slice(&profile.diagnostic.to_be_bytes());
    body[10..12].copy_from_slice(profile.variant.as_bytes());
    Some(body)
}
pub(super) fn simulated_reply(address: u8, request: &[u8]) -> Option<Vec<u8>> {
    let job = profile(address)?
        .jobs
        .iter()
        .find(|j| j.request == request)?;
    let header = if request[0] == 0x22 { 3 } else { 2 };
    let mut reply = request[..header].to_vec();
    reply[0] += 0x40;
    reply.resize(job.min_reply, 0);
    if address == 0x18 && request == [0x21, 1] {
        // GSB233 publishes the unsigned word minus 48 °C.
        reply[2..].copy_from_slice(&[0x00, 0x5c]);
    }
    Some(reply)
}
static FRM_BLOCKS: LazyLock<Vec<(u16, usize)>> = LazyLock::new(|| {
    (0x3000..=0x3009)
        .chain(0x3010..=0x3013)
        .chain(0x3400..=0x341d)
        .chain(0x3500..=0x350f)
        .map(|id| (id, 16))
        .collect()
});
static JBE_BLOCKS: LazyLock<Vec<(u16, usize)>> = LazyLock::new(|| {
    [(0x3000, 41), (0x3002, 31), (0x3004, 38)]
        .into_iter()
        .chain((0x3500..=0x3517).map(|id| (id, 16)))
        .chain([(0x3600, 57), (0x3602, 44), (0x3604, 52), (0x3606, 64)])
        .collect()
});
pub(crate) fn body_blocks(address: u8) -> &'static [(u16, usize)] {
    match address {
        0x00 => &JBE_BLOCKS,
        0x40 => &[
            (0x3000, 19),
            (0x3001, 24),
            (0x3002, 21),
            (0x3003, 12),
            (0x3004, 14),
            (0x3005, 6),
            (0x3006, 4),
        ],
        0x72 => &FRM_BLOCKS,
        _ => &[],
    }
}
pub(crate) fn body_block_length(address: u8, request: &[u8]) -> Option<usize> {
    let [0x22, hi, lo] = request else { return None };
    body_blocks(address)
        .iter()
        .find(|(id, _)| *id == u16::from_be_bytes([*hi, *lo]))
        .map(|(_, len)| *len)
}
pub(crate) fn body_index_matches(address: u8, reply: &[u8]) -> bool {
    !body_blocks(address).is_empty()
        && profile(address)
            .is_some_and(|p| reply == [0x5a, 0x9b, p.coding] || reply == [0x7f, 0x1a, 0x12])
}

pub(crate) fn fixed_read(target: u8, request: &[u8]) -> bool {
    profile(target).is_some_and(|p| {
        matches!(request, [0x17, _, _]) || p.jobs.iter().any(|job| job.request == request)
    })
}

fn fault_ids(reply: &[u8]) -> Option<BTreeSet<u16>> {
    match reply {
        [0x58, count, bytes @ ..] if bytes.len() == usize::from(*count) * 3 => Some(
            bytes
                .chunks_exact(3)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect(),
        ),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct Gate {
    matches: BTreeMap<u8, (Instant, BTreeSet<u16>)>,
    body_index: BTreeSet<u8>,
}
impl Gate {
    pub(crate) fn observe(&mut self, target: u8, request: &[u8], reply: Option<&[u8]>) {
        let Some(profile) = profile(target) else {
            return;
        };
        if request == [0x1a, 0x80] {
            self.matches.remove(&target);
            self.body_index.remove(&target);
            let identified = reply
                .and_then(|r| r.strip_prefix(&[0x5a, 0x80]))
                .and_then(|data| super::identity::decode(target, data));
            if identified
                .as_ref()
                .is_some_and(|identity| profile.matches(identity))
            {
                self.matches
                    .insert(target, (Instant::now(), BTreeSet::new()));
            }
        }
        if request == [0x1a, 0x9b] {
            self.body_index.remove(&target);
            if self.fresh(target) && reply.is_some_and(|r| body_index_matches(target, r)) {
                self.body_index.insert(target);
            }
        }
        if let Some((_, codes)) = self.matches.get_mut(&target) {
            if request == FAULT_MEMORY {
                *codes = reply.and_then(fault_ids).unwrap_or_default();
            } else if let [0x17, hi, lo] = request {
                codes.remove(&u16::from_be_bytes([*hi, *lo]));
            }
        }
    }
    pub(crate) fn fresh(&self, target: u8) -> bool {
        self.matches
            .get(&target)
            .is_some_and(|(at, _)| at.elapsed() <= FRESH)
    }
    pub(crate) fn allows(&self, target: u8, request: &[u8]) -> bool {
        if !self.fresh(target) {
            return false;
        }
        if let [0x17, hi, lo] = request {
            return self
                .matches
                .get(&target)
                .is_some_and(|(_, codes)| codes.contains(&u16::from_be_bytes([*hi, *lo])));
        }
        if body_block_length(target, request).is_some() {
            return self.body_index.contains(&target);
        }
        true
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub label: String,
    pub job: String,
    pub timestamp_ms: u64,
    pub request: String,
    pub response: Option<String>,
    pub error: Option<String>,
    pub results: Vec<BTreeMap<String, Value>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capture {
    pub address: u8,
    pub profile: String,
    pub definition_sha256: String,
    pub at_ms: u64,
    pub complete: bool,
    pub observations: Vec<Observation>,
}
impl Capture {
    pub fn valid(&self) -> bool {
        profile(self.address).is_some_and(|p| {
            p.name == self.profile
                && p.sha256 == self.definition_sha256
                && self.observations.len() <= 25
                && self.observations.iter().all(|r| {
                    r.label.len() <= 160
                        && r.job.len() <= 100
                        && r.request.len() <= 20
                        && r.response.as_ref().is_none_or(|s| s.len() <= 3 * 255)
                        && r.error.as_ref().is_none_or(|s| s.len() <= 2048)
                        && r.results.len() <= 64
                        && r.results.iter().all(|row| {
                            row.len() <= 96
                                && row.iter().all(|(key, val)| {
                                    key.len() <= 100
                                        && (val.is_number()
                                            || val.as_str().is_some_and(|s| s.len() <= 4096))
                                })
                        })
                })
        })
    }
}

fn paths(app: &tauri::AppHandle) -> Result<(PathBuf, PathBuf), String> {
    Ok((
        app.path()
            .resource_dir()
            .map_err(|e| e.to_string())?
            .join("x5-runtime"),
        app.path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("factory-data")
            .join("jobs"),
    ))
}
pub(super) fn available(app: &tauri::AppHandle, target: u8) -> bool {
    paths(app)
        .ok()
        .zip(profile(target))
        .is_some_and(|((_, directory), p)| directory.join(format!("{}.json", p.name)).is_file())
}

pub(super) fn import(app: &tauri::AppHandle, controller: &mut Controller) -> Result<Value, String> {
    let Some(folder) = app
        .dialog()
        .file()
        .set_title("Select your BMW EDIABAS ECU folder")
        .blocking_pick_folder()
    else {
        return Ok(Value::Null);
    };
    let folder = folder.into_path().map_err(|e| e.to_string())?;
    let (runtime, destination) = paths(app)?;
    let python = runtime.join("python");
    let output = helpers::run(
        &python.join("python.exe"),
        |cmd| {
            cmd.arg("-B")
                .arg(python.join("factory_programs.py"))
                .arg(folder)
                .arg(destination);
        },
        vec![],
        &controller.cancel,
        Duration::from_secs(120),
    )?;
    serde_json::from_slice(&output).map_err(|e| format!("Invalid diagnostic import response: {e}"))
}

fn bundle(directory: &Path, profile: &Profile) -> Result<Value, String> {
    let path = directory.join(format!("{}.json", profile.name));
    let file = std::fs::File::open(path).map_err(|_| {
        format!(
            "Import the matching {} definition from your ECU folder first",
            profile.name
        )
    })?;
    let mut data = vec![];
    file.take(MAX_PROGRAM + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_PROGRAM {
        return Err("Local factory program exceeds the size limit".into());
    }
    let bundle: Value =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid factory program: {e}"))?;
    if bundle["sha256"].as_str() != Some(profile.sha256.as_str())
        || bundle["program"]["sgbd"].as_str() != Some(profile.name.as_str())
    {
        return Err("The installed diagnostic definition does not match this profile".into());
    }
    Ok(bundle)
}

#[derive(Deserialize)]
struct Replay {
    #[serde(default)]
    rows: Vec<BTreeMap<String, Value>>,
    error: Option<String>,
}

fn read_one(
    c: &mut Controller,
    target: u8,
    job: &str,
    label: &str,
    request: &[u8],
    expected: &[u8],
    min_reply: usize,
    args: &str,
) -> (Observation, Option<Value>, Option<Vec<u8>>) {
    let result = c.checked_request(target, request);
    let mut observation = Observation {
        label: label.into(),
        job: job.into(),
        timestamp_ms: now_ms(),
        request: hex(request),
        response: None,
        error: None,
        results: vec![],
    };
    match result {
        Ok(reply) => {
            observation.response = Some(hex(&reply));
            if let [0x7f, sid, nrc] = &reply[..] {
                observation.error = Some(format!("ECU rejected service {sid:02X} (NRC {nrc:02X})"));
            } else if reply.len() < min_reply || reply.len() > 252 || !reply.starts_with(expected) {
                observation.error =
                    Some("Response header or length does not match the factory read".into());
            }
            if observation.error.is_none() {
                let input = json!({"name":job,"args":args,"request":request,"reply":reply});
                return (observation, Some(input), Some(reply));
            }
        }
        Err(error) => observation.error = Some(error),
    }
    (observation, None, None)
}

pub(super) fn read(app: &tauri::AppHandle, c: &mut Controller, target: u8) -> Result<(), String> {
    let (runtime, directory) = paths(app)?;
    if !c
        .session
        .modules
        .iter()
        .any(|m| m.address == target && m.detected)
    {
        return Err("Scan the vehicle to identify this module first".into());
    }
    let profile =
        profile(target).ok_or("No reviewed factory diagnostic procedure for this module")?;
    if c.session
        .factory_reads
        .iter()
        .any(|read| read.address == target && now_ms().saturating_sub(read.at_ms) < 5_000)
    {
        return Err("Allow five seconds before repeating this module read".into());
    }
    let program = bundle(&directory, profile)?;
    let raw = c.checked_request(target, &[0x1a, 0x80])?;
    let identified = raw
        .strip_prefix(&[0x5a, 0x80])
        .and_then(|b| super::identity::decode(target, b));
    if !identified
        .as_ref()
        .is_some_and(|identity| profile.matches(identity))
    {
        return Err("Live module identity differs from the reviewed diagnostic profile".into());
    }
    let mut capture = Capture {
        address: target,
        profile: profile.name.clone(),
        definition_sha256: profile.sha256.clone(),
        at_ms: now_ms(),
        complete: false,
        observations: vec![],
    };
    let mut inputs = vec![];
    let mut record = |observation, input| {
        if let Some(input) = input {
            inputs.push((capture.observations.len(), input));
        }
        capture.observations.push(observation);
    };
    let (mut faults, input, raw_faults) = read_one(
        c,
        target,
        "FS_LESEN",
        "Factory fault memory",
        FAULT_MEMORY,
        &[0x58],
        2,
        "",
    );
    let codes = raw_faults.as_deref().and_then(fault_ids);
    let input = if raw_faults.is_some() && codes.is_none() {
        faults.error = Some("Fault record count differs from the response length".into());
        None
    } else {
        input
    };
    record(faults, input);
    for code in codes.iter().flatten().copied().take(16) {
        if c.transport.is_none() || c.cancel.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        let [hi, lo] = code.to_be_bytes();
        let (observation, input, _) = read_one(
            c,
            target,
            "FS_LESEN_DETAIL",
            &format!("Environmental record for {code:04X}"),
            &[0x17, hi, lo],
            &[0x57],
            4,
            &code.to_string(),
        );
        record(observation, input);
    }
    for job in &profile.jobs {
        if c.transport.is_none() || c.cancel.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        let mut expected = job.request[..if job.request[0] == 0x22 { 3 } else { 2 }].to_vec();
        expected[0] += 0x40;
        let (observation, input, _) = read_one(
            c,
            target,
            &job.name,
            &job.label,
            &job.request,
            &expected,
            job.min_reply,
            "",
        );
        record(observation, input);
    }
    let node = runtime.join("node");
    let replay_result = (|| -> Result<(), String> {
        if inputs.is_empty() {
            return Ok(());
        }
        let jobs: Vec<_> = inputs.iter().map(|(_, input)| input).collect();
        let input = serde_json::to_vec(&json!({
            "bundle": program, "identity": raw, "target": target, "jobs": jobs,
        }))
        .map_err(|e| e.to_string())?;
        let output = helpers::run(
            &node.join("node.exe"),
            |cmd| {
                cmd.arg("--permission")
                    .arg(format!("--allow-fs-read={}", node.display()))
                    .arg("--max-old-space-size=160")
                    .arg(node.join("factory_jobs.cjs"));
            },
            input,
            &c.cancel,
            Duration::from_secs(15),
        )?;
        let replies: Vec<Replay> = serde_json::from_slice(&output)
            .map_err(|e| format!("Invalid factory interpreter result: {e}"))?;
        if replies.len() != inputs.len() {
            return Err("Incomplete factory interpreter results".into());
        }
        for ((index, _), reply) in inputs.iter().zip(replies) {
            let observation = &mut capture.observations[*index];
            observation.error = reply.error;
            observation.results = reply.rows;
        }
        Ok(())
    })();
    if let Err(error) = &replay_result {
        for (index, _) in inputs {
            capture.observations[index].error = Some(error.chars().take(500).collect());
        }
    }
    capture.complete = c.transport.is_some()
        && !c.cancel.load(std::sync::atomic::Ordering::Acquire)
        && replay_result.is_ok();
    if let Some(module) = c.session.modules.iter_mut().find(|m| m.address == target) {
        module.faults = raw_faults
            .as_deref()
            .and_then(|raw| super::core::faults_from_memory(raw).ok());
        module.checked_at_ms = Some(capture.at_ms);
        module.error = capture
            .observations
            .first()
            .and_then(|r| r.error.clone())
            .filter(|_| module.faults.is_none());
        for fault in module.faults.iter_mut().flatten() {
            if let Ok(code) = u16::from_str_radix(&fault.code, 16) {
                attach_fault_results(fault, code, &capture);
            }
        }
    }
    c.session
        .factory_reads
        .retain(|prior| prior.address != target);
    c.session.factory_reads.push(capture);
    c.sync();
    replay_result?;
    if c.transport.is_none() {
        return Err("Communication stopped. Partial module diagnostics saved.".into());
    }
    if c.cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Module read cancelled. Partial evidence saved.".into());
    }
    Ok(())
}

fn attach_fault_results(fault: &mut super::model::Fault, code: u16, capture: &Capture) {
    for observation in &capture.observations {
        if observation.error.is_some() {
            continue;
        }
        for row in &observation.results {
            if row.get("F_ORT_NR").and_then(Value::as_u64) != Some(u64::from(code)) {
                continue;
            }
            if observation.job == "FS_LESEN" {
                if let Some(status) = match row.get("F_VORHANDEN_NR").and_then(Value::as_u64) {
                    Some(35) => Some("Present and stored at the time of the factory read"),
                    Some(33) => Some("Stored, inactive at the time of the factory read"),
                    _ => None,
                } {
                    fault.status = status.into();
                }
            }
            if observation.job == "FS_LESEN_DETAIL" {
                for (key, value) in row.iter().filter(|(key, _)| key.starts_with("F_UW")) {
                    let Some(prefix) = key.strip_suffix("_WERT") else {
                        continue;
                    };
                    let label = row
                        .get(&format!("{prefix}_TEXT"))
                        .and_then(Value::as_str)
                        .unwrap_or(prefix);
                    let unit = row
                        .get(&format!("{prefix}_EINH"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    fault.freeze_values.push(crate::data::freeze::FreezeItem {
                        label: label.to_owned(),
                        value: format!("{value} {unit}").trim().into(),
                    });
                }
                if !fault.freeze_values.is_empty() {
                    fault.freeze_raw = observation.response.clone();
                    fault.freeze_note = format!(
                        "Environmental values from {} FS_LESEN_DETAIL",
                        capture.profile
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        transport::readonly::{permitted_for_vehicle, ReadOnlyTransport},
        x5::fixture::WorkshopSimulator,
    };
    use std::sync::{atomic::AtomicBool, Arc};

    #[test]
    fn detailed_fault_and_body_reads_require_fresh_independent_evidence() {
        let mut gate = Gate::default();
        let mut identity = vec![0x5a, 0x80];
        identity.extend(simulated_identity(0x72).unwrap());
        let block = [0x22, 0x34, 0x10];
        let fault = [0x17, 0xa2, 0xc7];
        assert!(!gate.allows(0x72, &block));
        gate.observe(0x72, &[0x1a, 0x80], Some(&identity));
        assert!(!gate.allows(0x72, &block));
        gate.observe(0x72, &[0x1a, 0x9b], Some(&[0x5a, 0x9b, 0x31]));
        assert!(!gate.allows(0x72, &block));
        gate.observe(0x72, &[0x1a, 0x9b], Some(&[0x7f, 0x1a, 0x12]));
        assert!(gate.allows(0x72, &block));
        assert!(!gate.allows(0x72, &fault));
        gate.observe(0x72, FAULT_MEMORY, Some(&[0x58, 1, 0xa2, 0xc7, 0x64]));
        assert!(gate.allows(0x72, &fault));
        gate.observe(0x72, &fault, None);
        assert!(!gate.allows(0x72, &fault));
        assert!(!permitted_for_vehicle(0x72, &[0x14, 0xff, 0xff]));
        assert!(!permitted_for_vehicle(0x72, &[0x30, 0x27, 1]));
    }

    #[test]
    fn baseline_checkpoints_full_cluster_and_body_captures_without_writes() {
        let mut controller = Controller::new(Arc::new(AtomicBool::new(false)));
        controller.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            WorkshopSimulator::parked_service(),
        )));
        let mut checkpoints = 0;
        controller
            .capture_baseline(
                |_, _, _| {},
                |_| {},
                |session| {
                    checkpoints += 1;
                    session.validate()
                },
            )
            .unwrap();
        assert_eq!(controller.session.modules.len(), 17);
        assert!(checkpoints >= 24);
        for (target, blocks) in [(0, 31), (0x40, 7), (0x60, 14), (0x6b, 8), (0x72, 60)] {
            let capture = controller
                .session
                .module_details
                .iter()
                .find(|c| c.address == target)
                .unwrap();
            assert!(capture.finished, "{target:02X}: {:?}", capture.stop_reason);
            assert_eq!(
                capture.items.iter().filter(|i| i.coding_block).count(),
                blocks
            );
        }
        assert!(controller
            .session
            .traffic
            .iter()
            .all(|e| !e.request.starts_with("2E ")
                && !e.request.starts_with("14 ")
                && !e.request.starts_with("11 ")));
    }
}
