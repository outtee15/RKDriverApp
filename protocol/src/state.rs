//! What the app knows about a keyboard. Distances are micrometres throughout.
use serde::{Deserialize, Serialize};

pub const ROWS: usize = 6;
pub const COLS: usize = 21;
/// Number of values stored per key.
pub const SLOTS: usize = 28;
/// Firmware's marker for "this key has no such value".
pub const UNSET: u16 = 0xFFFF;

/// Index of each value stored per key.
pub mod slot {
    pub const FN0: u8 = 0;
    pub const MODE: u8 = 8;
    pub const ACTUATION: u8 = 4;
    pub const DB1: u8 = 5;
    pub const DB2: u8 = 6;
    pub const DB3: u8 = 7;
    pub const DKS1: u8 = 9;
    pub const TRPS1: u8 = 13;
    pub const MACRO_ADDR: u8 = 17;
    pub const MACRO_LEN: u8 = 18;
    pub const DELAY: u8 = 19;
    pub const RT_PRESS: u8 = 20;
    pub const RT_RELEASE: u8 = 21;
    pub const DEAD_PRESS: u8 = 22;
    pub const DEAD_RELEASE: u8 = 23;
    pub const AXIS: u8 = 25;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchMode {
    Global,
    Single,
    Rapid,
}

impl TouchMode {
    pub fn code(self) -> u16 {
        self as u16
    }
}

/// Type numbers stored in the low nibble of [`slot::MODE`].
pub mod adv_type {
    pub const NONE: u8 = 0;
    pub const DKS: u8 = 1;
    pub const MPT: u8 = 2;
    pub const MT: u8 = 3;
    pub const TGL: u8 = 4;
    pub const END: u8 = 5;
    pub const MACRO: u8 = 6;
    pub const SOCD: u8 = 8;
    pub const RS: u8 = 9;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Adv {
    /// Up to four keys, each fired at any of seven points of the stroke.
    Dks {
        keys: [u16; 4],
        marks: [u8; 4],
        travel: [u16; 2],
    },
    /// Three keys at three depths.
    Mpt {
        keys: [u16; 3],
        travel: [u16; 3],
    },
    /// One key on hold, another on tap.
    Mt {
        hold: u16,
        tap: u16,
        delay_ms: u16,
    },
    /// Tap toggles auto-hold.
    Tgl {
        key: u16,
        delay_ms: u16,
    },
    /// A key sent on release.
    End {
        key: u16,
    },
    /// Two opposing keys that never register together.
    Socd {
        keys: [u8; 2],
        out: [u16; 2],
        bind_output: bool,
        mode: u8,
    },
    Macro {
        index: u16,
        mode: u8,
        repeat: u16,
        delay_ms: u32,
    },
    /// A type this app can show and remove but not edit.
    Other(u8),
}

impl Adv {
    pub fn type_code(&self) -> u8 {
        match self {
            Adv::Dks { .. } => adv_type::DKS,
            Adv::Mpt { .. } => adv_type::MPT,
            Adv::Mt { .. } => adv_type::MT,
            Adv::Tgl { .. } => adv_type::TGL,
            Adv::End { .. } => adv_type::END,
            Adv::Socd { .. } => adv_type::SOCD,
            Adv::Macro { .. } => adv_type::MACRO,
            Adv::Other(t) => *t,
        }
    }
}

/// The seven DKS dots, as bits of a mark byte. The middle dot covers two bits.
pub const DKS_DOTS: [u8; 7] = [1, 2, 4, 24, 32, 64, 128];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Factory HID code; also the key's address in every command.
    pub code: u8,
    pub row: u8,
    pub col: u8,
    pub raw: [u16; SLOTS],
    pub rgb: [u8; 3],
    pub macro_info: Option<(u16, u8, u16, u32)>,
}

impl Key {
    pub fn new(code: u8, row: u8, col: u8) -> Self {
        Key { code, row, col, raw: [UNSET; SLOTS], rgb: [0; 3], macro_info: None }
    }
    pub fn get(&self, slot: u8) -> u16 {
        self.raw[slot as usize]
    }
    pub fn layer(&self, n: u8) -> u16 {
        self.raw[(slot::FN0 + n) as usize]
    }
    pub fn touch_mode(&self) -> TouchMode {
        match (self.get(slot::MODE) >> 4) & 15 {
            1 => TouchMode::Single,
            2 => TouchMode::Rapid,
            _ => TouchMode::Global,
        }
    }
    pub fn adv_type(&self) -> u8 {
        match self.get(slot::MODE) {
            UNSET => 0,
            m => (m & 15) as u8,
        }
    }
    pub fn mode_value(&self, touch: TouchMode) -> u16 {
        touch.code() << 4 | self.adv_type() as u16
    }
    /// Factory value of a layer: the key itself on FN0, transparent elsewhere.
    /// Special Fn-layer functions come from the model's own table.
    pub fn plain_default(&self, layer: u8) -> u16 {
        match (layer, self.code) {
            (0, 1) => 0xF001,
            (0, c) => c as u16,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Os {
    Windows,
    Mac,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    pub serial: String,
    pub firmware: String,
    pub bootloader: bool,
    pub protocol: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub step: u16,
    pub min: u16,
    pub max: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Global {
    pub actuation: u16,
    pub dead_press: u16,
    pub dead_release: u16,
}

pub mod light_mode {
    pub const STATIC: u8 = 0;
    pub const CUSTOM: u8 = 21;
    pub const OFF: u8 = 99;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub on: bool,
    pub forward: bool,
    pub super_response: bool,
    pub brightness: u8,
    pub mode: u8,
    pub speed: u8,
    pub sleep_min: u8,
    pub static_index: u8,
    /// RGB palette used by the static mode.
    pub colors: [[u8; 3]; 7],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub pid: u16,
    pub info: Info,
    pub range: Range,
    pub profile: u8,
    /// Index into [`REPORT_RATES`].
    pub rate: Option<u8>,
    pub os: Option<Os>,
    pub global: Global,
    pub light: Light,
    pub keys: Vec<Key>,
}

pub const REPORT_RATES: [&str; 7] = ["8K", "4K", "2K", "1K", "500", "250", "125"];

impl State {
    pub fn key(&self, code: u8) -> Option<&Key> {
        self.keys.iter().find(|k| k.code == code)
    }
    pub fn key_mut(&mut self, code: u8) -> Option<&mut Key> {
        self.keys.iter_mut().find(|k| k.code == code)
    }
    pub fn at(&self, row: u8, col: u8) -> Option<&Key> {
        self.keys.iter().find(|k| k.row == row && k.col == col)
    }

    /// Decodes the advanced function stored on a key.
    pub fn adv(&self, code: u8) -> Option<Adv> {
        let k = self.key(code)?;
        let g = |s: u8| k.get(s);
        let dks = |n: u8| g(slot::DKS1 + n);
        let ms = |v: u16| v.saturating_mul(10);
        Some(match k.adv_type() {
            adv_type::NONE | 15 => return None,
            adv_type::DKS => Adv::Dks {
                keys: std::array::from_fn(|i| dks(i as u8)),
                marks: std::array::from_fn(|i| g(slot::TRPS1 + i as u8) as u8),
                travel: [g(slot::DB1), g(slot::DB2)],
            },
            adv_type::MPT => Adv::Mpt {
                keys: std::array::from_fn(|i| dks(i as u8)),
                travel: [g(slot::DB1), g(slot::DB2), g(slot::DB3)],
            },
            adv_type::MT => Adv::Mt { hold: dks(0), tap: dks(1), delay_ms: ms(g(slot::DELAY)) },
            adv_type::TGL => Adv::Tgl { key: dks(0), delay_ms: ms(g(slot::DELAY)) },
            adv_type::END => Adv::End { key: dks(0) },
            adv_type::SOCD if self.info.protocol >= [1, 0, 5] => {
                // Both partners are stored as packed matrix positions.
                let at = |b: u16| self.at((b >> 5 & 7) as u8, (b & 31) as u8).map_or(0, |k| k.code);
                Adv::Socd {
                    keys: [at(dks(0) >> 8), at(dks(0) & 255)],
                    out: [dks(1), dks(2)],
                    bind_output: dks(3) >> 8 == 1,
                    mode: dks(3) as u8,
                }
            }
            adv_type::SOCD => Adv::Socd {
                keys: [code, dks(0) as u8],
                out: [code as u16, dks(0)],
                bind_output: false,
                mode: dks(1) as u8,
            },
            adv_type::MACRO => {
                let (index, mode, repeat, delay_ms) = k.macro_info.unwrap_or((0, 0, 1, 0));
                Adv::Macro { index, mode, repeat, delay_ms }
            }
            t => Adv::Other(t),
        })
    }
}

/// One step of a macro as the keyboard stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacroStep {
    pub key: u16,
    pub release: bool,
    pub delay_ms: u32,
}
