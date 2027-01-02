use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use ureq::Agent;

use crate::stats_http::{LivePatch, agent};

const REFRESH_INTERVAL: Duration = Duration::from_secs(10 * 60);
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
    #[serde(default)]
    pub(crate) powers: HashMap<String, HeroPowerInfo>,
    skins: HashMap<String, String>,
    pub(crate) names: HashMap<String, String>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct HeroStats {
    pub(crate) hero_id: String,

    pub(crate) name_en: Option<String>,
    pub(crate) name_ru: Option<String>,
    pub(crate) hero_power: Option<HeroPowerInfo>,
    #[serde(default)]
    pub(crate) key_minions: Vec<KeyMinion>,
    pub(crate) best_composition: Option<BestComposition>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct HeroPowerInfo {
    pub(crate) id: String,
    pub(crate) cost: Option<i32>,
    #[serde(default)]
    pub(crate) text_en: String,
    #[serde(default)]
    pub(crate) text_ru: String,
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
    hero_power_dbf_id: Option<u32>,
    battlegrounds_skin_parent_id: Option<u32>,
}

impl Card {
    fn power_text(&self) -> String {
        self.text
            .as_deref()
            .unwrap_or_default()
            .replace("[x]", "")
            .replace("<b>", "")
            .replace("</b>", "")
            .replace("<i>", "")
            .replace("</i>", "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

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

#[derive(Default)]
pub(crate) struct StatsFeed {
    heroes: HashMap<String, HeroStats>,
    aliases: Option<(u32, Arc<Aliases>)>,
    pending: Option<Receiver<Result<LivePatch, Failure>>>,
    catalogue_pending: Option<Receiver<Aliases>>,
    catalogue_request: Option<(u32, Instant)>,
    requested: Option<(u32, Instant)>,
    patch: Option<LivePatch>,
    patch_check_failed: bool,
}

impl StatsFeed {
    pub(crate) fn poll(&mut self, build: u32) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(patch)) => {
                    self.patch = Some(patch);
                    self.patch_check_failed = false;
                    self.pending = None;
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.patch_check_failed = true;
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => {}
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
        let (tx, rx) = mpsc::channel();
        self.requested = Some((build, now));
        if thread::Builder::new()
            .name("live-patch".into())
            .spawn(move || {
                let _ = tx.send(LivePatch::fetch(&agent()));
            })
            .is_ok()
        {
            self.pending = Some(rx);
        } else {
            self.patch_check_failed = true;
        }
    }

    fn poll_catalogue(&mut self, build: u32, now: Instant) {
        if let Some((requested, when)) = self.catalogue_request
            && requested == build
        {
            while let Some(rx) = &self.catalogue_pending {
                match rx.try_recv() {
                    Ok(mut aliases) => {
                        aliases.complete_powers(build);
                        self.heroes = aliases
                            .powers
                            .iter()
                            .map(|(id, power)| {
                                (
                                    id.clone(),
                                    HeroStats {
                                        hero_id: id.clone(),
                                        hero_power: Some(power.clone()),
                                        name_en: aliases.names.get(id).cloned(),
                                        name_ru: aliases.ru_names.get(id).cloned(),
                                        key_minions: vec![],
                                        best_composition: None,
                                    },
                                )
                            })
                            .collect();
                        self.aliases = Some((build, Arc::new(aliases)));
                    }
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

    pub(crate) fn patch_unverified(&self) -> bool {
        self.patch.is_none() || self.patch_check_failed
    }

    pub(crate) fn hero(&self, build: Option<u32>, card_id: &str) -> Option<&HeroStats> {
        let (version, aliases) = self.aliases.as_ref()?;
        if Some(*version) != build {
            return None;
        }
        self.heroes.get(aliases.base_hero(card_id))
    }

    pub(crate) fn card_name(&self, build: Option<u32>, id: &str) -> Option<&str> {
        let (version, aliases) = self.aliases.as_ref()?;
        (Some(*version) == build).then(|| aliases.names.get(id).map(String::as_str))?
    }

    pub(crate) fn verified_hero(&self, build: Option<u32>, card_id: &str) -> Option<&HeroStats> {
        if self.patch_unverified() {
            return None;
        }
        self.hero(build, card_id)
    }

    pub(crate) fn live_patch(&self) -> Option<&LivePatch> {
        self.patch.as_ref()
    }
}

impl Aliases {
    fn complete_powers(&mut self, build: u32) {
        if self.catalogue_build.unwrap_or(build) != 258741
            || (!self.powers.is_empty()
                && self
                    .powers
                    .values()
                    .all(|p| !p.text_ru.is_empty() && !p.text_en.is_empty()))
        {
            return;
        }
        let bundled: HashMap<String, HeroPowerInfo> =
            serde_json::from_str(include_str!("tavern_compass/powers-258741.json"))
                .expect("bundled powers");
        if self.powers.is_empty() {
            self.powers = bundled;
            return;
        }
        for (hero, power) in &mut self.powers {
            if let Some(entry) = bundled.get(hero).filter(|p| p.id == power.id) {
                if power.text_en.is_empty() {
                    power.text_en.clone_from(&entry.text_en);
                }
                if power.text_ru.is_empty() {
                    power.text_ru.clone_from(&entry.text_ru);
                }
            }
        }
    }
    pub(crate) fn base_hero<'a>(&'a self, id: &'a str) -> &'a str {
        // The transformed Aranna forms use a non-draftable skin parent (61911).
        // Opponent observations must count toward the hero that was offered.
        if id == "TB_BaconShop_HERO_59t"
            || id.starts_with("TB_BaconShop_HERO_59t_SKIN_")
            || matches!(
                id,
                "TB_BaconShop_HERO_59_SKIN_F2t" | "TB_BaconShop_HERO_59_SKIN_Gt"
            )
        {
            return "TB_BaconShop_HERO_59";
        }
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
        let text: HashMap<_, _> = rows
            .iter()
            .filter(|c| c.kind.as_deref() == Some("HERO_POWER"))
            .map(|c| (c.id.as_str(), c.power_text()))
            .collect();
        for power in self.powers.values_mut() {
            if let Some(effect) = text.get(power.id.as_str()).filter(|s| !s.is_empty()) {
                power.text_ru.clone_from(effect);
            }
        }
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
            powers: HashMap::new(),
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
pub(crate) fn chinese_names(build: u32) -> Result<HashMap<String, String>, Failure> {
    let path = cache_folder().map(|d| d.join(format!("tc-zh-{build}.json")));
    if let Some(map) = read_cache(path.as_deref()) {
        return Ok(map);
    }
    let cards = load_cards(&agent(), &build.to_string(), "zhCN")?;
    let mut names = HashMap::new();
    for c in cards {
        if c.id.ends_with("_G") || c.id.starts_with("TB_BaconUps_") {
            continue;
        }
        if (c.is_battlegrounds_pool_minion
            || c.kind.as_deref() == Some("BATTLEGROUND_SPELL")
            || c.id.contains("_Giant_")
            || c.id.contains("_PreMadeChamp_"))
            && let Some(name) = c.name
        {
            names.insert(name, c.id);
        }
    }
    write_cache(path.as_deref(), &names);
    Ok(names)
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
    let power_cards: HashMap<_, _> = cards.iter().filter_map(|c| Some((c.dbf_id?, c))).collect();
    let powers = cards
        .iter()
        .filter(|c| c.battlegrounds_hero && c.battlegrounds_skin_parent_id.is_none())
        .filter_map(|c| {
            let power = power_cards.get(&c.hero_power_dbf_id?)?;
            Some((
                c.id.clone(),
                HeroPowerInfo {
                    id: power.id.clone(),
                    cost: power.cost,
                    text_en: power.power_text(),
                    text_ru: String::new(),
                },
            ))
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
        powers,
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

    use super::*;

    #[test]
    fn catalogue_supplies_original_power_cost_and_skin_identity() {
        let mut table = catalogue(
            serde_json::from_str(
                r#"[
            {"id":"H","battlegroundsHero":true,"dbfId":1,"heroPowerDbfId":2},
            {"id":"P","dbfId":2,"cost":0,"type":"HERO_POWER","text":"[x]Gain <b>1</b> Gold."},
            {"id":"S","battlegroundsSkinParentId":1}
        ]"#,
            )
            .unwrap(),
        )
        .unwrap();
        table.attach_ru(
            serde_json::from_str(
                r#"[{"id":"P","type":"HERO_POWER","text":"Получите <b>1</b> золотой."}]"#,
            )
            .unwrap(),
        );
        let power = &table.powers[table.base_hero("S")];
        assert_eq!((power.id.as_str(), power.cost), ("P", Some(0)));
        assert_eq!(power.text_en, "Gain 1 Gold.");
        assert_eq!(power.text_ru, "Получите 1 золотой.");
    }

    #[test]
    fn bundled_power_text_only_fills_matching_builds_and_power_ids() {
        let mut a: Aliases = serde_json::from_str(r#"{"skins":{},"names":{},"powers":{"BG26_HERO_101":{"id":"BG26_HERO_101p","cost":0}}}"#).unwrap();
        a.complete_powers(258742);
        assert!(a.powers["BG26_HERO_101"].text_ru.is_empty());
        a.complete_powers(258741);
        assert!(a.powers["BG26_HERO_101"].text_ru.contains("пирата"));
        let power = a.powers.get_mut("BG26_HERO_101").unwrap();
        power.id = "OTHER".into();
        power.text_ru.clear();
        a.complete_powers(258741);
        assert!(a.powers["BG26_HERO_101"].text_ru.is_empty());
        a.powers.clear();
        a.complete_powers(258741);
        assert_eq!(a.powers.len(), 125);
        assert!(
            a.powers
                .values()
                .all(|p| !p.text_ru.is_empty() && !p.text_en.is_empty())
        );
    }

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
        for id in [
            "TB_BaconShop_HERO_59t",
            "TB_BaconShop_HERO_59t_SKIN_E",
            "TB_BaconShop_HERO_59_SKIN_Gt",
        ] {
            assert_eq!(old.base_hero(id), "TB_BaconShop_HERO_59");
        }
    }
}
