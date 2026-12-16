// SPDX-License-Identifier: GPL-3.0-or-later
//! Reference-based CIC.C1A language-slot service. No generic ECU editor.
//! Paired reference traces and limits: docs/X5-ENGLISH-SERVICE.md.
use super::{core::Controller, identity, inspection, model::Session};
use crate::transport::{
    cic_language::{german_preserved, Permit, BLOCK_LEN, SLOT},
    cic_save::{acknowledged, SavePermit},
    readonly::{hex, now_ms},
    Transport,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

pub const SOURCE:&str="CIC.C1A language-slot mapping from paired FSW/NETTODAT references; save jobs extracted offline from owner-supplied CICR.PRG SHA-256 d52a4b3e41f33af822ccd017cf1eb6792c98d518719b7ebea620ad9d12a6ea0a. Reviewed workflow: working coding, master copy, reference CRC, read-back. Confirm English after normal vehicle shutdown/startup; real-car durable-save validation remains pending. See X5-CIC-SAVE-EVIDENCE.md.";
static PLAN_SEQUENCE: AtomicU64 = AtomicU64::new(0);
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    EnableEnglish,
    FinalizeEnglish,
    RestoreOriginal,
}
impl Direction {
    fn values(self) -> (u8, u8) {
        match self {
            Self::EnableEnglish => (6, 2),
            Self::FinalizeEnglish => (2, 2),
            Self::RestoreOriginal => (2, 6),
        }
    }
    pub fn confirmation(self) -> &'static str {
        match self {
            Self::EnableEnglish => "ENABLE ENGLISH",
            Self::FinalizeEnglish => "SAVE ENGLISH",
            Self::RestoreOriginal => "RESTORE ORIGINAL",
        }
    }
    fn summary(self) -> &'static str {
        match self {
            Self::EnableEnglish => {
                "Replace French with English (UK) in slot 2, copy coding to master storage and save its reference CRC"
            }
            Self::FinalizeEnglish => "Save the already-present English slot coding using the original German backup as the exact reference; no working-block rewrite",
            Self::RestoreOriginal => {
                "Restore and save the exact original German coding using the captured original backup"
            }
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub id: String,
    pub direction: Direction,
    pub summary: String,
    pub confirmation: String,
    pub offset: usize,
    pub before: u8,
    pub after: u8,
    pub changed_bytes: usize,
    #[serde(default = "default_working_write")]
    pub working_write_required: bool,
    pub backup_path: Option<String>,
    pub source: String,
    pub expires_at_ms: u64,
    pub ecu_supply_v: f64,
    pub restore_source_id: Option<String>,
}
fn default_working_write() -> bool {
    true
}
pub struct Plan {
    pub review: Review,
    blocks: Vec<Vec<u8>>,
    identity_raw: String,
    session_id: String,
    mode: String,
    created: Instant,
    restore_source: Option<PathBuf>,
    restore_blocks: Option<Vec<Vec<u8>>>,
}
#[derive(Deserialize)]
struct SavedBackup {
    format: String,
    mode: String,
    review: Review,
    identity_raw: String,
    original_blocks: Vec<Vec<u8>>,
}
#[derive(Serialize)]
pub struct BackupInfo {
    pub id: String,
    pub created_at_ms: u64,
    pub mode: String,
    pub path: String,
    pub sha256: String,
    pub label: String,
}
fn read_backup(path: &Path) -> Result<(SavedBackup, String), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Cannot read coding backup: {e}"))?;
    let mut bytes = Vec::new();
    file.take(super::model::MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > super::model::MAX_REPORT_BYTES {
        return Err("Coding backup exceeds size limit".into());
    }
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let mut sidecar = String::new();
    std::fs::File::open(path.with_extension("sha256"))
        .and_then(|f| f.take(256).read_to_string(&mut sidecar))
        .map_err(|e| format!("Cannot verify coding backup checksum: {e}"))?;
    if sidecar.trim() != digest {
        return Err("Coding backup checksum does not match; restore/write blocked".into());
    }
    let saved: SavedBackup =
        serde_json::from_slice(&bytes).map_err(|_| "Coding backup is unreadable")?;
    if saved.format != "cic-c1a-language-backup-v2"
        || !super::model::valid_id(&saved.review.id)
        || !matches!(saved.mode.as_str(), "simulator" | "vehicle")
        || saved.original_blocks.len() != 5
        || saved
            .original_blocks
            .iter()
            .any(|b| b.is_empty() || b.len() > 252)
        || !german_preserved(&saved.original_blocks[0])
    {
        return Err("Backup does not contain the supported original German coding layout".into());
    }
    let raw = parse_hex(&saved.identity_raw)?;
    let identity = identity::decode(0x63, &raw).ok_or("Backup CIC identity is unrecognized")?;
    if identity.profile.as_deref() != Some("CICR") || identity.coding_index != 0x1A {
        return Err("Backup is not from a CICR/C1A head unit".into());
    }
    Ok((saved, digest))
}
fn original_backup(dir: &Path, id: &str) -> Result<(SavedBackup, PathBuf), String> {
    if !super::model::valid_id(id) {
        return Err("Invalid original-backup ID".into());
    }
    let path = dir.join("cic-language-backups").join(format!("{id}.json"));
    let (saved, _) = read_backup(&path)?;
    if saved.review.id != id
        || saved.review.direction != Direction::EnableEnglish
        || saved.original_blocks[0][SLOT] != 6
        || saved.review.before != 6
        || saved.review.after != 2
    {
        return Err("Select an original German backup saved before enabling English".into());
    }
    Ok((saved, path))
}
/// Offline evidence comparison. This function never constructs a transport.
pub fn compare_report_to_original(
    original: &Path,
    session: &Session,
) -> Result<super::persistence::Check, String> {
    session.validate()?;
    let (saved, digest) = read_backup(original)?;
    if saved.review.direction != Direction::EnableEnglish
        || saved.review.before != 6
        || saved.review.after != 2
        || saved.original_blocks[0][SLOT] != 6
    {
        return Err("Select the original German pre-English backup".into());
    }
    if saved.mode != session.mode {
        return Err("Simulator and vehicle coding evidence cannot be compared".into());
    }
    let capture = session
        .module_details
        .iter()
        .find(|c| c.address == 0x63)
        .ok_or("The report has no CIC coding capture")?;
    super::persistence::compare(
        &saved.review.id,
        &digest,
        &saved.identity_raw,
        &saved.original_blocks,
        capture,
    )
}
fn copy_checked_backup(source: &Path, destination: &Path) -> Result<(), String> {
    let (_, digest) = read_backup(source)?;
    let mut bytes = Vec::new();
    std::fs::File::open(source)
        .map_err(|e| e.to_string())?
        .take(super::model::MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != digest {
        return Err("Backup changed during copying; nothing was exported/imported".into());
    }
    if destination.exists() || destination.with_extension("sha256").exists() {
        return Err("Destination already exists; original backups are never overwritten".into());
    }
    write_backup_files(destination, &bytes)
}
pub(super) fn write_backup_files(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > super::model::MAX_REPORT_BYTES {
        return Err("Coding backup exceeds size limit; write blocked".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Cannot create coding backup: {e}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("Cannot finish coding backup: {e}"))?;
    let digest = format!("{:x}\n", Sha256::digest(bytes));
    let mut checksum = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.with_extension("sha256"))
        .map_err(|e| format!("Cannot create backup checksum: {e}"))?;
    checksum
        .write_all(digest.as_bytes())
        .and_then(|_| checksum.sync_all())
        .map_err(|e| format!("Cannot save backup checksum: {e}"))
}
pub fn export_original_backup(dir: &Path, id: &str, destination: &Path) -> Result<(), String> {
    let (_, source) = original_backup(dir, id)?;
    if destination.extension().is_none_or(|e| e != "json") {
        return Err(
            "Choose a .json backup filename; its .sha256 checksum is saved beside it".into(),
        );
    }
    copy_checked_backup(&source, destination)
}
pub fn import_original_backup(dir: &Path, source: &Path) -> Result<String, String> {
    let (saved, digest) = read_backup(source)?;
    if saved.review.direction != Direction::EnableEnglish
        || saved.original_blocks[0][SLOT] != 6
        || saved.review.before != 6
        || saved.review.after != 2
    {
        return Err(
            "Only a saved original German pre-English coding backup can be imported".into(),
        );
    }
    let folder = dir.join("cic-language-backups");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let destination = folder.join(format!("{}.json", saved.review.id));
    if destination.exists() {
        let (_, existing) = read_backup(&destination)?;
        if existing != digest {
            return Err(
                "A different backup already has this ID; originals are never overwritten".into(),
            );
        }
    } else {
        copy_checked_backup(source, &destination)?;
    }
    Ok(saved.review.id)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub timestamp_ms: u64,
    pub direction: Direction,
    pub status: String,
    pub message: String,
    pub backup_path: String,
    #[serde(default)]
    pub restore_source_id: Option<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub timestamp_ms: u64,
    pub status: String,
    pub response: Option<String>,
}
pub(super) fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    s.split_whitespace()
        .map(|b| {
            if b.len() == 2 {
                u8::from_str_radix(b, 16).map_err(|_| "Invalid hex evidence".into())
            } else {
                Err("Invalid hex evidence".into())
            }
        })
        .collect()
}
impl Controller {
    pub fn language_backups(&self, dir: &Path) -> Result<Vec<BackupInfo>, String> {
        let folder = dir.join("cic-language-backups");
        if !folder.exists() {
            return Ok(vec![]);
        }
        let mut out = Vec::new();
        for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok((saved, path)) = original_backup(dir, id) {
                if self.transport.is_some() && saved.mode != self.session.mode {
                    continue;
                }
                let (_, sha256) = read_backup(&path)?;
                out.push(BackupInfo {
                    id: id.into(),
                    created_at_ms: saved.review.expires_at_ms.saturating_sub(120_000),
                    mode: saved.mode,
                    path: path.to_string_lossy().into(),
                    sha256,
                    label: "Original German coding · German slot 1 and master unchanged".into(),
                });
            }
        }
        out.sort_by_key(|b| std::cmp::Reverse(b.created_at_ms));
        Ok(out)
    }
    pub fn check_language_backup(&mut self, dir: &Path, id: &str) -> Result<(), String> {
        self.language_plan = None;
        let (saved, path) = original_backup(dir, id)?;
        if saved.mode != self.session.mode {
            return Err("Simulator and vehicle coding evidence cannot be compared".into());
        }
        // Built-in capture plan, pacing, cancellation and 30-second repeat
        // limit are reused. No preflight/write capability is created.
        self.inspect_module_matching(0x63, true, Some(&saved.identity_raw))?;
        let check = compare_report_to_original(&path, &self.session)?;
        self.session.language_checks.push(check);
        if self.session.language_checks.len() > 32 {
            self.session.language_checks.remove(0);
        }
        self.sync();
        Ok(())
    }
    pub(super) fn checked_request(&mut self, address: u8, p: &[u8]) -> Result<Vec<u8>, String> {
        let result = self
            .transport
            .as_mut()
            .ok_or("Cable is disconnected")?
            .request(address, p)
            .map_err(|e| e.to_string());
        self.check_io()?;
        result
    }
    fn language_identity(&mut self) -> Result<String, String> {
        let b = self.checked_request(0x63, &[0x1A, 0x80])?;
        if !b.starts_with(&[0x5A, 0x80]) {
            return Err("CIC identification did not succeed".into());
        }
        let i = identity::decode(0x63, &b[2..]).ok_or("Unrecognized CIC identity layout")?;
        if i.profile.as_deref() != Some("CICR") || i.coding_index != 0x1A {
            return Err("English service only supports the documented CICR coding index 1A".into());
        }
        Ok(i.raw_record)
    }
    fn language_block(&mut self, id: u8) -> Result<Vec<u8>, String> {
        let r = inspection::requests(true)
            .into_iter()
            .find(|r| r.payload == [0x22, 0x30, id])
            .ok_or("Unsupported coding block")?;
        let raw = self.checked_request(0x63, &r.payload)?;
        let item = inspection::decode(&r, Ok(raw));
        if let Some(e) = &item.error {
            return Err(e.clone());
        }
        let data = parse_hex(item.data.as_deref().ok_or("Coding data unavailable")?)?;
        if id == 0 && data.len() != BLOCK_LEN {
            return Err("CIC block 3000 does not match the documented 120-byte C1A layout".into());
        }
        if let Some(c) = self
            .session
            .module_details
            .iter_mut()
            .find(|c| c.address == 0x63)
        {
            if let Some(old) = c.items.iter_mut().find(|i| i.request == item.request) {
                *old = item;
            }
        }
        Ok(data)
    }
    pub(super) fn parked_preflight(&mut self) -> Result<(f64, Instant), String> {
        // SAE J1979 support bitmaps; no unsupported measurement is assumed zero.
        let mut masks = Vec::new();
        for base in [0u8, 0x20, 0x40] {
            let b = self.checked_request(0x12, &[1, base])?;
            if b.len() != 6 || b[..2] != [0x41, base] {
                return Err("Cannot verify engine measurement support".into());
            }
            if base == 0 && (b[3] & 0x18) != 0x18 {
                return Err(
                    "Verified RPM and vehicle-speed readings are required before coding".into(),
                );
            }
            if base < 0x40 && b[5] & 1 == 0 {
                return Err("ECU supply-voltage support cannot be verified".into());
            }
            masks.push(b);
        }
        if masks[2][2] & 0x40 == 0 {
            return Err("ECU supply voltage is not advertised; coding is blocked".into());
        }
        let mut volts = Vec::new();
        for _ in 0..2 {
            for pid in [0x0Cu8, 0x0D, 0x42] {
                let b = self.checked_request(0x12, &[1, pid])?;
                let len = if pid == 0x0D { 3 } else { 4 };
                if b.len() != len || b[..2] != [0x41, pid] {
                    return Err("A required preflight reading is unavailable".into());
                }
                match pid {
                    0x0C if b[2..] != [0, 0] => {
                        return Err("Switch the engine off before preparing/applying coding".into())
                    }
                    0x0D if b[2] != 0 => {
                        return Err("Vehicle must be stationary before coding".into())
                    }
                    0x42 => {
                        let v = u16::from_be_bytes([b[2], b[3]]) as f64 / 1000.;
                        if !(12.4..=14.9).contains(&v) {
                            return Err(format!(
                                "ECU supply is {v:.2} V; stable 12.4–14.9 V is required"
                            ));
                        }
                        volts.push(v);
                    }
                    _ => {}
                }
            }
        }
        if (volts[0] - volts[1]).abs() > 0.3 {
            return Err("Supply voltage is unstable; no coding request was sent".into());
        }
        Ok((volts[1], Instant::now()))
    }
    pub fn prepare_language(&mut self, direction: Direction) -> Result<Review, String> {
        if direction != Direction::EnableEnglish {
            return Err("Select the saved original German backup for restoration".into());
        }
        self.prepare_language_inner(direction, None)
    }
    pub fn prepare_original_restore(&mut self, dir: &Path, id: &str) -> Result<Review, String> {
        self.prepare_from_original(dir, id, Direction::RestoreOriginal)
    }
    pub fn prepare_from_original(
        &mut self,
        dir: &Path,
        id: &str,
        direction: Direction,
    ) -> Result<Review, String> {
        let original = original_backup(dir, id)?;
        if original.0.mode != self.session.mode {
            return Err("Simulator and vehicle backups cannot be interchanged".into());
        }
        self.prepare_language_inner(direction, Some(original))
    }
    fn prepare_language_inner(
        &mut self,
        direction: Direction,
        original: Option<(SavedBackup, PathBuf)>,
    ) -> Result<Review, String> {
        if self.transport.is_none() {
            return Err("Connect first".into());
        }
        if self
            .language_prepare_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            return Err("Wait 30 seconds between language preparation attempts".into());
        }
        self.clear_pending_writes();
        self.language_prepare_at = Some(Instant::now());
        self.language_plan = None;
        if !identity::has_profile(&self.session.identities, 0x63, "CICR", Some(0x1A))
            || !self
                .session
                .module_details
                .iter()
                .any(|c| c.address == 0x63)
        {
            self.inspect_module(0x63, true)?;
        }
        if !identity::has_profile(&self.session.identities, 0x63, "CICR", Some(0x1A)) {
            return Err("CICR/C1A identification is required".into());
        }
        let identity_raw = self.language_identity()?;
        let mut blocks = Vec::new();
        for id in 0..5 {
            blocks.push(self.language_block(id)?);
        }
        if !german_preserved(&blocks[0]) {
            return Err("The live German slot-1/master settings do not match this profile; no write is permitted".into());
        }
        if let Some((saved, _)) = &original {
            if identity_raw != saved.identity_raw {
                return Err(
                    "Original backup belongs to a different CIC identity; restore blocked".into(),
                );
            }
            let mut expected_current = saved.original_blocks.clone();
            expected_current[0][SLOT] = 2;
            let allowed = match direction {
                Direction::EnableEnglish => blocks == saved.original_blocks,
                Direction::FinalizeEnglish => blocks == expected_current,
                Direction::RestoreOriginal => {
                    blocks == expected_current || blocks == saved.original_blocks
                }
            };
            if !allowed {
                return Err("Live coding differs from the original backup beyond the English slot byte; automatic restoration is blocked".into());
            }
        }
        if direction != Direction::EnableEnglish && original.is_none() {
            return Err("Select the exact original German backup before saving existing coding or restoring".into());
        }
        let (required_before, after) = direction.values();
        let before = blocks[0][SLOT];
        if direction == Direction::EnableEnglish && before == after {
            return Err("English slot coding is already present. Select the original German backup and Prepare save existing English to finalize it without rewriting the working block.".into());
        }
        if before != required_before && !(direction == Direction::RestoreOriginal && before == 6) {
            return Err(format!(
                "Unexpected language-slot value {:02X}; this service will not guess a mapping",
                blocks[0][SLOT]
            ));
        }
        let (v, _) = self.parked_preflight()?;
        if self.cancel.load(Ordering::Acquire) {
            return Err("Preparation cancelled".into());
        }
        let now = now_ms();
        let review = Review {
            id: format!(
                "{}-{now}-{}",
                self.session.id,
                PLAN_SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ),
            direction,
            summary: direction.summary().into(),
            confirmation: direction.confirmation().into(),
            offset: SLOT,
            before,
            after,
            changed_bytes: usize::from(before != after),
            working_write_required: before != after,
            backup_path: None,
            source: SOURCE.into(),
            expires_at_ms: now + 120_000,
            ecu_supply_v: v,
            restore_source_id: original.as_ref().map(|(saved, _)| saved.review.id.clone()),
        };
        self.language_plan = Some(Plan {
            review: review.clone(),
            blocks,
            identity_raw,
            session_id: self.session.id.clone(),
            mode: self.session.mode.clone(),
            created: Instant::now(),
            restore_source: original.as_ref().map(|(_, path)| path.clone()),
            restore_blocks: original.map(|(saved, _)| saved.original_blocks),
        });
        self.sync();
        Ok(review)
    }
    pub fn backup_language_plan(&mut self, dir: &Path) -> Result<(), String> {
        let plan = self.language_plan.as_mut().ok_or("No language plan")?;
        let folder = dir.join("cic-language-backups");
        std::fs::create_dir_all(&folder)
            .map_err(|e| format!("Cannot create backup folder: {e}"))?;
        let path = folder.join(format!("{}.json", plan.review.id));
        let bytes=serde_json::to_vec_pretty(&serde_json::json!({"format":"cic-c1a-language-backup-v2","scope":"Coding blocks 3000-3004 only; not a direct master-memory dump, firmware, bootloader or system recovery","original_configuration":plan.review.direction==Direction::EnableEnglish && plan.blocks[0][SLOT]==6,"preserved_language":"German slot 1 and master","mode":plan.mode,"session":plan.session_id,"review":plan.review,"identity_raw":plan.identity_raw,"original_blocks":plan.blocks,"report":self.session})).map_err(|e|e.to_string())?;
        write_backup_files(&path, &bytes)?;
        plan.review.backup_path = Some(path.to_string_lossy().into());
        Ok(())
    }
    pub fn apply_language(
        &mut self,
        id: &str,
        confirmation: &str,
        stable_power_confirmed: bool,
        mut before_send: impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        let pending = self
            .language_plan
            .as_ref()
            .ok_or("Prepare and review a live language plan first")?;
        if id != pending.review.id
            || confirmation != pending.review.confirmation
            || !stable_power_confirmed
        {
            return Err(
                "The exact reviewed confirmation and stable-power acknowledgement are required"
                    .into(),
            );
        }
        let plan = self.language_plan.take().unwrap();
        if plan.created.elapsed() > Duration::from_secs(120)
            || plan.session_id != self.session.id
            || plan.mode != self.session.mode
        {
            return Err("Language plan expired or belongs to another connection".into());
        }
        let backup = PathBuf::from(
            plan.review
                .backup_path
                .as_deref()
                .ok_or("Original backup was not saved; write blocked")?,
        );
        if !backup.is_file() {
            return Err("Original backup is missing; write blocked".into());
        }
        let (saved, _) = read_backup(&backup)?;
        if saved.original_blocks != plan.blocks
            || saved.identity_raw != plan.identity_raw
            || saved.mode != plan.mode
            || saved.review.id != plan.review.id
        {
            return Err(
                "Original backup no longer matches the reviewed plan; write blocked".into(),
            );
        }
        if let Some(source) = &plan.restore_source {
            let (original, _) = read_backup(source)?;
            if original.review.direction != Direction::EnableEnglish
                || Some(&original.review.id) != plan.review.restore_source_id.as_ref()
                || original.mode != plan.mode
                || original.identity_raw != plan.identity_raw
                || Some(&original.original_blocks) != plan.restore_blocks.as_ref()
            {
                return Err("Selected original German backup changed; restore blocked".into());
            }
        }
        if self.language_identity()? != plan.identity_raw {
            return Err("CIC identity changed; prepare a new plan".into());
        }
        let (_, preflight_at) = self.parked_preflight()?;
        // Read target block last so the physical writer can require a fresh
        // matching read on its own connection, independently of the controller.
        for index in [1u8, 2, 3, 4, 0] {
            if self.language_block(index)? != plan.blocks[index as usize] {
                return Err("Coding data changed after preparation; no write sent".into());
            }
        }
        let mut changed = plan.blocks[0].clone();
        changed[SLOT] = plan.review.after;
        if let Some(original) = &plan.restore_blocks {
            let mut restored = plan.blocks.clone();
            restored[0] = changed.clone();
            let mut intended = original.clone();
            intended[0][SLOT] = plan.review.after;
            if restored != intended {
                return Err(
                    "Proposed restoration does not exactly match the original coding backup".into(),
                );
            }
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err("Cancelled before coding".into());
        }
        if self.session.language_actions.len() == 32 {
            self.session.language_actions.remove(0);
        }
        self.session.language_actions.push(Action {
            id: plan.review.id.clone(),
            timestamp_ms: now_ms(),
            direction: plan.review.direction,
            status: "intent_logged".into(),
            message: plan.review.summary.clone(),
            backup_path: backup.to_string_lossy().into(),
            restore_source_id: plan.review.restore_source_id.clone(),
            steps: if plan.review.working_write_required {
                vec![Step {
                    name: "working_write".into(),
                    timestamp_ms: now_ms(),
                    status: "intent_logged".into(),
                    response: None,
                }]
            } else {
                vec![]
            },
        });
        self.sync();
        if let Err(e) = before_send(&self.session) {
            self.session.language_actions.last_mut().unwrap().status =
                "not_sent_storage_error".into();
            return Err(e);
        }
        if preflight_at.elapsed() > Duration::from_secs(5) {
            self.session.language_actions.last_mut().unwrap().status =
                "not_sent_stale_preflight".into();
            return Err("Preflight became stale before writing; no request sent".into());
        }
        let mut expected = plan.blocks.clone();
        expected[0] = changed.clone();
        let original = plan.restore_blocks.as_ref().unwrap_or(&plan.blocks);
        let outcome = (|| -> Result<(), String> {
            if plan.review.working_write_required {
                let mut permit =
                    Permit::new(&plan.blocks[0], &changed).map_err(|e| e.to_string())?;
                let reply = self
                    .transport
                    .as_mut()
                    .ok_or("Cable disconnected")?
                    .cic_language_write(&mut permit)
                    .map_err(|e| e.to_string())?;
                self.record_language_reply(&reply, reply == [0x6E, 0x30, 0]);
                if reply != [0x6E, 0x30, 0] {
                    return Err(format!("Coding not acknowledged: {}", hex(&reply)));
                }
                self.verify_language_blocks(&expected)?;
            }
            // The permanent-save operations cover coding storage, not just
            // the slot byte. Re-check identity, vehicle state and ALL blocks
            // before EACH operation; do not save unknown working changes.
            self.prepare_language_save(
                "master_copy",
                &plan.identity_raw,
                &expected,
                &mut before_send,
            )?;
            let identity = parse_hex(&plan.identity_raw)?;
            let mut master =
                SavePermit::master(original, &expected, &identity).map_err(|e| e.to_string())?;
            let master_reply = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .cic_language_save(&mut master)
                .map_err(|e| e.to_string())?;
            let ack = acknowledged(&master_reply).map_err(|e| e.to_string());
            self.record_language_reply(&master_reply, ack.is_ok());
            ack?;
            self.prepare_language_save(
                "reference_crc",
                &plan.identity_raw,
                &expected,
                &mut before_send,
            )?;
            let mut crc = master.crc(&master_reply).map_err(|e| e.to_string())?;
            let crc_reply = self
                .transport
                .as_mut()
                .ok_or("Cable disconnected")?
                .cic_language_save(&mut crc)
                .map_err(|e| e.to_string())?;
            let ack = acknowledged(&crc_reply).map_err(|e| e.to_string());
            self.record_language_reply(&crc_reply, ack.is_ok());
            ack?;
            self.verify_language_blocks(&expected)?;
            Ok(())
        })();
        let action = self.session.language_actions.last_mut().unwrap();
        match &outcome {
            Ok(()) => {
                action.status = "save_acknowledged_read_back".into();
                action.message = match plan.review.direction {
                    Direction::EnableEnglish | Direction::FinalizeEnglish => "CIC acknowledged master-copy and reference-CRC saving; all five captured working blocks match the reviewed English configuration, with German slot 1/master preserved. Persistence after shutdown is not yet verified: confirm English after a normal locked shutdown/startup and use the read-only comparison. No reset or firmware flash was sent.",
                    Direction::RestoreOriginal => "CIC acknowledged master-copy and reference-CRC saving; all five captured working blocks match the original German backup. Persistence after shutdown is not yet verified: check after normal shutdown/startup. No firmware or system image was written.",
                }.into();
            }
            Err(e) => {
                action.status = "unverified_attempt".into();
                action.message=format!("{e}. A working write or master/CRC save may have occurred; inspect the recorded steps. No automatic retry, reset or rollback. Preserve the original backup and re-identify before reviewing recovery.");
            }
        }
        self.sync();
        if outcome.is_err() {
            if let Some(capture) = self
                .session
                .module_details
                .iter_mut()
                .find(|c| c.address == 0x63)
            {
                capture.finished = false;
                capture.stop_reason = Some("Language operation verification is incomplete. Earlier successful bytes are retained as evidence; use a fresh read-only capture after reconnecting before drawing conclusions about current coding.".into());
            }
            self.disconnect();
        }
        outcome
    }
    fn verify_language_blocks(&mut self, expected: &[Vec<u8>]) -> Result<(), String> {
        for index in [1u8, 2, 3, 4, 0] {
            if self.language_block(index)? != expected[index as usize] {
                return Err(format!("Coding block 30{index:02X} differs from the reviewed configuration; no further save operation permitted"));
            }
        }
        Ok(())
    }
    fn prepare_language_save(
        &mut self,
        name: &str,
        identity: &str,
        expected: &[Vec<u8>],
        journal: &mut impl FnMut(&Session) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.language_identity()? != identity {
            return Err("CIC identity changed before saving".into());
        }
        let (_, preflight) = self.parked_preflight()?;
        self.verify_language_blocks(expected)?;
        let action = self
            .session
            .language_actions
            .last_mut()
            .ok_or("No reviewed language action")?;
        action.status = format!("{name}_intent");
        action.steps.push(Step {
            name: name.into(),
            timestamp_ms: now_ms(),
            status: "intent_logged".into(),
            response: None,
        });
        self.sync();
        journal(&self.session)
            .map_err(|e| format!("Cannot journal {name}; no further request sent: {e}"))?;
        if preflight.elapsed() > Duration::from_secs(5) {
            return Err("State checks became stale before CIC save".into());
        }
        Ok(())
    }
    fn record_language_reply(&mut self, reply: &[u8], positive: bool) {
        if let Some(step) = self
            .session
            .language_actions
            .last_mut()
            .and_then(|a| a.steps.last_mut())
        {
            step.status = if positive {
                "acknowledged"
            } else {
                "rejected_or_unexpected"
            }
            .into();
            step.response = Some(hex(reply));
        }
        self.sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        transport::{readonly::ReadOnlyTransport, TransportError},
        x5::fixture::WorkshopSimulator,
    };
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize},
        Arc,
    };
    fn controller() -> Controller {
        let mut c = Controller::new(Arc::new(AtomicBool::new(false)));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(
            WorkshopSimulator::parked_service(),
        )));
        c.connection = "connected".into();
        c
    }
    fn backup(c: &mut Controller, label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "x5-language-{}-{}-{label}",
            std::process::id(),
            now_ms()
        ));
        c.backup_language_plan(&dir).unwrap();
        dir
    }
    #[test]
    fn english_then_saved_original_restore_preserves_german_and_backup_exactly() {
        let mut c = controller();
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "enable");
        let path = c
            .language_plan
            .as_ref()
            .unwrap()
            .review
            .backup_path
            .clone()
            .unwrap();
        let original_bytes = std::fs::read(&path).unwrap();
        let original_blocks = c.language_plan.as_ref().unwrap().blocks.clone();
        assert!(german_preserved(&original_blocks[0]));
        let mut journaled = false;
        c.apply_language(&p.id, &p.confirmation, true, |_| {
            journaled = true;
            Ok(())
        })
        .unwrap();
        assert!(journaled);
        assert!(c.language_plan.is_none());
        assert_eq!(
            c.session.language_actions[0].status,
            "save_acknowledged_read_back"
        );
        assert_eq!(
            c.session
                .traffic
                .iter()
                .filter(|e| e.request.starts_with("2E "))
                .count(),
            1
        );
        c.language_prepare_at = None;
        assert_eq!(c.language_backups(&dir).unwrap().len(), 1);
        let restore = c.prepare_original_restore(&dir, &p.id).unwrap();
        assert_eq!(restore.confirmation, "RESTORE ORIGINAL");
        assert_eq!(restore.restore_source_id.as_deref(), Some(p.id.as_str()));
        c.backup_language_plan(&dir).unwrap();
        c.apply_language(&restore.id, &restore.confirmation, true, |_| Ok(()))
            .unwrap();
        assert_eq!(c.session.language_actions.len(), 2);
        assert!(c
            .session
            .language_actions
            .iter()
            .all(|a| a.status == "save_acknowledged_read_back"));
        for n in 0..5 {
            assert_eq!(c.language_block(n).unwrap(), original_blocks[n as usize]);
        }
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert_eq!(
            c.language_backups(&dir).unwrap().len(),
            1,
            "the English pre-restore snapshot is not an original German backup"
        );
        assert_eq!(
            c.session.language_actions[1].restore_source_id.as_deref(),
            Some(p.id.as_str())
        );
    }
    #[test]
    fn missing_backup_confirmation_and_failed_journal_block_transmission() {
        let mut c = controller();
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        assert!(c.apply_language(&p.id, "wrong", true, |_| Ok(())).is_err());
        assert!(c
            .apply_language(&p.id, &p.confirmation, false, |_| Ok(()))
            .is_err());
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap_err()
            .contains("backup"));
        assert!(!c
            .session
            .traffic
            .iter()
            .any(|e| e.request.starts_with("2E")));
        let mut c = controller();
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "journal");
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Err("disk full".into()))
            .unwrap_err()
            .contains("disk full"));
        assert!(!c
            .session
            .traffic
            .iter()
            .any(|e| e.request.starts_with("2E")));
        assert_eq!(
            c.session.language_actions[0].status,
            "not_sent_storage_error"
        );
    }
    struct Faults {
        inner: WorkshopSimulator,
        kind: u8,
        drift: Arc<AtomicBool>,
        writes: Arc<AtomicUsize>,
    }
    impl Transport for Faults {
        fn name(&self) -> &'static str {
            "language negative-case fixture"
        }
        fn request(&mut self, a: u8, p: &[u8]) -> crate::transport::Result<Vec<u8>> {
            // Synthetic power-loss case: acknowledged working data need not be
            // durable. This models a verification limit, not CIC firmware.
            if self.kind == 7 && self.drift.swap(false, Ordering::AcqRel) {
                self.inner.simulate_power_cycle();
            }
            if self.kind == 8 && a == 0x63 && p == [0x22, 0x30, 2] {
                return Err(TransportError::Timeout);
            }
            let mut b = self.inner.request(a, p)?;
            if a == 0x12
                && p == [1, 0x42]
                && ((self.kind == 16 && self.writes.load(Ordering::Relaxed) > 0)
                    || (self.kind == 17 && self.drift.load(Ordering::Acquire)))
            {
                b = vec![0x41, 0x42, 0x2E, 0xE0];
            }
            if self.kind == 9 && a == 0x63 && p == [0x1A, 0x80] {
                b[2 + 10] = b'Y';
            }
            if a == 0x12 {
                match (self.kind, p) {
                    (1, [1, 0x0D]) => b = vec![0x41, 0x0D, 1],
                    (2, [1, 0x0C]) => b = vec![0x41, 0x0C, 0x0B, 0xB8],
                    (3, [1, 0x42]) => b = vec![0x41, 0x42, 0x2E, 0xE0],
                    (4, [1, 0]) => b = vec![0x41, 0, 0, 0, 0, 0],
                    _ => {}
                }
            }
            if a == 0x63 && p == [0x22, 0x30, 0] && self.drift.load(Ordering::Acquire) {
                b[3] ^= 1;
            }
            Ok(b)
        }
        fn cic_language_write(&mut self, p: &mut Permit) -> crate::transport::Result<Vec<u8>> {
            self.writes.fetch_add(1, Ordering::Relaxed);
            let b = self.inner.cic_language_write(p)?;
            if self.kind == 6 {
                self.drift.store(true, Ordering::Release);
            }
            if self.kind == 5 {
                Err(TransportError::Timeout)
            } else {
                Ok(b)
            }
        }
        fn cic_language_save(&mut self, p: &mut SavePermit) -> crate::transport::Result<Vec<u8>> {
            let packet = p.packet()?;
            if (self.kind == 10 && packet == [0x31, 0x62])
                || (self.kind == 12 && packet == [0x31, 0x63])
            {
                return Ok(vec![0x7F, 0x31, 0x22]);
            }
            let b = self.inner.cic_language_save(p)?;
            if self.kind == 17 && packet == [0x31, 0x62] {
                self.drift.store(true, Ordering::Release);
            }
            if (self.kind == 11 && packet == [0x31, 0x62])
                || (self.kind == 13 && packet == [0x31, 0x63])
            {
                return Err(TransportError::Timeout);
            }
            if self.kind == 14 && packet == [0x31, 0x63] {
                self.drift.store(true, Ordering::Release);
            }
            Ok(b)
        }
    }
    fn fault_controller(kind: u8) -> (Controller, Arc<AtomicBool>, Arc<AtomicUsize>) {
        let mut c = controller();
        let drift = Arc::new(AtomicBool::new(false));
        let writes = Arc::new(AtomicUsize::new(0));
        c.transport = Some(ReadOnlyTransport::unpaced(Box::new(Faults {
            inner: WorkshopSimulator::parked_service(),
            kind,
            drift: drift.clone(),
            writes: writes.clone(),
        })));
        (c, drift, writes)
    }
    #[test]
    fn moving_running_low_voltage_or_unsupported_readings_block_preparation() {
        for kind in 1..=4 {
            let (mut c, _, writes) = fault_controller(kind);
            assert!(c.prepare_language(Direction::EnableEnglish).is_err());
            assert_eq!(writes.load(Ordering::Relaxed), 0);
            assert!(c.language_plan.is_none());
        }
    }
    #[test]
    fn uncommitted_working_coding_is_lost_in_a_synthetic_power_cycle() {
        let (mut c, power_cycle, writes) = fault_controller(7);
        c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "volatile-coding");
        let path = c
            .language_plan
            .as_ref()
            .unwrap()
            .review
            .backup_path
            .clone()
            .unwrap();
        let original = std::fs::read(&path).unwrap();
        legacy_working_only(&mut c);
        assert_eq!(c.language_block(0).unwrap()[SLOT], 2);
        assert!(c.session.language_actions.is_empty());
        power_cycle.store(true, Ordering::Release);
        assert_eq!(c.language_block(0).unwrap()[SLOT], 6);
        assert_eq!(
            writes.load(Ordering::Relaxed),
            1,
            "no automatic recoding after reversion"
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
    fn legacy_working_only(c: &mut Controller) {
        let before = c.language_block(0).unwrap();
        let mut after = before.clone();
        after[SLOT] = 2;
        let mut permit = Permit::new(&before, &after).unwrap();
        c.transport
            .as_mut()
            .unwrap()
            .cic_language_write(&mut permit)
            .unwrap();
    }
    #[test]
    fn live_comparison_detects_reversion_without_recoding_or_changing_the_original_backup() {
        let (mut c, power_cycle, writes) = fault_controller(7);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "check-reversion");
        let path = c
            .language_plan
            .as_ref()
            .unwrap()
            .review
            .backup_path
            .clone()
            .unwrap();
        let original = std::fs::read(&path).unwrap();
        legacy_working_only(&mut c);
        let mut fresh = controller();
        fresh.transport = c.transport.take();
        c = fresh;
        power_cycle.store(true, Ordering::Release);
        c.check_language_backup(&dir, &p.id).unwrap();
        assert_eq!(
            c.session.language_checks[0].state,
            super::super::persistence::State::OriginalCodingObserved
        );
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(c.language_plan.is_none());
        c.session.validate().unwrap();
        let round_trip: Session =
            serde_json::from_slice(&serde_json::to_vec(&c.session).unwrap()).unwrap();
        assert_eq!(round_trip.language_checks.len(), 1);
        assert!(super::super::model::csv(&round_trip).contains("language_check"));
        assert!(super::super::model::text_report(&round_trip)
            .contains("Read-only CIC coding comparison"));
        assert!(c
            .check_language_backup(&dir, &p.id)
            .unwrap_err()
            .contains("30 seconds"));
    }
    #[test]
    fn comparison_requires_valid_original_provenance_and_never_sends_a_write() {
        let mut c = controller();
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "check-original");
        c.session.mode = "vehicle".into();
        let before = c.transport.as_ref().unwrap().traffic.len();
        assert!(c
            .check_language_backup(&dir, &p.id)
            .unwrap_err()
            .contains("Simulator and vehicle"));
        assert_eq!(c.transport.as_ref().unwrap().traffic.len(), before);
        let mut fresh = controller();
        fresh.transport = c.transport.take();
        c = fresh;
        c.check_language_backup(&dir, &p.id).unwrap();
        assert!(c
            .session
            .traffic
            .iter()
            .all(|e| !e.request.starts_with("2E ")));
        let path = dir
            .join("cic-language-backups")
            .join(format!("{}.json", p.id));
        let check = compare_report_to_original(&path, &c.session).unwrap();
        assert_eq!(
            check.state,
            super::super::persistence::State::OriginalCodingObserved
        );
        std::fs::write(path.with_extension("sha256"), "0".repeat(64)).unwrap();
        let before = c.transport.as_ref().unwrap().traffic.len();
        assert!(c
            .check_language_backup(&dir, &p.id)
            .unwrap_err()
            .contains("checksum"));
        assert_eq!(c.transport.as_ref().unwrap().traffic.len(), before);
    }
    #[test]
    fn live_comparison_recognizes_english_and_preserves_unrelated_coding_differences() {
        let (mut c, drift, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "check-english");
        c.apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap();
        let mut fresh = controller();
        fresh.transport = c.transport.take();
        c = fresh;
        c.check_language_backup(&dir, &p.id).unwrap();
        assert_eq!(
            c.session.language_checks[0].state,
            super::super::persistence::State::EnglishCodingObserved
        );
        // Use a fresh connection/capture fixture to exercise the other-change
        // branch without waiting for or bypassing the capture repeat limit.
        let mut other = controller();
        other.transport = c.transport.take();
        drift.store(true, Ordering::Release);
        other.check_language_backup(&dir, &p.id).unwrap();
        assert_eq!(
            other.session.language_checks[0].state,
            super::super::persistence::State::OtherCodingObserved
        );
        assert_eq!(writes.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn wrong_identity_stops_before_other_reads_and_partial_capture_never_passes() {
        for kind in [8, 9] {
            let mut c = controller();
            let p = c.prepare_language(Direction::EnableEnglish).unwrap();
            let dir = backup(&mut c, &format!("check-failure-{kind}"));
            let (mut c, _, writes) = fault_controller(kind);
            assert!(c.check_language_backup(&dir, &p.id).is_err());
            assert!(c.session.language_checks.is_empty());
            assert!(!c.session.module_details[0].finished);
            assert!(c.session.module_details[0].stop_reason.is_some());
            assert_eq!(writes.load(Ordering::Relaxed), 0);
            if kind == 9 {
                assert_eq!(c.session.traffic.len(), 1);
                assert_eq!(c.session.traffic[0].request, "1A 80");
            }
            c.session.validate().unwrap();
        }
    }
    #[test]
    fn changed_live_data_and_cancellation_prevent_a_write() {
        let (mut c, drift, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "drift");
        drift.store(true, Ordering::Release);
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap_err()
            .contains("changed"));
        assert_eq!(writes.load(Ordering::Relaxed), 0);
        let (mut c, _, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "cancel");
        c.cancel.store(true, Ordering::Release);
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .is_err());
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn uncertain_write_is_not_retried_and_closes_the_connection() {
        for kind in [5, 6] {
            let (mut c, _, writes) = fault_controller(kind);
            let p = c.prepare_language(Direction::EnableEnglish).unwrap();
            backup(&mut c, "timeout");
            assert!(c
                .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
                .is_err());
            assert_eq!(writes.load(Ordering::Relaxed), 1);
            assert!(c.transport.is_none());
            assert!(c.language_plan.is_none());
            assert_eq!(c.session.language_actions[0].status, "unverified_attempt");
        }
    }
    #[test]
    fn uncertain_write_at_traffic_retention_limit_remains_saveable() {
        let (mut c, _, writes) = fault_controller(5);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "full-journal");
        let traffic = &mut c.transport.as_mut().unwrap().traffic;
        let entry = traffic[0].clone();
        *traffic = vec![entry; 4096];
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .is_err());
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        assert_eq!(c.session.traffic.len(), 4096);
        assert_eq!(c.session.language_actions[0].status, "unverified_attempt");
        c.session.validate().unwrap();
        assert!(
            serde_json::to_vec(&c.session).unwrap().len()
                < super::super::model::MAX_REPORT_BYTES as usize
        );
    }
    #[test]
    fn expired_plan_and_modified_backup_cannot_authorize_a_write() {
        let (mut c, _, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "expired");
        c.language_plan.as_mut().unwrap().created = Instant::now() - Duration::from_secs(121);
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap_err()
            .contains("expired"));
        assert_eq!(writes.load(Ordering::Relaxed), 0);
        let (mut c, _, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        backup(&mut c, "modified");
        let file = c
            .language_plan
            .as_ref()
            .unwrap()
            .review
            .backup_path
            .clone()
            .unwrap();
        std::fs::write(file, b"{}").unwrap();
        assert!(c
            .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap_err()
            .contains("checksum"));
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn restore_requires_original_same_identity_same_mode_and_unchanged_other_bytes() {
        let (mut c, drift, writes) = fault_controller(0);
        assert!(c.prepare_language(Direction::RestoreOriginal).is_err());
        assert!(c
            .prepare_original_restore(Path::new("unused"), "../outside")
            .is_err());
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "restore-guards");
        c.apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap();
        let mut different_mode = controller();
        different_mode.session.mode = "vehicle".into();
        assert!(different_mode.language_backups(&dir).unwrap().is_empty());
        assert!(different_mode
            .prepare_original_restore(&dir, &p.id)
            .unwrap_err()
            .contains("interchanged"));
        c.language_prepare_at = None;
        drift.store(true, Ordering::Release);
        assert!(c
            .prepare_original_restore(&dir, &p.id)
            .unwrap_err()
            .contains("beyond"));
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        drift.store(false, Ordering::Release);
        c.language_prepare_at = None;
        let path = dir
            .join("cic-language-backups")
            .join(format!("{}.json", p.id));
        let mut data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let raw = data["identity_raw"]
            .as_str()
            .unwrap()
            .replacen("00 00 09", "00 00 08", 1);
        data["identity_raw"] = raw.into();
        let bytes = serde_json::to_vec(&data).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        std::fs::write(
            path.with_extension("sha256"),
            format!("{:x}", Sha256::digest(&bytes)),
        )
        .unwrap();
        assert!(c
            .prepare_original_restore(&dir, &p.id)
            .unwrap_err()
            .contains("different CIC identity"));
        assert_eq!(writes.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn original_backup_corruption_after_restore_review_prevents_transmission() {
        let (mut c, _, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "restore-source-corrupt");
        c.apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
            .unwrap();
        c.language_prepare_at = None;
        let restore = c.prepare_original_restore(&dir, &p.id).unwrap();
        c.backup_language_plan(&dir).unwrap();
        let path = dir
            .join("cic-language-backups")
            .join(format!("{}.json", p.id));
        std::fs::write(path, b"{}").unwrap();
        assert!(c
            .apply_language(&restore.id, &restore.confirmation, true, |_| Ok(()))
            .unwrap_err()
            .contains("checksum"));
        assert_eq!(writes.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn original_language_byte_alone_does_not_prove_original_coding_is_restored() {
        let (mut c, drift, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "already-original");
        // Slot 2 still has its original value, but another byte differs.
        drift.store(true, Ordering::Release);
        c.language_prepare_at = None;
        assert!(c
            .prepare_original_restore(&dir, &p.id)
            .unwrap_err()
            .contains("beyond"));
        drift.store(false, Ordering::Release);
        c.language_prepare_at = None;
        let restore = c.prepare_original_restore(&dir, &p.id).unwrap();
        assert_eq!(restore.changed_bytes, 0);
        assert!(!restore.working_write_required);
        c.backup_language_plan(&dir).unwrap();
        c.apply_language(&restore.id, &restore.confirmation, true, |_| Ok(()))
            .unwrap();
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
    #[test]
    fn master_crc_order_is_journaled_and_english_and_restore_survive_synthetic_cycles() {
        let (mut c, cycle, writes) = fault_controller(7);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "durable-cycle");
        let original = c.language_plan.as_ref().unwrap().blocks.clone();
        let mut journals = Vec::new();
        c.apply_language(&p.id, &p.confirmation, true, |s| {
            journals.push(s.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(journals.len(), 3);
        assert_eq!(journals[1].language_actions[0].status, "master_copy_intent");
        assert_eq!(
            journals[2].language_actions[0].status,
            "reference_crc_intent"
        );
        assert!(!journals[1]
            .traffic
            .iter()
            .any(|t| t.request.starts_with("31 ")));
        assert!(journals[2].traffic.iter().any(|t| t.request == "31 62"));
        assert!(!journals[2].traffic.iter().any(|t| t.request == "31 63"));
        assert!(c.session.language_actions[0]
            .steps
            .iter()
            .all(|s| s.status == "acknowledged"));
        cycle.store(true, Ordering::Release);
        assert_eq!(c.language_block(0).unwrap()[SLOT], 2);
        c.language_prepare_at = None;
        let r = c.prepare_original_restore(&dir, &p.id).unwrap();
        c.backup_language_plan(&dir).unwrap();
        c.apply_language(&r.id, &r.confirmation, true, |_| Ok(()))
            .unwrap();
        cycle.store(true, Ordering::Release);
        for n in 0..5 {
            assert_eq!(c.language_block(n).unwrap(), original[n as usize]);
        }
        assert_eq!(writes.load(Ordering::Relaxed), 2);
        assert_eq!(
            c.session
                .traffic
                .iter()
                .filter(|t| t.request == "31 62")
                .count(),
            2
        );
        assert_eq!(
            c.session
                .traffic
                .iter()
                .filter(|t| t.request == "31 63")
                .count(),
            2
        );
    }
    #[test]
    fn already_present_english_is_saved_without_another_working_write() {
        let (mut c, cycle, writes) = fault_controller(7);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "finish-english");
        let path = c
            .language_plan
            .as_ref()
            .unwrap()
            .review
            .backup_path
            .clone()
            .unwrap();
        let original = std::fs::read(&path).unwrap();
        legacy_working_only(&mut c);
        c.language_prepare_at = None;
        let f = c
            .prepare_from_original(&dir, &p.id, Direction::FinalizeEnglish)
            .unwrap();
        assert_eq!(f.confirmation, "SAVE ENGLISH");
        assert_eq!(f.changed_bytes, 0);
        assert!(!f.working_write_required);
        c.backup_language_plan(&dir).unwrap();
        c.apply_language(&f.id, &f.confirmation, true, |_| Ok(()))
            .unwrap();
        cycle.store(true, Ordering::Release);
        assert_eq!(c.language_block(0).unwrap()[SLOT], 2);
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        assert_eq!(c.session.language_actions[0].steps.len(), 2);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(c.language_backups(&dir).unwrap().len(), 1);
    }
    #[test]
    fn rejected_lost_or_mismatched_saves_stop_without_retry_or_rollback() {
        for kind in 10..=14 {
            let (mut c, _, writes) = fault_controller(kind);
            let p = c.prepare_language(Direction::EnableEnglish).unwrap();
            let _dir = backup(&mut c, &format!("save-failure-{kind}"));
            let path = c
                .language_plan
                .as_ref()
                .unwrap()
                .review
                .backup_path
                .clone()
                .unwrap();
            let original = std::fs::read(&path).unwrap();
            assert!(c
                .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
                .is_err());
            assert_eq!(c.session.language_actions[0].status, "unverified_attempt");
            assert_eq!(c.connection, "disconnected");
            assert!(
                !c.session
                    .module_details
                    .iter()
                    .find(|c| c.address == 0x63)
                    .unwrap()
                    .finished
            );
            assert!(c.transport.is_none());
            assert_eq!(writes.load(Ordering::Relaxed), 1);
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|t| t.request == "31 62")
                    .count(),
                1
            );
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|t| t.request == "31 63")
                    .count(),
                usize::from(kind >= 12)
            );
            assert_eq!(std::fs::read(&path).unwrap(), original);
            c.session.validate().unwrap();
        }
    }
    #[test]
    fn failed_intent_journal_prevents_the_next_save_step() {
        for fail_at in [2, 3] {
            let (mut c, _, writes) = fault_controller(0);
            let p = c.prepare_language(Direction::EnableEnglish).unwrap();
            backup(&mut c, &format!("save-journal-{fail_at}"));
            let mut calls = 0;
            assert!(c
                .apply_language(&p.id, &p.confirmation, true, |_| {
                    calls += 1;
                    if calls == fail_at {
                        Err("Disk error".into())
                    } else {
                        Ok(())
                    }
                })
                .is_err());
            assert_eq!(writes.load(Ordering::Relaxed), 1);
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|t| t.request == "31 62")
                    .count(),
                usize::from(fail_at == 3)
            );
            assert!(!c.session.traffic.iter().any(|t| t.request == "31 63"));
        }
    }
    #[test]
    fn low_supply_after_working_write_or_master_copy_blocks_the_next_save() {
        for kind in [16, 17] {
            let (mut c, _, writes) = fault_controller(kind);
            let p = c.prepare_language(Direction::EnableEnglish).unwrap();
            backup(&mut c, &format!("save-power-{kind}"));
            assert!(c
                .apply_language(&p.id, &p.confirmation, true, |_| Ok(()))
                .unwrap_err()
                .contains("ECU supply"));
            assert_eq!(writes.load(Ordering::Relaxed), 1);
            assert_eq!(
                c.session
                    .traffic
                    .iter()
                    .filter(|t| t.request == "31 62")
                    .count(),
                usize::from(kind == 17)
            );
            assert!(!c.session.traffic.iter().any(|t| t.request == "31 63"));
        }
    }
    #[test]
    fn portable_original_backup_roundtrips_without_overwriting_or_vehicle_commands() {
        let (mut c, _, writes) = fault_controller(0);
        let p = c.prepare_language(Direction::EnableEnglish).unwrap();
        let dir = backup(&mut c, "portable");
        let copy = dir.join("Original-German.json");
        export_original_backup(&dir, &p.id, &copy).unwrap();
        let original = dir
            .join("cic-language-backups")
            .join(format!("{}.json", p.id));
        assert_eq!(
            std::fs::read(&original).unwrap(),
            std::fs::read(&copy).unwrap()
        );
        assert!(export_original_backup(&dir, &p.id, &copy)
            .unwrap_err()
            .contains("never overwritten"));
        let imported = dir.join("new-install");
        assert_eq!(import_original_backup(&imported, &copy).unwrap(), p.id);
        assert_eq!(import_original_backup(&imported, &copy).unwrap(), p.id);
        assert_eq!(c.language_backups(&imported).unwrap().len(), 1);
        let mut offline = Controller::new(Arc::new(AtomicBool::new(false)));
        offline.session.mode = "vehicle".into();
        assert_eq!(
            offline.language_backups(&imported).unwrap().len(),
            1,
            "a disconnected fresh app must list portable backups regardless of its initial mode"
        );
        assert_eq!(writes.load(Ordering::Relaxed), 0);
        std::fs::write(copy.with_extension("sha256"), "wrong").unwrap();
        assert!(import_original_backup(&dir.join("corrupt"), &copy)
            .unwrap_err()
            .contains("checksum"));
        assert_eq!(writes.load(Ordering::Relaxed), 0);
    }
}
