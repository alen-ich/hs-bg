use std::{
    collections::BTreeSet,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::recruit::RecruitLog;

const SCRIPT: &str = include_str!("ocr_windows.ps1");
const TIMEOUT: Duration = Duration::from_secs(20);
const SCAN_INTERVAL: Duration = Duration::from_millis(900);
const FAILURE_INTERVAL: Duration = Duration::from_secs(12);
type Candidate = BTreeSet<String>;
type ScanDelivery = (u64, Result<ScanOutcome, String>);

struct ScanOutcome {
    candidate: Option<Candidate>,
    corroborated: bool,
    status: String,
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct CaptureRequest {
    pub(crate) hwnd: usize,
    pub(crate) pid: u32,
    pub(crate) mode: &'static str,
}

#[derive(Deserialize)]
struct ScanResponse {
    #[serde(default)]
    scans: Vec<Scan>,
    error: Option<String>,
    note: Option<String>,
}

#[derive(Deserialize)]
struct Scan {
    #[serde(default)]
    kind: String,
    lines: Vec<String>,
}

#[derive(Default)]
pub(crate) struct LobbyOcr {
    language: crate::i18n::Language,
    match_id: u64,
    pending: Option<Receiver<ScanDelivery>>,
    previous: Option<Candidate>,
    last_attempt: Option<Instant>,
    error: Option<String>,
    conflict: bool,
    last_status: Option<String>,
}

impl LobbyOcr {
    pub(crate) fn poll(
        &mut self,
        enabled: bool,
        match_id: u64,
        active: bool,
        target: Option<CaptureRequest>,
        recruit: &mut RecruitLog,
    ) {
        if self.language != crate::i18n::current() {
            self.language = crate::i18n::current();
            self.last_status = None;
            self.error = None;
        }
        if self.match_id != match_id {
            self.match_id = match_id;
            self.previous = None;
            self.last_attempt = None;
            self.error = None;
            self.conflict = false;
            self.last_status = None;
        }
        if !enabled || !active {
            self.previous = None;
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok((id, result)) => {
                    self.pending = None;
                    if id == match_id && enabled && active && !recruit.ocr_confirmed() {
                        match result {
                            Ok(outcome) => {
                                self.error = None;
                                self.last_status = Some(outcome.status);
                                if let Some(races) = outcome.candidate {
                                    if outcome.corroborated
                                        || self.previous.as_ref() == Some(&races)
                                    {
                                        self.conflict = !recruit.apply_ocr_races(races);
                                        self.previous = None;
                                    } else {
                                        self.previous = Some(races);
                                    }
                                } else {
                                    self.previous = None;
                                }
                            }
                            Err(error) => {
                                log_error!("Lobby OCR: {error}");
                                self.previous = None;
                                self.error = Some(error);
                                self.last_attempt = Some(Instant::now());
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.previous = None;
                    self.error = Some("OCR worker stopped".into());
                }
            }
        }
        if !enabled || !active || match_id == 0 || recruit.ocr_confirmed() || self.conflict {
            return;
        }
        let Some(request) = target else { return };
        let interval = if self.error.is_some() {
            FAILURE_INTERVAL
        } else {
            SCAN_INTERVAL
        };
        if self
            .last_attempt
            .is_some_and(|last| last.elapsed() < interval)
        {
            return;
        }
        self.last_attempt = Some(Instant::now());
        let (sender, receiver) = mpsc::channel();
        let language = self.language;
        match thread::Builder::new()
            .name("lobby-ocr".into())
            .spawn(move || {
                crate::i18n::set(language);
                let result = scan(request).map(|response| scan_outcome(&response));
                let _ = sender.send((match_id, result));
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(crate) fn status(&self, enabled: bool, recruit: &RecruitLog) -> &str {
        if recruit.ocr_confirmed() {
            tr!(
                "Расы распознаны. Их можно исправить вручную.",
                "Minion types detected. You can adjust them manually."
            )
        } else if !enabled {
            tr!("Автораспознавание выключено", "Auto-detection disabled")
        } else if self.conflict {
            tr!(
                "Распознавание расходится с ручным выбором. Проверь расы.",
                "Detection disagrees with your selection. Check minion types."
            )
        } else if self.previous.is_some() {
            tr!(
                "Распознано пять рас. Оставь список открытым ещё на секунду.",
                "Five types detected. Keep the list open for one more second."
            )
        } else if let Some(error) = &self.error {
            error
        } else if self.pending.is_some() {
            self.last_status
                .as_deref()
                .unwrap_or(tr!("Читаем список рас…", "Reading types…"))
        } else if let Some(status) = &self.last_status {
            status
        } else {
            tr!(
                "Считываем расы при выборе героя. Если список пуст, наведи курсор на колоду Боба.",
                "Detecting minion types during hero selection. Hover Bob’s deck if the list is empty."
            )
        }
    }
}

fn scan(request: CaptureRequest) -> Result<ScanResponse, String> {
    let system = std::env::var_os("SystemRoot").ok_or("Windows system path unavailable")?;
    let powershell = PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    // Windows limits the command line to 32767 UTF-16 code units. Stream the
    // script through stdin rather than embedding its expanding base64 payload.
    const BOOTSTRAP: &str = "& ([ScriptBlock]::Create([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::In.ReadToEnd()))))";
    let encoded = STANDARD.encode(
        BOOTSTRAP
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let mut child = Command::new(powershell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &encoded,
        ])
        .env(
            "HS_BG_OCR_REQUEST",
            serde_json::to_string(&request).map_err(|e| e.to_string())?,
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|error| format!("Windows OCR unavailable: {error}"))?;
    let mut stdin = child.stdin.take().expect("piped child input");
    if let Err(error) = stdin.write_all(STANDARD.encode(SCRIPT.as_bytes()).as_bytes()) {
        drop(stdin);
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("Could not send OCR script: {error}"));
    }
    drop(stdin);
    let stdout = child.stdout.take().expect("piped child output");
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(1024 * 1024)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < TIMEOUT => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(tr!("Windows OCR не ответил вовремя", "Windows OCR timed out").into());
            }
        }
    };
    let bytes = reader
        .join()
        .map_err(|_| "OCR response worker failed")?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Windows OCR process failed".into());
    }
    let response: ScanResponse =
        serde_json::from_slice(&bytes).map_err(|_| "Windows OCR returned an invalid response")?;
    if let Some(error) = response.error {
        let error = match error.as_str() {
            "Install an English or Russian Windows OCR language pack" => tr!(
                "Установите английский или русский языковой пакет распознавания Windows",
                "Install an English or Russian Windows OCR language pack"
            ),
            "Windows OCR engine unavailable" => tr!(
                "Распознавание текста Windows недоступно",
                "Windows OCR engine unavailable"
            ),
            other => other,
        };
        return Err(format!("OCR: {error}"));
    }
    Ok(response)
}

fn scan_outcome(response: &ScanResponse) -> ScanOutcome {
    let mut kinds = BTreeSet::new();
    let mut first = None;
    let mut conflict = false;
    for scan in &response.scans {
        let candidate = match scan.kind.as_str() {
            "hero-list" => parse_banner_list(&scan.lines),
            "hero" => parse_hero_header(&scan.lines).or_else(|| parse_lobby(&scan.lines)),
            _ => parse_lobby(&scan.lines),
        };
        if let Some(races) = candidate {
            kinds.insert(scan.kind.as_str());
            conflict |= first.get_or_insert_with(|| races.clone()) != &races;
        }
    }
    let line_count: usize = response.scans.iter().map(|scan| scan.lines.len()).sum();
    let has_heading = response.scans.iter().any(|scan| {
        scan.lines.iter().any(|line| {
            let words = tokens(line);
            heading(&words).is_some() || (scan.kind == "hero" && hero_heading(&words).is_some())
        })
    });
    let status = if conflict {
        tr!(
            "Результаты расходятся, повторяем распознавание",
            "Results disagree. Retrying detection"
        )
        .into()
    } else if first.is_some() {
        tr!(
            "Распознано пять рас, перепроверяем",
            "Five types detected. Checking again"
        )
        .into()
    } else if let Some(note) = &response.note {
        let note = match note.as_str() {
            "game lost focus before capture" | "game lost focus during capture" => {
                tr!("Игра не в фокусе", "Game lost focus")
            }
            "could not locate the game client" => {
                tr!("Окно игры не найдено", "Game window not found")
            }
            "unsupported game client size" => tr!(
                "Размер окна не поддерживается",
                "Unsupported game window size"
            ),
            other => other,
        };
        format!("OCR: {note}")
    } else if has_heading {
        tf!(
            "Виден заголовок, список неполный. Строк прочитано — {line_count}",
            "Header visible, incomplete list. Lines read — {line_count}"
        )
    } else {
        tf!(
            "Заголовок рас не найден. Попыток — {}, строк — {line_count}",
            "Type header missing. Attempts — {}, lines — {line_count}",
            response.scans.len()
        )
    };
    ScanOutcome {
        corroborated: !conflict && kinds.len() >= 2,
        candidate: if conflict { None } else { first },
        status,
    }
}

fn tokens(line: &str) -> Vec<String> {
    line.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn heading(words: &[String]) -> Option<(bool, usize)> {
    // Negative headings must be tried before the corresponding positive phrases.
    let patterns = [
        (false, "minion types not in this game"),
        (false, "minion types not in this match"),
        (false, "not in this game"),
        (false, "not ln this game"),
        (false, "not in this garne"),
        (false, "not ln this garne"),
        (false, "not in this match"),
        (false, "в этой игре отсутствуют"),
        (false, "в этой партии отсутствуют"),
        (false, "не в этой игре"),
        (false, "не в этой партии"),
        (false, "недоступные типы существ"),
        (true, "the tribes included in this game"),
        (true, "tribes included in this game"),
        (true, "minion types available in this game"),
        (true, "minion types in this game are"),
        (true, "minion types in this match are"),
        (true, "minion types in this game"),
        (true, "minion types in this match"),
        (true, "in this game"),
        (true, "ln this game"),
        (true, "in this garne"),
        (true, "ln this garne"),
        (true, "in this match"),
        (true, "типы существ в этой игре"),
        (true, "типы существ в этой партии"),
        (true, "доступные типы существ"),
        (true, "в этой игре доступны"),
        (true, "в этой партии доступны"),
        (true, "в этой игре"),
        (true, "в этой партии"),
    ];
    // Windows OCR can concatenate another nearby label with a heading.
    // Search for the longest explicit phrase, preferring a negative heading.
    patterns.iter().find_map(|(positive, phrase)| {
        let count = phrase.split_whitespace().count();
        words
            .windows(count)
            .position(|window| {
                window
                    .iter()
                    .map(String::as_str)
                    .eq(phrase.split_whitespace())
            })
            .map(|index| (*positive, index + count))
    })
}

fn tribe(word: &str) -> Option<&'static str> {
    Some(match word {
        "beast" | "beasts" | "звери" | "зверь" => "BEAST",
        "demon" | "demons" | "демоны" | "демон" => "DEMON",
        "dragon" | "dragons" | "драконы" | "дракон" => "DRAGON",
        "elemental" | "elementals" | "элементали" | "элементаль" => "ELEMENTAL",
        "mech" | "mechs" | "mechanical" | "механизмы" | "механизм" => "MECHANICAL",
        "murloc" | "murlocs" | "мурлоки" | "мурлок" => "MURLOC",
        "naga" | "nagas" | "нага" | "наги" => "NAGA",
        "pirate" | "pirates" | "пираты" | "пират" => "PIRATE",
        "quilboar" | "quilboars" | "свинобразы" | "свинобраз" => "QUILBOAR",
        "undead" | "нежить" => "UNDEAD",
        "aberration" | "aberrations" | "аберрации" | "аберрация" => "ABERRATION",
        _ => return None,
    })
}

fn section(
    lines: &[Vec<String>],
    index: usize,
    start: usize,
    positive: bool,
) -> Option<BTreeSet<String>> {
    let mut races = BTreeSet::new();
    let max = if positive { 5 } else { 6 };
    for (offset, line) in lines[index..].iter().take(7).enumerate() {
        if offset > 0 && heading(line).is_some() {
            break;
        }
        let words = if offset == 0 {
            &line[start..]
        } else {
            line.as_slice()
        };
        if words.is_empty() {
            continue;
        }
        if offset > 0 && races.len() >= 5 && hero_tribe(&words[0]).is_none() {
            break; // A subsequent, unrelated OCR line is not part of the list.
        }
        for word in words {
            if matches!(word.as_str(), "and" | "и") {
                continue;
            }
            let Some(race) = hero_tribe(word) else {
                if races.len() >= 5 {
                    break;
                }
                return None;
            };
            if !races.insert(race.to_owned()) || races.len() > max {
                return None;
            }
        }
    }
    (races.len() >= 5 && races.len() <= max).then_some(races)
}

fn hero_heading(words: &[String]) -> Option<usize> {
    [
        "choose a hero",
        "choose hero",
        "выберите героя",
        "выбери героя",
    ]
    .iter()
    .find_map(|phrase| {
        let count = phrase.split_whitespace().count();
        words
            .windows(count)
            .position(|w| w.iter().map(String::as_str).eq(phrase.split_whitespace()))
            .map(|index| index + count)
    })
}

fn one_edit(left: &str, right: &str) -> bool {
    let a: Vec<_> = left.chars().collect();
    let b: Vec<_> = right.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    if a.len() == b.len() {
        return a.iter().zip(&b).filter(|(a, b)| a != b).count() == 1;
    }
    let (short, long) = if a.len() < b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let mismatch = short
        .iter()
        .zip(long)
        .position(|(a, b)| a != b)
        .unwrap_or(short.len());
    short[mismatch..] == long[mismatch + 1..]
}

fn hero_tribe(word: &str) -> Option<&'static str> {
    if let Some(race) = tribe(word) {
        return Some(race);
    }
    if word.chars().count() < 5 {
        return None;
    }
    // Limited, unique one-character correction for tiny hero-banner text.
    let mut candidates = crate::tribes::TRIBES.iter().filter_map(|&(race, name)| {
        let name = name.to_lowercase();
        one_edit(word, &name).then_some(race)
    });
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

// Only the dedicated, narrow hero-list crop may omit the heading.
fn parse_banner_list(lines: &[String]) -> Option<Candidate> {
    let mut races = Candidate::new();
    for word in lines.iter().flat_map(|l| tokens(l)) {
        if matches!(word.as_str(), "and" | "и") {
            continue;
        }
        if !races.insert(hero_tribe(&word)?.to_owned()) {
            return None;
        }
    }
    (races.len() == 5).then_some(races)
}

fn parse_hero_header(lines: &[String]) -> Option<Candidate> {
    let lines: Vec<_> = lines.iter().map(|line| tokens(line)).collect();
    let (index, start) = lines
        .iter()
        .enumerate()
        .find_map(|(i, w)| hero_heading(w).map(|start| (i, start)))?;
    let mut races = BTreeSet::new();
    for (offset, line) in lines[index..].iter().take(6).enumerate() {
        let words = if offset == 0 {
            &line[start..]
        } else {
            line.as_slice()
        };
        for word in words {
            if matches!(word.as_str(), "and" | "и") {
                continue;
            }
            if let Some(race) = hero_tribe(word) {
                if !races.insert(race.to_owned()) || races.len() > 5 {
                    return None;
                }
            } else if races.len() == 5 {
                return Some(races);
            } else {
                return None;
            }
        }
    }
    (races.len() == 5).then_some(races)
}

fn parse_lobby(lines: &[String]) -> Option<BTreeSet<String>> {
    let lines: Vec<_> = lines.iter().map(|line| tokens(line)).collect();
    let mut included = None;
    let mut excluded = None;
    for (index, words) in lines.iter().enumerate() {
        if let Some((positive, start)) = heading(words) {
            let races = section(&lines, index, start, positive)?;
            let destination = if positive {
                &mut included
            } else {
                &mut excluded
            };
            if destination
                .as_ref()
                .is_some_and(|previous| previous != &races)
            {
                return None;
            }
            *destination = Some(races);
        }
    }
    let included = included?;
    if excluded.is_some_and(|excluded: BTreeSet<String>| !included.is_disjoint(&excluded)) {
        return None;
    }
    Some(included)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    const TOOLTIP: &str = "In this game:\nBeasts, Dragons, Murlocs,\nQuilboar, Undead\nNot in this game:\nAberrations, Demons,\nElementals, Mechs, Pirates";

    #[test]
    fn parses_user_provided_tooltip_text_and_hero_header() {
        let expected =
            BTreeSet::from(["BEAST", "DRAGON", "MURLOC", "QUILBOAR", "UNDEAD"].map(str::to_owned));
        assert_eq!(parse_lobby(&lines(TOOLTIP)), Some(expected.clone()));
        assert_eq!(
            parse_lobby(&lines(
                "Minion types in this game: Beasts, Dragons, Murlocs, Quilboar, Undead"
            )),
            Some(expected.clone())
        );
        assert_eq!(
            parse_lobby(&lines(
                "В этой игре:\nЗвери, драконы, мурлоки, свинобразы, нежить\nНе в этой игре:\nАберрации, демоны, элементали, механизмы, пираты"
            )),
            Some(expected)
        );
    }

    #[test]
    fn reads_hero_banner_only_in_hero_capture() {
        let expected = BTreeSet::from(
            ["ABERRATION", "BEAST", "DRAGON", "ELEMENTAL", "QUILBOAR"].map(str::to_owned),
        );
        let sample = lines("Choose a Hero\nAberrations, Beasts,\nDragons, Elementals,\nQuilboar");
        assert_eq!(parse_hero_header(&sample), Some(expected.clone()));
        assert!(parse_lobby(&sample).is_none());
        assert_eq!(
            parse_hero_header(&lines(
                "Choose a Hero Aberrations, BeastS\nDragons, Elementais, Quilboar"
            )),
            Some(expected)
        );
        assert!(
            parse_hero_header(&lines("Aberrations, Beasts, Dragons, Elementals, Quilboar"))
                .is_none()
        );
        assert!(
            parse_hero_header(&lines(
                "Choose a Hero\nAberrations, Beasts, Dragons, Elementals"
            ))
            .is_none()
        );
        assert!(
            parse_hero_header(&lines(
                "Choose a Hero\nAberrations, Beasts, Dragons, Elementals, Quilboar, Mechs"
            ))
            .is_none()
        );
        let response = ScanResponse {
            scans: vec![Scan {
                kind: "deck".into(),
                lines: sample,
            }],
            error: None,
            note: None,
        };
        assert!(scan_outcome(&response).candidate.is_none());
    }

    #[test]
    fn refuses_incomplete_conflicting_and_unlabelled_text() {
        for text in [
            "Beasts, Dragons, Murlocs, Quilboar, Undead",
            "Not in this game: Beasts, Dragons, Murlocs, Quilboar, Undead",
            "In this game: Beasts, Dragons, Murlocs, Undead",
            "In this game: Beasts, Dragons, Murlocs, Quilboar, Undead, Demons",
            "In this game: Beasts, Dragons, Murlocs, Quilboar, Undead\nNot in this game: Beasts, Demons, Elementals, Mechs, Pirates",
            "In this game: Beasts, Dragons, Murlocs, Quilboar, Undead\nNot in this game: Demons, Elementals, Mechs, Pirates",
        ] {
            assert!(parse_lobby(&lines(text)).is_none(), "{text}");
        }
    }

    #[test]
    fn ocr_preserves_manual_corrections_and_resets_on_new_game() {
        let races = parse_lobby(&lines(TOOLTIP)).unwrap();
        let mut game = crate::hero_log::MatchLog::default();
        game.line("D 00 GameState.DebugPrintPower() - CREATE_GAME");
        let id = game.id;
        game.recruit.set_race("BEAST", Some(false));
        assert!(!game.recruit.apply_ocr_races(races.clone()));
        game.recruit.set_race("BEAST", Some(true));
        assert!(game.recruit.apply_ocr_races(races));
        assert_eq!(game.recruit.lobby_races().get("DEMON"), Some(&false));
        assert_eq!(game.recruit.lobby_races().get("DRAGON"), Some(&true));
        assert_eq!(game.recruit.race_source("BEAST"), "Manual");
        assert_eq!(game.recruit.race_source("DRAGON"), "OCR");
        game.line("D 00 GameState.DebugPrintPower() - CREATE_GAME");
        assert_ne!(game.id, id);
        assert!(!game.recruit.ocr_confirmed());
        assert!(game.recruit.lobby_races().is_empty());
    }

    #[test]
    fn needs_two_matching_reads_and_never_applies_an_old_match_result() {
        let races = parse_lobby(&lines(TOOLTIP)).unwrap();
        let mut feed = LobbyOcr::default();
        let mut recruit = RecruitLog::default();
        let deliver = |feed: &mut LobbyOcr, id, races: Option<Candidate>| {
            let (sender, receiver) = mpsc::channel();
            sender
                .send((
                    id,
                    Ok(ScanOutcome {
                        candidate: races,
                        corroborated: false,
                        status: "test".into(),
                    }),
                ))
                .unwrap();
            feed.pending = Some(receiver);
        };
        deliver(&mut feed, 1, Some(races.clone()));
        feed.poll(true, 1, true, None, &mut recruit);
        assert!(!recruit.ocr_confirmed());
        deliver(&mut feed, 1, Some(races.clone()));
        feed.poll(true, 2, true, None, &mut recruit);
        assert!(!recruit.ocr_confirmed());
        deliver(&mut feed, 2, Some(races.clone()));
        feed.poll(true, 2, true, None, &mut recruit);
        assert!(!recruit.ocr_confirmed());
        deliver(&mut feed, 2, None);
        feed.poll(true, 2, true, None, &mut recruit);
        deliver(&mut feed, 2, Some(races.clone()));
        feed.poll(true, 2, true, None, &mut recruit);
        assert!(!recruit.ocr_confirmed());
        deliver(&mut feed, 2, Some(races));
        feed.poll(true, 2, true, None, &mut recruit);
        assert!(recruit.ocr_confirmed());
    }

    #[test]
    #[ignore = "requires Windows OCR language packs"]
    fn windows_ocr_reads_synthetic_deck_in_game_layout() {
        let response = scan(CaptureRequest {
            hwnd: 0,
            pid: 0,
            mode: "test-deck",
        })
        .unwrap();
        let result = scan_outcome(&response);
        assert_eq!(result.candidate, parse_lobby(&lines(TOOLTIP)));
        assert!(
            result.corroborated,
            "{:?}",
            response.scans.iter().map(|s| &s.lines).collect::<Vec<_>>()
        );
    }

    #[test]
    fn independent_crops_must_agree() {
        let mut response = ScanResponse {
            scans: vec![
                Scan {
                    kind: "hero-list".into(),
                    lines: lines("Aberrations, Beasts, Dragons, Elementais, Quilboar"),
                },
                Scan {
                    kind: "hero".into(),
                    lines: lines(
                        "Choose a Hero\nAberrations, Beasts, Dragons, Elementals, Quilboar",
                    ),
                },
            ],
            note: None,
            error: None,
        };
        assert!(scan_outcome(&response).corroborated);
        response.scans[1].lines =
            lines("Choose a Hero\nPirates, Beasts, Dragons, Elementals, Quilboar");
        assert!(scan_outcome(&response).candidate.is_none());
        response.scans[1].lines.clear();
        assert!(!scan_outcome(&response).corroborated);
    }

    #[test]
    #[ignore = "requires Windows OCR language packs"]
    fn windows_ocr_reads_synthetic_hero_banner() {
        let response = scan(CaptureRequest {
            hwnd: 0,
            pid: 0,
            mode: "test-hero",
        })
        .unwrap();
        let outcome = scan_outcome(&response);
        assert_eq!(
            outcome.candidate,
            parse_hero_header(&lines(
                "Choose a Hero\nAberrations, Beasts,\nDragons, Elementals,\nQuilboar"
            )),
            "{}: {:?}",
            outcome.status,
            response.scans.iter().map(|s| &s.lines).collect::<Vec<_>>()
        );
        assert!(outcome.candidate.is_some());
    }

    #[test]
    #[ignore = "requires Windows OCR language packs"]
    fn windows_ocr_reads_synthetic_tooltip() {
        let response = scan(CaptureRequest {
            hwnd: 0,
            pid: 0,
            mode: "test",
        })
        .unwrap();
        assert_eq!(
            scan_outcome(&response).candidate,
            parse_lobby(&lines(TOOLTIP))
        );
        assert!(scan_outcome(&response).candidate.is_some());
    }
}
