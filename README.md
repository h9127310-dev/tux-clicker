<p align="center"><img src="assets/logo.png" alt="Tux Clicker logo" width="260"></p>

# Tux Clicker

A small auto clicker for Linux that works on Wayland and X11, shipped as a single AppImage.

- Left, right or middle button; single, double or triple clicks
- Interval, random variation, hold time and click limit
- Saved profiles
- Built-in global hotkey with toggle and hold modes
- Sleeps when idle

## Install

Download `TuxClicker-x86_64.AppImage` from the Releases page, then:

```sh
chmod +x TuxClicker-x86_64.AppImage
./TuxClicker-x86_64.AppImage
```

Requires x86_64, glibc 2.28 or newer, OpenGL, and `fusermount` (FUSE).
Without FUSE, add `--appimage-extract-and-run`.

## One-time setup

Linux does not let ordinary programs fake input, so Tux Clicker needs permission.
The window shows each command with a copy button.

| Command in the window | Needed for | What it allows |
|---|---|---|
| Copy setup command | Clicking | Programs in your desktop session can create virtual input devices (mice and keyboards) |
| Copy keyboard setup command | Built-in hotkey | Programs in your desktop session can **read everything you type**, including passwords |

Tux Clicker only compares key presses with your hotkey and stores none of them, but the
permission is not limited to this app. If you do not want to grant it, skip the keyboard
command and bind the hotkey in your window manager instead.

To undo, then reboot:

```sh
sudo rm /etc/udev/rules.d/60-autoclicker-uinput.rules /etc/modules-load.d/uinput.conf
sudo rm /etc/udev/rules.d/70-autoclicker-keyboard.rules
```

## Hotkey

F6 by default. Click the hotkey button to change it, and pick **Toggle** or **Hold**.
The focused program receives the key too, so pick one it does not use.

### Window manager binding (no keyboard permission)

Keep the window open and bind a key to the app. Use the full path, and do not use the same key
as the built-in hotkey or it will toggle twice.

```sh
# Hyprland
bind = , F6, exec, /full/path/TuxClicker-x86_64.AppImage toggle
# Sway / i3
bindsym F6 exec /full/path/TuxClicker-x86_64.AppImage toggle
```

```kdl
// niri, inside binds
F6 { spawn "/full/path/TuxClicker-x86_64.AppImage" "toggle"; }
```

`start` and `stop` are also accepted.

## Settings file

`~/.config/tux-clicker/profiles.toml`

## Build from source

Needs Rust 1.88 or newer.

```sh
cargo test
cargo run --release
```

To build the AppImage, install [appimagetool](https://github.com/AppImage/appimagetool),
`pip install ziglang cargo-zigbuild`, then run `packaging/build-appimage.sh`.
After changing dependencies, run `packaging/third-party-notices.py`.

## Note

Many online games and services forbid auto clickers. Check their rules first.

## Credits and licence

Code: [MIT](LICENSE). Third-party libraries: [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

Tux was created by Larry Ewing (lewing@isc.tamu.edu) using The GIMP.
The other artwork in the logo belongs to its original creators and is not covered by the MIT licence.
