//! Names of keyboard functions and the palette they are picked from.

pub const TRANSPARENT: u16 = 1;

/// Legend for a function code, worded like the web driver's.
pub fn name(code: u16) -> String {
    let s = match code {
        0 => "△",
        1 => "Fn",
        4..=29 => return ((b'A' + (code - 4) as u8) as char).to_string(),
        30 => "1!",
        31 => "2@",
        32 => "3#",
        33 => "4$",
        34 => "5%",
        35 => "6^",
        36 => "7&",
        37 => "8*",
        38 => "9(",
        39 => "0)",
        40 | 88 => "Enter",
        41 => "Esc",
        42 => "BackSpace",
        43 => "Tab",
        44 => "Space",
        45 => "_-",
        46 => "+=",
        47 => "{[",
        48 => "}]",
        49 | 50 | 100 => "|\\",
        51 => ":;",
        52 => "\"'",
        53 => "`~",
        54 => "<,",
        55 => ">.",
        56 => "?/",
        57 => "Cap",
        58..=69 => return format!("F{}", code - 57),
        70 => "Print",
        71 => "ScrLock",
        72 => "Pause",
        73 => "Ins",
        74 => "Home",
        75 => "PgUp",
        76 => "Del",
        77 => "End",
        78 => "PgDn",
        79 => "→",
        80 => "←",
        81 => "↓",
        82 => "↑",
        83 => "NumLock",
        84 => "/",
        85 => "*",
        86 => "-",
        87 => "+",
        89..=97 => return (code - 88).to_string(),
        98 => "0",
        99 => ".",
        101 => "App",
        104..=115 => return format!("F{}", code - 91),
        133 | 135..=139 | 144 | 145 => {
            return format!("Intl {code}");
        }
        224 => "L-Ctrl",
        225 => "L-Shift",
        226 => "L-Alt",
        227 => "L-Win",
        228 => "R-Ctrl",
        229 => "R-Shift",
        230 => "R-Alt",
        231 => "R-Win",
        4207 => "Screen+",
        4208 => "Screen-",
        4277 => "NextTr",
        4278 => "PrevTr",
        4279 => "Stop",
        4301 => "Play",
        4322 => "Mute",
        4329 => "Vol+",
        4330 => "Vol-",
        4483 => "Media",
        4490 => "Email",
        4498 => "Calc",
        4500 => "PC",
        4641 => "Search",
        4643 => "WWW",
        4767 => "Desktop",
        25141 => "~",
        29441 => "Left key",
        29442 => "Right key",
        29443 => "Middle key",
        29444 => "Move left",
        29445 => "Move right",
        29446 => "Move up",
        29447 => "Move down",
        29448 => "Wheel+",
        29449 => "Wheel-",
        61441..=61456 => return format!("FN{}", code - 61440),
        61696 => "Restore",
        61697 => "Win",
        61698 => "Mac",
        61699 => "Calibration",
        61704 => "Profile 1",
        61705 => "Profile 2",
        61706 => "Profile 3",
        61707 => "WASD Switch",
        61708 => "Profile 4",
        62217 => "LockWin",
        62224 => "LED mode+",
        62225 => "LED direction",
        62226 => "LED bright+",
        62227 => "LED bright-",
        62228 => "LED speed+",
        62229 => "LED speed-",
        62231 => "LED on/off",
        62245 => "Ambient mode+",
        62246 => "Ambient on/off",
        62247 => "Ambient direction",
        62248 => "Ambient speed+",
        62249 => "Ambient speed-",
        62250 => "Ambient bright+",
        62251 => "Ambient bright-",
        62252 => "Ambient mode-",
        62255 => "LED mode-",
        62262 => "LED color",
        62265 => "Snap Tap",
        _ => return format!("0x{code:04X}"),
    };
    s.to_string()
}

/// Long form for tooltips and screen readers.
pub fn describe(code: u16) -> String {
    match code {
        TRANSPARENT => "Same as the layer below".into(),
        0 => "None (key does nothing)".into(),
        4207 => "Screen brightness up".into(),
        4208 => "Screen brightness down".into(),
        4277 => "Next track".into(),
        4278 => "Previous track".into(),
        4301 => "Play / pause".into(),
        4329 => "Volume up".into(),
        4330 => "Volume down".into(),
        4483 => "Media player".into(),
        4498 => "Calculator".into(),
        4500 => "My computer".into(),
        4643 => "Web browser".into(),
        84..=99 => format!("Numpad {}", name(code)),
        61704..=61706 | 61708 => format!("{} (hold for 5 seconds)", name(code)),
        61696 => "Restore (hold)".into(),
        _ => name(code),
    }
}

pub struct Category {
    pub title: &'static str,
    pub codes: &'static [u16],
}

pub const PALETTE: [Category; 7] = [
    Category {
        title: "Letter",
        codes: &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29],
    },
    Category {
        title: "Number key",
        codes: &[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98],
    },
    Category {
        title: "Symbol key",
        codes: &[84, 85, 86, 87, 25141, 45, 46, 47, 48, 49, 51, 52, 53, 54, 55, 56, 99, 57],
    },
    Category {
        title: "Basic key",
        codes: &[0, 40, 41, 42, 43, 44, 80, 79, 82, 81, 224, 225, 226, 227, 228, 229, 230, 231],
    },
    Category {
        title: "Function key",
        codes: &[
            58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115,
            70, 71, 72, 73, 74, 75, 76, 77, 78, 61441, 61442, 61443, 4329, 4330, 4207, 4208, 4278, 4277, 4279, 4301,
            4322, 4483, 4490, 4498, 4500, 4643,
        ],
    },
    Category {
        title: "Keyboard Control",
        codes: &[
            61696, 61697, 61698, 61699, 61704, 61705, 61706, 61708, 61707, 62217, 62224, 62255, 62225, 62226, 62227,
            62228, 62229, 62231, 62245, 62252, 62246, 62247, 62248, 62249, 62250, 62251,
        ],
    },
    Category { title: "Mouse", codes: &[29441, 29442, 29443, 29444, 29445, 29446, 29447, 29448, 29449] },
];

/// Legend inside the palette, where 0 needs a word.
pub fn palette_name(code: u16) -> String {
    match code {
        0 => "None".into(),
        89..=98 | 84..=87 | 99 => format!("Num {}", name(code)),
        _ => name(code),
    }
}

/// HID usage for a PC/AT scan code, as delivered by Windows raw input.
pub fn from_scancode(code: u16, e0: bool, e1: bool) -> Option<u16> {
    if e1 {
        return (code == 0x1D).then_some(72);
    }
    Some(if e0 {
        match code {
            0x1C => 88,
            0x1D => 228,
            0x35 => 84,
            0x37 => 70,
            0x38 => 230,
            0x46 => 72,
            0x47 => 74,
            0x48 => 82,
            0x49 => 75,
            0x4B => 80,
            0x4D => 79,
            0x4F => 77,
            0x50 => 81,
            0x51 => 78,
            0x52 => 73,
            0x53 => 76,
            0x5B => 227,
            0x5C => 231,
            0x5D => 101,
            0x10 => 4278,
            0x19 => 4277,
            0x20 => 4322,
            0x22 => 4301,
            0x24 => 4279,
            0x2E => 4330,
            0x30 => 4329,
            _ => return None,
        }
    } else {
        const ROW1: [u16; 14] = [41, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46, 42];
        const ROW2: [u16; 14] = [43, 20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48, 40];
        const ROW3: [u16; 13] = [224, 4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52, 53];
        const ROW4: [u16; 12] = [225, 49, 29, 27, 6, 25, 5, 17, 16, 54, 55, 56];
        const PAD: [u16; 13] = [95, 96, 97, 86, 92, 93, 94, 87, 89, 90, 91, 98, 99];
        match code {
            0x01..=0x0E => ROW1[code as usize - 0x01],
            0x0F..=0x1C => ROW2[code as usize - 0x0F],
            0x1D..=0x29 => ROW3[code as usize - 0x1D],
            0x2A..=0x35 => ROW4[code as usize - 0x2A],
            0x36 => 229,
            0x37 => 85,
            0x38 => 226,
            0x39 => 44,
            0x3A => 57,
            0x3B..=0x44 => 58 + code - 0x3B,
            0x45 => 83,
            0x46 => 71,
            0x47..=0x53 => PAD[code as usize - 0x47],
            0x54 => 70,
            0x56 => 100,
            0x57 => 68,
            0x58 => 69,
            0x64..=0x6E => 104 + code - 0x64,
            0x76 => 115,
            _ => return None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_entry_has_a_name() {
        for c in PALETTE.iter().flat_map(|c| c.codes) {
            assert!(!name(*c).starts_with("0x"), "{c}");
        }
    }

    #[test]
    fn scancodes_match_the_physical_layout() {
        for (scan, e0, hid) in [
            (0x1E, false, 4),
            (0x2C, false, 29),
            (0x32, false, 16),
            (0x10, false, 20),
            (0x39, false, 44),
            (0x1C, false, 40),
            (0x1C, true, 88),
            (0x1D, true, 228),
            (0x48, true, 82),
            (0x48, false, 96),
            (0x2B, false, 49),
            (0x29, false, 53),
            (0x35, false, 56),
            (0x44, false, 67),
            (0x53, false, 99),
        ] {
            assert_eq!(from_scancode(scan, e0, false), Some(hid), "scan {scan:#x} e0 {e0}");
        }
        assert_eq!(from_scancode(0x1D, false, true), Some(72));
        assert_eq!(from_scancode(0x2A, true, false), None);
    }
}
