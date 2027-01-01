//! Local Solo combat corpus. Only typed simulation inputs and combat events cross
//! the writer boundary. Log lines, names and the game seed stay in the parser.
use super::{CardKind, RecruitLog, ReplayOutcome, number};
use crate::{battle::Opening, hero_log::MatchLog};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState},
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    thread,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Attack {
    pub attacker: u32,
    pub target: u32,
    pub card: String,
    pub rows: [Vec<(u32, i64, i64, u8)>; 2],
    pub triggers: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Combat {
    pub schema: u8,
    pub build: u32,
    pub opening: Opening,
    pub attacks: Vec<Attack>,
    pub actual: Option<usize>,
    pub forecast: Option<[u32; 3]>,
}

fn attack(log: &RecruitLog, attacker: u32) -> Option<Attack> {
    let unit = log.entities.get(&attacker)?;
    if unit.kind != CardKind::Minion {
        return None;
    }
    let rows = [log.local_id()?, log.tavern_player?].map(|owner| {
        let mut row: Vec<_> = log
            .entities
            .iter()
            .filter(|(_, c)| {
                c.controller == Some(owner) && c.kind == CardKind::Minion && c.in_play && c.slot > 0
            })
            .collect();
        row.sort_by_key(|(_, c)| c.slot);
        row.into_iter()
            .map(|(&id, c)| {
                (
                    id,
                    i64::from(c.attack.unwrap_or(0)),
                    i64::from(c.health.unwrap_or(0)) - i64::from(c.damage),
                    u8::from(c.combat.divine_shield),
                )
            })
            .collect()
    });
    Some(Attack {
        attacker,
        target: 0,
        card: unit.card_id.clone().unwrap_or_default(),
        rows,
        triggers: vec![],
    })
}

struct Pending {
    game: u64,
    key: u64,
    data: Arc<Combat>,
}

#[derive(Default)]
struct Status {
    saved: AtomicUsize,
    failed: AtomicBool,
}

pub(crate) struct Recorder {
    observed: ReplayOutcome,
    current: Option<Pending>,
    sender: Option<mpsc::SyncSender<(u64, Arc<Combat>)>>,
    worker: Option<thread::JoinHandle<()>>,
    status: Arc<Status>,
}

impl Recorder {
    pub fn new(base: &Path) -> Self {
        let (sender, receiver) = mpsc::sync_channel::<(u64, Arc<Combat>)>(32);
        let status = Arc::new(Status::default());
        let progress = status.clone();
        let base = base.to_owned();
        let worker = thread::Builder::new()
            .name("bg-record".into())
            .spawn(move || {
                for (key, data) in receiver {
                    match save(&base, key, &data) {
                        Ok(true) => {
                            progress.saved.fetch_add(1, Relaxed);
                        }
                        Ok(false) => (),
                        Err(err) => {
                            progress.failed.store(true, Relaxed);
                            log_error!("Local combat archive: {err}");
                        }
                    }
                }
            })
            .ok();
        status.failed.store(worker.is_none(), Relaxed);
        Self {
            observed: Default::default(),
            current: None,
            sender: Some(sender),
            worker,
            status,
        }
    }

    pub fn saved(&self) -> usize {
        self.status.saved.load(Relaxed)
    }
    pub fn failed(&self) -> bool {
        self.status.failed.load(Relaxed)
    }
    #[cfg(test)]
    pub fn finish(mut self) {
        self.sender.take();
        self.worker.take().unwrap().join().unwrap();
        assert!(!self.failed());
        eprintln!("{} new combats", self.saved());
    }
    pub fn reset(&mut self) {
        self.current = None;
        self.observed = ReplayOutcome::default();
    }

    fn publish(&self) {
        if let Some(p) = &self.current
            && p.data.actual.is_some()
            && let Some(tx) = &self.sender
            && tx.try_send((p.key, p.data.clone())).is_err()
        {
            self.status.failed.store(true, Relaxed);
        }
    }

    // A server batch can contain the entire combat before the HUD worker finishes.
    pub fn forecast(&mut self, game: u64, opening: &Opening, outcomes: [u32; 3]) {
        if let Some(p) = &mut self.current
            && p.game == game
            && p.data.forecast.is_none()
            && &p.data.opening == opening
        {
            Arc::make_mut(&mut p.data).forecast = Some(outcomes);
            self.publish();
        }
    }

    pub fn observe(&mut self, game: &MatchLog, line: &str) {
        let Some((_, event)) = line.split_once("GameState.DebugPrintPower() - ") else {
            return;
        };
        let event = event.trim();
        if event == "CREATE_GAME" {
            self.reset();
            return;
        }
        if game.capped {
            return;
        }
        if let Some(((id, turn), actual)) = self.observed.observe(game, line) {
            if let Some(p) = &mut self.current
                && p.game == id
                && p.data.opening.turn == turn
                && p.data.actual.is_none()
            {
                Arc::make_mut(&mut p.data).actual = Some(actual);
                self.publish();
            }
            return;
        }
        let log = &game.recruit;
        if !log.in_combat {
            return;
        }
        if event.starts_with("BLOCK_START BlockType=ATTACK ") {
            let (Some(o), Some(build), Some(seed)) =
                (&log.opening, game.pick.build, log.replay_seed())
            else {
                return;
            };
            let Some(id) = number(event, "id=").or_else(|| number(event, "Entity=")) else {
                return;
            };
            if self
                .current
                .as_ref()
                .is_none_or(|p| p.game != game.id || p.data.opening.turn != o.turn)
            {
                if !o.live || o.attacker != Some(id) || game.recruit_view().is_none() {
                    return;
                }
                let mut h = DefaultHasher::new();
                (build, seed, log.local_id()).hash(&mut h);
                self.current = Some(Pending {
                    game: game.id,
                    key: h.finish(),
                    data: Arc::new(Combat {
                        schema: 1,
                        build,
                        opening: o.clone(),
                        attacks: vec![],
                        actual: None,
                        forecast: None,
                    }),
                });
            }
            if let Some(p) = &mut self.current
                && p.data.actual.is_none()
                && let Some(a) = attack(log, id)
            {
                Arc::make_mut(&mut p.data).attacks.push(a);
            }
            return;
        }
        let Some(p) = &mut self.current else { return };
        if p.data.actual.is_some() {
            return;
        }
        let Some(last) = Arc::make_mut(&mut p.data).attacks.last_mut() else {
            return;
        };
        if event.starts_with("TAG_CHANGE Entity=GameEntity tag=PROPOSED_DEFENDER ")
            && last.target == 0
        {
            last.target = number(event, "value=").unwrap_or(0);
        } else if event.starts_with("BLOCK_START BlockType=TRIGGER ")
            && let Some(id) = number(event, "id=").or_else(|| number(event, "Entity="))
            && let Some(card) = log.entities.get(&id).and_then(|c| c.card_id.as_ref())
            && !card.starts_with("PET_")
            && !card.starts_with("TB_BaconShop_8P_PlayerE")
            && !last.triggers.contains(card)
        {
            last.triggers.push(card.clone());
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

// Reject unexpected free text, including newly added fields in shared structs.
fn permitted_strings(field: &str, value: &serde_json::Value) -> bool {
    use serde_json::Value;
    match value {
        Value::String(s) => {
            matches!(
                field,
                "card_id"
                    | "card"
                    | "race"
                    | "triggers"
                    | "attached"
                    | "banned"
                    | "secrets"
                    | "powers"
                    | "spells"
            ) && s.len() <= 96
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        }
        Value::Array(a) => a.iter().all(|v| permitted_strings(field, v)),
        Value::Object(o) => o.iter().all(|(k, v)| permitted_strings(k, v)),
        _ => true,
    }
}

// Scope the filename to this installation. The archive never stores a raw seed,
// player number, session name, timestamp, or link to a player's history.
fn save(base: &Path, key: u64, data: &Combat) -> io::Result<bool> {
    let dir = base.join("combats-v1").join(data.build.to_string());
    fs::create_dir_all(&dir)?;
    let salt_file = base.join("combat-salt");
    let salt = match fs::read(&salt_file) {
        Ok(s) => s,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let bytes = RandomState::new().hash_one(1u8).to_le_bytes();
            fs::write(&salt_file, bytes)?;
            bytes.to_vec()
        }
        Err(err) => return Err(err),
    };
    let mut h = DefaultHasher::new();
    (salt, key).hash(&mut h);
    let path = dir.join(format!("{:016x}-{:02}.json", h.finish(), data.opening.turn));
    let new = !path.try_exists()?;
    if !new {
        if data.forecast.is_none() {
            return Ok(false);
        }
        let old: Combat = serde_json::from_slice(&fs::read(&path)?)?;
        if old.forecast.is_some() || old.actual != data.actual {
            return Ok(false);
        }
    }
    let payload = serde_json::to_value(data)?;
    if !permitted_strings("", &payload) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected text in combat",
        ));
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(&payload)?)?;
    fs::rename(tmp, path)?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recruit::Entity;

    #[test]
    fn rejects_free_text_in_archived_cards_and_new_fields() {
        assert!(!permitted_strings(
            "",
            &serde_json::json!({"hand":[{"card_id":"Test#1234"}]})
        ));
        assert!(!permitted_strings("", &serde_json::json!({"name":"Test"})));
        assert!(permitted_strings(
            "",
            &serde_json::json!({"attached":[[5,"BG25_001e"]]})
        ));
    }

    fn game() -> MatchLog {
        let mut game = MatchLog::default();
        game.line("D 00 GameState.DebugPrintPower() - CREATE_GAME");
        game.line("D 00 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS");
        game.line("D 00 GameState.DebugPrintGame() - BuildNumber=258741");
        let log = &mut game.recruit;
        log.game_seed = Some(12345678901234);
        log.local_player = Some(2);
        log.tavern_player = Some(13);
        log.in_combat = true;
        log.entities.insert(
            101,
            Entity {
                controller: Some(2),
                kind: CardKind::Hero,
                ..Default::default()
            },
        );
        for (id, controller) in [(301, 2), (302, 13)] {
            log.entities.insert(
                id,
                Entity {
                    controller: Some(controller),
                    kind: CardKind::Minion,
                    in_play: true,
                    slot: 1,
                    attack: Some(3),
                    health: Some(4),
                    stealth: Some(false),
                    resilient: Some(true),
                    script: [7, 2],
                    card_id: Some("BG26_146".into()),
                    ..Default::default()
                },
            );
        }
        log.opening = Some(Opening {
            turn: 1,
            seen: 1,
            player: 85342,
            live: true,
            attacker: Some(301),
            rows: [301, 302].map(|id| vec![log.entities[&id].recruit_card(id)]),
            tier: [Some(1); 2],
            life: [Some(30); 2],
            cap: None,
            gems: Default::default(),
            undead: [0; 2],
            inputs: Default::default(),
        });
        game
    }

    const START: &str = "D 00 GameState.DebugPrintPower() - BLOCK_START BlockType=ATTACK Entity=[entityName=Private#1234 id=301 zone=PLAY] Target=0";
    const END: &str = "D 00 GameState.DebugPrintPower() - BLOCK_START BlockType=ATTACK Entity=[entityName=Private#1234 id=101 zone=PLAY]";

    #[test]
    fn archive_deduplicates_and_preserves_a_late_forecast_without_identity() {
        let game = game();
        let root = std::env::temp_dir().join(format!("bg-confirmed-{}", std::process::id()));
        for i in 0..2 {
            let mut rec = Recorder::new(&root);
            rec.observe(&game, START);
            rec.observe(&game, "D 00 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=PROPOSED_DEFENDER value=302");
            rec.observe(&game, END);
            if i == 0 {
                rec.forecast(
                    game.id,
                    game.recruit.opening.as_ref().unwrap(),
                    [123, 200, 189],
                );
            }
            rec.finish();
        }
        let files: Vec<_> = fs::read_dir(root.join("combats-v1/258741"))
            .unwrap()
            .collect();
        assert_eq!(files.len(), 1);
        let text = fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        for forbidden in [
            "12345678901234",
            "85342",
            "Private",
            "player",
            "entityName",
            "preview",
        ] {
            assert!(!text.contains(forbidden));
        }
        let data: Combat = serde_json::from_str(&text).unwrap();
        assert_eq!(data.actual, Some(0));
        assert_eq!(data.forecast, Some([123, 200, 189]));
        assert_eq!(data.attacks.len(), 1);
        assert_eq!(data.attacks[0].target, 302);
        assert_eq!(data.opening.rows, game.recruit.opening.unwrap().rows);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unconfirmed_and_non_solo_fights_leave_no_files() {
        let root = std::env::temp_dir().join(format!("bg-unconfirmed-{}", std::process::id()));
        let mut game = game();
        let mut rec = Recorder::new(&root);
        rec.observe(&game, START);
        rec.observe(&game, "D 00 PowerTaskList.DebugPrintPower() - BLOCK_START BlockType=ATTACK Entity=[id=101 zone=PLAY]");
        rec.reset();
        game.line("D 00 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS_DUO");
        rec.observe(&game, START);
        rec.observe(&game, END);
        rec.finish();
        assert!(!root.exists());
    }
}
