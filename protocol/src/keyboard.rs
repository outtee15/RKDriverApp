//! Request/response layer: every method talks to the keyboard and waits for its answer.
use crate::state::*;
use crate::transport::Transport;
use crate::wire::{self, READ, WRITE, cmd, order};
use anyhow::{Context, Result, bail, ensure};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(400);
const TRIES: usize = 3;
const KEYS_PER_PACKET: usize = 14;
/// Macro steps are addressed from here.
pub const MACRO_BASE: u16 = 256;
pub const MACRO_MAX_STEPS: usize = 255;
const STEPS_PER_PACKET: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyValue {
    pub key: u8,
    pub slot: u8,
    pub value: u16,
}

pub fn kv(key: u8, slot: u8, value: u16) -> KeyValue {
    KeyValue { key, slot, value }
}

/// Live matrix readings, indexed `[row][col]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub travel: [[u16; COLS]; ROWS],
    pub adc: [[u16; COLS]; ROWS],
}

pub struct Keyboard {
    t: Box<dyn Transport>,
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

/// Whether a reply belongs to this request. Windows hands every reply to every
/// program that has the keyboard open, so with the web driver running in a
/// browser its answers arrive here too.
fn answers(cmd: u8, payload: &[u8], reply: &[u8]) -> bool {
    match cmd {
        cmd::ORDER | cmd::MATRIX => reply[1] == payload[0],
        cmd::DEF_KEY => reply[1] == payload[1],
        cmd::MACRO_MODE => reply[1] == payload[1],
        cmd::KEY_RGB => payload[1..].chunks_exact(4).zip(reply[1..].chunks_exact(4)).all(|(p, r)| p[0] == r[0]),
        cmd::KEY => {
            let mut echoed = false;
            let mut expected = false;
            for (p, r) in payload[1..].chunks_exact(4).zip(reply[1..].chunks_exact(4)) {
                match (p[0], r[0]) {
                    (255, 255) => {}
                    (255, _) => return false,
                    // Values a key does not have come back blank.
                    (_, 255) => expected |= !matches!(p[1], 17 | 18 | 24 | 26 | 27),
                    _ if p[..2] == r[..2] => echoed = true,
                    _ => return false,
                }
            }
            echoed || !expected
        }
        _ => true,
    }
}

impl Keyboard {
    pub fn new(t: impl Transport + 'static) -> Self {
        Keyboard { t: Box::new(t) }
    }

    /// Sends one packet and returns the reply without its header; byte 0 is the
    /// status, which is always 0 here. Every command is idempotent, so a lost
    /// reply is simply asked for again.
    fn request(&mut self, cmd: u8, payload: &[u8], frames: usize) -> Result<Vec<u8>> {
        let packet = wire::encode(cmd, payload);
        for _ in 0..TRIES {
            while self.t.read(0)?.is_some() {}
            self.t.write(&packet)?;
            if let Some(reply) = self.reply(cmd, payload, frames)? {
                return Ok(reply);
            }
        }
        bail!("the keyboard did not answer (command {cmd})")
    }

    fn reply(&mut self, cmd: u8, payload: &[u8], frames: usize) -> Result<Option<Vec<u8>>> {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            let Some(r) = self.t.read(left.as_millis().max(1) as i32)? else { continue };
            if r[0] != wire::HEAD {
                continue;
            }
            if r[2] == 0xFF && r[5] == cmd {
                bail!("the keyboard rejected command {cmd}");
            }
            if r[2] != cmd | 0x80 {
                continue;
            }
            if r[4] != 0 {
                bail!("keyboard error on command {cmd}: {}", wire::status_text(r[4]));
            }
            if !answers(cmd, payload, &r[4..]) {
                continue;
            }
            let mut out = r[4..].to_vec();
            for _ in 1..frames {
                match self.t.read(TIMEOUT.as_millis() as i32)? {
                    Some(more) => out.extend_from_slice(&more),
                    None => return Ok(None),
                }
            }
            return Ok(Some(out));
        }
    }

    /// Runs a sub-command and returns its arguments.
    pub fn order(&mut self, order: u8, arg: u8) -> Result<Vec<u8>> {
        Ok(self.request(cmd::ORDER, &[order, arg, 255, 255], 1)?.split_off(2))
    }

    // ---- reading -------------------------------------------------------

    pub fn info(&mut self) -> Result<Info> {
        let r = self.request(cmd::SYNC, &[1, 2, 3, 4, 255, 255], 1)?;
        let text =
            |b: &[u8]| b.iter().filter(|c| c.is_ascii_graphic() || **c == b' ').map(|c| *c as char).collect::<String>();
        let fw = &r[26..54];
        let boot = r[7] != 0;
        let mut info = Info {
            serial: text(&r[9..25]),
            firmware: text(&fw[..if fw.starts_with(b"Boot") { 11 } else { 10 }]).trim().to_string(),
            bootloader: boot,
            ..Default::default()
        };
        if boot {
            return Ok(info);
        }
        let v = self.order(order::PROTO_VERSION, 255)?;
        info.protocol = [v[1] & 15, v[0] >> 4, v[0] & 15];
        let n = self.order(order::KEYBOARD_NAME, 255)?;
        let end = n.iter().position(|b| *b == 0).unwrap_or(n.len());
        info.name = String::from_utf8_lossy(&n[..end]).trim().to_string();
        Ok(info)
    }

    /// Reads the complete configuration of the active profile.
    pub fn read_state(&mut self, pid: u16) -> Result<State> {
        let info = self.info().context("identifying the keyboard")?;
        ensure!(!info.bootloader, "the keyboard is in firmware-update mode; replug it");
        let t = self.order(order::TRAVEL_RANGE, 255)?;
        let range = Range { step: (t[0] as u16).max(1), min: u16le(&t, 1), max: u16le(&t, 3) };
        ensure!(range.min < range.max, "the keyboard reported an invalid travel range");
        let profile = self.active_profile()?;
        let rate = self.order(order::REPORT_RATE, 7)?[0];
        let mut keys = Vec::new();
        for row in [0u8, 2, 4] {
            let r = self.request(cmd::DEF_KEY, &[0, row, row + 1], 1)?;
            for (row_at, first) in [(1, 2), (23, 24)] {
                for col in 0..COLS {
                    let code = r[first + col];
                    if code != 0 && code != 255 {
                        keys.push(Key::new(code, r[row_at], col as u8));
                    }
                }
            }
        }
        ensure!(!keys.is_empty(), "the keyboard reported no keys");
        let mut s = State {
            pid,
            info,
            range,
            profile,
            rate: (rate < 7).then_some(rate),
            os: self.os()?,
            global: self.global()?,
            light: self.light()?,
            keys,
        };
        self.read_keys(&mut s)?;
        self.read_rgb(&mut s)?;
        if s.keys.iter().all(|k| k.rgb == [0; 3]) {
            // The colour table is blank until a profile has been selected once.
            self.order(order::PROFILE, profile)?;
            self.read_rgb(&mut s)?;
        }
        Ok(s)
    }

    /// Which system layout is active; `None` when the keyboard has no such switch.
    pub fn os(&mut self) -> Result<Option<Os>> {
        let r = self.order(order::QUERY_WIN, 255)?;
        Ok(match (r[0], r[1]) {
            (255, _) => None,
            (1, _) => Some(Os::Windows),
            _ => Some(Os::Mac),
        })
    }

    pub fn global(&mut self) -> Result<Global> {
        let mut p = [0u8; 15];
        p[0] = READ;
        let r = self.request(cmd::TRAVEL, &p, 1)?;
        Ok(Global { actuation: u16le(&r, 3), dead_press: u16le(&r, 5), dead_release: u16le(&r, 7) })
    }

    pub fn light(&mut self) -> Result<Light> {
        let r = self.request(cmd::LIGHT, &[READ; 43], 1)?;
        let flags = r[37];
        let on = flags & 1 != 0;
        Ok(Light {
            on,
            forward: flags & 2 != 0,
            super_response: flags & 16 != 0,
            brightness: r[38].min(4),
            mode: r[39],
            speed: r[40].min(4),
            sleep_min: r[41],
            static_index: r[42].min(6),
            colors: std::array::from_fn(|i| [r[7 + 4 * i], r[6 + 4 * i], r[5 + 4 * i]]),
        })
    }

    /// Reads arbitrary per-key values. Slots a key does not use come back missing.
    pub fn values(&mut self, wanted: &[(u8, u8)]) -> Result<Vec<KeyValue>> {
        let mut out = Vec::with_capacity(wanted.len());
        for chunk in wanted.chunks(KEYS_PER_PACKET) {
            let mut p = [255u8; 57];
            p[0] = READ;
            for (i, (key, slot)) in chunk.iter().enumerate() {
                p[1 + 4 * i..5 + 4 * i].copy_from_slice(&[*key, *slot, 0, 0]);
            }
            let r = self.request(cmd::KEY, &p, 1)?;
            for e in r[1..57].chunks_exact(4) {
                if e[0] != 0 && e[0] != 255 {
                    out.push(kv(e[0], e[1], u16le(e, 2)));
                }
            }
        }
        Ok(out)
    }

    pub fn read_keys(&mut self, s: &mut State) -> Result<()> {
        let codes: Vec<u8> = s.keys.iter().map(|k| k.code).collect();
        self.refresh_keys(s, &codes)
    }

    /// Re-reads every value of the given keys.
    pub fn refresh_keys(&mut self, s: &mut State, codes: &[u8]) -> Result<()> {
        let wanted: Vec<_> = (0..SLOTS as u8).flat_map(|slot| codes.iter().map(move |c| (*c, slot))).collect();
        let got = self.values(&wanted)?;
        for c in codes {
            if let Some(k) = s.key_mut(*c) {
                k.raw = [UNSET; SLOTS];
                k.macro_info = None;
            }
        }
        for v in got {
            if let (Some(k), true) = (s.key_mut(v.key), (v.slot as usize) < SLOTS) {
                k.raw[v.slot as usize] = v.value;
            }
        }
        for c in codes {
            if s.key(*c).is_some_and(|k| k.adv_type() == adv_type::MACRO) {
                let mut p = [0u8; 57];
                p[1] = *c;
                let r = self.request(cmd::MACRO_MODE, &p, 1)?;
                let delay = u32::from_le_bytes([r[8], r[9], r[10], 0]);
                s.key_mut(*c).unwrap().macro_info = Some((u16le(&r, 2), r[5], u16le(&r, 6), delay));
            }
        }
        Ok(())
    }

    pub fn read_rgb(&mut self, s: &mut State) -> Result<()> {
        let codes: Vec<u8> = s.keys.iter().map(|k| k.code).collect();
        for chunk in codes.chunks(KEYS_PER_PACKET) {
            let mut p = [255u8; 57];
            p[0] = READ;
            for (i, c) in chunk.iter().enumerate() {
                p[1 + 4 * i..5 + 4 * i].copy_from_slice(&[*c, 0, 0, 0]);
            }
            let r = self.request(cmd::KEY_RGB, &p, 1)?;
            for e in r[1..57].chunks_exact(4) {
                if let Some(k) = s.key_mut(e[0]) {
                    k.rgb = [e[1], e[2], e[3]];
                }
            }
        }
        Ok(())
    }

    /// One 6x21 table: `kind` 2 is travel in micrometres, 6 is raw sensor data.
    fn table(&mut self, kind: u8) -> Result<[[u16; COLS]; ROWS]> {
        let mut out = [[0; COLS]; ROWS];
        for page in 0..2 {
            let r = self.request(cmd::MATRIX, &[kind, page as u8 + 1, 255, 255], 3)?;
            for i in 0..3 * COLS {
                out[page * 3 + i / COLS][i % COLS] = u16le(&r, 2 + 2 * i);
            }
        }
        Ok(out)
    }

    pub fn live(&mut self, with_adc: bool) -> Result<Live> {
        Ok(Live { travel: self.table(2)?, adc: if with_adc { self.table(6)? } else { [[0; COLS]; ROWS] } })
    }

    // ---- writing -------------------------------------------------------

    /// Writes per-key values, then reads them back into `s` so the app shows
    /// what the keyboard really stored.
    pub fn write_values(&mut self, s: &mut State, values: &[KeyValue]) -> Result<()> {
        for chunk in values.chunks(KEYS_PER_PACKET) {
            let mut p = [255u8; 57];
            p[0] = WRITE;
            for (i, v) in chunk.iter().enumerate() {
                let [lo, hi] = v.value.to_le_bytes();
                p[1 + 4 * i..5 + 4 * i].copy_from_slice(&[v.key, v.slot, lo, hi]);
            }
            self.request(cmd::KEY, &p, 1)?;
        }
        let wanted: Vec<_> = values.iter().map(|v| (v.key, v.slot)).collect();
        let got = self.values(&wanted)?;
        for v in &got {
            if let (Some(k), true) = (s.key_mut(v.key), (v.slot as usize) < SLOTS) {
                k.raw[v.slot as usize] = v.value;
            }
        }
        // A later entry for the same slot wins, so compare against the final state.
        let refused = values.iter().enumerate().any(|(i, v)| {
            let last = !values[i + 1..].iter().any(|w| (w.key, w.slot) == (v.key, v.slot));
            last && s.key(v.key).is_some_and(|k| k.get(v.slot) != v.value)
        });
        ensure!(!refused, "the keyboard did not keep every changed value");
        Ok(())
    }

    pub fn write_global(&mut self, s: &mut State, g: Global) -> Result<()> {
        let mut p = [0u8; 15];
        p[0] = WRITE;
        p[3..5].copy_from_slice(&g.actuation.to_le_bytes());
        p[5..7].copy_from_slice(&g.dead_press.to_le_bytes());
        p[7..9].copy_from_slice(&g.dead_release.to_le_bytes());
        self.request(cmd::TRAVEL, &p, 1)?;
        s.global = self.global()?;
        ensure!(s.global == g, "the keyboard did not keep the global travel settings");
        Ok(())
    }

    pub fn write_light(&mut self, s: &mut State, l: &Light) -> Result<()> {
        let mut p = [0u8; 43];
        p[0] = WRITE;
        for (i, [r, g, b]) in l.colors.iter().enumerate() {
            p[5 + 4 * i..9 + 4 * i].copy_from_slice(&[*b, *g, *r, 255]);
        }
        p[37] = l.on as u8 | (l.forward as u8) << 1 | (l.super_response as u8) << 4;
        p[38] = l.brightness;
        p[39] = l.mode;
        p[40] = l.speed;
        p[41] = l.sleep_min;
        p[42] = l.static_index;
        self.request(cmd::LIGHT, &p, 1)?;
        s.light = self.light()?;
        ensure!(&s.light == l, "the keyboard did not keep the lighting settings");
        Ok(())
    }

    pub fn write_rgb(&mut self, s: &mut State, colors: &[(u8, [u8; 3])]) -> Result<()> {
        for chunk in colors.chunks(KEYS_PER_PACKET) {
            let mut p = [255u8; 57];
            p[0] = WRITE;
            for (i, (c, [r, g, b])) in chunk.iter().enumerate() {
                p[1 + 4 * i..5 + 4 * i].copy_from_slice(&[*c, *r, *g, *b]);
            }
            self.request(cmd::KEY_RGB, &p, 1)?;
        }
        self.read_rgb(s)
    }

    /// Puts an advanced function on `code`. SOCD is applied to both of its keys.
    pub fn write_adv(&mut self, s: &mut State, code: u8, adv: &Adv) -> Result<()> {
        ensure!(s.info.protocol >= [1, 0, 3], "this firmware is too old for advanced keys; update it first");
        let k = s.key(code).context("unknown key")?;
        let mode_value = k.mode_value(k.touch_mode()) & 0xF0 | adv.type_code() as u16;
        let mut p = vec![WRITE, code];
        let word = |p: &mut Vec<u8>, v: u16| p.extend(v.to_le_bytes());
        let mut touched = vec![code];
        let command = match adv {
            Adv::Dks { keys, marks, travel } => {
                keys.iter().for_each(|k| word(&mut p, *k));
                p.extend(marks);
                travel.iter().for_each(|t| word(&mut p, *t));
                cmd::DKS
            }
            Adv::Mpt { keys, travel } => {
                keys.iter().chain(travel).for_each(|v| word(&mut p, *v));
                cmd::MPT
            }
            Adv::Mt { hold, tap, delay_ms } => {
                word(&mut p, *hold);
                word(&mut p, *tap);
                p.push((delay_ms / 10).min(255) as u8);
                cmd::MT
            }
            Adv::Tgl { key, delay_ms } => {
                word(&mut p, *key);
                p.push((delay_ms / 10).min(255) as u8);
                cmd::TGL
            }
            Adv::End { key } => {
                word(&mut p, *key);
                cmd::END
            }
            Adv::Socd { keys, out, bind_output, mode } => {
                ensure!(keys[0] != keys[1], "choose two different keys");
                p = vec![WRITE, keys[0], keys[1]];
                out.iter().for_each(|k| word(&mut p, *k));
                p.extend([*bind_output as u8, *mode]);
                touched = keys.to_vec();
                cmd::SOCD
            }
            Adv::Macro { .. } | Adv::Other(_) => bail!("this function has its own command"),
        };
        p.resize(p.len().max(15), 0);
        self.request(command, &p, 1)?;
        if let Adv::Dks { travel, .. } = adv {
            // The command itself always stores a fixed second depth.
            self.write_values(s, &[kv(code, slot::DB1, travel[0]), kv(code, slot::DB2, travel[1])])?;
        }
        self.refresh_keys(s, &touched)?;
        // Some firmware leaves the mode flag to the host.
        if s.key(code).is_some_and(|k| k.adv_type() != adv.type_code()) {
            self.write_values(s, &[kv(code, slot::MODE, mode_value)])?;
            self.refresh_keys(s, &touched)?;
        }
        ensure!(s.adv(code).as_ref() == Some(adv), "the keyboard stored a different advanced key setting");
        Ok(())
    }

    /// Stores a macro and assigns it to a key.
    pub fn write_macro(
        &mut self,
        s: &mut State,
        code: u8,
        steps: &[MacroStep],
        index: u16,
        mode: u8,
        delay_ms: u32,
    ) -> Result<()> {
        ensure!(s.info.protocol >= [1, 0, 4], "this firmware is too old for macros; update it first");
        ensure!(!steps.is_empty(), "the macro is empty");
        ensure!(steps.len() <= MACRO_MAX_STEPS, "a macro can have at most {MACRO_MAX_STEPS} steps");
        for (n, chunk) in steps.chunks(STEPS_PER_PACKET).enumerate() {
            let mut p = [0u8; 58];
            p[0] = WRITE;
            p[1..3].copy_from_slice(&(MACRO_BASE + (n * STEPS_PER_PACKET) as u16).to_le_bytes());
            p[3] = chunk.len() as u8;
            for (i, st) in chunk.iter().enumerate() {
                let v = (if st.release { 8u32 } else { 1 }) << 24 | st.delay_ms & 0xFF_FFFF;
                p[4 + 6 * i..6 + 6 * i].copy_from_slice(&st.key.to_le_bytes());
                p[6 + 6 * i..10 + 6 * i].copy_from_slice(&v.to_le_bytes());
            }
            self.request(cmd::MACRO, &p, 1)?;
        }
        let k = s.key(code).context("unknown key")?;
        let mode_value = k.touch_mode().code() << 4 | adv_type::MACRO as u16;
        self.write_values(s, &[kv(code, slot::MODE, mode_value)])?;
        let repeat: u16 = if mode == 0 { 1 } else { 65530 };
        let mut p = [0u8; 57];
        p[0] = WRITE;
        p[1] = code;
        p[2..4].copy_from_slice(&index.to_le_bytes());
        p[4] = steps.len() as u8;
        p[5] = mode;
        p[6..8].copy_from_slice(&repeat.to_le_bytes());
        p[8..11].copy_from_slice(&delay_ms.to_le_bytes()[..3]);
        self.request(cmd::MACRO_MODE, &p, 1)?;
        self.refresh_keys(s, &[code])
    }

    /// Turns a key back into a normal one (both keys for SOCD).
    pub fn clear_adv(&mut self, s: &mut State, code: u8) -> Result<()> {
        let mut codes = vec![code];
        if let Some(Adv::Socd { keys, .. }) = s.adv(code) {
            codes.extend(keys.iter().filter(|k| **k != code && s.key(**k).is_some()));
        }
        let values: Vec<_> =
            codes.iter().filter_map(|c| s.key(*c).map(|k| kv(*c, slot::MODE, k.touch_mode().code() << 4))).collect();
        self.write_values(s, &values)?;
        self.refresh_keys(s, &codes)
    }

    /// Stores pending changes now. The firmware does this by itself about a
    /// second after the last change, but forgets them if the profile changes first.
    pub fn save(&mut self) -> Result<()> {
        self.order(order::SAVE, 255).map(drop)
    }

    pub fn active_profile(&mut self) -> Result<u8> {
        Ok(self.order(order::PROFILE, 4)?[0].min(3))
    }

    pub fn set_profile(&mut self, s: &mut State, n: u8) -> Result<()> {
        ensure!(n < 4, "no such profile");
        self.save()?;
        self.order(order::PROFILE, n)?;
        *s = self.read_state(s.pid)?;
        ensure!(s.profile == n, "the keyboard stayed on profile {}", s.profile + 1);
        Ok(())
    }

    pub fn set_os(&mut self, s: &mut State, os: Os) -> Result<()> {
        self.save()?;
        self.order(if os == Os::Mac { order::SWITCH_MAC } else { order::SWITCH_WIN }, 0)?;
        *s = self.read_state(s.pid)?;
        Ok(())
    }

    /// The keyboard restarts afterwards, so no answer is guaranteed.
    pub fn set_report_rate(&mut self, index: u8) -> Result<()> {
        ensure!((index as usize) < REPORT_RATES.len(), "no such polling rate");
        self.t.write(&wire::encode(cmd::ORDER, &[order::REPORT_RATE, index, 255, 255]))
    }

    pub fn calibration(&mut self, on: bool) -> Result<()> {
        self.order(if on { order::CALIBRATION_ON } else { order::CALIBRATION_OFF }, 255)?;
        Ok(())
    }

    /// Erases every profile. The keyboard may restart instead of answering.
    pub fn restore_factory(&mut self) -> Result<()> {
        self.t.write(&wire::encode(cmd::ORDER, &[order::RESTORE_FACTORY, 255, 255, 255]))
    }
}
