//! Packet framing.
//!
//! Every packet is one 64-byte HID report:
//! `[0x5C, len, cmd, checksum, payload...]`. Replies set bit 7 of `cmd` and put
//! a status byte in front of the data.

pub const REPORT_LEN: usize = 64;
pub const HEAD: u8 = 0x5C;
pub const MAX_PAYLOAD: usize = REPORT_LEN - 4;

pub type Report = [u8; REPORT_LEN];

/// Command bytes.
pub mod cmd {
    pub const ORDER: u8 = 0;
    pub const SYNC: u8 = 1;
    pub const MATRIX: u8 = 18;
    pub const LIGHT: u8 = 24;
    pub const MACRO: u8 = 32;
    pub const MACRO_MODE: u8 = 33;
    pub const KEY: u8 = 35;
    pub const MT: u8 = 36;
    pub const TGL: u8 = 37;
    pub const DKS: u8 = 38;
    pub const MPT: u8 = 39;
    pub const END: u8 = 40;
    pub const TRAVEL: u8 = 41;
    pub const KEY_RGB: u8 = 42;
    pub const DEF_KEY: u8 = 43;
    pub const SOCD: u8 = 44;
}

/// Sub-commands of [`cmd::ORDER`].
pub mod order {
    pub const PROTO_VERSION: u8 = 1;
    pub const SAVE: u8 = 2;
    pub const CALIBRATION_ON: u8 = 12;
    pub const CALIBRATION_OFF: u8 = 13;
    pub const RESTORE_FACTORY: u8 = 17;
    pub const QUERY_WIN: u8 = 33;
    pub const TRAVEL_RANGE: u8 = 37;
    pub const KEYBOARD_NAME: u8 = 38;
    pub const SWITCH_WIN: u8 = 48;
    pub const SWITCH_MAC: u8 = 49;
    pub const REPORT_RATE: u8 = 80;
    pub const PROFILE: u8 = 112;
}

pub const READ: u8 = 0;
pub const WRITE: u8 = 1;

/// The checksum covers the header and only the *last* payload byte.
pub fn checksum(len: u8, cmd: u8, last: u8) -> u8 {
    let mut sum = 53u8.wrapping_add(HEAD).wrapping_add(len).wrapping_add(cmd);
    if len > 0 && len <= 252 {
        sum = sum.wrapping_add(last);
    }
    sum
}

pub fn encode(cmd: u8, payload: &[u8]) -> Report {
    assert!(payload.len() <= MAX_PAYLOAD, "payload too long");
    let mut r = [0u8; REPORT_LEN];
    r[0] = HEAD;
    r[1] = payload.len() as u8;
    r[2] = cmd;
    r[3] = checksum(r[1], cmd, payload.last().copied().unwrap_or(0));
    r[4..4 + payload.len()].copy_from_slice(payload);
    r
}

/// Human-readable meaning of a non-zero status byte.
pub fn status_text(code: u8) -> &'static str {
    match code {
        0 => "success",
        1 => "flash address out of range",
        2 => "flash size out of range",
        3 => "buffer overflow",
        4 => "bad parameter",
        5..=9 => "signature rejected",
        10 => "keyboard busy",
        11 => "already written",
        12 => "wrong state",
        13 => "checksum mismatch",
        _ => "invalid command",
    }
}
