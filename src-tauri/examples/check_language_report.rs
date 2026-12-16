// SPDX-License-Identifier: GPL-3.0-or-later
//! Compare saved evidence only. Never creates a transport or sends a request.
use beeemuu_lib::x5::{
    language::compare_report_to_original,
    model::{Session, MAX_REPORT_BYTES},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 {
        return Err(
            "Pass original backup JSON (with adjacent .sha256) and captured report JSON".into(),
        );
    }
    use std::io::Read;
    let file = std::fs::File::open(&args[2])?;
    let mut bytes = Vec::new();
    file.take(MAX_REPORT_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err("Report exceeds size limit".into());
    }
    let session: Session = serde_json::from_slice(&bytes)?;
    let check = compare_report_to_original(std::path::Path::new(&args[1]), &session)?;
    println!("{}", serde_json::to_string_pretty(&check)?);
    Ok(())
}
