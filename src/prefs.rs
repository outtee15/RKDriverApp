//! Choices about the app itself, kept on this PC beside the macro library.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// The web driver's own colours.
    #[default]
    Light,
    Dark,
    System,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub look: Look,
    /// Snap tap with every keyboard.
    pub snap_tap: bool,
    /// Snap tap only while one of these is plugged in, by [`keyboard_id`].
    pub snap_keyboards: BTreeSet<String>,
    /// Keep snap tap running in the system tray when the window closes.
    pub tray: bool,
    /// Stay out of the way when Windows starts the app.
    pub start_minimized: bool,
    #[serde(skip)]
    path: Option<PathBuf>,
}

/// Recognises one keyboard again: a checksum (FNV-1a) of its model and its own serial
/// number, so that the number itself is not written to disk.
pub fn keyboard_id(pid: u16, serial: &str) -> String {
    let text = format!("{:04x}:{pid:04x}:{}", rk_protocol::models::VID, serial.trim());
    let sum = text.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01B3));
    format!("{sum:016x}")
}

impl Prefs {
    pub fn default_path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("RK Driver").join("settings.json"))
    }

    /// Missing or unreadable settings simply mean the defaults.
    pub fn load(path: Option<PathBuf>) -> Self {
        let text = path.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
        let read = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Prefs { path, ..read }
    }

    /// Whether anything is left to do once the window is closed.
    pub fn keeps_running(&self) -> bool {
        self.tray && self.has_snap_tap()
    }

    pub fn has_snap_tap(&self) -> bool {
        self.snap_tap || !self.snap_keyboards.is_empty()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, serde_json::to_vec_pretty(self)?)
        };
        write().map_err(|e| format!("Could not save the settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboards_are_told_apart() {
        let id = keyboard_id(5638, "SERIAL-1");
        assert_eq!(id, "9f7055d77b695253", "saved settings depend on this never changing");
        assert_eq!(id, keyboard_id(5638, " SERIAL-1 "));
        assert_ne!(id, keyboard_id(5638, "SERIAL-2"));
        assert_ne!(id, keyboard_id(5637, "SERIAL-1"));
    }

    #[test]
    fn stays_in_the_tray_only_with_snap_tap() {
        let mut p = Prefs { tray: true, ..Default::default() };
        assert!(!p.keeps_running());
        p.snap_keyboards.insert("one".into());
        assert!(p.keeps_running());
        p = Prefs { snap_tap: true, ..Default::default() };
        assert!(!p.keeps_running(), "off unless chosen");
        p.tray = true;
        assert!(p.keeps_running());
    }

    #[test]
    fn look_survives_a_restart_and_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("rk-prefs-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut p = Prefs::load(Some(path.clone()));
        assert_eq!(p.look, Look::Light);
        for look in [Look::Dark, Look::System, Look::Light, Look::Dark] {
            (p.look, p.snap_tap) = (look, !p.snap_tap);
            p.snap_keyboards.insert(keyboard_id(5638, &format!("{look:?}")));
            (p.tray, p.start_minimized) = (p.snap_tap, !p.snap_tap);
            p.save().unwrap();
            let read = Prefs::load(Some(path.clone()));
            assert_eq!((read.tray, read.start_minimized), (p.tray, p.start_minimized));
            assert_eq!((read.look, read.snap_tap, &read.snap_keyboards), (look, p.snap_tap, &p.snap_keyboards));
        }
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(Prefs::load(Some(path)).look, Look::Light);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
