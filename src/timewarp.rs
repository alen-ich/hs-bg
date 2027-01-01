use std::{
    collections::HashMap,
    sync::Arc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use ureq::Agent;

use crate::{
    hero_advice::HeroContext,
    planner::{Focus, Role},
    recruit::{RecruitCard, TimewarpShop},
    stats_http::{Failure, LivePatch, Refresh, agent, get_json, refresh_for_patch},
    tavern_compass::Report,
};

const SOURCE: &str = "hsreplay_battlegrounds_timewarped";
const PERIOD: &str = "CURRENT_BATTLEGROUNDS_PATCH";
const URL: &str = "https://api.kolodahearthstone.com/v1/battlegrounds/timewarped?mmr=ALL&period=CURRENT_BATTLEGROUNDS_PATCH&limit=500";
const MIN_SAMPLE: u32 = 100;

#[derive(Deserialize)]
struct Envelope {
    data: Vec<TimewarpStats>,
    meta: Meta,
}

#[derive(Deserialize)]
struct Meta {
    #[serde(default)]
    stale: bool,
    source_id: String,
    count: usize,
    fetched_at: String,
    upstream_at: Option<String>,
    period: String,
    mmr: String,
    stats_level: String,
}

#[derive(Deserialize)]
pub(crate) struct TimewarpStats {
    #[serde(skip)]
    community: bool,
    #[serde(skip)]
    stale: bool,
    card_id: Option<String>,
    timewarp: String,
    tier: Option<String>,
    avg_placement: Option<f64>,
    pick_rate: Option<f64>,
    games: Option<u32>,
    #[serde(default)]
    minion_types: Vec<String>,
}

impl TimewarpStats {
    pub(crate) fn community(avg: f64, games: u32) -> Self {
        Self {
            community: true,
            stale: false,
            card_id: None,
            timewarp: String::new(),
            tier: None,
            avg_placement: Some(avg),
            games: Some(games),
            pick_rate: None,
            minion_types: vec![],
        }
    }

    fn signal(&self) -> Option<f64> {
        let n = f64::from(self.games.filter(|&n| self.community || n >= MIN_SAMPLE)?);
        let weight = n / (n + 500.0);
        if let Some(avg) = self.avg_placement.filter(|v| (1.0..=8.0).contains(v)) {
            Some(1.0 + (4.5 - avg).clamp(-2.0, 2.0) * weight)
        } else {
            // Free statistics: popularity when offered, not evidence of win rate.
            self.pick_rate
                .filter(|v| (0.0..=100.0).contains(v))
                .map(|rate| 1.0 + (rate - 50.0) / 100.0 * weight)
        }
    }

    pub(crate) fn label(&self) -> String {
        let label = self.summary();
        if self.stale {
            format!("{} · {label}", tr!("Устарело", "Stale"))
        } else {
            label
        }
    }

    fn summary(&self) -> String {
        let sample = self
            .games
            .map_or_else(|| "n=?".into(), |n| format!("n={n}"));
        if let Some(avg) = self.avg_placement.filter(|v| (1.0..=8.0).contains(v)) {
            tf!(
                "{}  ·  ср. {:.2}  ·  {}",
                "{}  ·  avg. {:.2}  ·  {}",
                if self.community {
                    "TavernCompass"
                } else {
                    self.tier.as_deref().unwrap_or("?")
                },
                avg,
                sample
            )
        } else if let Some(pick) = self.pick_rate.filter(|v| (0.0..=100.0).contains(v)) {
            tf!("Выбор {:.0}%  ·  {}", "Picked {:.0}%  ·  {}", pick, sample)
        } else {
            tr!("Нет статистики", "No stats").into()
        }
    }
}

pub(crate) struct TimewarpMeta {
    pub(crate) stale: bool,
    backup: Option<Arc<Report>>,
    patch: LivePatch,
    by_card: HashMap<(String, String), TimewarpStats>,
}

impl TimewarpMeta {
    fn parse(response: Envelope, patch: &LivePatch, now: OffsetDateTime) -> Result<Self, Failure> {
        let meta = response.meta;
        if meta.source_id != SOURCE
            || meta.period != PERIOD
            || meta.mmr != "ALL"
            || !matches!(meta.stats_level.as_str(), "premium" | "free")
            || meta.count != response.data.len()
            || meta.count == 0
        {
            return Err("Invalid Timewarp statistics envelope".into());
        }
        let fetched = OffsetDateTime::parse(&meta.fetched_at, &Rfc3339)?;
        let upstream = meta
            .upstream_at
            .as_deref()
            .map(|v| OffsetDateTime::parse(v, &Rfc3339))
            .transpose()?
            .unwrap_or(fetched);
        if !patch.includes(fetched, now) || !patch.includes(upstream, now) {
            return Err("Timewarp statistics are outside the current patch".into());
        }
        let mut by_card = HashMap::new();
        for mut row in response.data {
            row.stale = meta.stale;
            if let Some(id) = row.card_id.as_ref().filter(|id| !id.is_empty())
                && matches!(row.timewarp.as_str(), "minor" | "major")
                && by_card
                    .insert((id.clone(), row.timewarp.clone()), row)
                    .is_some()
            {
                return Err("Duplicate Timewarp statistic".into());
            }
        }
        if by_card.is_empty() {
            return Err("No Timewarp cards available".into());
        }
        Ok(Self {
            stale: meta.stale,
            backup: None,
            patch: patch.clone(),
            by_card,
        })
    }

    fn stats(&self, card: &RecruitCard, visit: Option<u32>) -> Option<&TimewarpStats> {
        let id = card.card_id.as_ref()?;
        if let Some(row) = self.backup.as_ref().and_then(|r| r.timewarp.get(id)) {
            return Some(row);
        }
        // The entity's tier identifies the kind of shop even for nonstandard hero visits.
        let stage = match card.tavern_tier {
            Some(3) => "minor",
            Some(5) => "major",
            _ => match visit {
                Some(1) => "minor",
                Some(2) => "major",
                _ => "",
            },
        };
        self.by_card.get(&(id.clone(), stage.into())).or_else(|| {
            // Some offers have no TECH_LEVEL. A unique exact card ID is stronger
            // evidence than an assumed visit number (heroes can alter visits).
            let mut matches = self.by_card.iter().filter(|((key, _), _)| key == id);
            let (_, row) = matches.next()?;
            matches.next().is_none().then_some(row)
        })
    }
}

fn fetch(http: &Agent, patch: &LivePatch) -> Result<TimewarpMeta, Failure> {
    TimewarpMeta::parse(get_json(http, URL)?, patch, OffsetDateTime::now_utc())
}

#[derive(Default)]
pub(crate) struct TimewarpFeed {
    current: Option<TimewarpMeta>,
    pending: Option<Receiver<Refresh<TimewarpMeta>>>,
    last_attempt: Option<Instant>,
}

impl TimewarpFeed {
    pub(crate) fn set_backup(&mut self, report: Option<&Arc<Report>>) {
        if let Some(meta) = &mut self.current {
            meta.backup = report
                .filter(|r| meta.stale && r.patch == meta.patch)
                .cloned();
        }
    }

    pub(crate) fn poll(&mut self) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(refresh) => {
                    if refresh
                        .patch
                        .as_ref()
                        .is_some_and(|p| self.current.as_ref().is_some_and(|m| &m.patch != p))
                    {
                        self.current = None;
                    }
                    match refresh.data {
                        Ok(meta) => self.current = Some(meta),
                        Err(error) => log_error!("Timewarp stats refresh failed: {error}"),
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        let now = Instant::now();
        if self
            .last_attempt
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(600))
        {
            return;
        }
        self.last_attempt = Some(now);
        let (tx, rx) = mpsc::channel();
        if thread::Builder::new()
            .name("timewarp-meta".into())
            .spawn(move || {
                let http = agent();
                let _ = tx.send(refresh_for_patch(&http, |patch| fetch(&http, patch)));
            })
            .is_ok()
        {
            self.pending = Some(rx);
        }
    }

    pub(crate) fn current(&self, patch: Option<&LivePatch>) -> Option<&TimewarpMeta> {
        self.current
            .as_ref()
            .filter(|m| patch.is_none_or(|p| p == &m.patch))
    }
}

pub(crate) struct Candidate<'a> {
    pub(crate) card: &'a RecruitCard,
    pub(crate) stats: Option<&'a TimewarpStats>,
    pub(crate) score: Option<f64>,
    pub(crate) reason: Vec<&'static str>,
}

pub(crate) fn candidates<'a>(
    shop: &'a TimewarpShop,
    meta: Option<&'a TimewarpMeta>,
    hero: Option<&HeroContext<'_>>,
    focus: &Focus,
) -> Vec<Candidate<'a>> {
    let hero = hero.filter(|_| !focus.active());
    let mut result: Vec<_> = shop
        .offers
        .iter()
        .map(|card| {
            let stats = meta.and_then(|m| m.stats(card, shop.visit));
            let mut score = stats.and_then(TimewarpStats::signal);
            let mut reason = vec![];
            if let Some(context) = &shop.context {
                let mut races: Vec<_> = card.race.iter().map(String::as_str).collect();
                if let Some(stats) = stats {
                    races.extend(stats.minion_types.iter().map(String::as_str));
                }
                let matches = context
                    .board
                    .iter()
                    .filter(|b| b.race.as_deref().is_some_and(|r| races.contains(&r)))
                    .count();
                let is_minion = card.attack.is_some() && card.health.is_some() && !card.spell;
                let mut role = focus.role(card);
                if role == Role::Other && races.iter().any(|r| focus.matches_race(r)) {
                    role = Role::Tribe;
                }
                if is_minion && role != Role::Other {
                    let (bonus, why) = match role {
                        Role::MissingCore | Role::Core => (2., tr!("Основа сборки", "Build core")),
                        Role::Support => (1.2, tr!("Поддержка сборки", "Build support")),
                        _ => (0.65, tr!("Раса сборки", "Build type")),
                    };
                    *score.get_or_insert(0.35) += bonus;
                    reason.push(why);
                }
                if is_minion && score.is_none() && context.board.len() < 7 && !focus.established {
                    let stats = card
                        .attack
                        .unwrap_or_default()
                        .max(0)
                        .saturating_add(card.health.unwrap_or_default().max(0));
                    if stats > 0 {
                        score = Some(0.15 + (f64::from(stats) / 40.0).min(0.5));
                        reason.push(tr!("Учтены только характеристики", "Stats only"));
                    }
                }
                if is_minion && let Some(triple) = card.triple_id {
                    let copies = context
                        .board
                        .iter()
                        .filter(|c| c.triple_id == Some(triple))
                        .count()
                        + context
                            .hand_triples
                            .iter()
                            .filter(|&&id| id == triple)
                            .count();
                    if copies >= 2 {
                        *score.get_or_insert(0.35) += 1.2;
                        reason.push(tr!("Возможен триплет", "Possible triple"));
                    }
                }
                if is_minion
                    && matches >= 2
                    && !focus.menagerie
                    && (!focus.active() || role != Role::Other)
                {
                    *score.get_or_insert(0.35) += 0.15 * matches.min(4) as f64;
                    reason.push(tr!("Совпадение расы со столом", "Board type match"));
                }
                if is_minion && let Some(hero) = hero {
                    let mut best = hero.minion_bonus(card, context);
                    for race in races {
                        let mut candidate = card.clone();
                        candidate.race = Some(race.into());
                        let adjustment = hero.minion_bonus(&candidate, context);
                        if adjustment.0 > best.0 {
                            best = adjustment;
                        }
                    }
                    if let Some(why) = best.1 {
                        *score.get_or_insert(0.35) += 0.4 * best.0;
                        reason.push(why);
                    }
                }
                // The catalogue confirms these spells grant a Вторая сила героя.
                // Only score narrow, verified synergies; never apply Tavern spell rules.
                if let Some(id) = card
                    .card_id
                    .as_deref()
                    .filter(|id| id.starts_with("BG34_HeroPowerSpell_"))
                {
                    reason.push(tr!("Вторая сила героя", "Second Hero Power"));
                    match id {
                        "BG34_HeroPowerSpell_016" => {
                            let murlocs = context
                                .board
                                .iter()
                                .filter(|c| c.race.as_deref() == Some("MURLOC"))
                                .count();
                            if murlocs >= 2 {
                                *score.get_or_insert(0.35) += 0.15 * murlocs.min(4) as f64;
                                reason.push(tr!("На столе есть мурлоки", "Murlocs on board"));
                            }
                            if let Some(hero) = hero {
                                let probe = RecruitCard {
                                    race: Some("MURLOC".into()),
                                    ..Default::default()
                                };
                                let (bonus, why) = hero.minion_bonus(&probe, context);
                                if let Some(why) = why {
                                    *score.get_or_insert(0.35) += 0.3 * bonus;
                                    reason.push(why);
                                }
                            }
                        }
                        "BG34_HeroPowerSpell_012" => {
                            let mut counts = HashMap::new();
                            for triple in context
                                .board
                                .iter()
                                .filter_map(|c| c.triple_id)
                                .chain(context.hand_triples.iter().copied())
                            {
                                *counts.entry(triple).or_insert(0u32) += 1;
                            }
                            if counts.values().any(|&n| n == 2) {
                                *score.get_or_insert(0.35) += 0.8;
                                reason.push(tr!(
                                    "Есть пара для «Трёх желаний»",
                                    "Pair for Three Wishes"
                                ));
                            }
                        }
                        "BG34_HeroPowerSpell_006"
                            if context.board.iter().any(|c| {
                                !c.combat.divine_shield && c.attack.unwrap_or_default() >= 8
                            }) =>
                        {
                            *score.get_or_insert(0.35) += 0.3;
                            reason.push(tr!(
                                "Хорошая цель для божественного щита",
                                "Good Divine Shield target"
                            ));
                        }
                        _ => {}
                    }
                }
            }
            Candidate {
                card,
                stats,
                score,
                reason,
            }
        })
        .collect();
    result.sort_by(|a, b| {
        b.score
            .unwrap_or(f64::NEG_INFINITY)
            .total_cmp(&a.score.unwrap_or(f64::NEG_INFINITY))
            .then_with(|| a.card.slot.cmp(&b.card.slot))
    });
    result
}

// Choose a feasible bundle, accounting for the opportunity cost of expensive cards.
// Scores are heuristic, not an estimate of win probability or card text effects.
pub(crate) fn best_bundle(candidates: &[Candidate<'_>], budget: Option<i32>) -> Vec<u32> {
    let Some(budget) = budget.filter(|n| *n >= 0) else {
        return vec![];
    };
    let known: Vec<_> = candidates
        .iter()
        .filter_map(|c| Some((c.card.slot, c.card.buy_cost.filter(|&n| n >= 0)?, c.score?)))
        .filter(|(_, cost, _)| *cost <= budget)
        .take(10)
        .collect();
    let mut best = (f64::NEG_INFINITY, 0, vec![]);
    for mask in 1usize..(1usize << known.len()) {
        let mut cost = 0i64;
        let mut score = 0.0;
        let mut slots = vec![];
        for (index, &(slot, price, value)) in known.iter().enumerate() {
            if mask & (1 << index) != 0 {
                cost += i64::from(price);
                score += value;
                slots.push(slot);
            }
        }
        if cost <= i64::from(budget) && (score > best.0 || (score == best.0 && cost > best.1)) {
            best = (score, cost, slots);
        }
    }
    best.2
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn current_patch_and_free_stats_validation() {
        let now = OffsetDateTime::parse("2026-12-28T00:00:00Z", &Rfc3339).unwrap();
        let patch = LivePatch {
            period_start: (now - time::Duration::days(10)).unix_timestamp() * 1000,
            patch_version: "test".into(),
        };
        let row = json!({"card_id":"A", "timewarp":"minor", "tier":null, "avg_placement":null, "pick_rate":75.0, "games":500, "minion_types":[]});
        let mut raw = json!({"data":[row],"meta":{"source_id":SOURCE,"count":1,"fetched_at":"2026-12-20T00:00:00Z","upstream_at":null,"period":PERIOD,"mmr":"ALL","stats_level":"free"}});
        let m =
            TimewarpMeta::parse(serde_json::from_value(raw.clone()).unwrap(), &patch, now).unwrap();
        assert!(
            m.stats(
                &RecruitCard {
                    card_id: Some("A".into()),
                    tavern_tier: Some(3),
                    ..Default::default()
                },
                None
            )
            .unwrap()
            .signal()
            .is_some()
        );
        raw["meta"]["fetched_at"] = json!("2026-12-10T00:00:00Z");
        assert!(TimewarpMeta::parse(serde_json::from_value(raw).unwrap(), &patch, now).is_err());
    }

    #[test]
    fn timewarp_reverts_when_manacost_recovers() {
        let now = OffsetDateTime::parse("2026-12-28T00:00:00Z", &Rfc3339).unwrap();
        let patch = LivePatch {
            period_start: (now.unix_timestamp() - 86400) * 1000,
            patch_version: "test".into(),
        };
        let report = Arc::new(Report {
            patch: patch.clone(),
            through: now.date(),
            heroes: Default::default(),
            minions: Default::default(),
            timewarp: HashMap::from([("A".into(), TimewarpStats::community(3.2, 27))]),
        });
        let card = RecruitCard {
            card_id: Some("A".into()),
            tavern_tier: Some(3),
            ..Default::default()
        };
        let mut feed = TimewarpFeed::default();
        for stale in [false, true, false] {
            let raw = json!({"data":[{"card_id":"A","timewarp":"minor","avg_placement":4.2,"games":500}],
              "meta":{"source_id":SOURCE,"count":1,"fetched_at":"2026-12-27T18:00:00Z","period":PERIOD,"mmr":"ALL","stats_level":"premium","stale":stale}});
            feed.current = Some(
                TimewarpMeta::parse(serde_json::from_value(raw).unwrap(), &patch, now).unwrap(),
            );
            feed.set_backup(Some(&report));
            let row = feed
                .current(Some(&patch))
                .unwrap()
                .stats(&card, None)
                .unwrap();
            assert_eq!(row.community, stale);
            assert_eq!(row.avg_placement, Some(if stale { 3.2 } else { 4.2 }));
            assert!(row.signal().is_some());
        }
    }

    #[test]
    fn hero_and_board_change_timewarp_ranking_without_inventing_spell_effects() {
        use crate::{hero_stats::HeroStats, recruit::RecruitSnapshot};
        let stats: HeroStats = serde_json::from_value(json!({
            "hero_id":"HERO", "dbf_id":116920, "name_en":"Test hero",
            "hero_power":{"id":"TB_BaconShop_HP_015"}
        }))
        .unwrap();
        let lobby = Default::default();
        let hero = HeroContext {
            stats: &stats,
            detail: None,
            power_id: Some("TB_BaconShop_HP_015"),
            lobby: &lobby,
        };
        let card = |slot, id: &str, race: &str| RecruitCard {
            slot,
            card_id: Some(id.into()),
            race: Some(race.into()),
            attack: Some(5),
            health: Some(5),
            buy_cost: Some(1),
            ..Default::default()
        };
        let mech = card(2, "MECH", "MECHANICAL");
        let murloc = card(1, "MURLOC", "MURLOC");
        let shop = TimewarpShop {
            chronum: Some(1),
            visit: Some(1),
            offers: vec![
                murloc.clone(),
                mech.clone(),
                RecruitCard {
                    slot: 3,
                    card_id: Some("UNKNOWN_SPELL".into()),
                    spell: true,
                    buy_cost: Some(1),
                    ..Default::default()
                },
            ],
            context: Some(RecruitSnapshot {
                turn: 6,
                tier: Some(3),
                gold: Some(1),
                effective_health: None,
                upgrade: None,
                roll_cost: None,
                hero_power: None,
                board: vec![mech.clone(), mech],
                shop: vec![],
                excavation_ready: false,
                actions: Default::default(),
                hand_triples: vec![],
            }),
        };
        let ranked = candidates(&shop, None, Some(&hero), &Focus::default());
        assert_eq!(ranked[0].card.slot, 2);
        assert!(ranked[0].reason.contains(&"Синергия с силой героя"));
        assert!(ranked[0].reason.contains(&"Совпадение расы со столом"));
        assert!(
            ranked
                .iter()
                .find(|c| c.card.slot == 3)
                .unwrap()
                .score
                .is_none()
        );
        assert_eq!(best_bundle(&ranked, shop.chronum), vec![2]);
        let mut shop = shop;
        shop.context.as_mut().unwrap().board = vec![murloc; 3];
        let plan = crate::planner::evaluate_offers(
            shop.context.as_ref().unwrap(),
            &[],
            None,
            Some(&shop.offers),
            |_| true,
            |_| "",
        );
        assert!(plan.pinned.is_none() && plan.position.is_none() && plan.pivot.is_none());
        let ranked = candidates(&shop, None, Some(&hero), &plan.focus);
        assert_eq!(best_bundle(&ranked, Some(2)), vec![1]);
        let other = ranked.iter().find(|c| c.card.slot == 2).unwrap();
        assert!(other.score.is_none() && !other.reason.contains(&"Синергия с силой героя"));
    }

    #[test]
    fn picks_affordable_bundle_and_ignores_unpriced_or_unknown_offers() {
        let cards: Vec<_> = [Some(2), Some(1), Some(1), Some(1), None]
            .into_iter()
            .enumerate()
            .map(|(i, cost)| RecruitCard {
                slot: i as u32 + 1,
                buy_cost: cost,
                ..Default::default()
            })
            .collect();
        let c: Vec<_> = cards
            .iter()
            .zip([Some(1.7), Some(1.2), Some(1.1), None, Some(9.0)])
            .map(|(card, score)| Candidate {
                card,
                stats: None,
                score,
                reason: vec![],
            })
            .collect();
        assert_eq!(best_bundle(&c, Some(2)), vec![2, 3]);
        assert_eq!(best_bundle(&c, Some(1)), vec![2]);
        assert!(best_bundle(&c, None).is_empty());
    }
}
