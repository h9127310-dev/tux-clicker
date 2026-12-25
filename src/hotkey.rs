//! Global hotkey read straight from the keyboards, so it works on any compositor.
//! Key events are only compared with the hotkey; nothing is stored or logged.
use crate::{
    engine::{Command, Handle},
    waker::Waker,
};
use evdev::{Device, EventSummary, KeyCode};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// Codes from here up are mouse and controller buttons, not keyboard keys.
const FIRST_BUTTON: u16 = 0x100;

pub const SETUP_COMMAND: &str = "echo 'KERNEL==\"event*\", SUBSYSTEM==\"input\", ENV{ID_INPUT_KEYBOARD}==\"1\", TAG+=\"uaccess\"' | sudo tee /etc/udev/rules.d/70-autoclicker-keyboard.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=input";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    /// Press to start, press again to stop.
    #[default]
    Toggle,
    /// Click only while the key is down.
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub key: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
    pub mode: Mode,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self { key: KeyCode::KEY_F6.0, ctrl: false, alt: false, shift: false, logo: false, mode: Mode::Toggle }
    }
}

impl Hotkey {
    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.logo, "Super+")] {
            if on {
                s.push_str(name);
            }
        }
        s + format!("{:?}", KeyCode(self.key)).trim_start_matches("KEY_")
    }
}

fn modifiers() -> [[KeyCode; 2]; 4] {
    use KeyCode as K;
    [
        [K::KEY_LEFTCTRL, K::KEY_RIGHTCTRL],
        [K::KEY_LEFTALT, K::KEY_RIGHTALT],
        [K::KEY_LEFTSHIFT, K::KEY_RIGHTSHIFT],
        [K::KEY_LEFTMETA, K::KEY_RIGHTMETA],
    ]
}

#[derive(Default)]
pub struct Matcher {
    pub hotkey: Hotkey,
    /// Set while the window is waiting for a new hotkey.
    pub capturing: bool,
    /// Keyboards currently open.
    pub keyboards: usize,
    /// Woken when the keyboard count or the hotkey changes.
    pub waker: Waker,
    held: HashSet<(usize, u16)>,
    /// Keyboard whose hotkey press started a hold.
    holding: Option<usize>,
}

impl Matcher {
    pub fn new(hotkey: Hotkey) -> Self {
        Self { hotkey, ..Default::default() }
    }

    /// `value` is 0 for release, 1 for press, 2 for auto-repeat.
    pub fn key(&mut self, device: usize, code: u16, value: i32) -> Option<Command> {
        match value {
            0 => {
                self.held.remove(&(device, code));
                if code == self.hotkey.key && self.holding == Some(device) {
                    self.holding = None;
                    return Some(Command::Stop);
                }
                None
            }
            1 => {
                self.held.insert((device, code));
                let mods = modifiers().map(|pair| self.held.iter().any(|(_, c)| pair.iter().any(|k| k.0 == *c)));
                let is_modifier = modifiers().iter().flatten().any(|k| k.0 == code);
                if self.capturing {
                    // mouse buttons and modifiers on their own cannot be the hotkey
                    if !is_modifier && code < FIRST_BUTTON {
                        self.capturing = false;
                        self.waker.wake();
                        if code != KeyCode::KEY_ESC.0 {
                            let [ctrl, alt, shift, logo] = mods;
                            self.hotkey = Hotkey { key: code, ctrl, alt, shift, logo, mode: self.hotkey.mode };
                        }
                    }
                    return None;
                }
                let h = self.hotkey;
                if code != h.key || mods != [h.ctrl, h.alt, h.shift, h.logo] {
                    return None;
                }
                Some(match h.mode {
                    Mode::Toggle => Command::Toggle,
                    Mode::Hold => {
                        self.holding = Some(device);
                        Command::Start
                    }
                })
            }
            _ => None,
        }
    }

    /// Forgets a keyboard that was unplugged, ending a hold that started on it.
    pub fn remove(&mut self, device: usize) -> Option<Command> {
        self.held.retain(|(d, _)| *d != device);
        self.holding.take_if(|d| *d == device).map(|_| Command::Stop)
    }
}

/// Watches for keyboards, including ones plugged in or permitted later.
pub fn listen(matcher: Arc<Mutex<Matcher>>, engine: Handle) {
    thread::spawn(move || {
        let open: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let mut id = 0;
        // Devices that are not usable keyboards, so they are not reopened until they change.
        let mut skipped: HashMap<PathBuf, (i64, i64)> = HashMap::new();
        loop {
            for entry in std::fs::read_dir("/dev/input").into_iter().flatten().flatten() {
                let path = entry.path();
                if !entry.file_name().to_string_lossy().starts_with("event") || open.lock().unwrap().contains(&path) {
                    continue;
                }
                // A permission change or a replug updates the change time.
                let Ok(changed) = entry.metadata().map(|m| (m.ctime(), m.ctime_nsec())) else { continue };
                if skipped.get(&path) == Some(&changed) {
                    continue;
                }
                let keyboard =
                    Device::open(&path).ok().filter(|d| d.supported_keys().is_some_and(|k| k.iter().any(|c| c.0 < FIRST_BUTTON)));
                let Some(mut dev) = keyboard else {
                    skipped.insert(path, changed);
                    continue;
                };
                id += 1;
                open.lock().unwrap().insert(path.clone());
                {
                    let mut m = matcher.lock().unwrap();
                    m.keyboards += 1;
                    m.waker.wake();
                }
                let (matcher, engine, open) = (matcher.clone(), engine.clone(), open.clone());
                thread::spawn(move || {
                    while let Ok(events) = dev.fetch_events() {
                        for event in events {
                            if let EventSummary::Key(_, code, value) = event.destructure()
                                && let Some(c) = matcher.lock().unwrap().key(id, code.0, value)
                            {
                                engine.send(c);
                            }
                        }
                    }
                    let mut m = matcher.lock().unwrap();
                    m.keyboards -= 1;
                    m.waker.wake();
                    if let Some(c) = m.remove(id) {
                        engine.send(c);
                    }
                    open.lock().unwrap().remove(&path);
                });
            }
            thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const F6: u16 = KeyCode::KEY_F6.0;
    const CTRL: u16 = KeyCode::KEY_LEFTCTRL.0;

    #[test]
    fn toggle_ignores_repeat_release_and_extra_modifiers() {
        let mut m = Matcher::default();
        assert_eq!(m.key(1, F6, 1), Some(Command::Toggle));
        assert_eq!(m.key(1, F6, 2), None);
        assert_eq!(m.key(1, F6, 0), None);
        m.key(1, CTRL, 1);
        assert_eq!(m.key(1, F6, 1), None);
    }

    #[test]
    fn hold_stops_on_release_or_unplug() {
        let mut m = Matcher { hotkey: Hotkey { mode: Mode::Hold, ..Default::default() }, ..Default::default() };
        assert_eq!(m.key(1, F6, 1), Some(Command::Start));
        assert_eq!(m.key(1, F6, 0), Some(Command::Stop));
        m.key(1, F6, 1);
        assert_eq!(m.remove(1), Some(Command::Stop));
    }

    #[test]
    fn capture_takes_modifiers_and_escape_cancels() {
        let mut m = Matcher { capturing: true, ..Default::default() };
        m.key(1, CTRL, 1);
        assert_eq!(m.key(1, KeyCode::KEY_A.0, 1), None);
        assert_eq!(m.hotkey.label(), "Ctrl+A");
        m.capturing = true;
        m.key(1, KeyCode::KEY_ESC.0, 1);
        assert!(!m.capturing);
        assert_eq!(m.hotkey.label(), "Ctrl+A");
    }
}
