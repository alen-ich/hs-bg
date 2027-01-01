use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime},
};

use crate::recruit::{RecruitLog, RecruitView};

const READ_CHUNK: u64 = 512 * 1024;
const CATCH_UP_CHUNK: u64 = 2 * 1024 * 1024;
const READ_INTERVAL: Duration = Duration::from_millis(200);
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(1);
static MATCH_IDS: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(crate) struct HeroPick {
    pub(crate) build: Option<u32>,
    pub(crate) offers: BTreeMap<u32, String>,
    game_type: Option<String>,
    pub(crate) confirmed: bool,
    choice_id: Option<u32>,
    collecting: bool,
    pending_selection: Option<BTreeMap<u32, String>>,
    pub(crate) selected: Option<String>,
}

impl HeroPick {
    pub(crate) fn solo(&self) -> bool {
        self.game_type.as_deref() == Some("GT_BATTLEGROUNDS")
    }

    pub(crate) fn unsupported_mode(&self) -> bool {
        self.game_type.is_some() && !self.solo()
    }

    pub(crate) fn visible(&self) -> bool {
        self.solo() && self.choice_id.is_some() && !self.collecting && !self.offers.is_empty()
    }

    fn event(&mut self, method: &str, event: &str) {
        if method == "GameState.DebugPrintEntitiesChosen()"
            && let Some(offers) = self.pending_selection.take()
            && event.starts_with("Entities[0]=")
            && let Some(id) = token(event, "cardId=")
            && offers.values().any(|offered| offered == id)
        {
            self.selected = Some(id.to_owned());
        }
        if method == "GameState.DebugPrintEntityChoices()" {
            if event.starts_with("id=") {
                self.pending_selection = None;
                self.offers.clear();
                let mulligan = token(event, "ChoiceType=") == Some("MULLIGAN")
                    && token(event, "CountMax=") == Some("1");
                self.choice_id = if self.solo() && mulligan {
                    number(event, "id=")
                } else {
                    None
                };
                self.collecting = self.choice_id.is_some();
            } else if self.choice_id.is_some()
                && event.starts_with("Entities[")
                && let (Some(slot), Some(card)) =
                    (number(event, "zonePos="), token(event, "cardId="))
                && slot > 0
                && !card.is_empty()
            {
                self.collecting = true;
                self.offers.insert(slot, card.to_owned());
            }
            return;
        }

        self.collecting = false;
        if method == "GameState.DebugPrintGame()" {
            if let Some(kind) = event.strip_prefix("GameType=") {
                self.game_type = Some(kind.to_owned());
            } else if let Some(build) = event.strip_prefix("BuildNumber=") {
                self.build = build.parse().ok();
            }
        } else if method == "GameState.DebugPrintPower()" {
            if event.starts_with("TAG_CHANGE Entity=GameEntity tag=STEP value=")
                && matches!(
                    token(event, "value="),
                    Some("MAIN_READY" | "FINAL_GAMEOVER")
                )
            {
                self.close();
            }
        } else if method == "GameState.DebugPrintEntitiesChosen()"
            && self.choice_id.is_some()
            && number(event, "id=") == self.choice_id
        {
            if number(event, "EntitiesCount=") == Some(1) {
                self.pending_selection = Some(self.offers.clone());
            }
            self.close();
        }
    }

    fn close(&mut self) {
        self.confirmed |= self.choice_id.is_some();
        self.choice_id = None;
        self.offers.clear();
    }
}

pub(crate) fn token<'a>(event: &'a str, key: &str) -> Option<&'a str> {
    event
        .split_ascii_whitespace()
        .find_map(|part| part.strip_prefix(key))
}

pub(crate) fn number(event: &str, key: &str) -> Option<u32> {
    token(event, key)?.parse().ok()
}

struct Interrupted {
    started: String,
    build: u32,
    selected: Option<String>,
    recruit: RecruitLog,
}

#[derive(Default)]
pub(crate) struct MatchLog {
    interrupted: Option<Box<Interrupted>>,
    pub(crate) id: u64,
    pub(crate) started: String,
    pub(crate) pick: HeroPick,
    pub(crate) recruit: RecruitLog,
    pub(crate) capped: bool,
}

impl MatchLog {
    pub(crate) fn hero_id(&self) -> Option<&str> {
        if self.pick.solo() && !self.pick.visible() && !self.capped {
            self.recruit
                .local_hero_id()
                .or(self.pick.selected.as_deref())
        } else {
            None
        }
    }

    pub(crate) fn line(&mut self, line: &str) {
        if line.starts_with("Truncating log, which has reached the size limit") {
            self.capped = true;
            return;
        }
        let Some((header, event)) = line.split_once(" - ") else {
            return;
        };
        let Some(method) = header.split_ascii_whitespace().last() else {
            return;
        };
        let event = event.trim();
        if method == "GameState.DebugPrintPower()" && event == "CREATE_GAME" {
            let interrupted = self
                .pick
                .build
                .filter(|_| {
                    self.pick.solo()
                        && self.pick.confirmed
                        && !self.capped
                        && !self.recruit.complete
                })
                .map(|build| {
                    Box::new(Interrupted {
                        started: std::mem::take(&mut self.started),
                        build,
                        selected: self.pick.selected.take(),
                        recruit: std::mem::take(&mut self.recruit),
                    })
                })
                .or_else(|| self.interrupted.take());
            *self = Self {
                interrupted,
                started: header
                    .split_ascii_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_owned(),
                id: MATCH_IDS.fetch_add(1, Ordering::Relaxed),
                ..Self::default()
            };
            return;
        }
        if self.capped {
            return;
        }
        if method.starts_with("PowerTaskList.") {
            // Playback events may occur between two authoritative hero/option rows.
            if method == "PowerTaskList.DebugPrintPower()" && self.pick.solo() {
                self.recruit.task_power(event);
            }
            return;
        }
        if method != "GameState.DebugPrintOptions()" {
            self.recruit.prepare_choice();
        }
        self.pick.event(method, event);
        match method {
            "GameState.DebugPrintPower()" => self.recruit.power(event),
            "GameState.DebugPrintGame()" => self.recruit.player_metadata(event),
            "GameState.DebugPrintEntityChoices()" => {
                if self.pick.choice_id.is_some() {
                    self.interrupted = None;
                }
                if self.pick.collecting && event.starts_with("Entities[") {
                    self.recruit.choice_entity(event);
                }
                if self.pick.solo() {
                    self.recruit.entity_choices(event);
                }
            }
            "GameState.DebugPrintEntitiesChosen()" if self.pick.solo() => {
                self.recruit.entities_chosen(event)
            }
            "GameState.DebugPrintOptions()" if self.pick.solo() => {
                self.recruit.options(event);
                if event.starts_with("id=")
                    && self.pick.build.is_some()
                    && self
                        .interrupted
                        .as_ref()
                        .is_some_and(|old| self.recruit.ready_to_resume(&old.recruit))
                    && let Some(old) = self.interrupted.take()
                    && !self.pick.confirmed
                    && self.pick.choice_id.is_none()
                    && Some(old.build) == self.pick.build
                    && self.recruit.resume_observations(old.recruit)
                {
                    self.started = old.started;
                    self.pick.confirmed = true;
                    self.pick.selected = old.selected;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn result(
        &self,
    ) -> Option<(&'static str, Option<&crate::recruit::RecruitSnapshot>)> {
        if self.capped || !self.pick.solo() {
            return None;
        }
        self.recruit.result()
    }

    pub(crate) fn hud_view(&self) -> Option<RecruitView<'_>> {
        if self.capped || !self.pick.solo() || self.pick.visible() {
            return None;
        }
        self.recruit.playback_view().or_else(|| self.recruit_view())
    }

    pub(crate) fn hud_result(
        &self,
    ) -> Option<(&'static str, Option<&crate::recruit::RecruitSnapshot>)> {
        if self.recruit.animating() {
            return None;
        }
        self.result()
    }

    pub(crate) fn recruit_view(&self) -> Option<RecruitView<'_>> {
        if self.capped || !self.pick.solo() || self.pick.visible() {
            return None;
        }
        self.recruit.view(self.pick.confirmed)
    }
}

#[derive(Default)]
pub(crate) struct LogReader {
    pub(crate) game: MatchLog,
    pub(crate) recording: Option<crate::recruit::recording::Recorder>,
    pub(crate) finished: Vec<crate::history::Record>,
    process_start: Option<SystemTime>,
    file: Option<PathBuf>,
    pub(crate) offset: u64,
    pending: Vec<u8>,
    caught_up: bool,
    pub(crate) read_failed: bool,
    last_read: Option<Instant>,
    last_discovery: Option<Instant>,
}

impl LogReader {
    pub(crate) fn catching_up(&self) -> bool {
        self.file.is_some() && !self.caught_up && !self.read_failed
    }

    pub(crate) fn poll(&mut self, directory: &Path, started: SystemTime, archive: Option<&Path>) {
        if self.process_start != Some(started) {
            *self = Self {
                process_start: Some(started),
                ..Self::default()
            };
        }
        if let Some(folder) = archive {
            self.recording
                .get_or_insert_with(|| crate::recruit::recording::Recorder::new(folder));
        } else {
            self.recording = None;
        }
        let now = Instant::now();
        if self
            .last_discovery
            .is_none_or(|last| now.duration_since(last) >= DISCOVERY_INTERVAL)
        {
            self.last_discovery = Some(now);
            let newest = latest_power_log(directory, started);
            if self.file != newest {
                self.file = newest;
                self.reset_tail();
            }
        }
        if self
            .last_read
            .is_none_or(|last| now.duration_since(last) >= READ_INTERVAL)
        {
            self.last_read = Some(now);
            self.read_failed = false;
            if let Err(error) = self.read_chunk() {
                self.reset_tail();
                self.read_failed = true;
                log_error!("Could not read Hearthstone Power.log: {error}");
            }
        }
    }

    fn reset_tail(&mut self) {
        if let Some(rec) = &mut self.recording {
            rec.reset();
        }
        self.offset = 0;
        self.pending.clear();
        self.caught_up = false;
        self.read_failed = false;
        self.game = MatchLog::default();
    }

    pub(crate) fn source(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub(crate) fn archive(path: PathBuf) -> io::Result<Vec<crate::history::Record>> {
        let mut reader = Self {
            file: Some(path),
            ..Self::default()
        };
        while !reader.caught_up {
            reader.read_chunk()?;
        }
        Ok(reader.finished)
    }

    fn read_chunk(&mut self) -> io::Result<()> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size < self.offset {
            self.reset_tail();
        }
        if size == self.offset {
            // No more complete rows for one poll. PowerTaskList may be the only
            // stream between the last hero offer and the player's confirmation.
            if self.pending.is_empty() {
                self.game.pick.collecting = false;
            }
            self.caught_up = true;
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let limit = if self.caught_up {
            READ_CHUNK
        } else {
            CATCH_UP_CHUNK
        };
        self.offset += file.take(limit).read_to_end(&mut self.pending)? as u64;
        let session = self
            .file
            .as_deref()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("Hearthstone_"));
        let mut consumed = 0;
        for line in self.pending.split_inclusive(|byte| *byte == b'\n') {
            if line.last() != Some(&b'\n') {
                break;
            }
            let text = String::from_utf8_lossy(line);
            let was_complete = self.game.recruit.complete;
            self.game.line(&text);
            if let Some(rec) = &mut self.recording {
                rec.observe(&self.game, &text);
            }
            if !was_complete
                && self.game.recruit.complete
                && let Some(session) = session
                && let Some(record) = crate::history::Record::capture(&self.game, session)
            {
                self.finished.push(record);
            }
            consumed += line.len();
        }
        self.pending.drain(..consumed);
        self.caught_up = self.offset >= size;
        Ok(())
    }
}

fn latest_power_log(directory: &Path, started: SystemTime) -> Option<PathBuf> {
    fs::read_dir(directory)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("Hearthstone_")
        })
        .filter_map(|entry| {
            let path = entry.path().join("Power.log");
            let updated = path.metadata().ok()?.modified().ok()?;
            (updated >= started).then_some((entry.file_name(), path))
        })
        .max_by(|first, second| first.0.cmp(&second.0))
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires HS_BG_TEST_POWER_LOG and HS_BG_RECORD_DIR"]
    fn archive_solo_combats() -> std::io::Result<()> {
        use std::env;
        let root = std::path::PathBuf::from(env::var_os("HS_BG_RECORD_DIR").unwrap());
        let mut reader = LogReader {
            recording: Some(crate::recruit::recording::Recorder::new(&root)),
            ..Default::default()
        };
        for path in env::split_paths(&env::var_os("HS_BG_TEST_POWER_LOG").unwrap()) {
            reader.file = Some(path);
            reader.reset_tail();
            while !reader.caught_up {
                reader.read_chunk()?;
            }
        }
        let recorder = reader.recording.take().unwrap();
        recorder.finish();
        Ok(())
    }

    use super::{LogReader, MatchLog};

    #[test]
    fn waiting_for_a_fresh_log_recovers_after_a_read_error_and_detects_solo() -> std::io::Result<()>
    {
        use std::{fs, io::Write, time::SystemTime};

        let root = std::env::temp_dir().join(format!("rollbert-connect-{}", std::process::id()));
        let session = root.join("Hearthstone_2027_01_01_12_00_00");
        fs::create_dir_all(&session)?;
        let file = session.join("Power.log");
        let mut reader = LogReader::default();
        let started = SystemTime::UNIX_EPOCH;
        reader.poll(&root, started, None);
        assert!(reader.source().is_none());

        fs::write(&file, "")?;
        reader.last_discovery = None;
        reader.last_read = None;
        reader.poll(&root, started, None);
        assert_eq!(reader.source(), Some(file.as_path()));
        assert_eq!(reader.offset, 0);
        assert!(!reader.catching_up() && !reader.read_failed);

        fs::remove_file(&file)?;
        reader.last_discovery = Some(std::time::Instant::now());
        reader.last_read = None;
        reader.poll(&root, started, None);
        assert!(reader.read_failed && !reader.catching_up());

        fs::write(
            &file,
            "D 00 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS_DUO\n",
        )?;
        reader.last_read = None;
        reader.poll(&root, started, None);
        assert!(!reader.read_failed);
        assert!(reader.game.pick.unsupported_mode() && !reader.game.pick.visible());
        fs::OpenOptions::new().append(true).open(&file)?.write_all(concat!(
            "D 00 GameState.DebugPrintPower() - CREATE_GAME\n",
            "D 00 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS\n",
            "D 00 GameState.DebugPrintEntityChoices() - id=1 ChoiceType=MULLIGAN CountMax=1\n",
            "D 00 GameState.DebugPrintEntityChoices() - Entities[0]=[entityName=Hero id=80 zone=HAND zonePos=1 cardId=HERO player=2]\n",
            "D 00 GameState.DebugPrintPower() - BLOCK_END\n",
        ).as_bytes())?;
        reader.last_read = None;
        reader.poll(&root, started, None);
        assert!(reader.game.pick.visible() && !reader.game.pick.unsupported_mode());
        fs::remove_file(file)?;
        fs::remove_dir(session)?;
        fs::remove_dir(root)
    }

    #[test]
    fn only_shows_a_solo_offer_between_its_options_and_confirmation() {
        let mut game = MatchLog::default();
        for line in [
            "D 00 GameState.DebugPrintPower() - CREATE_GAME",
            "D 00 GameState.DebugPrintGame() - BuildNumber=258741",
            "D 00 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS",
            "D 00 GameState.DebugPrintEntityChoices() - id=1 Player=Local TaskList= ChoiceType=MULLIGAN CountMin=1 CountMax=1",
            "D 00 GameState.DebugPrintEntityChoices() - Entities[0]=[entityName=Skin id=80 zone=HAND zonePos=2 cardId=SKIN_C player=2]",
            "D 00 PowerTaskList.DebugPrintPower() - BLOCK_END",
            "D 00 GameState.DebugPrintEntityChoices() - Entities[1]=[entityName=Base id=79 zone=HAND zonePos=1 cardId=BASE player=2]",
        ] {
            game.line(line);
        }
        assert!(!game.pick.visible());
        game.line("D 00 PowerTaskList.DebugPrintPower() - CREATE_GAME");
        assert!(!game.pick.visible());
        game.line("D 00 GameState.DebugPrintPower() - BLOCK_END");
        assert!(game.pick.visible());
        assert_eq!(game.pick.build, Some(258741));
        assert_eq!(
            game.pick
                .offers
                .values()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["BASE", "SKIN_C"]
        );
        game.line("D 00 GameState.DebugPrintEntitiesChosen() - id=1 Player=Local EntitiesCount=1");
        assert!(!game.pick.visible());
        game.line("D 00 GameState.DebugPrintEntitiesChosen() - Entities[0]=[entityName=Skin id=80 zone=HAND zonePos=2 cardId=SKIN_C player=2]");
        assert_eq!(game.pick.selected.as_deref(), Some("SKIN_C"));
        game.line("D 00 GameState.DebugPrintEntityChoices() - id=2 Player=Local TaskList= ChoiceType=GENERAL CountMin=1 CountMax=1");
        game.line("D 00 GameState.DebugPrintEntitiesChosen() - id=2 Player=Local EntitiesCount=1");
        game.line("D 00 GameState.DebugPrintEntitiesChosen() - Entities[0]=[entityName=Other id=99 zone=HAND zonePos=2 cardId=OTHER player=2]");
        assert_eq!(game.pick.selected.as_deref(), Some("SKIN_C"));
        game.line("D 00 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY");
        assert!(!game.pick.visible());
        game.line("D 00 GameState.DebugPrintPower() - CREATE_GAME");
        assert!(game.pick.selected.is_none());
    }

    #[test]
    fn reports_the_undated_log_limit_marker_until_a_new_game() {
        let mut game = MatchLog::default();
        game.line("Truncating log, which has reached the size limit of 10000KB");
        assert!(game.capped);
        game.line("D 00 GameState.DebugPrintOptions() - id=12");
        assert!(game.capped);
        assert!(game.recruit_view().is_none());
        game.line("D 00 GameState.DebugPrintPower() - CREATE_GAME");
        assert!(!game.capped);
    }

    #[test]
    fn rebuilds_state_on_truncation_and_does_not_parse_partial_lines() {
        use std::{fs, io::Write};
        let path = std::env::temp_dir().join(format!("hs-bg-tail-{}.log", std::process::id()));
        fs::write(&path, b"D 00 GameState.DebugPrintPower() - CREATE_GAME\nD 00 GameState.DebugPrintGame() - BuildNumber=258741").unwrap();
        let mut reader = LogReader {
            file: Some(path.clone()),
            ..LogReader::default()
        };
        reader.read_chunk().unwrap();
        assert!(reader.game.pick.build.is_none());
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"\n")
            .unwrap();
        reader.read_chunk().unwrap();
        assert_eq!(reader.game.pick.build, Some(258741));
        fs::write(&path, b"D 00 GameState.DebugPrintPower() - CREATE_GAME\n").unwrap();
        reader.read_chunk().unwrap();
        assert!(reader.game.pick.build.is_none());
        fs::remove_file(path).unwrap();
    }
}
