// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline report interpretation only; no transport is constructed or opened.
use beeemuu_lib::x5::{
    annotations,
    model::{text_report, Session},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Pass input JSON report and a new output directory".into());
    }
    let mut s: Session = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    s.validate()?;
    annotations::enrich(&mut s);
    let output = std::path::Path::new(&args[2]);
    std::fs::create_dir_all(output)?;
    std::fs::write(
        output.join("report-explained.json"),
        serde_json::to_vec_pretty(&s)?,
    )?;
    std::fs::write(output.join("report-explained.txt"), text_report(&s))?;
    println!(
        "Interpreted {} modules, {} recorded faults. No vehicle connection.",
        s.modules.len(),
        s.modules
            .iter()
            .flat_map(|m| m.faults.iter().flatten())
            .count()
    );
    Ok(())
}
