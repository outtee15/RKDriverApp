//! The macro library. Keyboards cannot return stored macros, so it lives on this
//! PC, in the same JSON shape the web driver exports.
use rk_protocol::MacroStep;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PRESS: i8 = 0;
pub const RELEASE: i8 = 1;
pub const DELAY: i8 = -1;
pub const DEFAULT_DELAY: u32 = 30;
pub const MAX_DELAY: u32 = 0xFF_FFFF;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub action: i8,
    /// Milliseconds before the next step.
    pub delay: u32,
    #[serde(default)]
    pub key: u16,
    #[serde(default)]
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub repeat: u32,
}

impl Macro {
    pub fn new(name: impl Into<String>) -> Self {
        Macro { name: name.into(), actions: vec![], index: 0, repeat: 0 }
    }

    pub fn renumber(&mut self) {
        for (i, a) in self.actions.iter_mut().enumerate() {
            a.index = i;
        }
    }

    /// The keyboard has no pure waits, so they are added to the step before them.
    pub fn steps(&self) -> Vec<MacroStep> {
        let mut out: Vec<MacroStep> = vec![];
        for a in &self.actions {
            if a.action == DELAY {
                if let Some(last) = out.last_mut() {
                    last.delay_ms = last.delay_ms.saturating_add(a.delay).min(MAX_DELAY);
                }
            } else {
                out.push(MacroStep { key: a.key, release: a.action == RELEASE, delay_ms: a.delay.min(MAX_DELAY) });
            }
        }
        out
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut m: Macro = serde_json::from_str(text).map_err(|e| format!("Not a macro file: {e}"))?;
        if let Some(a) = m.actions.iter().find(|a| !matches!(a.action, PRESS | RELEASE | DELAY)) {
            return Err(format!("Unknown action {} in macro", a.action));
        }
        m.renumber();
        Ok(m)
    }
}

pub struct Library {
    pub list: Vec<Macro>,
    path: Option<PathBuf>,
}

impl Library {
    pub fn default_path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("RK Driver").join("macros.json"))
    }

    /// A file that exists but cannot be read is kept aside, never overwritten.
    pub fn load(path: Option<PathBuf>) -> (Self, Option<String>) {
        let mut warning = None;
        let list = path.as_deref().filter(|p| p.exists()).and_then(|p| match read(p) {
            Ok(l) => Some(l),
            Err(e) => {
                let aside = p.with_extension("damaged.json");
                let kept = std::fs::rename(p, &aside).is_ok();
                warning = Some(format!(
                    "The macro library could not be read ({e}).{}",
                    if kept { format!(" It was kept as {}.", aside.display()) } else { String::new() }
                ));
                None
            }
        });
        let mut lib = Library { list: list.unwrap_or_default(), path };
        if lib.list.is_empty() {
            lib.list.push(Macro::new("Default Macro"));
        }
        lib.renumber();
        (lib, warning)
    }

    fn renumber(&mut self) {
        for (i, m) in self.list.iter_mut().enumerate() {
            m.index = i;
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.renumber();
        let Some(path) = &self.path else { return Ok(()) };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&self.list)?)?;
            std::fs::rename(&tmp, path)
        };
        write().map_err(|e| format!("Could not save the macros: {e}"))
    }
}

fn read(p: &Path) -> Result<Vec<Macro>, String> {
    let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_web_drivers_export_format() {
        let m = Macro::from_json(
            r#"{"name":"hi","actions":[{"action":0,"delay":30,"key":11,"index":0},{"action":1,"delay":20,"key":11,"index":1},{"action":-1,"delay":500,"key":0,"index":2}],"index":3,"repeat":0}"#,
        )
        .unwrap();
        assert_eq!(
            m.steps(),
            [MacroStep { key: 11, release: false, delay_ms: 30 }, MacroStep { key: 11, release: true, delay_ms: 520 }]
        );
        assert!(Macro::from_json("{}").is_err());
        assert!(Macro::from_json(r#"{"name":"x","actions":[{"action":7,"delay":1}]}"#).is_err());
    }

    #[test]
    fn library_survives_reload_and_damage() {
        let dir = std::env::temp_dir().join(format!("rk-macros-{}", std::process::id()));
        let path = dir.join("macros.json");
        let (mut lib, w) = Library::load(Some(path.clone()));
        assert!(w.is_none());
        assert_eq!(lib.list.len(), 1);
        lib.list.push(Macro::new("second"));
        lib.save().unwrap();
        assert_eq!(Library::load(Some(path.clone())).0.list[1].name, "second");
        std::fs::write(&path, "garbage").unwrap();
        let (lib, w) = Library::load(Some(path.clone()));
        assert!(w.unwrap().contains("kept as"));
        assert_eq!(lib.list.len(), 1);
        assert_eq!(std::fs::read_to_string(dir.join("macros.damaged.json")).unwrap(), "garbage");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
