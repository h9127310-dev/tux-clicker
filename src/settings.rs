use crate::hotkey::Hotkey;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

pub const MIN_INTERVAL_MS: u64 = 10;
pub const MAX_INTERVAL_MS: u64 = 3_600_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub button: Button,
    /// Clicks per burst: 1 single, 2 double, 3 triple.
    pub per_burst: u32,
    pub interval_ms: u64,
    pub jitter_ms: u64,
    pub hold_ms: u64,
    /// 0 means never stop on its own.
    pub stop_after: u64,
    /// Delay before clicking when started from the window.
    pub start_delay_s: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { button: Button::Left, per_burst: 1, interval_ms: 100, jitter_ms: 0, hold_ms: 10, stop_after: 0, start_delay_s: 3 }
    }
}

impl Settings {
    /// Forces every value into a safe range, including values from a hand-edited file.
    pub fn clamped(&self) -> Self {
        let interval_ms = self.interval_ms.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
        Self {
            button: self.button,
            per_burst: self.per_burst.clamp(1, 3),
            interval_ms,
            jitter_ms: self.jitter_ms.min(interval_ms - MIN_INTERVAL_MS),
            hold_ms: self.hold_ms.clamp(1, 10_000),
            stop_after: self.stop_after,
            start_delay_s: self.start_delay_s.min(60),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Profiles {
    pub active: String,
    #[serde(default)]
    pub hotkey: Hotkey,
    pub profiles: BTreeMap<String, Settings>,
}

impl Default for Profiles {
    fn default() -> Self {
        Self { active: "Default".into(), hotkey: Hotkey::default(), profiles: BTreeMap::from([("Default".into(), Settings::default())]) }
    }
}

impl Profiles {
    /// A missing file gives the defaults. A broken file is an error, so it is not silently overwritten.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        let mut p: Self = toml::from_str(&text).map_err(|e| e.to_string())?;
        if p.profiles.is_empty() {
            p = Self::default();
        }
        if !p.profiles.contains_key(&p.active) {
            p.active = p.profiles.keys().next().cloned().unwrap_or_default();
        }
        for s in p.profiles.values_mut() {
            *s = s.clamped();
        }
        Ok(p)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, toml::to_string_pretty(self).map_err(io::Error::other)?)?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_values_are_clamped() {
        let s = Settings { interval_ms: 0, jitter_ms: 500, per_burst: 99, hold_ms: 0, ..Default::default() }.clamped();
        assert_eq!((s.interval_ms, s.jitter_ms, s.per_burst, s.hold_ms), (10, 0, 3, 1));
    }

    #[test]
    fn profiles_round_trip_and_broken_file_is_reported() {
        let path = std::env::temp_dir().join(format!("ac-test-{}/p.toml", std::process::id()));
        assert_eq!(Profiles::load(&path).unwrap().active, "Default");
        let mut p = Profiles::default();
        p.profiles.insert("Game".into(), Settings { button: Button::Right, ..Default::default() });
        p.active = "Game".into();
        p.save(&path).unwrap();
        let q = Profiles::load(&path).unwrap();
        assert_eq!(q.profiles["Game"].button, Button::Right);
        assert_eq!(q.active, "Game");
        fs::write(&path, "not = [valid").unwrap();
        assert!(Profiles::load(&path).is_err());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
