//! Hearthstone reads log.config at startup. Keep the Match tab settings in sync with tools/HearthstoneLogging.cs.
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

const REQUIRED: [(&str, &str); 3] = [
    ("LogLevel", "1"),
    ("FilePrinting", "true"),
    ("Verbose", "true"),
];

fn path() -> io::Result<PathBuf> {
    let local = env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("LOCALAPPDATA"))?;
    Ok(PathBuf::from(local).join(r"Blizzard\Hearthstone\log.config"))
}

fn updated(text: &str) -> io::Result<String> {
    if text.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "log.config"));
    }
    let newline = if text.contains("\r\n") || !text.contains('\n') {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<_> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut power = false;
    let mut insert = None;
    let mut seen = [false; REQUIRED.len()];
    for (index, line) in lines.iter_mut().enumerate() {
        let entry = line.trim_start_matches('\u{feff}').trim();
        if entry.starts_with('[') {
            power = entry.eq_ignore_ascii_case("[Power]");
            if power {
                if insert.is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "duplicate [Power]",
                    ));
                }
                insert = Some(index + 1);
            }
        } else if power && let Some((name, value)) = entry.split_once('=') {
            for (i, (key, expected)) in REQUIRED.iter().enumerate() {
                if name.trim().eq_ignore_ascii_case(key) {
                    seen[i] = true;
                    if !value.trim().eq_ignore_ascii_case(expected) {
                        let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                        *line = format!("{key}={expected}{ending}");
                    }
                    break;
                }
            }
        }
    }
    let mut extra = String::new();
    if insert.is_none() {
        extra.push_str(&format!(
            "[Power]{newline}ConsolePrinting=false{newline}ScreenPrinting=false{newline}"
        ));
    }
    for (i, (key, value)) in REQUIRED.iter().enumerate() {
        if !seen[i] {
            extra.push_str(&format!("{key}={value}{newline}"));
        }
    }
    let at = insert.unwrap_or(lines.len());
    if !extra.is_empty() && at > 0 && !lines[at - 1].ends_with('\n') {
        lines[at - 1].push_str(newline);
    }
    lines.insert(at, extra);
    Ok(lines.concat())
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}

fn enable(path: &Path) -> io::Result<bool> {
    let original = read(path)?;
    let text = updated(original.as_deref().unwrap_or_default())?;
    if original.as_ref() == Some(&text) {
        return Ok(false);
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    if let Some(old) = &original {
        let backup = path.with_file_name(format!("log.config.rollbert-{stamp}.bak"));
        fs::File::create_new(backup)?.write_all(old.as_bytes())?;
    }
    let temp = path.with_file_name(format!("log.config.rollbert-{stamp}.tmp"));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if read(path)? != original {
            return Err(io::Error::other("log.config changed"));
        }
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map(|_| true)
}

pub(crate) fn enable_power_log() -> io::Result<bool> {
    enable(&path()?)
}

pub(crate) enum Status {
    Ready,
    Missing,
    Restart(SystemTime),
    Error(String),
}

impl Status {
    pub(crate) fn check() -> Self {
        match path().and_then(|p| read(&p)).and_then(|old| {
            let old = old.unwrap_or_default();
            Ok(updated(&old)? == old)
        }) {
            Ok(true) => Self::Ready,
            Ok(false) => Self::Missing,
            Err(e) => Self::Error(e.to_string()),
        }
    }

    pub(crate) fn enable(&mut self, game: Option<SystemTime>) {
        *self = match enable_power_log() {
            Ok(true) => game.map_or(Self::Ready, Self::Restart),
            Ok(false) => Self::Ready,
            Err(e) => Self::Error(e.to_string()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_install_enables_only_power_and_keeps_a_backup_when_repairing() -> io::Result<()> {
        let dir = env::temp_dir().join(format!("rollbert-log-config-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let path = dir.join("log.config");
        assert!(enable(&path)?);
        let text = fs::read_to_string(&path)?;
        assert!(text.starts_with("[Power]\r\n"));
        for (key, value) in REQUIRED {
            assert!(text.contains(&format!("{key}={value}\r\n")));
        }
        assert!(!enable(&path)?);
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
        let original =
            "\u{feff}[Decks]\nVerbose=false\n[Power]\nFilePrinting=false\n[Net]\nLogLevel=5";
        fs::write(&path, original)?;
        assert!(enable(&path)?);
        let fixed = fs::read_to_string(&path)?;
        assert!(fixed.starts_with("\u{feff}[Decks]\nVerbose=false\n[Power]\n"));
        assert!(fixed.ends_with("FilePrinting=true\n[Net]\nLogLevel=5"));
        assert!(!enable(&path)?);
        let backup = fs::read_dir(&dir)?
            .flatten()
            .map(|f| f.path())
            .find(|p| p != &path)
            .unwrap();
        assert_eq!(fs::read_to_string(&backup)?, original);
        fs::remove_file(backup)?;
        fs::remove_file(path)?;
        fs::remove_dir(dir)
    }

    #[test]
    fn preserves_existing_tracker_options_and_does_not_duplicate_power() {
        let other = "[Net]\r\nFilePrinting=false";
        let added = updated(other).unwrap();
        assert!(added.starts_with(&format!("{other}\r\n[Power]")));
        let configured = "\u{feff}[Power]\r\nLogLevel=1\r\nFilePrinting=True\r\nScreenPrinting=true\r\nVerbose=TRUE";
        assert_eq!(updated(configured).unwrap(), configured);
        assert!(updated("[Power]\n[power]\n").is_err());
        assert!(updated("[\0P\0").is_err());
    }
}
