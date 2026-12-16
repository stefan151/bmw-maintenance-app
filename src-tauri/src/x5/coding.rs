// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared prepare / immutable backup / write / verify / restore workflow.
//! The transport independently restricts every named coding capability.
use super::{
    core::Controller,
    identity, inspection, language,
    model::{valid_id, Session},
};
use crate::transport::{
    cic_save::{self, SavePermit},
    comfort_coding::{Feature, Permit},
    readonly::{hex, now_ms},
    Transport,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
pub const SOURCE:&str="Matched E70 factory coding definitions and module procedures. A complete coding backup and read-back accompany each reviewed change. Cluster and tailgate use a module restart. CIC service history uses master copy and reference CRC. See X5-COMFORT-CODING.md.";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Enable,
    RestoreOriginal,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Block {
    pub id: u16,
    pub data: Vec<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub format: String,
    pub id: String,
    pub timestamp_ms: u64,
    pub feature: Feature,
    pub mode: String,
    pub identity: identity::Identity,
    pub definition: String,
    pub definition_sha256: String,
    pub blocks: Vec<Block>,
}
impl Backup {
    fn valid(&self) -> bool {
        self.format == "e70-comfort-coding-backup/1"
            && valid_id(&self.id)
            && matches!(self.mode.as_str(), "vehicle" | "simulator")
            && self.feature.matches(&self.identity)
            && self.identity.raw_record.len() <= 3 * 58
            && self.definition == self.feature.definition()
            && self.definition_sha256 == self.feature.definition_sha()
            && self.blocks.len() == self.feature.blocks().len()
            && self
                .blocks
                .iter()
                .zip(self.feature.blocks())
                .all(|(b, (id, _))| b.id == *id && self.feature.valid_block(b.id, &b.data))
            && language::parse_hex(&self.identity.raw_record)
                .ok()
                .and_then(|raw| identity::decode(self.feature.target(), &raw))
                .is_some_and(|i| {
                    self.feature.matches(&i) && i.raw_record == self.identity.raw_record
                })
    }
    fn selected(&self) -> &[u8] {
        &self
            .blocks
            .iter()
            .find(|b| b.id == self.feature.block())
            .expect("validated backup")
            .data
    }
    fn snapshot_sha256(&self) -> Result<String, String> {
        let mut hash = Sha256::new();
        hash.update(language::parse_hex(&self.identity.raw_record)?);
        for block in &self.blocks {
            hash.update(block.id.to_be_bytes());
            hash.update((block.data.len() as u16).to_be_bytes());
            hash.update(&block.data);
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftEvidence {
    report_id: String,
    definition_sha256: String,
    snapshot_sha256: String,
    after_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub offset: usize,
    pub before: u8,
    pub after: u8,
    pub purpose: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub id: String,
    pub feature: Feature,
    pub direction: Direction,
    pub summary: String,
    pub confirmation: String,
    pub definition: String,
    pub target: u8,
    pub block: u16,
    pub changes: Vec<Change>,
    pub backup_id: String,
    pub backup_path: String,
    pub backup_sha256: String,
    pub restore_source_id: Option<String>,
    pub ecu_supply_v: f64,
    pub expires_at_ms: u64,
    pub mode: String,
    pub source: String,
}
pub struct Plan {
    pub review: Review,
    before: Backup,
    after: Vec<u8>,
    created: Instant,
    session_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub status: String,
    pub timestamp_ms: u64,
    pub response: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub timestamp_ms: u64,
    pub feature: Feature,
    pub direction: Direction,
    pub status: String,
    pub message: String,
    pub backup_id: String,
    pub backup_path: String,
    pub steps: Vec<Step>,
}
impl Action {
    pub fn valid(&self) -> bool {
        valid_id(&self.id)
            && valid_id(&self.backup_id)
            && self.message.len() <= 2048
            && self.backup_path.len() <= 4096
            && self.status.len() <= 80
            && self.steps.len() <= 8
            && self.steps.iter().all(|s| {
                matches!(
                    s.name.as_str(),
                    "block_write"
                        | "working_readback"
                        | "module_restart"
                        | "master_copy"
                        | "reference_crc"
                        | "complete_readback"
                ) && matches!(
                    s.status.as_str(),
                    "intent_logged" | "acknowledged" | "verified" | "rejected_or_unexpected"
                ) && s.response.as_ref().is_none_or(|s| s.len() <= 3 * 252)
            })
    }
}
#[derive(Serialize)]
pub struct BackupInfo {
    pub id: String,
    pub timestamp_ms: u64,
    pub feature: Feature,
    pub mode: String,
    pub path: String,
    pub sha256: String,
    pub label: String,
}
fn backup_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("Invalid coding-backup identifier".into());
    }
    Ok(dir
        .join("comfort-coding-backups")
        .join(format!("{id}.json")))
}
fn load_backup_file(path: &Path) -> Result<(Backup, String), String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(|e| format!("Cannot open coding backup: {e}"))?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 256 * 1024 {
        return Err("Coding backup exceeds the size limit".into());
    }
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let mut checksum = String::new();
    fs::File::open(path.with_extension("sha256"))
        .map_err(|e| format!("Coding-backup checksum is missing: {e}"))?
        .take(128)
        .read_to_string(&mut checksum)
        .map_err(|e| e.to_string())?;
    if checksum.trim() != hash {
        return Err("Coding-backup checksum differs; operation blocked".into());
    }
    let saved: Backup =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid comfort-coding backup")?;
    if !saved.valid() {
        return Err("Coding backup does not match the complete supported E70 profile".into());
    }
    Ok((saved, hash))
}
fn load_backup(dir: &Path, id: &str) -> Result<(Backup, PathBuf, String), String> {
    let path = backup_path(dir, id)?;
    let (saved, hash) = load_backup_file(&path)?;
    if saved.id != id {
        return Err("Coding-backup filename and identifier differ".into());
    }
    Ok((saved, path, hash))
}
pub fn export_backup(dir: &Path, id: &str, destination: &Path) -> Result<(), String> {
    let (_, source, hash) = load_backup(dir, id)?;
    if destination.extension().is_none_or(|e| e != "json")
        || destination.exists()
        || destination.with_extension("sha256").exists()
    {
        return Err("Choose a new .json filename; existing backups are never overwritten".into());
    }
    let bytes = fs::read(source).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != hash {
        return Err("Backup changed while exporting".into());
    }
    language::write_backup_files(destination, &bytes)
}
pub fn import_backup(dir: &Path, source: &Path) -> Result<String, String> {
    let (saved, hash) = load_backup_file(source)?;
    let dest = backup_path(dir, &saved.id)?;
    fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    if dest.exists() {
        if load_backup_file(&dest)?.1 != hash {
            return Err("Different coding backup already uses this identifier".into());
        }
    } else {
        let bytes = fs::read(source).map_err(|e| e.to_string())?;
        if format!("{:x}", Sha256::digest(&bytes)) != hash {
            return Err("Backup changed while importing".into());
        }
        language::write_backup_files(&dest, &bytes)?;
    }
    Ok(saved.id)
}
impl Controller {
    pub fn coding_backups(&self, dir: &Path) -> Result<Vec<BackupInfo>, String> {
        let folder = dir.join("comfort-coding-backups");
        if !folder.exists() {
            return Ok(vec![]);
        }
        let mut out = vec![];
        for entry in fs::read_dir(folder).map_err(|e| e.to_string())?.take(2048) {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok((saved, _, hash)) = load_backup(dir, id) {
                if self.transport.is_some() && saved.mode != self.session.mode {
                    continue;
                }
                if saved.feature.enabled(saved.selected()) != Some(false) {
                    continue;
                }
                out.push(BackupInfo {
                    id: saved.id,
                    timestamp_ms: saved.timestamp_ms,
                    feature: saved.feature,
                    mode: saved.mode,
                    path: path.to_string_lossy().into(),
                    sha256: hash,
                    label: format!("Complete original {} coding", saved.definition),
                });
            }
        }
        out.sort_by_key(|b| std::cmp::Reverse(b.timestamp_ms));
        Ok(out)
    }
    fn comfort_identity(&mut self, f: Feature) -> Result<identity::Identity, String> {
        let raw = self.checked_request(f.target(), &[0x1A, 0x80])?;
        let i = raw
            .strip_prefix(&[0x5A, 0x80])
            .and_then(|b| identity::decode(f.target(), b))
            .filter(|i| f.matches(i))
            .ok_or("The live module identity does not match this car's supported coding profile")?;
        let ci = self.checked_request(f.target(), &[0x1A, 0x9B])?;
        if !f.matches_index_reply(&ci) {
            return Err(format!(
                "Coding index could not be confirmed for {}. Reply to 1A 9B: {}. Preparation stopped before writing.",
                f.definition(),
                hex(&ci)
            ));
        }
        if let Some(found) = self
            .session
            .identities
            .iter_mut()
            .find(|item| item.address == f.target())
        {
            *found = i.clone();
        } else {
            self.session.identities.push(i.clone());
        }
        Ok(i)
    }
    fn comfort_block(&mut self, f: Feature, id: u16) -> Result<Vec<u8>, String> {
        if !f.blocks().iter().any(|(b, _)| *b == id) {
            return Err("Coding block is outside the fixed matched profile".into());
        }
        let [hi, lo] = id.to_be_bytes();
        let bytes = self.checked_request(f.target(), &[0x22, hi, lo])?;
        if bytes.starts_with(&[0x7F, 0x22]) {
            return Err(format!(
                "Module rejected coding block {id:04X}: {}",
                bytes
                    .get(2)
                    .map(|c| crate::protocol::nrc_text(*c))
                    .unwrap_or("malformed reply")
            ));
        }
        if !bytes.starts_with(&[0x62, hi, lo]) || !f.valid_block(id, bytes.get(3..).unwrap_or(&[]))
        {
            return Err(format!(
                "Coding block {id:04X} has a different identifier, length, chassis or checksum"
            ));
        }
        Ok(bytes[3..].to_vec())
    }
    fn comfort_capture(&mut self, f: Feature) -> Result<Backup, String> {
        let id = self.comfort_identity(f)?;
        let mut blocks = vec![];
        for (block, _) in f.blocks() {
            blocks.push(Block {
                id: *block,
                data: self.comfort_block(f, *block)?,
            });
        }
        let saved = Backup {
            format: "e70-comfort-coding-backup/1".into(),
            id: format!("{}-{}", now_ms(), SEQUENCE.fetch_add(1, Ordering::Relaxed)),
            timestamp_ms: now_ms(),
            feature: f,
            mode: self.session.mode.clone(),
            identity: id,
            definition: f.definition().into(),
            definition_sha256: f.definition_sha().into(),
            blocks,
        };
        if !saved.valid() {
            return Err("A complete, matching coding backup could not be established".into());
        }
        Ok(saved)
    }
    fn comfort_recheck_conditions(&mut self, reference_v: f64) -> Result<(), String> {
        for pid in [0x0C, 0x0D, 0x42] {
            let b = self.checked_request(0x12, &[1, pid])?;
            let len = if pid == 0x0D { 3 } else { 4 };
            if b.len() != len || b[..2] != [0x41, pid] {
                return Err(
                    "Cannot recheck parked/power conditions before finalizing coding".into(),
                );
            }
            match pid {
                0x0C if b[2..] != [0, 0] => {
                    return Err("Engine started before finalizing coding".into())
                }
                0x0D if b[2] != 0 => return Err("Vehicle moved before finalizing coding".into()),
                0x42 => {
                    let v = u16::from_be_bytes([b[2], b[3]]) as f64 / 1000.;
                    if !(12.4..=14.9).contains(&v) || (v - reference_v).abs() > 0.3 {
                        return Err(format!(
                            "Supply changed to {v:.2} V before finalizing coding"
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn prepare_coding(
        &mut self,
        dir: &Path,
        f: Feature,
        direction: Direction,
        source_id: Option<&str>,
    ) -> Result<Review, String> {
        self.prepare_coding_with_draft(dir, f, direction, source_id, None)
    }
    pub(super) fn prepare_coding_with_draft(
        &mut self,
        dir: &Path,
        f: Feature,
        direction: Direction,
        source_id: Option<&str>,
        draft: Option<&DraftEvidence>,
    ) -> Result<Review, String> {
        self.clear_pending_writes();
        if self.transport.is_none() {
            return Err("Connect to the car or parked E70 simulator first".into());
        }
        if draft.is_some_and(|d| {
            d.report_id != self.session.id
                || direction != Direction::Enable
                || d.definition_sha256 != f.definition_sha()
                || d.snapshot_sha256.len() != 64
                || d.after_sha256.len() != 64
        }) {
            return Err(
                "The draft is outside the current session or the reviewed coding definition".into(),
            );
        }
        if self
            .coding_prepare_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return Err("Wait 30 seconds between coding preparations".into());
        }
        self.coding_prepare_at = Some(Instant::now());
        let source = match direction {
            Direction::Enable => None,
            Direction::RestoreOriginal => {
                Some(load_backup(dir, source_id.ok_or("Select the original coding backup")?)?.0)
            }
        };
        let before = self.comfort_capture(f)?;
        if let Some(draft) = draft {
            let requested = f
                .draft_bytes(before.selected())
                .map_err(|e| e.to_string())?;
            if draft.snapshot_sha256 != before.snapshot_sha256()?
                || draft.after_sha256 != format!("{:x}", Sha256::digest(requested))
            {
                return Err("Live coding or the requested value differs from the draft. Read the vehicle configuration again before reviewing a change.".into());
            }
        }
        let after = if let Some(original) = &source {
            if original.feature != f
                || original.mode != before.mode
                || original.identity.raw_record != before.identity.raw_record
            {
                return Err("Original backup belongs to a different module or provenance".into());
            }
            let mut expected = original.blocks.clone();
            expected
                .iter_mut()
                .find(|b| b.id == f.block())
                .unwrap()
                .data = f
                .enabled_bytes(original.selected())
                .map_err(|e| e.to_string())?;
            if before.blocks != expected {
                return Err("Live coding differs beyond this feature; preserve it and review before restoring".into());
            }
            original.selected().to_vec()
        } else {
            f.enabled_bytes(before.selected())
                .map_err(|e| e.to_string())?
        };
        if before.selected() == after {
            return Err("The selected settings are already present; no write is prepared".into());
        }
        Permit::write(f, before.selected(), &after).map_err(|e| e.to_string())?;
        let (voltage, _) = self.parked_preflight()?;
        let path = backup_path(dir, &before.id)?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&before).map_err(|e| e.to_string())?;
        language::write_backup_files(&path, &bytes)?;
        let review = Review {
            id: before.id.clone(),
            feature: f,
            direction,
            summary: format!(
                "{}{}",
                if direction == Direction::Enable {
                    "Enable "
                } else {
                    "Restore original "
                },
                f.label()
            ),
            confirmation: if direction == Direction::Enable {
                f.confirmation().into()
            } else {
                "RESTORE COMFORT CODING".into()
            },
            definition: f.definition().into(),
            target: f.target(),
            block: f.block(),
            changes: before
                .selected()
                .iter()
                .zip(&after)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(n, (a, b))| Change {
                    offset: n,
                    before: *a,
                    after: *b,
                    purpose: if f.target() == 0x60 && n == 0 {
                        "Required module checksum".into()
                    } else {
                        "Selected comfort setting".into()
                    },
                })
                .collect(),
            backup_id: before.id.clone(),
            backup_path: path.to_string_lossy().into(),
            backup_sha256: format!("{:x}", Sha256::digest(&bytes)),
            restore_source_id: source.map(|s| s.id),
            ecu_supply_v: voltage,
            expires_at_ms: now_ms() + 120_000,
            mode: before.mode.clone(),
            source: SOURCE.into(),
        };
        self.coding_plan = Some(Plan {
            review: review.clone(),
            before,
            after,
            created: Instant::now(),
            session_id: self.session.id.clone(),
        });
        self.sync();
        Ok(review)
    }
    fn coding_step(
        &mut self,
        index: usize,
        name: &str,
        status: &str,
        response: Option<String>,
        journal: &mut impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        self.session.coding_actions[index].steps.push(Step {
            name: name.into(),
            status: status.into(),
            timestamp_ms: now_ms(),
            response,
        });
        self.sync();
        journal(&self.session)
    }
    fn save_cic_service_history(
        &mut self,
        index: usize,
        plan: &Plan,
        expected: &[Block],
        voltage: f64,
        journal: &mut impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let f = plan.review.feature;
        let identity = language::parse_hex(&plan.before.identity.raw_record)?;
        let before: Vec<_> = plan.before.blocks.iter().map(|b| b.data.clone()).collect();
        let after: Vec<_> = expected.iter().map(|b| b.data.clone()).collect();
        let mut master: Option<(SavePermit, Vec<u8>)> = None;
        for stage in ["master_copy", "reference_crc"] {
            let live = self.comfort_capture(f)?;
            if live.identity.raw_record != plan.before.identity.raw_record
                || live.blocks != expected
            {
                return Err("CIC identity or working coding changed before saving".into());
            }
            self.comfort_recheck_conditions(voltage)?;
            self.coding_step(index, stage, "intent_logged", None, journal)?;
            let mut permit = match master.take() {
                Some((permit, reply)) => permit.crc(&reply),
                None => SavePermit::service_history(&before, &after, &identity),
            }
            .map_err(|e| e.to_string())?;
            let reply = self
                .transport
                .as_mut()
                .ok_or("Disconnected")?
                .cic_language_save(&mut permit)
                .map_err(|e| e.to_string());
            self.check_io()?;
            let reply = reply?;
            let ack = cic_save::acknowledged(&reply).map_err(|e| e.to_string());
            let step = self.session.coding_actions[index]
                .steps
                .last_mut()
                .expect("save intent recorded");
            step.status = if ack.is_ok() {
                "acknowledged"
            } else {
                "rejected_or_unexpected"
            }
            .into();
            step.response = Some(hex(&reply));
            self.sync();
            journal(&self.session)?;
            ack?;
            master = Some((permit, reply));
        }
        Ok(())
    }
    fn refresh_coding_capture(&mut self, readback: &Backup) {
        let Some(capture) = self
            .session
            .module_details
            .iter_mut()
            .find(|c| c.address == readback.feature.target())
        else {
            return;
        };
        if capture.stop_reason.as_deref() != Some("Coding verification pending") {
            return;
        }
        for block in &readback.blocks {
            let [hi, lo] = block.id.to_be_bytes();
            let request = [0x22, hi, lo];
            if let Some(item) = capture
                .items
                .iter_mut()
                .find(|i| i.coding_block && i.request == hex(&request))
            {
                let mut response = vec![0x62, hi, lo];
                response.extend(&block.data);
                let mut observed = inspection::decode(
                    &inspection::Request {
                        label: "Coding block",
                        payload: request.to_vec(),
                        coding_block: true,
                    },
                    Ok(response),
                );
                observed.label = item.label.clone();
                *item = observed;
            }
        }
        capture.finished = true;
        capture.stop_reason = None;
        capture.note = "Coding blocks refreshed from the verified read-back".into();
    }
    pub fn apply_coding(
        &mut self,
        dir: &Path,
        id: &str,
        confirmation: &str,
        conditions_confirmed: bool,
        mut journal: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let plan = self
            .coding_plan
            .take()
            .ok_or("Prepare this coding operation again before applying")?;
        if id != plan.review.id || confirmation != plan.review.confirmation || !conditions_confirmed
        {
            return Err("Exact confirmation and parked/power/backup conditions are required; no write was sent".into());
        }
        if plan.created.elapsed() > Duration::from_secs(120)
            || plan.session_id != self.session.id
            || plan.before.mode != self.session.mode
        {
            return Err("Coding plan expired or connection changed; prepare again".into());
        }
        let (saved, _, hash) = load_backup(dir, &plan.review.backup_id)?;
        if hash != plan.review.backup_sha256
            || saved.blocks != plan.before.blocks
            || saved.identity.raw_record != plan.before.identity.raw_record
        {
            return Err("Saved original changed; coding is blocked".into());
        }
        let f = plan.review.feature;
        let index = self.session.coding_actions.len();
        if index >= 32 {
            return Err("Save and reconnect before starting more coding operations".into());
        }
        self.session.coding_actions.push(Action {
            id: plan.review.id.clone(),
            timestamp_ms: now_ms(),
            feature: f,
            direction: plan.review.direction,
            status: "checking".into(),
            message: "Checking current module, complete original and parked conditions".into(),
            backup_id: plan.review.backup_id.clone(),
            backup_path: plan.review.backup_path.clone(),
            steps: vec![],
        });
        let result = (|| -> Result<(), String> {
            journal(&self.session)?;
            let current = self.comfort_capture(f)?;
            if current.identity.raw_record != plan.before.identity.raw_record
                || current.blocks != plan.before.blocks
            {
                return Err(
                    "Coding changed since preparation; no write was sent. Prepare a new review."
                        .into(),
                );
            }
            let (voltage, _) = self.parked_preflight()?;
            if self.comfort_block(f, f.block())? != plan.before.selected() {
                return Err("Selected block changed before writing".into());
            }
            if let Some(capture) = self.session.module_details.iter_mut().find(|c| {
                c.address == f.target()
                    && c.finished
                    && c.coding_requested
                    && c.items.first().and_then(|item| item.data.as_deref())
                        == Some(plan.before.identity.raw_record.as_str())
            }) {
                capture.finished = false;
                capture.stop_reason = Some("Coding verification pending".into());
            }
            self.coding_step(index, "block_write", "intent_logged", None, &mut journal)?;
            let mut permit =
                Permit::write(f, plan.before.selected(), &plan.after).map_err(|e| e.to_string())?;
            let result = self
                .transport
                .as_mut()
                .ok_or("Disconnected")?
                .comfort_coding(&mut permit);
            if let Err(error) = result {
                self.disconnect();
                return Err(error.to_string());
            }
            let reply = result.unwrap();
            self.check_io()?;
            let mut expected = vec![0x6E];
            expected.extend(f.block().to_be_bytes());
            if reply != expected {
                return Err(format!("Write was not positively acknowledged: {}. Outcome may be incomplete; no reset or automatic retry.",hex(&reply)));
            }
            self.coding_step(
                index,
                "block_write",
                "acknowledged",
                Some(hex(&reply)),
                &mut journal,
            )?;
            if self.comfort_block(f, f.block())? != plan.after {
                return Err(
                    "Write response arrived, but coding read-back differs before finalization"
                        .into(),
                );
            }
            self.coding_step(index, "working_readback", "verified", None, &mut journal)?;
            let mut expected = plan.before.blocks.clone();
            expected
                .iter_mut()
                .find(|b| b.id == f.block())
                .expect("validated block")
                .data = plan.after.clone();
            let cic_save = f == Feature::CicServiceHistory;
            if cic_save {
                self.save_cic_service_history(index, &plan, &expected, voltage, &mut journal)?;
            } else {
                self.comfort_recheck_conditions(voltage)?;
                if self.comfort_block(f, f.block())? != plan.after {
                    return Err("Working coding changed before restart; no restart was sent".into());
                }
                self.coding_step(index, "module_restart", "intent_logged", None, &mut journal)?;
                let mut permit = Permit::restart(f);
                let result = self
                    .transport
                    .as_mut()
                    .ok_or("Disconnected")?
                    .comfort_coding(&mut permit);
                if let Err(error) = result {
                    self.disconnect();
                    return Err(error.to_string());
                }
                let reply = result.unwrap();
                self.check_io()?;
                if !matches!(reply.as_slice(), [0x51] | [0x51, 1]) {
                    return Err(format!("Module restart was not positively acknowledged: {}. Preserve the record before retrying.",hex(&reply)));
                }
                self.coding_step(
                    index,
                    "module_restart",
                    "acknowledged",
                    Some(hex(&reply)),
                    &mut journal,
                )?;
                #[cfg(not(test))]
                std::thread::sleep(Duration::from_secs(2));
            }
            let readback = self.comfort_capture(f)?;
            if readback.identity.raw_record != plan.before.identity.raw_record
                || readback.blocks != expected
            {
                return Err("Final full coding read-back differs from the reviewed result".into());
            }
            self.refresh_coding_capture(&readback);
            self.coding_step(index, "complete_readback", "verified", None, &mut journal)?;
            let (status, message) = if cic_save {
                ("save_acknowledged_read_back", "CIC acknowledged master copy and reference CRC. All five working blocks match the review. Check the menu after a normal shutdown and startup.")
            } else {
                ("verified_after_restart", "Write and required restart acknowledged; every declared coding block verified. Check the feature on the car and after its next normal shutdown/startup.")
            };
            self.session.coding_actions[index].status = status.into();
            self.session.coding_actions[index].message = message.into();
            self.sync();
            journal(&self.session)
        })();
        if let Err(error) = &result {
            let attempted = self.session.coding_actions[index]
                .steps
                .iter()
                .any(|s| s.name == "block_write");
            self.session.coding_actions[index].status = if attempted {
                "stopped_check_outcome"
            } else {
                "blocked_before_write"
            }
            .into();
            self.session.coding_actions[index].message = if attempted {
                format!("{error} Original backup retained. Check the recorded outcome before any retry.")
            } else {
                format!("{error} No coding write or restart was sent. Original backup retained.")
            };
            self.sync();
            if let Err(storage) = journal(&self.session) {
                return Err(format!(
                    "{error}; saving the outcome also failed: {storage}"
                ));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{self, readonly::ReadOnlyTransport, TransportError};
    use std::sync::{atomic::AtomicBool, Arc, Mutex};
    fn sandbox() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "x5-comfort-tests-{}-{}-{}",
            std::process::id(),
            now_ms(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }
    fn cleanup(p: &Path) {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let absolute = p.canonicalize().unwrap();
        assert_eq!(absolute.parent(), Some(root.as_path()));
        assert!(absolute
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("x5-comfort-tests-"));
        fs::remove_dir_all(absolute).unwrap();
    }
    fn controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            super::super::fixture::WorkshopSimulator::parked_service(),
        )));
        c.connection = "connected".into();
        c
    }
    #[test]
    fn supported_features_finalize_verify_export_and_restore_the_exact_original() {
        for f in [
            Feature::DigitalSpeed,
            Feature::DigitalSpeedCorrection,
            Feature::EmptyBcPage,
            Feature::RemoteTailgateClosing,
            Feature::CicServiceHistory,
        ] {
            let dir = sandbox();
            let mut c = controller();
            let review = c.prepare_coding(&dir, f, Direction::Enable, None).unwrap();
            let (original, path, hash) = load_backup(&dir, &review.backup_id).unwrap();
            let bytes = fs::read(&path).unwrap();
            assert_eq!(original.blocks.len(), f.blocks().len());
            assert_eq!(original.feature.enabled(original.selected()), Some(false));
            assert!(c
                .session
                .traffic
                .iter()
                .all(|e| !e.request.starts_with("2E") && !e.request.starts_with("11")));
            c.apply_coding(&dir, &review.id, &review.confirmation, true, |s| {
                s.validate()
            })
            .unwrap();
            let cic = f == Feature::CicServiceHistory;
            assert_eq!(
                c.session.coding_actions.last().unwrap().status,
                if cic {
                    "save_acknowledged_read_back"
                } else {
                    "verified_after_restart"
                }
            );
            assert_eq!(c.session.coding_actions.last().unwrap().steps.len(), 6);
            c.session.validate().unwrap();
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|e| e.request.starts_with("2E"))
                    .count(),
                1
            );
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|e| e.request == "11 01")
                    .count(),
                usize::from(!cic)
            );
            if cic {
                let saves: Vec<_> = c
                    .session
                    .traffic
                    .iter()
                    .filter_map(|e| e.request.starts_with("31").then_some(e.request.as_str()))
                    .collect();
                assert_eq!(saves, ["31 62", "31 63"]);
                let after = c.comfort_capture(f).unwrap();
                assert_eq!(after.selected()[22] ^ original.selected()[22], 0x10);
                assert_eq!(
                    after.selected()[crate::transport::cic_language::SLOT],
                    original.selected()[crate::transport::cic_language::SLOT]
                );
            }
            assert_eq!(load_backup(&dir, &review.backup_id).unwrap().2, hash);
            assert_eq!(fs::read(path).unwrap(), bytes);
            assert!(super::super::model::csv(&c.session).contains("comfort_coding"));
            assert!(super::super::model::text_report(&c.session).contains("Comfort coding"));
            c.coding_prepare_at = None;
            let restore = c
                .prepare_coding(&dir, f, Direction::RestoreOriginal, Some(&review.backup_id))
                .unwrap();
            c.apply_coding(&dir, &restore.id, &restore.confirmation, true, |s| {
                s.validate()
            })
            .unwrap();
            assert_eq!(c.comfort_capture(f).unwrap().blocks, original.blocks);
            let exported = dir.join("portable.json");
            export_backup(&dir, &review.backup_id, &exported).unwrap();
            assert!(export_backup(&dir, &review.backup_id, &exported).is_err());
            let imported = dir.join("imported");
            fs::create_dir(&imported).unwrap();
            assert_eq!(
                import_backup(&imported, &exported).unwrap(),
                review.backup_id
            );
            cleanup(&dir);
        }
    }
    #[test]
    fn draft_is_bound_to_the_complete_observed_snapshot_and_updates_verified_capture() {
        let dir = sandbox();
        let mut c = controller();
        let f = Feature::CicServiceHistory;
        c.inspect_module(f.target(), true).unwrap();
        let before = c.comfort_capture(f).unwrap();
        let mut draft = DraftEvidence {
            report_id: c.session.id.clone(),
            definition_sha256: f.definition_sha().into(),
            snapshot_sha256: "0".repeat(64),
            after_sha256: format!(
                "{:x}",
                Sha256::digest(f.draft_bytes(before.selected()).unwrap())
            ),
        };
        assert!(c
            .prepare_coding_with_draft(&dir, f, Direction::Enable, None, Some(&draft))
            .is_err());
        assert!(c.coding_plan.is_none());
        c.coding_prepare_at = None;
        draft.snapshot_sha256 = before.snapshot_sha256().unwrap();
        let review = c
            .prepare_coding_with_draft(&dir, f, Direction::Enable, None, Some(&draft))
            .unwrap();
        c.apply_coding(&dir, &review.id, &review.confirmation, true, |s| {
            s.validate()
        })
        .unwrap();
        let capture = c
            .session
            .module_details
            .iter()
            .find(|c| c.address == f.target())
            .unwrap();
        assert!(capture.finished);
        let raw = capture
            .items
            .iter()
            .find(|r| r.request == "22 30 00")
            .unwrap()
            .data
            .as_deref()
            .unwrap();
        assert_eq!(f.enabled(&language::parse_hex(raw).unwrap()), Some(true));
        cleanup(&dir);
    }
    #[derive(Clone, Copy)]
    enum Failure {
        WrongIdentity,
        ShortBlock,
        LowPower,
        ChangedCoding,
        LostWriteAck,
        RejectedWrite,
        IgnoredWrite,
        WrongWriteAck,
        DropBeforeRestart,
        WrongPostReset,
        BriefReset,
    }
    struct Faulty {
        sim: super::super::fixture::WorkshopSimulator,
        failure: Failure,
        changed: Arc<AtomicBool>,
        writes: Arc<Mutex<Vec<Vec<u8>>>>,
        written: bool,
        restarted: bool,
    }
    impl Transport for Faulty {
        fn name(&self) -> &'static str {
            "fault-injected synthetic E70"
        }
        fn request(&mut self, t: u8, p: &[u8]) -> transport::Result<Vec<u8>> {
            let mut b = self.sim.request(t, p)?;
            match self.failure {
                Failure::WrongIdentity if t == 0x60 && p == [0x1A, 0x80] => b[8] ^= 1,
                Failure::ShortBlock if t == 0x60 && p == [0x22, 0x30, 1] => {
                    b.pop();
                }
                Failure::LowPower if t == 0x12 && p == [1, 0x42] => {
                    b = vec![0x41, 0x42, 0x2E, 0xE0]
                }
                Failure::DropBeforeRestart if self.written && t == 0x12 && p == [1, 0x42] => {
                    b = vec![0x41, 0x42, 0x2E, 0xE0]
                }
                Failure::ChangedCoding
                    if self.changed.load(Ordering::Relaxed)
                        && t == 0x60
                        && p == [0x22, 0x30, 1] =>
                {
                    b[3] ^= 1
                }
                Failure::WrongPostReset if self.restarted && t == 0x60 && p == [0x22, 0x30, 1] => {
                    b[3] ^= 1
                }
                _ => {}
            }
            Ok(b)
        }
        fn comfort_coding(&mut self, p: &mut Permit) -> transport::Result<Vec<u8>> {
            let packet = p.packet()?;
            self.writes.lock().unwrap().push(packet.clone());
            if packet[0] == 0x2E {
                match self.failure {
                    Failure::RejectedWrite => return Ok(vec![0x7F, 0x2E, 0x31]),
                    Failure::IgnoredWrite => return Ok(vec![0x6E, 0x30, 0]),
                    Failure::WrongWriteAck => return Ok(vec![0x6E, 0x30, 1]),
                    _ => {}
                }
                let b = self.sim.comfort_coding(p)?;
                self.written = true;
                if matches!(self.failure, Failure::LostWriteAck) {
                    return Err(TransportError::Timeout);
                }
                return Ok(b);
            }
            let b = self.sim.comfort_coding(p)?;
            self.restarted = true;
            Ok(if matches!(self.failure, Failure::BriefReset) {
                vec![0x51]
            } else {
                b
            })
        }
    }
    fn fault_controller(
        failure: Failure,
    ) -> (Controller, Arc<AtomicBool>, Arc<Mutex<Vec<Vec<u8>>>>) {
        let flag = Arc::new(AtomicBool::new(false));
        let writes = Arc::new(Mutex::new(vec![]));
        let mut c = controller();
        c.transport = Some(ReadOnlyTransport::unpaced_with_cancel(
            Box::new(Faulty {
                sim: super::super::fixture::WorkshopSimulator::parked_service(),
                failure,
                changed: flag.clone(),
                writes: writes.clone(),
                written: false,
                restarted: false,
            }),
            c.cancel.clone(),
        ));
        (c, flag, writes)
    }
    #[test]
    fn wrong_identity_partial_backup_and_low_supply_never_prepare_a_write() {
        for failure in [
            Failure::WrongIdentity,
            Failure::ShortBlock,
            Failure::LowPower,
        ] {
            let dir = sandbox();
            let (mut c, _, writes) = fault_controller(failure);
            assert!(c
                .prepare_coding(&dir, Feature::DigitalSpeed, Direction::Enable, None)
                .is_err());
            assert!(c.coding_plan.is_none());
            assert!(writes.lock().unwrap().is_empty());
            cleanup(&dir);
        }
    }
    #[test]
    fn changed_coding_bad_confirmation_expiry_corrupted_backup_and_storage_failure_block_writes() {
        for case in 0..6 {
            let dir = sandbox();
            let (mut c, changed, writes) = fault_controller(Failure::ChangedCoding);
            let r = c
                .prepare_coding(&dir, Feature::DigitalSpeed, Direction::Enable, None)
                .unwrap();
            match case {
                0 => changed.store(true, Ordering::Relaxed),
                1 => {
                    c.coding_plan.as_mut().unwrap().created =
                        Instant::now() - Duration::from_secs(121)
                }
                2 => {
                    fs::write(backup_path(&dir, &r.backup_id).unwrap(), b"changed").unwrap();
                }
                _ => {}
            }
            let result = c.apply_coding(
                &dir,
                &r.id,
                if case == 3 { "wrong" } else { &r.confirmation },
                case != 4,
                |s| {
                    if case == 5 && s.coding_actions.last().is_some_and(|a| !a.steps.is_empty()) {
                        return Err("simulated disk failure".into());
                    }
                    Ok(())
                },
            );
            assert!(result.is_err());
            assert!(writes.lock().unwrap().is_empty());
            assert!(c.coding_plan.is_none());
            cleanup(&dir);
        }
    }
    #[test]
    fn failed_ignored_or_lost_write_never_restarts_retries_or_reports_success() {
        for failure in [
            Failure::LostWriteAck,
            Failure::RejectedWrite,
            Failure::IgnoredWrite,
            Failure::WrongWriteAck,
            Failure::DropBeforeRestart,
            Failure::WrongPostReset,
        ] {
            let dir = sandbox();
            let (mut c, _, writes) = fault_controller(failure);
            let r = c
                .prepare_coding(&dir, Feature::DigitalSpeed, Direction::Enable, None)
                .unwrap();
            assert!(c
                .apply_coding(&dir, &r.id, &r.confirmation, true, |s| s.validate())
                .is_err());
            let calls = writes.lock().unwrap();
            assert_eq!(calls.iter().filter(|p| p[0] == 0x2E).count(), 1);
            assert_eq!(
                calls.iter().filter(|p| p[0] == 0x11).count(),
                if matches!(failure, Failure::WrongPostReset) {
                    1
                } else {
                    0
                }
            );
            assert_eq!(
                c.session.coding_actions.last().unwrap().status,
                "stopped_check_outcome"
            );
            c.session.validate().unwrap();
            if matches!(failure, Failure::LostWriteAck) {
                assert_eq!(c.connection, "disconnected");
            }
            assert!(c.coding_plan.is_none());
            assert!(load_backup(&dir, &r.backup_id).is_ok());
            drop(calls);
            cleanup(&dir);
        }
    }
    #[test]
    fn both_documented_positive_reset_forms_are_accepted_then_verified() {
        let dir = sandbox();
        let (mut c, _, _) = fault_controller(Failure::BriefReset);
        let r = c
            .prepare_coding(&dir, Feature::DigitalSpeed, Direction::Enable, None)
            .unwrap();
        c.apply_coding(&dir, &r.id, &r.confirmation, true, |s| s.validate())
            .unwrap();
        assert_eq!(
            c.session.coding_actions.last().unwrap().status,
            "verified_after_restart"
        );
        cleanup(&dir);
    }
    #[test]
    fn cancellation_at_write_intent_sends_nothing_and_consumes_the_review() {
        let dir = sandbox();
        let (mut c, _, writes) = fault_controller(Failure::ChangedCoding);
        let r = c
            .prepare_coding(&dir, Feature::DigitalSpeed, Direction::Enable, None)
            .unwrap();
        let cancel = c.cancel.clone();
        assert!(c
            .apply_coding(&dir, &r.id, &r.confirmation, true, |s| {
                if s.coding_actions
                    .last()
                    .is_some_and(|a| a.steps.iter().any(|s| s.name == "block_write"))
                {
                    cancel.store(true, Ordering::Release);
                }
                Ok(())
            })
            .is_err());
        assert!(writes.lock().unwrap().is_empty());
        assert!(c
            .apply_coding(&dir, &r.id, &r.confirmation, true, |_| Ok(()))
            .is_err());
        cleanup(&dir);
    }
}
