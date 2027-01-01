//! Local diagnostics for the windowed release build, which has no stderr.
//! Nothing here is uploaded. Callers must not pass raw Power.log lines.
use std::{
    collections::HashMap,
    fmt::Arguments,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, TryLockError},
    time::{Duration, Instant},
};

const FILE: &str = "rollbert.log";
const OLD: &str = "rollbert.old.log";
const MAX: u64 = 512 * 1024;
const REPEAT: Duration = Duration::from_secs(3600);
const RECENT: usize = 64;

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

struct Log {
    folder: PathBuf,
    recent: HashMap<String, Instant>,
}

impl Log {
    fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            recent: HashMap::new(),
        }
    }

    /// The HUD retries failures often. Record an identical message once an hour.
    fn error(&mut self, message: &str, now: Instant) -> io::Result<()> {
        self.recent
            .retain(|_, at| now.saturating_duration_since(*at) < REPEAT);
        if self.recent.contains_key(message) {
            return Ok(());
        }
        if self.recent.len() >= RECENT {
            self.recent.clear();
        }
        self.recent.insert(message.to_owned(), now);
        append(&self.folder, message)
    }
}

fn append(folder: &Path, message: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = folder.join(FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() >= MAX) {
        fs::rename(&path, folder.join(OLD))?;
    }
    let t = time::OffsetDateTime::now_utc();
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z {message}\r\n",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    );
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

pub(crate) fn folder() -> Option<PathBuf> {
    crate::settings::Settings::path()?
        .parent()
        .map(Path::to_owned)
}

/// Only the running client writes to the profile. Tests never call this.
pub(crate) fn init() {
    let Some(folder) = folder() else { return };
    let _ = append(
        &folder,
        &format!("Rollbert {} started", env!("CARGO_PKG_VERSION")),
    );
    let _ = LOG.set(Mutex::new(Log::new(folder)));
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // The payload can quote log text with player names. Record only the location.
        let place = info
            .location()
            .map_or_else(|| "unknown location".to_owned(), ToString::to_string);
        let thread = std::thread::current();
        write(format_args!(
            "Panic in {} at {place}",
            thread.name().unwrap_or("worker")
        ));
        default(info);
    }));
}

pub(crate) fn write(message: Arguments<'_>) {
    eprintln!("{message}");
    let Some(log) = LOG.get() else { return };
    // A panic hook must not wait for a lock held by its own thread.
    let mut log = match log.try_lock() {
        Ok(log) => log,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    let _ = log.error(&message.to_string(), Instant::now());
}

macro_rules! log_error {
    ($($arg:tt)*) => { $crate::error_log::write(format_args!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_once_an_hour_and_keeps_one_rotated_file() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("rollbert-errors-{}", std::process::id()));
        let path = folder.join(FILE);
        let mut log = Log::new(folder.clone());
        let now = Instant::now();
        log.error("offline", now)?;
        log.error("offline", now + Duration::from_secs(60))?;
        log.error("denied", now + Duration::from_secs(60))?;
        log.error("offline", now + REPEAT)?;
        let text = fs::read_to_string(&path)?;
        assert_eq!(text.matches("Z offline\r\n").count(), 2);
        assert_eq!(text.lines().count(), 3);
        for _ in 0..2 {
            fs::write(&path, vec![b'x'; MAX as usize])?;
            append(&folder, "rotated")?;
            assert_eq!(fs::read_to_string(&path)?.lines().count(), 1);
            assert_eq!(fs::metadata(folder.join(OLD))?.len(), MAX);
        }
        assert_eq!(fs::read_dir(&folder)?.count(), 2);
        fs::remove_dir_all(folder)
    }
}
