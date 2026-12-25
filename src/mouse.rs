use crate::{engine::Mouse, settings::Button};
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, uinput::VirtualDevice};
use std::io;

pub const SETUP_COMMAND: &str = "echo 'KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"' | sudo tee /etc/udev/rules.d/60-autoclicker-uinput.rules && echo uinput | sudo tee /etc/modules-load.d/uinput.conf && sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger --name-match=uinput";

/// The virtual device is opened on first use, so finishing setup does not need a restart.
#[derive(Default)]
pub struct Uinput(Option<VirtualDevice>);

fn open() -> io::Result<VirtualDevice> {
    let keys = AttributeSet::from_iter([KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT, KeyCode::BTN_MIDDLE]);
    // Movement axes make the desktop treat the device as a mouse.
    let axes = AttributeSet::from_iter([RelativeAxisCode::REL_X, RelativeAxisCode::REL_Y]);
    let dev = VirtualDevice::builder()?.name("Tux Clicker virtual mouse").with_keys(&keys)?.with_relative_axes(&axes)?.build()?;
    // Give the compositor time to notice the new device before the first click.
    std::thread::sleep(std::time::Duration::from_millis(500));
    Ok(dev)
}

pub fn available() -> bool {
    std::fs::OpenOptions::new().write(true).open("/dev/uinput").is_ok()
}

impl Mouse for Uinput {
    fn set(&mut self, button: Button, down: bool) -> io::Result<()> {
        if self.0.is_none() {
            self.0 = Some(open()?);
        }
        let code = match button {
            Button::Left => KeyCode::BTN_LEFT,
            Button::Right => KeyCode::BTN_RIGHT,
            Button::Middle => KeyCode::BTN_MIDDLE,
        };
        self.0.as_mut().unwrap().emit(&[InputEvent::new(EventType::KEY.0, code.0, down as i32)])
    }
}
