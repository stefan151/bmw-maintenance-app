//! Verify that shipping diagnostic commands keep blocking work off the webview thread.

use std::path::Path;

/// Extract every `#[tauri::command]` fn as (name, is_async).
fn parse_commands(source: &str) -> Vec<(String, bool)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim() != "#[tauri::command]" {
            continue;
        }
        // Find the fn signature on the following lines.
        for sig in lines.iter().skip(i + 1) {
            let sig = sig.trim();
            if sig.is_empty() {
                continue;
            }
            let is_async = sig.starts_with("pub async fn ");
            let rest = sig
                .strip_prefix("pub async fn ")
                .or_else(|| sig.strip_prefix("pub fn "));
            if let Some(rest) = rest {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                assert!(!name.is_empty(), "failed to parse fn name after line {i}");
                out.push((name, is_async));
            }
            break;
        }
    }
    out
}

#[test]
fn shipping_x5_commands_keep_transport_and_filesystem_work_async() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/x5/mod.rs");
    let source = std::fs::read_to_string(path).unwrap();
    let commands = parse_commands(&source);
    assert_eq!(
        commands.len(),
        39,
        "review the shipping command inventory when it changes"
    );
    let sync: Vec<_> = commands
        .iter()
        .filter(|(_, is_async)| !is_async)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        sync,
        ["x5_cancel"],
        "only the nonblocking cancellation flag/try_lock may stay synchronous"
    );
    let maintenance = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/x5/maintenance.rs");
    let source = std::fs::read_to_string(maintenance).unwrap();
    assert_eq!(parse_commands(&source), [("x5_maintenance".into(), true)]);
}
