use crate::{hero_advice::HeroContext, stats_http::LivePatch};
use std::{collections::BTreeMap, sync::Arc};
use time::OffsetDateTime;

#[derive(Clone)]
pub(crate) struct Build {
    pub(crate) guide: Option<crate::tavern_compass::guides::Info>,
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
    pub(crate) fn has_race(&self, race: &str) -> bool {
        self.race == Some(race) || self.guide.as_ref().is_some_and(|g| g.races.contains(&race))
    }
    pub(crate) fn allowed(&self, lobby: &BTreeMap<String, bool>) -> bool {
        self.guide
            .as_ref()
            .is_none_or(|g| g.races.iter().all(|&r| lobby.get(r) != Some(&false)))
            && self.race.is_none_or(|race| lobby.get(race) != Some(&false))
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
    pub(crate) manacost: Option<Arc<crate::manacost::Archetypes>>,
    pub(crate) snapshot: Option<Arc<Builds>>,
    pub(crate) failure: Option<String>,
}
impl BuildsFeed {
    #[cfg(test)]
    pub(crate) fn sample(rows: Vec<Build>) -> Self {
        Self {
            snapshot: Some(Arc::new(Builds {
                rows,
                fetched_at: OffsetDateTime::UNIX_EPOCH,
                patch: LivePatch {
                    period_start: 0,
                    patch_version: "test".into(),
                },
            })),
            ..Default::default()
        }
    }
    pub(crate) fn snapshot(&self) -> Option<&Builds> {
        self.snapshot.as_deref()
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub(crate) fn status(&self) -> &str {
        if self.failure.is_some() && self.snapshot.is_some() {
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
            tr!("Сборки от TavernCompass", "Builds from TavernCompass")
        } else {
            tr!("Нет данных о сборках", "No build data")
        }
    }
}

pub(crate) fn tier_rank(tier: Option<&str>) -> usize {
    if let Some(t @ 0..=4) = tier.and_then(|t| t.strip_prefix('T')?.parse::<usize>().ok()) {
        return t;
    }
    ["S", "A", "B", "C", "D", "F"]
        .iter()
        .position(|&candidate| Some(candidate) == tier)
        .unwrap_or(6)
}
