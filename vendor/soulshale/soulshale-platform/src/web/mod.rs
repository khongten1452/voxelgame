//! The wasm32-unknown-unknown backend (the browser build): std only, no
//! threads (single core), no files (the data pack is `include_dir!`'d), no
//! sockets, no dylib. Only the traits the game actually calls need real
//! implementations; the rest are stubs so the compiler's "every trait, in
//! full" checklist passes.

pub(crate) mod dylib;
pub(crate) mod http;
pub(crate) mod net;

use std::fs::{File, Metadata, OpenOptions, TryLockError};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use crate::env::Environment;
use crate::fault::Faults;
use crate::fs::Files;
use crate::limits::{Limits, ProcessStats};
use crate::process::Process;
use crate::random::Random;
use crate::thread::{STACK, ThreadClass, Threads};
use crate::time::Clock;

/// The browser build has no host that takes status events.
pub(crate) fn host_event(_json: &str) -> bool {
    false
}

/// The size of the linear memory in bytes.
pub(crate) fn memory_size() -> Option<u64> {
    u64::try_from(core::arch::wasm32::memory_size(0))
        .ok()?
        .checked_mul(65536)
}

/// No allocation tracking on the browser build.
pub(crate) fn allocated_memory() -> Option<u64> {
    None
}

/// The wasm32-unknown-unknown backend.
#[derive(Clone, Copy, Debug)]
pub struct Web;

impl Clock for Web {
    #[inline(always)]
    fn now() -> Instant {
        Instant::now()
    }

    #[inline(always)]
    fn wall() -> SystemTime {
        SystemTime::now()
    }
}

impl Threads for Web {
    const CLASSES: bool = false;

    #[expect(clippy::disallowed_methods, reason = "the one place that builds threads")]
    #[inline]
    fn builder(name: String) -> std::thread::Builder {
        std::thread::Builder::new().name(name).stack_size(STACK)
    }

    #[inline]
    fn set_class(_class: ThreadClass) -> io::Result<()> {
        Ok(())
    }

    #[inline]
    fn nice() -> i32 {
        0
    }

    #[inline]
    fn cores() -> Option<NonZeroUsize> {
        // Single-threaded on wasm32-unknown-unknown: `available_parallelism`
        // errors, and spawning threads panics. Count one core.
        None
    }

    #[inline]
    fn sleep(duration: Duration) {
        std::thread::sleep(duration);
    }

    fn os_name() -> Option<String> {
        None
    }
}

impl Limits for Web {
    #[inline]
    fn memory_limit() -> Option<(u64, &'static str)> {
        None
    }

    #[inline]
    fn limited_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn cpu_quota() -> Option<f64> {
        None
    }

    #[inline]
    fn allowed_cpus() -> Option<usize> {
        None
    }

    #[inline]
    fn process_cpu() -> Duration {
        Duration::ZERO
    }

    #[inline]
    fn total_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn available_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn process() -> ProcessStats {
        ProcessStats::default()
    }

    #[inline]
    fn huge_page_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn cpu_model() -> Option<String> {
        None
    }

    #[inline]
    fn steal_share() -> f64 {
        0.0
    }

    #[inline]
    fn raise_open_files() -> Option<u64> {
        None
    }

    #[inline]
    fn page_out_program() {}

    #[inline]
    fn huge_pages_always() -> bool {
        false
    }

    #[inline]
    fn set_huge_pages_off(_off: bool) {}
}

impl Random for Web {
    type Rng = getrandom::SysRng;
}

impl Files for Web {
    #[inline]
    fn read_exact_at(file: &File, buf: &mut [u8], _offset: u64) -> io::Result<()> {
        use std::io::Read as _;
        let mut f = file;
        f.read_exact(buf)
    }

    #[inline]
    fn write_all_at(file: &File, buf: &[u8], _offset: u64) -> io::Result<()> {
        use std::io::Write as _;
        let mut f = file;
        f.write_all(buf)
    }

    #[inline]
    fn owner_only(_options: &mut OpenOptions) {}

    #[inline]
    fn restrict_dir(_path: &Path) -> io::Result<()> {
        Ok(())
    }

    #[inline]
    fn readable_by_everyone(_metadata: &Metadata) -> bool {
        false
    }

    #[inline]
    fn symlink(_original: &Path, _link: &Path, _dir: bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[inline]
    fn copy_owner(_like: &Metadata, _file: &Path) {}

    #[inline]
    fn free_space(_path: &Path) -> Option<u64> {
        None
    }

    #[inline]
    fn try_lock(_file: &File) -> Result<(), TryLockError> {
        Ok(())
    }
}

impl Process for Web {
    const HANDOVER: bool = false;

    fn id() -> u32 {
        static ID: OnceLock<u32> = OnceLock::new();
        *ID.get_or_init(|| {
            let mut bytes = [0; 4];
            let _ = getrandom::fill(&mut bytes);
            u32::from_le_bytes(bytes)
        })
    }

    #[inline]
    fn program() -> Option<PathBuf> {
        None
    }
}

impl Environment for Web {
    fn temp_dir() -> PathBuf {
        PathBuf::from("/tmp")
    }
}

impl Faults for Web {
    type Path = ();
    const HANDLERS: bool = false;

    #[inline]
    fn install() {}

    #[inline]
    fn path(_path: &Path) -> Option<()> {
        Some(())
    }

    #[inline]
    fn append(_path: &(), _bytes: &[u8]) {}

    fn stderr(bytes: &[u8]) {
        use std::io::Write as _;
        let _ = std::io::stderr().write_all(bytes);
    }

    #[inline]
    fn now() -> u64 {
        0
    }
}

impl crate::stack::Stacks for Web {
    const SAMPLES: bool = false;

    #[inline]
    fn current() -> crate::stack::StackThread {
        crate::stack::StackThread(0)
    }

    #[inline]
    fn sample(
        _thread: crate::stack::StackThread,
        _timeout: std::time::Duration,
    ) -> Option<Vec<usize>> {
        None
    }

    #[inline]
    fn threads() -> Vec<(crate::stack::StackThread, String)> {
        Vec::new()
    }

    #[inline]
    fn describe(_addresses: &[usize]) -> Vec<String> {
        Vec::new()
    }
}
