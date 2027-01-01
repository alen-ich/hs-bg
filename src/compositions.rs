use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::hero_advice::HeroContext;
use crate::stats_http::{Failure, LivePatch, Refresh, agent, get_json, refresh_for_patch};

const URL: &str = "https://api.kolodahearthstone.com/datasets/hsreplay_battlegrounds_comps";
const SOURCE: &str = "hsreplay_battlegrounds_comps";

#[derive(Deserialize)]
struct Dataset {
    source_id: String,
    state: Option<String>,
    fetched_at: String,
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    structured: Structured,
}

#[derive(Deserialize)]
struct Structured {
    #[serde(rename = "type")]
    kind: String,
    blocked: bool,
    comps: Vec<RawBuild>,
}

#[derive(Deserialize)]
struct RawBuild {
    name: Option<String>,
    title: Option<String>,
    strategy_title: Option<String>,
    description: Option<String>,
    tier: Option<String>,
    difficulty: Option<String>,
    #[serde(default)]
    main_cards: Vec<NamedCard>,
    #[serde(default)]
    core_cards: Vec<NamedCard>,
    #[serde(default)]
    additional_cards: Vec<NamedCard>,
    #[serde(default)]
    addon_cards: Vec<NamedCard>,
    #[serde(default)]
    when_to_commit_cards: Vec<NamedCard>,
    #[serde(default)]
    enabler_cards: Vec<NamedCard>,
}

#[derive(Deserialize)]
struct NamedCard {
    name: Option<String>,
    card_id: Option<String>,
}

pub(crate) struct Build {
    pub(crate) description: Option<String>,
    pub(crate) card_ids: BTreeMap<String, String>,
    pub(crate) title: String,
    pub(crate) tier: Option<String>,
    pub(crate) difficulty: Option<String>,
    pub(crate) race: Option<&'static str>,
    pub(crate) core: Vec<String>,
    pub(crate) synergy: Vec<String>,
    pub(crate) commit: Vec<String>,
}

impl Build {
    pub(crate) fn id(&self, name: &str) -> Option<&str> {
        self.card_ids.get(name).map(String::as_str)
    }
    pub(crate) fn matches_card(&self, key: &str, id: Option<&str>, name: &str) -> bool {
        match (self.id(key), id) {
            (Some(expected), Some(actual)) => {
                actual == expected
                    || actual.strip_suffix("_G") == Some(expected)
                    || (actual.starts_with("TB_BaconUps_") && key.eq_ignore_ascii_case(name))
            }
            _ => key.eq_ignore_ascii_case(name),
        }
    }
    pub(crate) fn has_core(&self, id: Option<&str>, name: &str) -> bool {
        self.core.iter().any(|key| self.matches_card(key, id, name))
    }
    pub(crate) fn allowed(&self, lobby: &BTreeMap<String, bool>) -> bool {
        self.race.is_none_or(|race| lobby.get(race) != Some(&false))
    }
}

pub(crate) fn ranked_builds<'a>(
    rows: &'a [Build],
    lobby: Option<&BTreeMap<String, bool>>,
    hero: Option<&HeroContext<'_>>,
) -> Vec<&'a Build> {
    let mut visible: Vec<_> = rows
        .iter()
        .filter(|build| lobby.is_none_or(|races| build.allowed(races)))
        .collect();
    if let Some(hero) = hero {
        let score = |build: &Build| {
            (6 - tier_rank(build.tier.as_deref())) as f64 * 0.65 + hero.build_bonus(build)
        };
        visible.sort_by(|a, b| {
            hero.power_fit(b)
                .is_some()
                .cmp(&hero.power_fit(a).is_some())
                .then_with(|| score(b).total_cmp(&score(a)))
                .then_with(|| tier_rank(a.tier.as_deref()).cmp(&tier_rank(b.tier.as_deref())))
                .then_with(|| a.title.cmp(&b.title))
        });
    }
    visible
}

pub(crate) struct Builds {
    pub(crate) rows: Vec<Build>,
    pub(crate) fetched_at: OffsetDateTime,
    pub(crate) patch: LivePatch,
}

#[derive(Default)]
pub(crate) struct BuildsFeed {
    snapshot: Option<Builds>,
    pending: Option<Receiver<Refresh<Builds>>>,
    last_attempt: Option<Instant>,
    failure: Option<String>,
}

impl BuildsFeed {
    pub(crate) fn poll(&mut self) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(refresh) => self.apply_refresh(refresh),
                Err(TryRecvError::Disconnected) => self.failure = Some("Refresh stopped".into()),
                Err(TryRecvError::Empty) => return,
            }
            self.pending = None;
        }
        if self
            .last_attempt
            .is_some_and(|last| last.elapsed() < Duration::from_secs(600))
        {
            return;
        }
        self.last_attempt = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        match thread::Builder::new()
            .name("composition-stats".into())
            .spawn(move || {
                let http = agent();
                let _ = tx.send(refresh_for_patch(&http, |patch| fetch(&http, patch)));
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(error) => self.failure = Some(error.to_string()),
        }
    }

    #[cfg(test)]
    pub(crate) fn sample(rows: Vec<Build>) -> Self {
        Self {
            snapshot: Some(Builds {
                rows,
                fetched_at: OffsetDateTime::UNIX_EPOCH,
                patch: LivePatch {
                    period_start: 0,
                    patch_version: "test".into(),
                },
            }),
            ..Default::default()
        }
    }
    pub(crate) fn snapshot(&self) -> Option<&Builds> {
        self.snapshot.as_ref()
    }

    fn apply_refresh(&mut self, refresh: Refresh<Builds>) {
        if let Some(patch) = &refresh.patch
            && self
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| &snapshot.patch != patch)
        {
            self.snapshot = None;
        }
        match refresh.data {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.failure = None;
            }
            Err(error) => {
                log_error!("Build statistics refresh failed: {error}");
                self.failure = Some(error.to_string());
            }
        }
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub(crate) fn status(&self) -> &str {
        if self.pending.is_some() {
            tr!("Обновляем сборки…", "Updating builds…")
        } else if self.failure.is_some() && self.snapshot.is_some() {
            tr!(
                "Не удалось обновить сборки. Показаны последние проверенные данные.",
                "Could not update builds. Showing the last verified data."
            )
        } else if self.failure.is_some() {
            tr!(
                "Сборки недоступны. Не удалось проверить источник или патч.",
                "Builds unavailable. Could not verify the source or patch."
            )
        } else if self.snapshot().is_some() {
            tr!(
                "Сборки от Manacost / HSReplay",
                "Builds from Manacost / HSReplay"
            )
        } else {
            tr!("Нет данных о сборках", "No build data")
        }
    }
}

fn fetch(agent: &ureq::Agent, patch: &LivePatch) -> Result<Builds, Failure> {
    let dataset: Dataset = get_json(agent, URL)?;
    validated(dataset, patch, OffsetDateTime::now_utc())
}

fn validated(dataset: Dataset, patch: &LivePatch, now: OffsetDateTime) -> Result<Builds, Failure> {
    let fetched_at = OffsetDateTime::parse(&dataset.fetched_at, &Rfc3339)?;
    if dataset.source_id != SOURCE
        || dataset.state.as_deref().is_some_and(|state| state != "ok")
        || dataset.data.structured.kind != "bg_comps"
        || dataset.data.structured.blocked
    {
        return Err("Invalid or blocked Manacost composition snapshot".into());
    }
    if !patch.includes(fetched_at, now) {
        return Err("Composition snapshot is outside the current patch".into());
    }
    let mut rows: Vec<_> = dataset
        .data
        .structured
        .comps
        .into_iter()
        .filter_map(|raw| {
            let title = raw
                .title
                .or(raw.strategy_title)
                .or_else(|| raw.name.clone())?;
            let card_ids = raw
                .main_cards
                .iter()
                .chain(&raw.core_cards)
                .chain(&raw.additional_cards)
                .chain(&raw.addon_cards)
                .chain(&raw.enabler_cards)
                .chain(&raw.when_to_commit_cards)
                .filter_map(|c| {
                    Some((
                        c.name.clone()?,
                        c.card_id.clone().filter(|id| crate::art::valid(id))?,
                    ))
                })
                .collect();
            let core = names(raw.main_cards.into_iter().chain(raw.core_cards));
            if title.trim().is_empty() || core.is_empty() {
                return None;
            }
            Some(Build {
                description: raw.description.filter(|s| !s.trim().is_empty()),
                card_ids,
                title,
                tier: raw.tier,
                difficulty: raw.difficulty,
                race: raw.name.as_deref().and_then(family_race),
                core,
                synergy: names(
                    raw.additional_cards
                        .into_iter()
                        .chain(raw.addon_cards)
                        .chain(raw.enabler_cards),
                ),
                commit: names(raw.when_to_commit_cards.into_iter()),
            })
        })
        .collect();
    if rows.is_empty() {
        return Err("Composition snapshot has no usable rows".into());
    }
    rows.sort_by(|a, b| {
        tier_rank(a.tier.as_deref())
            .cmp(&tier_rank(b.tier.as_deref()))
            .then(a.title.cmp(&b.title))
    });
    rows.dedup_by(|a, b| a.title == b.title);
    Ok(Builds {
        rows,
        fetched_at,
        patch: patch.clone(),
    })
}

fn names(cards: impl Iterator<Item = NamedCard>) -> Vec<String> {
    let mut names = Vec::new();
    for name in cards
        .filter_map(|card| card.name)
        .filter(|name| !name.trim().is_empty())
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn tier_rank(tier: Option<&str>) -> usize {
    ["S", "A", "B", "C", "D", "F"]
        .iter()
        .position(|&candidate| Some(candidate) == tier)
        .unwrap_or(6)
}

fn family_race(family: &str) -> Option<&'static str> {
    crate::tribes::TRIBES.iter().find_map(|&(key, label)| {
        (family.eq_ignore_ascii_case(label) || family.eq_ignore_ascii_case(key)).then_some(key)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_old_current_patch_data_and_filters_only_confirmed_absent_races() {
        let raw = r#"{"source_id":"hsreplay_battlegrounds_comps","fetched_at":"2026-12-28T10:00:00Z","data":{"structured":{"type":"bg_comps","blocked":false,"comps":[{"name":"Mechs","title":"Magnetics","tier":"S","main_cards":[{"name":"Core"}],"additional_cards":[{"name":"Synergy"}]},{"name":"Mixed","title":"Mixed","tier":"A","main_cards":[{"name":"Other"}]}]}}}"#;
        let at = OffsetDateTime::parse("2026-12-28T10:00:00Z", &Rfc3339).unwrap();
        let patch = LivePatch {
            period_start: (at - time::Duration::hours(2)).unix_timestamp() * 1000,
            patch_version: "37.2.2".into(),
        };
        let snapshot = validated(serde_json::from_str(raw).unwrap(), &patch, at).unwrap();
        assert_eq!(snapshot.rows[0].core, ["Core"]);
        assert!(snapshot.rows[0].allowed(&BTreeMap::new()));
        let unavailable = BTreeMap::from([("MECHANICAL".into(), false)]);
        assert!(!snapshot.rows[0].allowed(&unavailable));
        assert!(snapshot.rows[1].allowed(&unavailable));
        assert!(
            validated(
                serde_json::from_str(raw).unwrap(),
                &patch,
                at + time::Duration::days(14)
            )
            .is_ok()
        );
        let mut next = patch.clone();
        next.period_start = (at + time::Duration::days(1)).unix_timestamp() * 1000;
        assert!(
            validated(
                serde_json::from_str(raw).unwrap(),
                &next,
                at + time::Duration::days(14)
            )
            .is_err()
        );
        let mut feed = BuildsFeed {
            snapshot: Some(snapshot),
            ..BuildsFeed::default()
        };
        feed.apply_refresh(Refresh {
            patch: Some(patch),
            data: Err("offline".into()),
        });
        assert!(feed.snapshot().is_some());
        feed.apply_refresh(Refresh {
            patch: Some(next),
            data: Err("offline".into()),
        });
        assert!(feed.snapshot().is_none());
    }

    #[test]
    fn accepts_observed_manacost_envelope_without_state_and_rejects_blocked_or_wrong_source() {
        // Reduced from the public response observed on 2026-12-28.
        let raw = serde_json::json!({
            "source_id": SOURCE,
            "fetched_at": "2026-12-28T06:00:04.203280+00:00",
            "data": {"structured": {"type": "bg_comps", "blocked": false, "comps": [
                {"name": "Demons", "title": "Demons - Spells/Shop Buff", "tier": "S", "difficulty": "Easy",
                 "main_cards": [{"card_id":"BG37_006","name":"Nonchalant Napper"},{"card_id":"BG35_883","name":"Balinda Stonehearth"}],
                 "core_cards": [{"card_id":"BG37_006","name":"Nonchalant Napper"},{"card_id":"BG35_883","name":"Balinda Stonehearth"}],
                 "additional_cards": [], "addon_cards": []},
                {"name": "Eclectic Lightfang", "title": "Eclectic Lightfang", "tier": "B", "core_cards": [{"name":"Eclectic Musician"}]},
                {"name": "Aberrations", "title": "Aberrations - Ooze", "tier": "A", "core_cards": [{"name":"Ominous Ooze"}]}
            ]}},
            "publication": {"schema_version": 1, "source_id": SOURCE, "mode": "stable", "channel": "stable"}
        });
        let now = OffsetDateTime::parse("2026-12-28T12:00:00Z", &Rfc3339).unwrap();
        let patch = LivePatch {
            period_start: 1796930400000,
            patch_version: "37.2.2".into(),
        };
        let parse = |value| validated(serde_json::from_value(value).unwrap(), &patch, now);
        let builds = parse(raw.clone()).unwrap();
        assert_eq!(builds.rows.len(), 3);
        assert_eq!(builds.rows[0].id("Nonchalant Napper"), Some("BG37_006"));
        assert!(builds.rows[0].has_core(Some("BG35_883"), "Другой язык"));
        assert!(!builds.rows[0].has_core(Some("AV_284"), "Balinda Stonehearth"));
        assert!(builds.rows[1].has_core(None, "Ominous Ooze"));
        assert_eq!(
            builds.rows[0].core,
            ["Nonchalant Napper", "Balinda Stonehearth"]
        );
        assert_eq!(builds.rows[1].race, Some("ABERRATION"));
        assert_eq!(builds.rows[2].race, None);
        let mut blocked = raw.clone();
        blocked["data"]["structured"]["blocked"] = true.into();
        assert!(parse(blocked).is_err());
        let mut wrong_source = raw.clone();
        wrong_source["source_id"] = "another_dataset".into();
        assert!(parse(wrong_source).is_err());
        let mut error_state = raw;
        error_state["state"] = "error".into();
        assert!(parse(error_state).is_err());
    }

    #[test]
    #[ignore = "requires the public Manacost and HSReplay APIs"]
    fn verifies_live_compositions() -> Result<(), Failure> {
        let http = agent();
        let patch = LivePatch::fetch(&http)?;
        let builds = fetch(&http, &patch)?;
        println!(
            "{} builds for patch {} (fetched {})",
            builds.rows.len(),
            patch.patch_version,
            builds.fetched_at
        );
        for build in builds.rows {
            println!(
                "{} - {}: {}",
                build.tier.as_deref().unwrap_or("-"),
                build.title,
                build.core.join(", ")
            );
        }
        Ok(())
    }
}
