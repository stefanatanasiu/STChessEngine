//! Cross-target time primitives used by search and advisory reporting.

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use std::time::{Duration, Instant};

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use core::time::Duration;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[derive(Debug, Clone, Copy)]
pub struct Instant {
    millis: f64,
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
impl Instant {
    #[must_use]
    pub fn now() -> Self {
        Self {
            millis: unsafe { stchess_now_ms() },
        }
    }

    #[must_use]
    pub fn elapsed(self) -> Duration {
        let elapsed = unsafe { stchess_now_ms() } - self.millis;
        if elapsed.is_finite() && elapsed > 0.0 {
            Duration::from_secs_f64(elapsed / 1000.0)
        } else {
            Duration::ZERO
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn stchess_now_ms() -> f64;
}
