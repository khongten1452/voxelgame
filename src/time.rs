//! Clock shims: native uses `std::time`; on wasm32-unknown-unknown `std::time`
//! panics ("time not implemented on this platform"), so use `web-time`
//! (performance.now() based Instant, Date.now() based SystemTime).

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Duration, Instant};

#[cfg(target_arch = "wasm32")]
pub use web_time::{Duration, Instant};