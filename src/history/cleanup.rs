//! Only the Power.log of an imported, older Hearthstone session is eligible.
use std::{
    collections::BTreeMap,
    fs, io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FileDispositionInfo, SetFileInformationByHandle,
};

const RETENTION: Duration = Duration::from_secs(72 * 3600);
const INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub(super) struct Cleanup {
    last: Option<(PathBuf, Instant)>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Cleanup {
    pub(super) fn schedule(&mut self, live: &Path, imported: &BTreeMap<String, u64>) {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished())
            || self
                .last
                .as_ref()
                .is_some_and(|(path, at)| path == live && at.elapsed() < INTERVAL)
        {
            return;
        }
        let path = live.to_owned();
        self.last = Some((path.clone(), Instant::now()));
        let saved = imported.clone();
        self.worker = Some(thread::spawn(move || {
            if let Err(err) = sweep(&path, &saved, SystemTime::now()) {
                log_error!("Power.log cleanup skipped: {err}");
            }
        }));
    }
}

fn session(name: &str) -> bool {
    let Some(stamp) = name.strip_prefix("Hearthstone_") else {
        return false;
    };
    stamp.len() == 19
        && stamp.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 4 | 7 | 10 | 13 | 16) {
                b == b'_'
            } else {
                b.is_ascii_digit()
            }
        })
}

fn plain_dir(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

fn sweep(live: &Path, saved: &BTreeMap<String, u64>, now: SystemTime) -> io::Result<()> {
    let Some(active) = live.parent() else {
        return Ok(());
    };
    let Some(root) = active.parent() else {
        return Ok(());
    };
    let Some(current) = active
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| session(n))
    else {
        return Ok(());
    };
    if live.file_name() != Some("Power.log".as_ref())
        || !live.is_file()
        || !plain_dir(root)
        || !plain_dir(active)
    {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|n| session(n) && *n < current) else {
            continue;
        };
        let Some(&size) = saved.get(&format!("coach2/{name}")) else {
            continue;
        };
        if !plain_dir(&entry.path()) {
            continue;
        }
        let path = entry.path().join("Power.log");
        // Avoid taking an exclusive handle to a recent log even briefly.
        if !path
            .symlink_metadata()
            .is_ok_and(|m| eligible(&m, size, now))
        {
            continue;
        }
        if let Err(err) = remove_old(&path, size, now) {
            log_error!("Skipping archived Power.log: {err}");
        }
    }
    Ok(())
}

fn eligible(meta: &fs::Metadata, size: u64, now: SystemTime) -> bool {
    meta.is_file()
        && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
        && meta.len() == size
        && meta
            .modified()
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > RETENTION))
}

fn remove_old(path: &Path, size: u64, now: SystemTime) -> io::Result<()> {
    let file = fs::OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !eligible(&file.metadata()?, size, now) {
        return Ok(());
    }
    let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: delete on close using the same exclusive handle whose metadata we checked.
    // The fixed-size disposition structure lives until this synchronous call returns.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> io::Result<PathBuf> {
        let id = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("rollbert-retention-{}-{id}", std::process::id()));
        fs::create_dir(&root)?;
        Ok(root)
    }

    fn write_log(root: &Path, name: &str, modified: SystemTime) -> io::Result<PathBuf> {
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        let path = dir.join("Power.log");
        fs::write(&path, b"sample")?;
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(modified)?;
        Ok(path)
    }

    #[test]
    fn only_archived_idle_logs_older_than_72_hours() -> io::Result<()> {
        let root = temp_root()?;
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let old = now - RETENTION - Duration::from_secs(1);
        let mut saved = BTreeMap::new();
        let mut add = |name: &str, t, size| -> io::Result<PathBuf> {
            saved.insert(format!("coach2/{name}"), size);
            write_log(&root, name, t)
        };
        let expired = add("Hearthstone_2026_01_01_00_00_00", old, 6)?;
        let other = expired.with_file_name("Zone.log");
        fs::write(&other, "keep")?;
        let boundary = add("Hearthstone_2026_01_02_00_00_00", now - RETENTION, 6)?;
        let changed = add("Hearthstone_2026_01_03_00_00_00", old, 5)?;
        let locked = add("Hearthstone_2026_01_04_00_00_00", old, 6)?;
        let lock = fs::File::options().read(true).share_mode(0).open(&locked)?;
        let unknown = add("Hearthstone_backup", old, 6)?;
        let unimported = write_log(&root, "Hearthstone_2026_01_05_00_00_00", old)?;
        let fresh = add("Hearthstone_2026_01_06_00_00_00", now, 6)?;
        let live = add("Hearthstone_2026_01_07_00_00_00", old, 6)?;
        let later = add("Hearthstone_2026_01_08_00_00_00", old, 6)?;
        sweep(&live, &saved, now)?;
        drop(lock);
        assert!(!expired.exists());
        for path in [
            &other,
            &live,
            &boundary,
            &changed,
            &locked,
            &unknown,
            &unimported,
            &fresh,
            &later,
        ] {
            assert!(path.is_file(), "{path:?}");
        }
        fs::remove_dir_all(root)
    }

    #[test]
    fn cleanup_waits_for_persisted_import() -> io::Result<()> {
        use crate::{hero_log::LogReader, history::History};
        let root = temp_root()?;
        let now = SystemTime::now();
        let old = write_log(
            &root,
            "Hearthstone_2026_01_01_00_00_00",
            now - RETENTION - Duration::from_secs(60),
        )?;
        let live = write_log(&root, "Hearthstone_2026_01_02_00_00_00", now)?;
        let mut log = LogReader::default();
        log.poll(&root, SystemTime::UNIX_EPOCH, None);
        let settings = root.join("settings.json");
        let mut history = History::load(Some(&settings));
        let db = root.join("history-v1.json");
        fs::create_dir(&db)?; // Force history persistence to fail.
        let start = Instant::now();
        while history.failed.is_none() {
            history.poll(&mut log, &[]);
            history.cleanup_logs(&log);
            assert!(history.cleanup.worker.is_none());
            assert!(start.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(10));
        }
        assert!(old.exists());
        fs::remove_dir(&db)?;
        history.failed = None;
        history.poll(&mut log, &[]);
        history.finish_save();
        history.cleanup_logs(&log);
        history.cleanup.worker.take().unwrap().join().unwrap();
        assert!(db.is_file() && live.is_file() && !old.exists());
        fs::remove_dir_all(root)
    }
}
