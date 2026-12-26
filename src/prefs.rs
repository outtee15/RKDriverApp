//! Choices about the app itself, kept on this PC beside the macro library.
use serde::{Deserialize, Serialize};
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
    pub snap_tap: bool,
    #[serde(skip)]
    path: Option<PathBuf>,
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
    fn look_survives_a_restart_and_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("rk-prefs-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut p = Prefs::load(Some(path.clone()));
        assert_eq!(p.look, Look::Light);
        for look in [Look::Dark, Look::System, Look::Light, Look::Dark] {
            (p.look, p.snap_tap) = (look, !p.snap_tap);
            p.save().unwrap();
            let read = Prefs::load(Some(path.clone()));
            assert_eq!((read.look, read.snap_tap), (look, p.snap_tap));
        }
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(Prefs::load(Some(path)).look, Look::Light);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
