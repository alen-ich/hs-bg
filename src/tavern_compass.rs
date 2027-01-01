//! Read-only TavernCompass v4 game stream. Only contact the configured node,
//! never peers or URLs supplied in the response.
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime, format_description::well_known::Rfc3339};
use ureq::Agent;

use crate::{
    hero_stats::{Aliases, cache_folder, persist_cache, read_cache},
    minion_meta::MinionSignal,
    stats_http::{Failure, LivePatch, agent, get_json},
    timewarp::TimewarpStats,
};

const ROOT: &str = "https://bg.lihan3238.com/api/v4";
const TILE: usize = 256;
const MAX_TILES: usize = 8;
const SAMPLE: u32 = 20;
const MAX_AGE: time::Duration = time::Duration::days(2);

#[derive(Deserialize)]
struct Node {
    software: String,
    key: String,
    logs: Vec<Log>,
}

#[derive(Deserialize)]
struct Log {
    key: String,
    game: Vec<serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
struct Game {
    build: String,
    day: String,
    mode: String,
    lobby: String,
    hero: String,
    place: Option<u8>,
    lobby_heroes: Vec<Opponent>,
    #[serde(default)]
    picks: Vec<Pick>,
    #[serde(default)]
    my_boards: HashMap<u8, Vec<String>>,
}

#[derive(Deserialize, Serialize)]
struct Opponent {
    hero: String,
    place: Option<u8>,
    #[serde(default)]
    boards: HashMap<u8, Vec<String>>,
}

#[derive(Deserialize, Serialize)]
struct Pick {
    category: String,
    picked: Vec<String>,
}

fn decode(bytes: &[u8], expected: usize) -> Result<Vec<Game>, Failure> {
    let mut raw = Vec::new();
    let limit = expected * 32769;
    lzma_rust2::Lzma2Reader::new(bytes, 1 << 23, None)
        .take(limit as u64 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() > limit || raw.iter().filter(|&&b| b == b'\n').count() + 1 != expected {
        return Err("Invalid TavernCompass game packet size".into());
    }
    raw.split(|&b| b == b'\n')
        .map(|line| {
            if line.len() > 32768 {
                return Err("Oversized TavernCompass record".into());
            }
            Ok(serde_json::from_slice(line)?)
        })
        .collect()
}

fn games(http: &Agent, cache: Option<&Path>) -> Result<Vec<Game>, Failure> {
    let node: Node = get_json(http, &format!("{ROOT}/node.bin"))?;
    let key = node.key;
    if node.software != "TavernCompass/4"
        || key.len() != 64
        || !key.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Unexpected TavernCompass node".into());
    }
    let total = node
        .logs
        .iter()
        .find(|log| log.key == key)
        .and_then(|log| log.game.first()?.as_u64())
        .filter(|&n| (1..=u32::MAX as u64).contains(&n))
        .ok_or("Missing TavernCompass game count")? as usize;
    let mut result = Vec::new();
    let end = total.div_ceil(TILE);
    for tile in end.saturating_sub(MAX_TILES)..end {
        let count = TILE.min(total - tile * TILE);
        // The log is append-only. Reuse sealed packets, replace the growing tail.
        let path = cache.map(|p| p.join(format!("tc-v4-{key}-{tile}.json")));
        if let Some(rows) = read_cache::<Vec<Game>>(path.as_deref()).filter(|v| v.len() == count) {
            result.extend(rows);
            continue;
        }
        let url = format!("{ROOT}/items/{key}/game/{tile}/0-{count}.bin");
        let bytes = http
            .get(&url)
            .call()?
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()?;
        let rows = decode(&bytes, count)?;
        if let Some(path) = path
            && let Err(e) = persist_cache(&path, &rows)
        {
            log_error!("TavernCompass cache: {e}");
        }
        result.extend(rows);
    }
    Ok(result)
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Results {
    pub(crate) games: u32,
    sum: u32,
    top4: u32,
    first: u32,
}

impl Results {
    fn add(&mut self, place: u8) {
        self.games += 1;
        self.sum += u32::from(place);
        self.top4 += u32::from(place <= 4);
        self.first += u32::from(place == 1);
    }
    pub(crate) fn avg(self) -> f64 {
        self.sum as f64 / self.games as f64
    }
    pub(crate) fn top4(self) -> f64 {
        100. * self.top4 as f64 / self.games as f64
    }
    pub(crate) fn first(self) -> f64 {
        100. * self.first as f64 / self.games as f64
    }
}

pub(crate) struct Report {
    pub(crate) patch: LivePatch,
    pub(crate) through: Date,
    pub(crate) heroes: HashMap<String, Results>,
    pub(crate) timewarp: HashMap<String, TimewarpStats>,
    pub(crate) minions: HashMap<String, (u8, MinionSignal)>,
}

impl Game {
    fn complete(&self) -> bool {
        let places = std::iter::once(self.place).chain(self.lobby_heroes.iter().map(|h| h.place));
        self.lobby_heroes.len() == 7
            && places
                .flatten()
                .filter(|p| (1..=8).contains(p))
                .collect::<HashSet<_>>()
                .len()
                == 8
    }
}

fn aggregate(
    rows: Vec<Game>,
    build: u32,
    patch: &LivePatch,
    aliases: &Aliases,
    now: OffsetDateTime,
) -> Result<Report, Failure> {
    let start = patch.start(now)?.date();
    let build = build.to_string();
    let mut through = start;
    let mut heroes = HashMap::<String, Results>::new();
    let mut picks = HashMap::<String, Results>::new();
    let mut seen = HashSet::new();
    let mut boards = Boards::default();
    for row in rows {
        if row.build != build || row.mode != "solo" || row.lobby.len() != 16 || !row.complete() {
            continue;
        }
        // The protocol has no time of day. Exclude the patch boundary day.
        let Ok(at) = OffsetDateTime::parse(&format!("{}T00:00:00Z", row.day), &Rfc3339) else {
            continue;
        };
        let day = at.date();
        if day <= start || day > now.date() || !seen.insert(row.lobby) {
            continue;
        }
        through = through.max(day);
        let place = row.place.unwrap();
        let players = std::iter::once((row.hero, place, row.my_boards, true)).chain(
            row.lobby_heroes
                .into_iter()
                .map(|h| (h.hero, h.place.unwrap(), h.boards, false)),
        );
        for (hero, place, observations, own) in players {
            heroes
                .entry(aliases.base_hero(&hero).to_owned())
                .or_default()
                .add(place);
            boards.add(observations, place, own);
        }
        let cards: HashSet<_> = row
            .picks
            .into_iter()
            .filter(|p| p.category == "timewarp")
            .flat_map(|p| p.picked)
            .collect();
        for id in cards {
            picks.entry(id).or_default().add(place);
        }
    }
    heroes.retain(|_, r| r.games >= SAMPLE);
    if now.date() - through > MAX_AGE || heroes.is_empty() {
        return Err("No recent, sufficiently sampled TavernCompass Solo data".into());
    }
    Ok(Report {
        patch: patch.clone(),
        through,
        heroes,
        timewarp: picks
            .into_iter()
            .filter(|(_, r)| r.games >= SAMPLE)
            .map(|(id, r)| (id, TimewarpStats::community(r.avg(), r.games)))
            .collect(),
        minions: boards.signals(aliases),
    })
}

// Opponents are only observed during encounters. Compare them separately
// from uploaders, whose boards are recorded on every turn.
type Cohort = (u8, bool);

#[derive(Default)]
struct Exposure {
    first: Results,
    present: Results,
}

#[derive(Default)]
struct Boards {
    totals: HashMap<Cohort, Results>,
    present: HashMap<String, HashMap<Cohort, Exposure>>,
}

impl Boards {
    fn add(&mut self, boards: HashMap<u8, Vec<String>>, place: u8, own: bool) {
        let mut ordered: Vec<_> = boards.into_iter().collect();
        ordered.sort_unstable_by_key(|(turn, _)| *turn);
        let mut seen = HashSet::new();
        for (turn, cards) in ordered {
            let cohort = (turn, own);
            self.totals.entry(cohort).or_default().add(place);
            for id in cards.into_iter().collect::<HashSet<_>>() {
                let first = seen.insert(id.clone());
                let exposure = self
                    .present
                    .entry(id)
                    .or_default()
                    .entry(cohort)
                    .or_default();
                exposure.present.add(place);
                if first {
                    exposure.first.add(place);
                }
            }
        }
    }

    fn signals(&self, aliases: &Aliases) -> HashMap<String, (u8, MinionSignal)> {
        let mut out = HashMap::new();
        for card in &aliases.pool {
            let Some(turns) = self.present.get(&card.id) else {
                continue;
            };
            let mut delta = 0.;
            let mut games = 0;
            let mut min_controls = u32::MAX;
            for (turn, exposure) in turns {
                let total = self.totals[turn];
                let others = total.games - exposure.present.games;
                let with = exposure.first;
                if others >= 100 && with.games > 0 {
                    min_controls = min_controls.min(others);
                    let baseline = (total.sum - exposure.present.sum) as f64 / others as f64;
                    delta += (baseline - with.avg()) * with.games as f64;
                    games += with.games;
                }
            }
            if games >= 100
                && let Some(face) = aliases.faces.get(&card.id)
            {
                out.insert(
                    card.id.clone(),
                    (
                        face.tier,
                        MinionSignal::community(delta / games as f64, games, min_controls),
                    ),
                );
            }
        }
        out
    }
}

#[derive(Default)]
pub(crate) struct Feed {
    request: Option<(u32, LivePatch, Instant)>,
    pending: Option<Receiver<Result<Report, Failure>>>,
    pub(crate) current: Option<Arc<Report>>,
}

impl Feed {
    pub(crate) fn poll(
        &mut self,
        needed: bool,
        build: Option<u32>,
        patch: Option<&LivePatch>,
        catalogue: Option<&Arc<Aliases>>,
    ) {
        let (true, Some(build), Some(patch)) = (needed, build.filter(|v| *v != 0), patch) else {
            *self = Self::default();
            return;
        };
        if self
            .request
            .as_ref()
            .is_some_and(|(b, p, _)| *b != build || p != patch)
        {
            *self = Self::default();
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(data)) => self.current = Some(Arc::new(data)),
                Ok(Err(e)) => log_error!("TavernCompass: {e}"),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        if self
            .current
            .as_ref()
            .is_some_and(|r| OffsetDateTime::now_utc().date() - r.through > MAX_AGE)
        {
            self.current = None;
        }
        if self
            .request
            .as_ref()
            .is_some_and(|(_, _, t)| t.elapsed() < Duration::from_secs(600))
        {
            return;
        }
        let Some(aliases) = catalogue.filter(|a| !a.pool.is_empty()).cloned() else {
            return;
        };
        self.request = Some((build, patch.clone(), Instant::now()));
        let patch = patch.clone();
        let (tx, rx) = mpsc::channel();
        if thread::Builder::new()
            .name("tavern-compass".into())
            .spawn(move || {
                let result = games(&agent(), cache_folder().as_deref()).and_then(|rows| {
                    aggregate(rows, build, &patch, &aliases, OffsetDateTime::now_utc())
                });
                let _ = tx.send(result);
            })
            .is_ok()
        {
            self.pending = Some(rx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(id: usize) -> Game {
        serde_json::from_value(json!({
            "build":"42", "day":"2026-12-30", "mode":"solo", "lobby": format!("{id:016x}"),
            "hero":"skin", "place":1,
            "lobby_heroes": (2..=8).map(|p| json!({"hero":format!("H{p}"), "place":p})).collect::<Vec<_>>(),
            "picks":[{"category":"timewarp","picked":["T","T"]},{"category":"discover","picked":["D"]}]
        })).unwrap()
    }

    fn patch() -> LivePatch {
        LivePatch {
            patch_version: "test".into(),
            period_start: OffsetDateTime::parse("2026-12-20T14:00:00Z", &Rfc3339)
                .unwrap()
                .unix_timestamp()
                * 1000,
        }
    }

    fn sample(rows: Vec<Game>) -> Result<Report, Failure> {
        let aliases = serde_json::from_value(json!({"skins":{"skin":"base"},"names":{}}))?;
        aggregate(
            rows,
            42,
            &patch(),
            &aliases,
            OffsetDateTime::parse("2026-12-31T02:00:00Z", &Rfc3339)?,
        )
    }

    #[test]
    fn only_unique_complete_current_solo_games_count() {
        let mut rows: Vec<_> = (0..26).map(game).collect();
        rows[20].build = "43".into();
        rows[21].mode = "duos".into();
        rows[22].lobby_heroes[0].place = Some(1);
        rows[23].day = "2026-12-20".into();
        rows[24].day = "2027-01-01".into();
        rows[25].place = None;
        rows.push(game(0));
        let first = &mut rows[0];
        std::mem::swap(&mut first.hero, &mut first.lobby_heroes[6].hero);
        let report = sample(rows).unwrap();
        let r = report.heroes["base"];
        assert_eq!(
            (r.games, r.avg(), r.top4(), r.first()),
            (20, 1.35, 95., 95.)
        );
        assert_eq!(report.heroes["H4"].top4(), 100.);
        assert_eq!(report.heroes["H5"].top4(), 0.);
        assert_eq!(report.timewarp.len(), 1);
        assert!(report.timewarp["T"].label().contains("n=20"));
        assert!(sample((0..19).map(game).collect()).is_err());
        let mut old: Vec<_> = (0..20).map(game).collect();
        for g in &mut old {
            g.day = "2026-12-28".into();
        }
        assert!(sample(old).is_err());
    }

    #[test]
    fn packet_must_be_complete() {
        let line = serde_json::to_vec(&game(0)).unwrap();
        // Uncompressed LZMA2 chunk with dictionary reset, then end of stream.
        let mut data = vec![1];
        data.extend(((line.len() - 1) as u16).to_be_bytes());
        data.extend(line);
        data.push(0);
        assert_eq!(decode(&data, 1).unwrap().len(), 1);
        assert!(decode(&data, 2).is_err());
        assert!(decode(&data[..10], 1).is_err());
    }

    #[test]
    fn fresh_primary_or_build_change_immediately_drops_backup() {
        for (needed, build) in [(false, 42), (true, 43)] {
            let mut feed = Feed {
                current: Some(Arc::new(sample((0..20).map(game).collect()).unwrap())),
                request: Some((42, patch(), Instant::now())),
                pending: None,
            };
            feed.poll(needed, Some(build), Some(&patch()), None);
            assert!(feed.current.is_none() && feed.request.is_none());
        }
    }

    #[test]
    fn minion_copies_and_later_boards_do_not_inflate_sample() {
        let aliases: Aliases = serde_json::from_value(json!({
            "skins":{}, "names":{}, "pool":[{"id":"M","races":[]}],
            "faces":{"M":{"name":"Minion","tier":1,"text":"","tribe":"","health_price":false}}
        }))
        .unwrap();
        let mut boards = Boards::default();
        for _ in 0..100 {
            boards.add(
                HashMap::from([(1, vec!["M".into(), "M".into()]), (2, vec!["M".into()])]),
                3,
                true,
            );
            boards.add(HashMap::from([(1, vec!["OTHER".into()])]), 5, true);
            boards.add(HashMap::from([(1, vec!["OTHER".into()])]), 8, false);
        }
        let (_, signal) = boards.signals(&aliases)["M"];
        assert_eq!((signal.games, signal.impact), (100, 2.));
    }

    #[test]
    #[ignore = "needs the public TavernCompass node, live patch and local catalogue"]
    fn live_compass() -> Result<(), Failure> {
        let http = agent();
        let patch = LivePatch::fetch(&http)?;
        let aliases = read_cache(Some(Path::new("target/release/bg-names-258741.json")))
            .ok_or("missing catalogue")?;
        let rows = games(&http, None)?;
        println!("{} records", rows.len());
        let report = aggregate(rows, 258741, &patch, &aliases, OffsetDateTime::now_utc())?;
        println!(
            "{} heroes, {} minions, {} Timewarp through {}",
            report.heroes.len(),
            report.minions.len(),
            report.timewarp.len(),
            report.through
        );
        for id in [
            "TB_BaconShop_HERO_15",
            "BG20_HERO_242_SKIN_C",
            "BG34_HERO_001",
            "BG22_HERO_004",
        ] {
            let r = report.heroes[aliases.base_hero(id)];
            println!(
                "{id} n={} avg={:.2} top4={:.1} first={:.1}",
                r.games,
                r.avg(),
                r.top4(),
                r.first()
            );
        }
        Ok(())
    }
}
