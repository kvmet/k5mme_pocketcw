//! A game's best score as an EEPROM record.

use crate::record::{self, body_mut, frame, unframe};

const VERSION: u8 = 1;
/// Body: the score, low byte first.
pub const RECORD_LEN: usize = 2 + record::OVERHEAD;

pub fn encode(magic: [u8; 2], best: u16) -> [u8; RECORD_LEN] {
    let mut out = [0; RECORD_LEN];
    body_mut(&mut out).copy_from_slice(&best.to_le_bytes());
    frame(&mut out, magic, VERSION);
    out
}

pub fn decode(magic: [u8; 2], slot: &[u8]) -> Option<u16> {
    unframe(slot, magic, VERSION)?.first_chunk().map(|&b| u16::from_le_bytes(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_score_reads_back_under_its_own_magic_only() {
        let record = encode(*b"Rd", 1234);
        assert_eq!(decode(*b"Rd", &record), Some(1234));
        assert_eq!(decode(*b"Rq", &record), None);
        assert_eq!(decode(*b"Rd", &[0xFF; 16]), None);
    }
}
