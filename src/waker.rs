use std::sync::{Arc, OnceLock};

/// Lets background threads ask the window to redraw. Does nothing until a window is attached.
#[derive(Clone, Default)]
pub struct Waker(Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>);

impl Waker {
    pub fn set(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.0.set(Box::new(f));
    }

    pub fn wake(&self) {
        if let Some(f) = self.0.get() {
            f();
        }
    }
}
