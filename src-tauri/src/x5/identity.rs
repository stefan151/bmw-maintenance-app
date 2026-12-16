// SPDX-License-Identifier: GPL-3.0-or-later
//! Independently reconstructed BMW KWP 1A80 identity-table decoder.
//! Fixed fields were cross-checked across the owner's nine ECU replies and
//! the public T_GRTB address/variant/diagnostic reference. No software-version
//! offsets or chassis/engine suffix are guessed. See X5-MODULE-PROFILES.md.
use serde::{Deserialize, Serialize};
pub const SOURCE: &str = "BMW KWP identity table; public EdiabasX T_GRTB profile reference. Exact chassis and software build are not established. https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/T_GRTB.md";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identity {
    pub address: u8,
    pub part_number: String,
    pub hardware_index: u8,
    pub coding_index: u8,
    pub diagnostic_index: u16,
    pub variant: String,
    pub profile: Option<String>,
    pub family: Option<String>,
    pub raw_record: String,
    pub source: String,
}
fn bcd(b: &[u8]) -> Option<String> {
    if b.iter().any(|v| v >> 4 > 9 || v & 15 > 9) {
        return None;
    }
    let s = b.iter().map(|v| format!("{v:02X}")).collect::<String>();
    let trimmed = s.trim_start_matches('0');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
pub fn decode(address: u8, data: &[u8]) -> Option<Identity> {
    if !matches!(data.len(), 29 | 58) {
        return None;
    }
    let part_number = bcd(&data[..6])?;
    if part_number.len() < 7 || !data[10..12].iter().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let variant = String::from_utf8_lossy(&data[10..12]).into_owned();
    let diagnostic_index = u16::from_be_bytes([data[8], data[9]]);
    let matched = match (address, diagnostic_index, variant.as_str()) {
        (0x63, 0x10F0, _) => Some(("CICR", "CIC iDrive head unit")),
        (0x19, 0x1230, _) => Some(("LMV_84", "Transfer-case controller")),
        (0x12, 0x0010, "XY") => Some(("D73N57D0", "DDE 7.31 / N57 engine family")),
        (0x60, 0x0CF0, _) => Some(("KOMB70", "E70 instrument-cluster reference")),
        (0x6B, 0x0D70, _) => Some(("HKL_70", "E70 powered-tailgate controller")),
        (0x18, 0x1220, _) => Some(("GSB233", "E70 transmission controller TCU 2.3.3")),
        (0x29, 0x0BC5, _) => Some(("DXC_70", "E70 stability and braking controller")),
        (0x40, 0x06A0, _) => Some(("CAS", "Vehicle access controller CAS 2 / 3")),
        (0x72, 0x0E60, _) => Some(("FRM_70", "E70 footwell electronics")),
        (0x00, 0x0DD0, _) => Some(("JBBF70", "E70 junction-box electronics")),
        (0x06, 0x1280, _) => Some(("TRSVC70", "E70 surround view")),
        (0x37, 0x0E40, _) => Some(("AMPT70", "E70 audio amplifier")),
        (0x37, 0x0E50, _) => Some(("AMPH70", "E70 audio amplifier")),
        (0x38, 0x02B1, _) => Some(("EHC_70", "E70 ride-height controller")),
        (0x56, 0x0D70, _) => Some(("FZD_70", "E70 roof function controller")),
        (0x64, 0x1270, _) => Some(("PDCR3", "E70 parking distance controller")),
        (0x77, 0x0E80, _) => Some(("RFK_70", "E70 rear-view camera")),
        (0x78, 0x0D30, _) => Some(("IHKA70", "E70 climate control")),
        _ => None,
    };
    Some(Identity {
        address,
        part_number,
        hardware_index: data[6],
        coding_index: data[7],
        diagnostic_index,
        variant,
        profile: matched.map(|m| m.0.into()),
        family: matched.map(|m| m.1.into()),
        raw_record: crate::transport::readonly::hex(data),
        source: SOURCE.into(),
    })
}
pub fn summary(i: &Identity) -> String {
    format!(
        "{} · reported part {} · HW {:02X} · coding {:02X} · diagnostic {:04X} · variant {}",
        i.family.as_deref().unwrap_or("ECU identity table"),
        i.part_number,
        i.hardware_index,
        i.coding_index,
        i.diagnostic_index,
        i.variant
    )
}
pub fn has_profile(identities: &[Identity], address: u8, profile: &str, ci: Option<u8>) -> bool {
    identities.iter().any(|i| {
        i.address == address
            && i.profile.as_deref() == Some(profile)
            && ci.is_none_or(|ci| i.coding_index == ci)
    })
}

#[cfg(test)]
pub fn fixture(address: u8, diagnostic: u16, ci: u8, variant: &[u8; 2]) -> Vec<u8> {
    let mut b = vec![0u8; 29];
    b[..6].copy_from_slice(&[0, 0, 0x09, 0x00, 0x00, 0x01]);
    b[6] = 1;
    b[7] = ci;
    b[8..10].copy_from_slice(&diagnostic.to_be_bytes());
    b[10..12].copy_from_slice(variant);
    b[12..16].copy_from_slice(&[0x20, 0x12, 0x01, 0x01]);
    let _ = address;
    b
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_identity_does_not_guess_from_text_or_partial_binary() {
        let b = fixture(0x63, 0x10F0, 0x1A, b"UU");
        let id = decode(0x63, &b).unwrap();
        assert_eq!(id.part_number, "9000001");
        assert_eq!(id.profile.as_deref(), Some("CICR"));
        assert_eq!(id.coding_index, 0x1A);
        assert!(decode(0x63, &b[..28]).is_none());
        let mut bad = b.clone();
        bad[0] = 0xFF;
        assert!(decode(0x63, &bad).is_none());
        let mut other = b;
        other[8] = 0x11;
        assert!(decode(0x63, &other).unwrap().profile.is_none());
    }
    #[test]
    fn reference_matches_address_diagnostic_and_engine_variant() {
        let b = fixture(0x12, 0x10, 2, b"XY");
        assert_eq!(
            decode(0x12, &b).unwrap().profile.as_deref(),
            Some("D73N57D0")
        );
        assert!(decode(0x18, &b).unwrap().profile.is_none());
        assert_eq!(
            decode(0x19, &fixture(0x19, 0x1230, 0, b"XB"))
                .unwrap()
                .profile
                .as_deref(),
            Some("LMV_84")
        );
    }
    #[test]
    fn baseline_routes_match_factory_address_and_diagnostic_index() {
        for (address, diagnostic, variant, profile) in [
            (0x18, 0x1220, *b"QO", "GSB233"),
            (0x29, 0x0BC5, *b"PD", "DXC_70"),
            (0x40, 0x06A0, *b"SA", "CAS"),
            (0x72, 0x0E60, *b"VE", "FRM_70"),
            (0x00, 0x0DD0, *b"WE", "JBBF70"),
        ] {
            let record = fixture(address, diagnostic, 0, &variant);
            assert_eq!(decode(address, &record).unwrap().profile.as_deref(), Some(profile));
            assert!(decode(0x7E, &record).unwrap().profile.is_none());
            let mut wrong = record.clone();
            wrong[9] ^= 1;
            assert!(decode(address, &wrong).unwrap().profile.is_none());
        }
    }
}
