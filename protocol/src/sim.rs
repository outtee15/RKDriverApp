//! A keyboard that exists only in memory: used by the tests and by demo mode.
use crate::state::{COLS, ROWS, SLOTS, UNSET, slot};
use crate::transport::Transport;
use crate::wire::{HEAD, REPORT_LEN, Report, WRITE, checksum, cmd, order};
use anyhow::{Result, ensure};
use std::collections::{HashMap, VecDeque};

/// Factory codes of the C84 matrix, as the real keyboard reports them.
pub const C84: [[u8; COLS]; ROWS] = [
    [41, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 72, 76, 0, 0, 0, 0, 0],
    [53, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46, 42, 0, 74, 0, 0, 0, 0, 0],
    [43, 20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48, 49, 0, 77, 0, 0, 0, 0, 0],
    [57, 4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52, 0, 40, 0, 75, 0, 0, 0, 0, 0],
    [225, 0, 29, 27, 6, 25, 5, 17, 16, 54, 55, 56, 229, 0, 82, 78, 0, 0, 0, 0, 0],
    [224, 227, 226, 0, 0, 0, 44, 0, 0, 0, 230, 1, 228, 80, 81, 79, 0, 0, 0, 0, 0],
];

struct Profile {
    keys: HashMap<u8, [u16; SLOTS]>,
    rgb: HashMap<u8, [u8; 3]>,
    macros: HashMap<u8, [u8; 9]>,
    light: [u8; 43],
    travel: [u8; 15],
}

impl Profile {
    fn new() -> Self {
        let codes = C84.iter().flatten().copied().filter(|c| *c != 0);
        let key = |c: u8| {
            let mut v = [UNSET; SLOTS];
            v[..4].copy_from_slice(&[if c == 1 { 0xF001 } else { c as u16 }, 1, 1, 1]);
            v[4..8].copy_from_slice(&[2000, 1000, 2000, 3000]);
            v[8] = 0;
            v[9..13].fill(0);
            v[13..17].fill(255);
            v[slot::DELAY as usize] = 0;
            v[20..24].copy_from_slice(&[20, 20, 200, 200]);
            v[25] = 0;
            v
        };
        let mut light = [0u8; 43];
        let colors = [0xff0000u32, 0x00ff00, 0x7f7f00, 0x0000ff, 0x7f007f, 0x007f7f, 0x7f7f7f];
        for (i, c) in colors.iter().enumerate() {
            let [b, g, r, _] = c.to_le_bytes();
            light[5 + 4 * i..9 + 4 * i].copy_from_slice(&[b, g, r, 255]);
        }
        light[37..43].copy_from_slice(&[1, 3, 1, 3, 2, 0]);
        let mut travel = [0u8; 15];
        travel[3..5].copy_from_slice(&2000u16.to_le_bytes());
        Profile {
            keys: codes.clone().map(|c| (c, key(c))).collect(),
            rgb: codes.map(|c| (c, [0; 3])).collect(),
            macros: HashMap::new(),
            light,
            travel,
        }
    }
}

pub struct SimKeyboard {
    profiles: Vec<Profile>,
    active: usize,
    rate: u8,
    mac: bool,
    calibrating: bool,
    out: VecDeque<Report>,
    ticks: u32,
    drop_replies: u32,
    animate: bool,
}

impl Default for SimKeyboard {
    fn default() -> Self {
        SimKeyboard {
            profiles: (0..4).map(|_| Profile::new()).collect(),
            active: 0,
            rate: 0,
            mac: false,
            calibrating: false,
            out: VecDeque::new(),
            ticks: 0,
            drop_replies: 0,
            animate: false,
        }
    }
}

impl SimKeyboard {
    /// Loses the first `n` replies, to exercise retries.
    pub fn dropping(n: u32) -> Self {
        SimKeyboard { drop_replies: n, ..Default::default() }
    }

    /// Moves keys on its own, so live views have something to show.
    pub fn animated() -> Self {
        SimKeyboard { animate: true, ..Default::default() }
    }

    fn position(code: u8) -> u16 {
        for (r, row) in C84.iter().enumerate() {
            if let Some(c) = row.iter().position(|k| *k == code) {
                return (r << 5 | c) as u16;
            }
        }
        0
    }

    fn handle(&mut self, c: u8, p: &[u8]) -> Result<(u8, Vec<u8>)> {
        let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
        let active = self.active;
        let prof = &mut self.profiles[active];
        // Replies echo the request with the read/write byte replaced by the status.
        let mut body = p[1..].to_vec();
        match c {
            cmd::ORDER => {
                let arg = p[1];
                let args: Vec<u8> = match p[0] {
                    order::PROTO_VERSION => vec![0x07, 0x01],
                    order::SAVE => vec![0],
                    order::KEYBOARD_NAME => b"RK C84".to_vec(),
                    order::TRAVEL_RANGE => vec![10, 10, 0, 0xAC, 0x0D],
                    order::PROFILE => {
                        if arg < 4 {
                            self.active = arg as usize;
                        }
                        vec![self.active as u8]
                    }
                    order::REPORT_RATE => {
                        if arg < 7 {
                            self.rate = arg;
                        }
                        vec![self.rate]
                    }
                    order::QUERY_WIN => vec![!self.mac as u8],
                    order::SWITCH_MAC => {
                        self.mac = true;
                        vec![0]
                    }
                    order::SWITCH_WIN => {
                        self.mac = false;
                        vec![0]
                    }
                    order::CALIBRATION_ON | order::CALIBRATION_OFF => {
                        self.calibrating = p[0] == order::CALIBRATION_ON;
                        vec![0]
                    }
                    order::RESTORE_FACTORY => {
                        self.profiles = (0..4).map(|_| Profile::new()).collect();
                        self.active = 0;
                        vec![0]
                    }
                    _ => return Ok((4, vec![])),
                };
                body = vec![p[0]];
                body.extend(args);
            }
            cmd::SYNC => {
                body = vec![0; 53];
                body[..7].copy_from_slice(&[6, 0x16, 2, 1, 0xC0, 1, 0]);
                body[8..24].copy_from_slice(b"SIMULATED-000001");
                body[25..53].copy_from_slice(b"App V0.0.7\0\x0011:11 Sep 9 2024");
            }
            cmd::TRAVEL => {
                if p[0] == WRITE {
                    if word(3) > 3500 {
                        return Ok((4, vec![]));
                    }
                    prof.travel.copy_from_slice(&p[..15]);
                }
                body = prof.travel[1..].to_vec();
            }
            cmd::LIGHT => {
                if p[0] == WRITE {
                    prof.light.copy_from_slice(&p[..43]);
                }
                body = prof.light[1..].to_vec();
            }
            cmd::DEF_KEY => {
                body = vec![];
                for r in [p[1], p[2]] {
                    body.push(r);
                    body.extend(C84[r as usize]);
                }
            }
            cmd::KEY => {
                for e in body[..56].chunks_exact_mut(4) {
                    let Some(v) = prof.keys.get_mut(&e[0]) else { continue };
                    let Some(v) = v.get_mut(e[1] as usize) else { continue };
                    if p[0] == WRITE {
                        *v = u16::from_le_bytes([e[2], e[3]]);
                    }
                    if *v == UNSET {
                        e.fill(255);
                    } else {
                        e[2..].copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
            cmd::KEY_RGB => {
                for e in body[..56].chunks_exact_mut(4) {
                    let Some(v) = prof.rgb.get_mut(&e[0]) else { continue };
                    if p[0] == WRITE {
                        v.copy_from_slice(&e[1..]);
                    }
                    e[1..].copy_from_slice(v);
                }
            }
            cmd::MT | cmd::TGL | cmd::DKS | cmd::MPT | cmd::END => {
                let v = prof.keys.get_mut(&p[1]).unwrap();
                let (ty, n) = match c {
                    cmd::DKS => (1, 4),
                    cmd::MPT => (2, 3),
                    cmd::MT => (3, 2),
                    cmd::TGL => (4, 1),
                    _ => (5, 1),
                };
                v[8] = v[8] & 0xF0 | ty;
                for i in 0..n {
                    v[9 + i] = word(2 + 2 * i);
                }
                match c {
                    cmd::DKS => {
                        (0..4).for_each(|i| v[13 + i] = p[10 + i] as u16);
                        (0..2).for_each(|i| v[5 + i] = word(14 + 2 * i));
                    }
                    cmd::MPT => (0..3).for_each(|i| v[5 + i] = word(8 + 2 * i)),
                    cmd::MT => v[19] = p[6] as u16,
                    cmd::TGL => v[19] = p[4] as u16,
                    _ => {}
                }
            }
            cmd::SOCD => {
                for k in [p[1], p[2]] {
                    let v = prof.keys.get_mut(&k).unwrap();
                    v[8] = v[8] & 0xF0 | 8;
                    v[9] = Self::position(p[1]) << 8 | Self::position(p[2]);
                    v[10] = word(3);
                    v[11] = word(5);
                    v[12] = (p[7] as u16) << 8 | p[8] as u16;
                }
            }
            cmd::MACRO => {}
            cmd::MACRO_MODE => {
                if p[0] == WRITE {
                    prof.macros.insert(p[1], p[2..11].try_into().unwrap());
                } else if let Some(m) = prof.macros.get(&p[1]) {
                    body[1..10].copy_from_slice(m);
                }
            }
            cmd::MATRIX => {
                self.ticks += 1;
                body = vec![p[0]];
                for row in 0..3u32 {
                    for col in 0..COLS as u32 {
                        let r = row + 3 * (p[1] as u32 - 1);
                        let there = C84[r as usize][col as usize] != 0;
                        let phase = (self.ticks / 2 + col * 9 + r * 31) % 140;
                        let mm = if self.animate && there && phase < 40 { phase.min(40 - phase) * 175 } else { 0 };
                        let v = if p[0] == 6 { 2000 + mm / 4 } else { mm };
                        body.extend((v as u16).to_le_bytes());
                    }
                }
            }
            _ => return Ok((255, vec![])),
        }
        Ok((0, body))
    }
}

impl Transport for SimKeyboard {
    fn write(&mut self, r: &Report) -> Result<()> {
        let len = r[1] as usize;
        ensure!(r[0] == HEAD && len <= REPORT_LEN - 4, "bad header");
        let last = if len > 0 { r[3 + len] } else { 0 };
        ensure!(r[3] == checksum(r[1], r[2], last), "bad checksum");
        // The payload keeps its trailing zeroes, as the firmware sees the whole report.
        let (status, body) = self.handle(r[2], &r[4..])?;
        if self.drop_replies > 0 {
            self.drop_replies -= 1;
            return Ok(());
        }
        let mut full = vec![HEAD, (body.len() + 1) as u8, r[2] | 0x80, 0, status];
        full.extend(body);
        if r[2] == cmd::MATRIX {
            full.resize(3 * REPORT_LEN, 0);
        } else {
            full.resize(REPORT_LEN, 0);
        }
        for f in full.chunks(REPORT_LEN) {
            self.out.push_back(f.try_into().unwrap());
        }
        Ok(())
    }

    fn read(&mut self, _timeout_ms: i32) -> Result<Option<Report>> {
        Ok(self.out.pop_front())
    }
}
