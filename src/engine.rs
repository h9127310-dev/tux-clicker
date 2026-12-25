use crate::{
    settings::{Button, Settings},
    waker::Waker,
};
use std::{
    io,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub trait Mouse: Send + 'static {
    fn set(&mut self, button: Button, down: bool) -> io::Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Start now (hotkey).
    Start,
    /// Start after the profile's delay (window button).
    StartDelayed,
    Stop,
    Toggle,
}

#[derive(Default)]
pub struct Status {
    pub running: bool,
    pub clicks: u64,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Handle {
    tx: mpsc::Sender<Command>,
    pub settings: Arc<Mutex<Settings>>,
    pub status: Arc<Mutex<Status>>,
    /// Woken when clicking starts or stops.
    pub waker: Waker,
}

impl Handle {
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}

pub fn spawn(mut mouse: impl Mouse, settings: Settings) -> Handle {
    let (tx, rx) = mpsc::channel();
    let h = Handle { tx, settings: Arc::new(Mutex::new(settings)), status: Arc::default(), waker: Waker::default() };
    let (settings, status, waker) = (h.settings.clone(), h.status.clone(), h.waker.clone());
    thread::spawn(move || {
        while let Ok(cmd) = rx.recv() {
            if cmd == Command::Stop {
                continue;
            }
            let s = settings.lock().unwrap().clamped();
            *status.lock().unwrap() = Status { running: true, ..Default::default() };
            waker.wake();
            let delay = if cmd == Command::StartDelayed { s.start_delay_s } else { 0 };
            if let Err(e) = run(&mut mouse, &rx, &s, &status, Duration::from_secs(delay)) {
                status.lock().unwrap().error = Some(format!("Click failed: {e}"));
            }
            status.lock().unwrap().running = false;
            waker.wake();
        }
    });
    h
}

/// Waits for `d`. Returns true if a stop arrived (or the app is closing). Repeated starts are ignored.
fn stopped(rx: &mpsc::Receiver<Command>, d: Duration) -> bool {
    let end = std::time::Instant::now() + d;
    loop {
        match rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
            Ok(Command::Stop | Command::Toggle) => return true,
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return false,
            Err(mpsc::RecvTimeoutError::Disconnected) => return true,
        }
    }
}

fn run(mouse: &mut impl Mouse, rx: &mpsc::Receiver<Command>, s: &Settings, status: &Mutex<Status>, delay: Duration) -> io::Result<()> {
    if stopped(rx, delay) {
        return Ok(());
    }
    let mut seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    let hold = Duration::from_millis(s.hold_ms);
    let gap = Duration::from_millis(30);
    let mut done = 0u64;
    loop {
        let began = std::time::Instant::now();
        for i in 0..s.per_burst {
            if i > 0 && stopped(rx, gap) {
                return Ok(());
            }
            mouse.set(s.button, true)?;
            let stop = stopped(rx, hold);
            mouse.set(s.button, false)?;
            done += 1;
            status.lock().unwrap().clicks = done;
            if stop || (s.stop_after > 0 && done >= s.stop_after) {
                return Ok(());
            }
        }
        // xorshift is plenty for timing jitter
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let wait = s.interval_ms - s.jitter_ms + seed % (2 * s.jitter_ms + 1);
        // at least 1 ms of pause, even when hold time exceeds the interval
        let rest = Duration::from_millis(wait).saturating_sub(began.elapsed()).max(Duration::from_millis(1));
        if stopped(rx, rest) {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<bool>>>);
    impl Mouse for Fake {
        fn set(&mut self, _: Button, down: bool) -> io::Result<()> {
            self.0.lock().unwrap().push(down);
            Ok(())
        }
    }

    fn sleep(ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    fn stops_after_count() {
        let f = Fake::default();
        let h = spawn(f.clone(), Settings { interval_ms: 10, hold_ms: 1, per_burst: 2, stop_after: 3, ..Default::default() });
        h.send(Command::Start);
        sleep(400);
        assert_eq!(*f.0.lock().unwrap(), [true, false, true, false, true, false]);
        assert!(!h.status.lock().unwrap().running);
    }

    #[test]
    fn stop_is_immediate_and_releases_a_held_button() {
        let f = Fake::default();
        let h = spawn(f.clone(), Settings { interval_ms: 60_000, hold_ms: 10_000, ..Default::default() });
        h.send(Command::Toggle);
        sleep(100);
        h.send(Command::Toggle);
        sleep(100);
        assert_eq!(*f.0.lock().unwrap(), [true, false]);
        assert!(!h.status.lock().unwrap().running);
    }

    #[test]
    fn delayed_start_can_be_cancelled() {
        let f = Fake::default();
        let h = spawn(f.clone(), Settings::default());
        h.send(Command::StartDelayed);
        h.send(Command::Stop);
        sleep(100);
        assert!(f.0.lock().unwrap().is_empty());
    }
}
