use std::io;
use std::path::Path;

use super::Web;
use crate::dylib::Libraries;

impl Libraries for Web {
    const DYNAMIC: bool = false;
}

/// A loaded library: none exists on wasm32-unknown-unknown.
#[derive(Debug)]
pub enum Library {}

impl Library {
    /// Fails: wasm loads no libraries.
    ///
    /// # Safety
    /// As the native backend's.
    pub unsafe fn open(_path: &Path) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "native libraries cannot be loaded on this target",
        ))
    }

    /// The address of the symbol `name`: see the native backend.
    ///
    /// # Safety
    /// As the native backend's.
    pub unsafe fn symbol<T: Copy>(&self, _name: &[u8]) -> Option<T> {
        match *self {}
    }

    /// Keeps the library loaded for the life of the process.
    pub fn keep(self) {
        match self {}
    }
}
