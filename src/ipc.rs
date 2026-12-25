use crate::engine::{Command, Handle};
use std::{
    io::{self, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("tux-clicker.sock"))
}

pub fn parse(word: &str) -> Option<Command> {
    match word {
        "start" => Some(Command::Start),
        "stop" => Some(Command::Stop),
        "toggle" => Some(Command::Toggle),
        _ => None,
    }
}

pub fn send(path: &Path, word: &str) -> io::Result<()> {
    UnixStream::connect(path)?.write_all(word.as_bytes())
}

/// Fails if another window is already listening; replaces a socket left behind by a crash.
pub fn listen(path: &Path, engine: Handle) -> io::Result<()> {
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "Tux Clicker is already running"));
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
            let mut word = String::new();
            if (&mut conn).take(16).read_to_string(&mut word).is_ok()
                && let Some(c) = parse(word.trim())
            {
                engine.send(c);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine,
        settings::{Button, Settings},
    };

    struct Null;
    impl engine::Mouse for Null {
        fn set(&mut self, _: Button, _: bool) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn commands_reach_the_engine_and_second_listener_is_refused() {
        let path = std::env::temp_dir().join(format!("ac-{}.sock", std::process::id()));
        std::fs::write(&path, "stale").unwrap();
        let h = engine::spawn(Null, Settings::default());
        listen(&path, h.clone()).unwrap();
        assert!(listen(&path, h.clone()).is_err());
        let running = || h.status.lock().unwrap().running;
        send(&path, "start").unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(running());
        send(&path, "toggle").unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(!running());
        std::fs::remove_file(path).unwrap();
    }
}
