use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use ureq::Agent;

use crate::stats_http::{LivePatch, agent};

const HERO_STATS_URL: &str = "https://api.kolodahearthstone.com/v1/battlegrounds/heroes/stats?mmr=ALL&period=CURRENT_BATTLEGROUNDS_PATCH&limit=300";
const REFRESH_INTERVAL: Duration = Duration::from_secs(10 * 60);
const SNAPSHOT_FILE: &str = "manacost-solo-v2.json";
type Failure = Box<dyn std::error::Error + Send + Sync>;
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Aliases {
    // Outside a match the request uses build zero. Keep the actual catalogue
    // version for prefetching, without treating it as a running client.
    #[serde(skip)]
    pub(crate) catalogue_build: Option<u32>,
    #[serde(default)]
    pub(crate) ru: HashMap<String, CardFace>,
    #[serde(default)]
    pub(crate) ru_names: HashMap<String, String>,
    #[serde(default)]
    pub(crate) faces: HashMap<String, CardFace>,
    #[serde(default)]
    pub(crate) pool: Vec<PoolMinion>,
    skins: HashMap<String, String>,
    pub(crate) names: HashMap<String, String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct HeroStats {
    pub(crate) hero_id: String,
    pub(crate) dbf_id: Option<u32>,
    pub(crate) name_en: Option<String>,
    pub(crate) name_ru: Option<String>,
    pub(crate) tier: Option<String>,
    pub(crate) avg_placement: Option<f64>,
    pub(crate) top4_rate: Option<f64>,
    pub(crate) top1_rate: Option<f64>,
    pub(crate) hero_power: Option<HeroPowerInfo>,
    #[serde(default)]
    pub(crate) key_minions: Vec<KeyMinion>,
    pub(crate) best_composition: Option<BestComposition>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct HeroPowerInfo {
    pub(crate) id: String,
    pub(crate) cost: Option<i32>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct KeyMinion {
    pub(crate) id: String,
    pub(crate) name_en: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct BestComposition {
    #[serde(default)]
    pub(crate) tribes: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Meta {
    source_id: String,
    mmr: String,
    period: String,
    count: usize,
    fetched_at: String,
    stale: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Snapshot {
    data: Vec<HeroStats>,
    meta: Meta,
}

impl Snapshot {
    pub(crate) fn stale(&self) -> bool {
        self.meta.stale
    }

    fn valid(&self) -> bool {
        !self.data.is_empty()
            && self.meta.count == self.data.len()
            && self.meta.source_id == "hsreplay_battlegrounds_hero_stats"
            && self.meta.mmr == "ALL"
            && self.meta.period == "CURRENT_BATTLEGROUNDS_PATCH"
            && self
                .data
                .iter()
                .map(|row| &row.hero_id)
                .collect::<HashSet<_>>()
                .len()
                == self.data.len()
            && self.fetched_at().is_some()
    }

    pub(crate) fn fetched_at(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(&self.meta.fetched_at, &Rfc3339)
            .ok()
            .map(|time| time.to_offset(time::UtcOffset::UTC))
    }

    fn matches_patch(&self, patch: &LivePatch, now: OffsetDateTime) -> bool {
        self.fetched_at()
            .is_some_and(|date| patch.includes(date, now))
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct StoredSnapshot {
    etag: Option<String>,
    snapshot: Snapshot,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardFace {
    pub name: String,
    pub tier: u8,
    pub text: String,
    pub tribe: String,
    pub stats: Option<(i32, i32)>,
    pub price: Option<i32>,
    pub health_price: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct PoolMinion {
    pub id: String,
    pub golden: Option<String>,
    pub races: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    #[serde(default)]
    is_battlegrounds_pool_minion: bool,
    #[serde(default)]
    is_battlegrounds_duos_exclusive: bool,
    battlegrounds_premium_dbf_id: Option<u32>,
    #[serde(default)]
    battlegrounds_associated_races: Vec<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    tech_level: Option<u8>,
    text: Option<String>,
    attack: Option<i32>,
    health: Option<i32>,
    cost: Option<i32>,
    race: Option<String>,
    #[serde(default)]
    races: Vec<String>,
    id: String,
    name: Option<String>,
    dbf_id: Option<u32>,
    #[serde(default)]
    battlegrounds_hero: bool,
    battlegrounds_skin_parent_id: Option<u32>,
}

impl Card {
    fn face(&self) -> Option<CardFace> {
        let tier = self.tech_level.filter(|n| (1..=7).contains(n))?;
        let spell = match self.kind.as_deref()? {
            "MINION" => false,
            "BATTLEGROUND_SPELL" | "SPELL" => true,
            _ => return None,
        };
        let raw = self.text.as_deref().unwrap_or_default().replace("[x]", "");
        let mut text = raw
            .replace("<b>", "")
            .replace("</b>", "")
            .replace("<i>", "")
            .replace("</i>", "");
        // Some line breaks separate standalone keywords. Others merely wrap
        // sentences mid-phrase, including after a bold target or trigger.
        if let Some((first, _)) = text.split_once('\n')
            && matches!(
                first,
                "Taunt"
                    | "Resilient"
                    | "Magnetic"
                    | "Windfury"
                    | "Divine Shield"
                    | "Reborn"
                    | "Stealth"
                    | "Venomous"
            )
        {
            text.insert(first.len(), '.');
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let races = if self.races.is_empty() {
            self.race.as_slice()
        } else {
            &self.races
        };
        let tribe = if spell {
            "Tavern Spell".into()
        } else {
            races
                .iter()
                .map(|race| match race.as_str() {
                    "MECHANICAL" => "Mech".to_owned(),
                    name => {
                        let mut name = name.to_ascii_lowercase();
                        if let Some(first) = name.get_mut(..1) {
                            first.make_ascii_uppercase();
                        }
                        name
                    }
                })
                .collect::<Vec<_>>()
                .join(" / ")
        };
        Some(CardFace {
            name: self.name.clone()?,
            tier,
            text,
            tribe,
            stats: if spell {
                None
            } else {
                self.attack.zip(self.health)
            },
            price: if spell { self.cost } else { None },
            health_price: self.id == crate::recruit::EXCAVATION,
        })
    }
}

enum Delivery {
    Snapshot(StoredSnapshot),
    Patch(LivePatch),
    PatchUnavailable,
    Finished { offline: bool },
}

#[derive(Default)]
pub(crate) struct StatsFeed {
    data: Option<StoredSnapshot>,
    aliases: Option<(u32, Arc<Aliases>)>,
    pending: Option<Receiver<Delivery>>,
    catalogue_pending: Option<Receiver<Aliases>>,
    catalogue_request: Option<(u32, Instant)>,
    requested: Option<(u32, Instant)>,
    patch: Option<LivePatch>,
    patch_check_failed: bool,
    pub(crate) offline: bool,
}

impl StatsFeed {
    pub(crate) fn poll(&mut self, build: u32) {
        while let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(Delivery::Snapshot(snapshot)) => self.data = Some(snapshot),
                Ok(Delivery::Patch(patch)) => {
                    self.patch = Some(patch);
                    self.patch_check_failed = false;
                }
                Ok(Delivery::PatchUnavailable) => self.patch_check_failed = true,
                Ok(Delivery::Finished { offline }) => {
                    self.offline = offline;
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.offline = true;
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let now = Instant::now();
        self.poll_catalogue(build, now);
        if self.pending.is_some()
            || self.requested.is_some_and(|(previous, requested)| {
                previous == build && now.duration_since(requested) < REFRESH_INTERVAL
            })
        {
            return;
        }
        let prior = self.data.clone();
        let (sender, receiver) = mpsc::channel();
        self.requested = Some((build, now));
        match thread::Builder::new()
            .name("hero-stats".into())
            .spawn(move || {
                refresh(prior, cache_folder().as_deref(), &sender);
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => {
                log_error!("Could not start hero stats refresh: {error}");
                self.offline = true;
            }
        }
    }

    fn poll_catalogue(&mut self, build: u32, now: Instant) {
        if let Some((requested, when)) = self.catalogue_request
            && requested == build
        {
            while let Some(rx) = &self.catalogue_pending {
                match rx.try_recv() {
                    Ok(aliases) => self.aliases = Some((build, Arc::new(aliases))),
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => self.catalogue_pending = None,
                }
            }
            let interval = if build == 0 {
                REFRESH_INTERVAL
            } else {
                Duration::from_secs(60)
            };
            if now.duration_since(when) < interval {
                return;
            }
        }
        let ready = self
            .aliases
            .as_ref()
            .is_some_and(|(v, c)| *v == build && !c.pool.is_empty());
        if ready && build != 0 && self.aliases.as_ref().is_some_and(|(_, a)| a.bilingual()) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.catalogue_request = Some((build, now));
        self.catalogue_pending = Some(rx);
        thread::spawn(move || refresh_catalogue(build, ready, &tx));
    }

    pub(crate) fn catalogue(&self, build: Option<u32>) -> Option<Arc<Aliases>> {
        self.aliases
            .as_ref()
            .filter(|(id, _)| *id == build.unwrap_or_default())
            .map(|(_, a)| a.clone())
    }

    pub(crate) fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn snapshot(&self) -> Option<&Snapshot> {
        self.data
            .as_ref()
            .map(|entry| &entry.snapshot)
            .filter(|snapshot| {
                self.patch
                    .as_ref()
                    .is_none_or(|patch| snapshot.matches_patch(patch, OffsetDateTime::now_utc()))
            })
    }

    pub(crate) fn patch_unverified(&self) -> bool {
        self.patch.is_none() || self.patch_check_failed
    }

    pub(crate) fn hero(&self, build: Option<u32>, card_id: &str) -> Option<&HeroStats> {
        let base = self
            .aliases
            .as_ref()
            .filter(|(catalogue_build, _)| Some(*catalogue_build) == build)
            .and_then(|(_, aliases)| aliases.skins.get(card_id))
            .map_or(card_id, String::as_str);
        self.snapshot()?.data.iter().find(|row| row.hero_id == base)
    }

    pub(crate) fn card_name(&self, build: Option<u32>, id: &str) -> Option<&str> {
        let (version, aliases) = self.aliases.as_ref()?;
        (Some(*version) == build).then(|| aliases.names.get(id).map(String::as_str))?
    }

    pub(crate) fn verified_hero(&self, build: Option<u32>, card_id: &str) -> Option<&HeroStats> {
        self.patch.as_ref()?;
        self.hero(build, card_id)
    }

    pub(crate) fn live_patch(&self) -> Option<&LivePatch> {
        self.patch.as_ref()
    }
}

impl Aliases {
    pub(crate) fn base_hero<'a>(&'a self, id: &'a str) -> &'a str {
        self.skins.get(id).map_or(id, String::as_str)
    }

    pub(crate) fn localized_name(&self, id: &str) -> Option<&str> {
        if crate::i18n::english() {
            self.names.get(id).map(String::as_str)
        } else {
            self.ru
                .get(id)
                .map(|f| f.name.as_str())
                .or_else(|| self.ru_names.get(id).map(String::as_str))
        }
    }
    fn coverage(&self) -> (usize, usize) {
        (self.ru.len(), self.ru_names.len())
    }
    fn bilingual(&self) -> bool {
        !self.ru.is_empty() && !self.ru_names.is_empty()
    }
    fn translate(&mut self, build: u32) -> bool {
        if build == 0 {
            return false;
        }
        let Ok(rows) = load_cards(&agent(), &build.to_string(), "ruRU") else {
            return false;
        };
        self.attach_ru(rows);
        !self.ru.is_empty()
    }
    fn attach_ru(&mut self, rows: Vec<Card>) {
        for raw in rows {
            if (raw.id.starts_with("BG")
                || raw.id.starts_with("TB_Bacon")
                || self.faces.contains_key(&raw.id))
                && self.names.contains_key(&raw.id)
                && let Some(name) = raw.name.as_ref().filter(|n| !n.trim().is_empty())
            {
                self.ru_names.insert(raw.id.clone(), name.clone());
            }
            if let Some(base) = self.faces.get(&raw.id)
                && let Some(mut face) = raw.face()
                && face.tier == base.tier
                && !face.name.trim().is_empty()
            {
                if face.text.trim().is_empty() {
                    face.text.clone_from(&base.text);
                }
                self.ru.insert(raw.id, face);
            }
        }
    }
    fn complete(&self) -> bool {
        !self.faces.is_empty()
            && !self.pool.is_empty()
            && self.pool.iter().all(|c| self.faces.contains_key(&c.id))
    }
}

fn latest_local_catalogue<'a>(folders: impl Iterator<Item = &'a Path>) -> Option<(u32, Aliases)> {
    let mut candidates: Vec<_> = folders
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|item| {
            let path = item.path();
            let build = path
                .file_name()?
                .to_str()?
                .strip_prefix("bg-names-")?
                .strip_suffix(".json")?
                .parse::<u32>()
                .ok()?;
            Some((build, path))
        })
        .collect();
    candidates.sort_by_key(|(build, _)| std::cmp::Reverse(*build));
    for batch in candidates.chunk_by(|a, b| a.0 == b.0) {
        if let Some(table) = batch
            .iter()
            .filter_map(|(_, path)| read_cache::<Aliases>(Some(path)).filter(Aliases::complete))
            .max_by_key(Aliases::coverage)
        {
            return Some((batch[0].0, table));
        }
    }
    None
}

pub(crate) fn cache_folder() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(|path| PathBuf::from(path).join("hs-bg-overlay/cache"))
}

fn refresh_catalogue(build: u32, ready: bool, tx: &Sender<Aliases>) {
    let cache = cache_folder();
    let bundled = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned));
    let filename = format!("bg-names-{build}.json");
    let path = cache
        .as_ref()
        .filter(|_| build != 0)
        .map(|dir| dir.join(&filename));
    let folders = bundled.as_deref().into_iter().chain(cache.as_deref());
    if build == 0 {
        if let Some((version, mut local)) = latest_local_catalogue(folders) {
            local.catalogue_build = Some(version);
            if !ready {
                let _ = tx.send(local.clone());
            }
            if !local.bilingual() && local.translate(version) {
                let path = cache.map(|c| c.join(format!("bg-names-{version}.json")));
                write_cache(path.as_deref(), &local);
                let _ = tx.send(local);
            }
            return;
        }
    } else if let Some(mut local) = folders
        .filter_map(|dir| {
            read_cache::<Aliases>(Some(&dir.join(&filename))).filter(Aliases::complete)
        })
        .max_by_key(Aliases::coverage)
    {
        if !local.bilingual() {
            if !ready {
                let _ = tx.send(local.clone());
            }
            if !local.translate(build) {
                return;
            }
            write_cache(path.as_deref(), &local);
        }
        let _ = tx.send(local);
        return;
    } else if let Some(dir) = cache
        && let Some(skins) = read_cache(Some(&dir.join(format!("hero-skins-{build}.json"))))
    {
        let _ = tx.send(Aliases {
            catalogue_build: None,
            ru: Default::default(),
            ru_names: Default::default(),
            skins,
            faces: HashMap::new(),
            names: HashMap::new(),
            pool: vec![],
        });
    }
    let build = if build == 0 {
        use ureq::ResponseExt;
        agent()
            .head("https://api.hearthstonejson.com/v1/latest/enUS/cards.json")
            .call()
            .ok()
            .and_then(|r| {
                r.get_uri()
                    .path()
                    .strip_prefix("/v1/")?
                    .split('/')
                    .next()?
                    .parse::<u32>()
                    .ok()
            })
            .unwrap_or(0)
    } else {
        build
    };
    let path = path.or_else(|| {
        cache_folder()
            .filter(|_| build > 0)
            .map(|d| d.join(format!("bg-names-{build}.json")))
    });
    match fetch_aliases(&agent(), build) {
        Ok(mut aliases) => {
            aliases.catalogue_build = Some(build);
            write_cache(path.as_deref(), &aliases);
            if build != 0 {
                let _ = tx.send(aliases.clone());
                if !aliases.translate(build) {
                    return;
                }
                write_cache(path.as_deref(), &aliases);
            }
            let _ = tx.send(aliases);
        }
        Err(error) => log_error!("HearthstoneJSON catalogue refresh failed: {error}"),
    }
}

fn refresh(prior: Option<StoredSnapshot>, cache: Option<&Path>, sender: &Sender<Delivery>) {
    let snapshot_path = cache.map(|path| path.join(SNAPSHOT_FILE));
    let cached = prior.or_else(|| {
        let snapshot: StoredSnapshot = read_cache(snapshot_path.as_deref())?;
        if !snapshot.snapshot.valid() {
            return None;
        }
        let _ = sender.send(Delivery::Snapshot(snapshot.clone()));
        Some(snapshot)
    });
    let agent = agent();
    match LivePatch::fetch(&agent) {
        Ok(patch) => {
            let _ = sender.send(Delivery::Patch(patch));
        }
        Err(error) => {
            log_error!("Unable to verify hero statistics patch: {error}");
            let _ = sender.send(Delivery::PatchUnavailable);
        }
    }
    let offline = match fetch_stats(&agent, cached.as_ref()) {
        Ok(Some(snapshot)) => {
            write_cache(snapshot_path.as_deref(), &snapshot);
            let _ = sender.send(Delivery::Snapshot(snapshot));
            false
        }
        Ok(None) => false,
        Err(error) => {
            log_error!("Manacost hero stats refresh failed: {error}");
            true
        }
    };
    let _ = sender.send(Delivery::Finished { offline });
}

fn fetch_stats(
    agent: &Agent,
    cached: Option<&StoredSnapshot>,
) -> Result<Option<StoredSnapshot>, Failure> {
    let mut request = agent.get(HERO_STATS_URL);
    if let Some(etag) = cached.and_then(|value| value.etag.as_deref()) {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call()?;
    if response.status() == 304 && cached.is_some() {
        return Ok(None);
    }
    if response.status() != 200 {
        return Err(format!("Unexpected HTTP status {}", response.status()).into());
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|tag| tag.to_str().ok())
        .map(str::to_owned);
    let snapshot: Snapshot = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_json()?;
    if !snapshot.valid() {
        return Err("Invalid or incomplete Manacost hero snapshot".into());
    }
    Ok(Some(StoredSnapshot { etag, snapshot }))
}

fn load_cards(agent: &Agent, version: &str, locale: &str) -> Result<Vec<Card>, Failure> {
    let url = format!("https://api.hearthstonejson.com/v1/{version}/{locale}/cards.json");
    Ok(agent
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(48 * 1024 * 1024)
        .read_json()?)
}
fn fetch_aliases(agent: &Agent, build: u32) -> Result<Aliases, Failure> {
    let version = if build == 0 {
        "latest".to_owned()
    } else {
        build.to_string()
    };
    let aliases = catalogue(load_cards(agent, &version, "enUS")?)?;
    if !aliases.complete() {
        return Err("Incomplete Battlegrounds catalogue".into());
    }
    Ok(aliases)
}
fn catalogue(cards: Vec<Card>) -> Result<Aliases, Failure> {
    let faces: HashMap<_, _> = cards
        .iter()
        .filter_map(|c| Some((c.id.clone(), c.face()?)))
        .collect();
    let ids: HashMap<_, _> = cards
        .iter()
        .filter_map(|c| Some((c.dbf_id?, c.id.as_str())))
        .collect();
    let mut pool = Vec::new();
    for c in &cards {
        if !c.is_battlegrounds_pool_minion
            || c.is_battlegrounds_duos_exclusive
            || c.kind.as_deref() != Some("MINION")
            || !faces.contains_key(&c.id)
        {
            continue;
        }
        let mut races = c.races.clone();
        if races.is_empty() {
            races.extend(c.race.clone());
        }
        races.extend(c.battlegrounds_associated_races.iter().cloned());
        let golden = c
            .battlegrounds_premium_dbf_id
            .and_then(|db| ids.get(&db))
            .filter(|id| faces.contains_key(**id))
            .map(|id| (*id).to_owned());
        pool.push(PoolMinion {
            id: c.id.clone(),
            golden,
            races,
        });
    }
    pool.sort_by_key(|c| (faces[&c.id].tier, faces[&c.id].name.clone()));
    let canonical: HashMap<_, _> = cards
        .iter()
        .filter(|card| card.battlegrounds_hero)
        .filter_map(|card| Some((card.dbf_id?, card.id.as_str())))
        .collect();
    if canonical.is_empty() {
        return Err("The catalogue has no Battlegrounds heroes".into());
    }
    let skins = cards
        .iter()
        .filter_map(|card| {
            let base = canonical.get(&card.battlegrounds_skin_parent_id?)?;
            Some((card.id.clone(), (*base).to_owned()))
        })
        .collect();
    let names = cards
        .into_iter()
        .filter_map(|c| Some((c.id, c.name?)))
        .collect();
    Ok(Aliases {
        catalogue_build: None,
        ru: Default::default(),
        ru_names: Default::default(),
        pool,
        faces,
        skins,
        names,
    })
}

pub(crate) fn read_cache<T: DeserializeOwned>(path: Option<&Path>) -> Option<T> {
    serde_json::from_slice(&fs::read(path?).ok()?).ok()
}

fn write_cache(path: Option<&Path>, value: &impl Serialize) {
    let Some(path) = path else {
        return;
    };
    if let Err(error) = persist_cache(path, value) {
        log_error!("Could not save overlay cache: {error}");
    }
}

pub(crate) fn persist_cache(path: &Path, value: &impl Serialize) -> Result<(), Failure> {
    fs::create_dir_all(path.parent().ok_or("Cache path has no parent")?)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec(value)?)?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};

    use super::*;
    use crate::hero_log::MatchLog;

    #[test]
    fn pool_excludes_duos_and_resolves_golden() {
        let cards=serde_json::from_str(r#"[
          {"id":"Hero","battlegroundsHero":true,"dbfId":1},
          {"id":"Solo","type":"MINION","name":"Test","techLevel":1,"isBattlegroundsPoolMinion":true,"battlegroundsPremiumDbfId":3,"battlegroundsAssociatedRaces":["BEAST"]},
          {"id":"Golden","type":"MINION","name":"Test","techLevel":1,"dbfId":3},
          {"id":"Duo","type":"MINION","name":"Duo","techLevel":1,"isBattlegroundsPoolMinion":true,"isBattlegroundsDuosExclusive":true}
        ]"#).unwrap();
        let table = catalogue(cards).unwrap();
        assert_eq!(table.pool.len(), 1);
        assert_eq!(table.pool[0].golden.as_deref(), Some("Golden"));
        assert_eq!(table.pool[0].races, ["BEAST"]);
    }
    #[test]
    fn translations_preserve_the_rules_and_reject_mismatched_tiers() {
        let mut a=catalogue(serde_json::from_str(r#"[{"id":"h","dbfId":1,"battlegroundsHero":true},{"id":"x","name":"Go","type":"MINION","techLevel":3,"text":"Taunt"}]"#).unwrap()).unwrap();
        a.attach_ru(
            serde_json::from_str(r#"[{"id":"x","name":"Иди","type":"MINION","techLevel":2}]"#)
                .unwrap(),
        );
        assert!(a.ru.is_empty());
        a.attach_ru(
            serde_json::from_str(r#"[{"id":"x","name":"Иди","type":"MINION","techLevel":3}]"#)
                .unwrap(),
        );
        assert_eq!(a.ru["x"].name, "Иди");
        assert_eq!(a.faces["x"].name, "Go");
        assert_eq!(a.ru["x"].text, "Taunt");
    }
    #[test]
    fn browser_falls_back_from_broken_patch_to_last_complete_catalogue() {
        let path = std::env::temp_dir().join(format!("hs-bg-catalogue-{}", std::process::id()));
        let cards=serde_json::from_str(r#"[{"id":"Hero","battlegroundsHero":true,"dbfId":1},
        {"id":"Solo","type":"MINION","name":"Test","techLevel":1,"isBattlegroundsPoolMinion":true}]"#).unwrap();
        let table = catalogue(cards).unwrap();
        persist_cache(&path.join("bg-names-10.json"), &table).unwrap();
        fs::write(path.join("bg-names-11.json"), b"bad").unwrap();
        assert!(
            latest_local_catalogue(std::iter::once(path.as_path()))
                .unwrap()
                .1
                .complete()
        );
        let cache = path.join("cache");
        let mut bilingual = table;
        bilingual.attach_ru(
            serde_json::from_str(r#"[{"id":"Solo","name":"Тест","type":"MINION","techLevel":1}]"#)
                .unwrap(),
        );
        persist_cache(&cache.join("bg-names-10.json"), &bilingual).unwrap();
        for folders in [
            [path.as_path(), cache.as_path()],
            [cache.as_path(), path.as_path()],
        ] {
            assert!(
                latest_local_catalogue(folders.into_iter())
                    .unwrap()
                    .1
                    .bilingual()
            );
        }
        fs::remove_file(cache.join("bg-names-10.json")).unwrap();
        fs::remove_dir(cache).unwrap();
        fs::remove_file(path.join("bg-names-10.json")).unwrap();
        fs::remove_file(path.join("bg-names-11.json")).unwrap();
        fs::remove_dir(path).unwrap();
    }

    #[test]
    fn card_faces_keep_dual_tribes_and_spell_currency() {
        let m:Card=serde_json::from_str(r#"{"id":"bg_test","name":"Mech","type":"MINION","techLevel":3,"attack":0,"health":4,"races":["MECHANICAL","BEAST"],"text":"[x]<b>Taunt</b>\n<i>Effect</i>"}"#).unwrap();
        let card = m.face().unwrap();
        assert_eq!(card.stats, Some((0, 4)));
        assert_eq!(card.tribe, "Mech / Beast");
        assert_eq!(card.text, "Taunt. Effect");
        let spell:Card=serde_json::from_str(r#"{"id":"BG28_571","name":"Hasty Excavation","type":"BATTLEGROUND_SPELL","techLevel":2,"cost":3}"#).unwrap();
        let card = spell.face().unwrap();
        assert!(card.health_price && card.price == Some(3) && card.stats.is_none());
        let old: Aliases = serde_json::from_str(r#"{"names":{"A":"First"},"skins":{}}"#).unwrap();
        assert!(old.faces.is_empty());
        assert_eq!(old.names["A"], "First");
    }

    #[test]
    fn accepts_cached_statistics_for_the_same_patch_regardless_of_age() {
        let now = OffsetDateTime::parse("2026-12-28T00:00:00Z", &Rfc3339).unwrap();
        let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "data":[{"hero_id":"HERO","name_en":"Hero","tier":"S","avg_placement":4.0,"top4_rate":50.0,"top1_rate":10.0}],
            "meta":{"source_id":"hsreplay_battlegrounds_hero_stats","mmr":"ALL","period":"CURRENT_BATTLEGROUNDS_PATCH","count":1,"fetched_at":"2026-12-10T00:00:00Z","stale":true}
        })).unwrap();
        let patch = |start: &str| LivePatch {
            period_start: OffsetDateTime::parse(start, &Rfc3339)
                .unwrap()
                .unix_timestamp()
                * 1000,
            patch_version: "37.2.2".into(),
        };
        assert!(snapshot.valid());
        assert!(snapshot.matches_patch(&patch("2026-12-05T00:00:00Z"), now));
        assert!(!snapshot.matches_patch(&patch("2026-12-11T00:00:00Z"), now));
    }

    #[test]
    #[ignore = "requires an actual Power.log and the two public HTTPS endpoints"]
    fn manacost_matches_a_real_battlegrounds_hero_pick() -> Result<(), Failure> {
        let path = env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Set HS_BG_TEST_POWER_LOG")?;
        let mut game = MatchLog::default();
        for line in BufReader::new(fs::File::open(path)?).lines() {
            game.line(&line?);
            if game.pick.visible() {
                break;
            }
        }
        let pick = &game.pick;
        let build = pick.build.ok_or("No game build in Power.log")?;
        assert!(pick.visible());
        assert_eq!(pick.offers.len(), 4);
        let agent = agent();
        let snapshot = fetch_stats(&agent, None)?.ok_or("Expected a Manacost snapshot")?;
        let aliases = fetch_aliases(&agent, build)?;
        let feed = StatsFeed {
            data: Some(snapshot),
            aliases: Some((build, Arc::new(aliases))),
            ..StatsFeed::default()
        };
        for (slot, id) in &pick.offers {
            let row = feed
                .hero(Some(build), id)
                .ok_or("No row for the selected hero")?;
            assert!(
                row.avg_placement.is_some() && row.top4_rate.is_some() && row.top1_rate.is_some()
            );
            println!("Slot {slot}: {id} -> {}", row.hero_id);
        }
        let snapshot = feed.snapshot().unwrap();
        println!(
            "Snapshot {} · source stale={}",
            snapshot.meta.fetched_at, snapshot.meta.stale
        );
        let _ = fetch_stats(&agent, feed.data.as_ref())?;
        Ok(())
    }
}
