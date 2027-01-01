use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use ureq::Agent;

use crate::{
    recruit::RecruitCard,
    stats_http::{
        CLOCK_TOLERANCE, Failure, LivePatch, Refresh, agent, get_json, refresh_for_patch,
    },
    tavern_compass::Report,
};

const SOURCE: &str = "hsreplay_battlegrounds_minion_stats";
const PERIOD: &str = "CURRENT_BATTLEGROUNDS_PATCH";
const MMR: &str = "ALL";
const SLICES_URL: &str = "https://api.kolodahearthstone.com/v1/battlegrounds/minions/stats/slices";
const STATS_URL: &str = "https://api.kolodahearthstone.com/v1/battlegrounds/minions/stats?mmr=ALL&period=CURRENT_BATTLEGROUNDS_PATCH&limit=500";
const REFRESH_INTERVAL: Duration = Duration::from_secs(10 * 60);
const MIN_SAMPLE: u32 = 100;

#[derive(Clone, Copy)]
enum Source {
    Manacost,
    Stale,
    Compass,
}

#[derive(Clone, Copy)]
pub(crate) struct MinionSignal {
    source: Source,
    pub(crate) impact: f64,
    pub(crate) games: u32,
    comparison_games: u32,
}

impl MinionSignal {
    pub(crate) fn community(impact: f64, games: u32, comparison_games: u32) -> Self {
        Self {
            impact,
            games,
            comparison_games,
            source: Source::Compass,
        }
    }

    pub(crate) fn label(self) -> String {
        let source = match self.source {
            Source::Compass => "TavernCompass Δ",
            Source::Stale => tr!("Manacost (устар.)", "Manacost (stale)"),
            Source::Manacost => tr!("Влияние", "Impact"),
        };
        format!("{source} {:+.2} · n={}", self.impact, self.games)
    }

    pub(crate) fn weight(self) -> f64 {
        let sample = f64::from(self.games.min(self.comparison_games));
        // Aggregate impact is an observational signal. Keep it weaker than a triple.
        (self.impact * 4.0).clamp(-1.25, 1.25) * sample / (sample + 500.0)
    }
}

pub(crate) struct MinionMeta {
    pub(crate) stale: bool,
    backup: Option<Arc<Report>>,
    pub(crate) as_of: OffsetDateTime,
    pub(crate) patch: LivePatch,
    by_card: HashMap<String, (u8, MinionSignal)>,
}

impl MinionMeta {
    pub(crate) fn source_label(&self) -> String {
        if let Some(report) = &self.backup {
            format!(
                "TavernCompass · {}  /  Manacost · {}",
                report.through,
                self.as_of.date()
            )
        } else {
            format!("Manacost · {}", self.as_of)
        }
    }

    pub(crate) fn signal(&self, card: &RecruitCard) -> Option<MinionSignal> {
        let id = card.card_id.as_deref()?;
        let (tier, signal) = self
            .backup
            .as_ref()
            .and_then(|r| r.minions.get(id))
            .or_else(|| self.by_card.get(id))?;
        card.tavern_tier
            .is_none_or(|actual| actual == *tier)
            .then_some(*signal)
    }
}

#[derive(Default)]
enum FeedState {
    #[default]
    Unavailable,
    PreviousPatch,
    Ready(MinionMeta),
}

#[derive(Default)]
pub(crate) struct MinionMetaFeed {
    state: FeedState,
    pending: Option<Receiver<Refresh<FeedState>>>,
    last_attempt: Option<Instant>,
}

impl MinionMetaFeed {
    pub(crate) fn set_backup(&mut self, report: Option<&Arc<Report>>) {
        if let FeedState::Ready(meta) = &mut self.state {
            meta.backup = report
                .filter(|r| meta.stale && r.patch == meta.patch)
                .cloned();
        }
    }

    pub(crate) fn poll(&mut self) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(refresh) => self.apply_refresh(refresh),
                Err(TryRecvError::Disconnected) => {}
                Err(TryRecvError::Empty) => return,
            }
            self.pending = None;
        }
        let now = Instant::now();
        if self
            .last_attempt
            .is_some_and(|last| now.duration_since(last) < REFRESH_INTERVAL)
        {
            return;
        }
        self.last_attempt = Some(now);
        let (sender, receiver) = mpsc::channel();
        match thread::Builder::new()
            .name("minion-meta".into())
            .spawn(move || {
                let http = agent();
                let _ = sender.send(refresh_for_patch(&http, |patch| fetch(&http, patch)));
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => log_error!("Could not start minion meta refresh: {error}"),
        }
    }

    pub(crate) fn current(&self) -> Option<&MinionMeta> {
        match &self.state {
            FeedState::Ready(meta) => Some(meta),
            _ => None,
        }
    }

    pub(crate) fn unavailable_message(&self) -> String {
        match &self.state {
            FeedState::Ready(_) => {
                tr!("Данные Manacost доступны", "Manacost data available").into()
            }
            FeedState::PreviousPatch => tr!(
                "Данные Manacost относятся к прошлому патчу",
                "Manacost data is from the previous patch"
            )
            .into(),
            FeedState::Unavailable if self.pending.is_some() => {
                tr!("Загружаем статистику существ…", "Loading minion stats…").into()
            }
            FeedState::Unavailable => {
                tr!("Статистика существ недоступна", "Minion stats unavailable").into()
            }
        }
    }

    fn apply_refresh(&mut self, refresh: Refresh<FeedState>) {
        if let Some(patch) = &refresh.patch
            && self.current().is_some_and(|meta| &meta.patch != patch)
        {
            self.state = FeedState::PreviousPatch;
        }
        match refresh.data {
            Ok(FeedState::Ready(meta)) => self.state = FeedState::Ready(meta),
            Ok(state) if self.current().is_none() => self.state = state,
            Ok(_) => {}
            Err(error) => log_error!("Minion meta refresh failed: {error}"),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: Vec<T>,
    meta: ResponseMeta,
}

#[derive(Deserialize)]
struct ResponseMeta {
    #[serde(default)]
    stale: bool,
    source_id: String,
    count: usize,
    fetched_at: String,
}

impl<T> Envelope<T> {
    fn complete(&self) -> bool {
        self.meta.source_id == SOURCE && self.data.len() == self.meta.count && !self.data.is_empty()
    }
}

#[derive(Deserialize)]
struct Slice {
    #[serde(default)]
    stale: bool,
    mmr_percentile: String,
    time_range: String,
    list_as_of: Option<String>,
    fetched_at: String,
    minions_total: usize,
}

impl Slice {
    fn stamps(&self) -> Result<(OffsetDateTime, OffsetDateTime), Failure> {
        let as_of = self
            .list_as_of
            .as_deref()
            .ok_or("Missing upstream minion data time")?;
        Ok((
            OffsetDateTime::parse(as_of, &Rfc3339)?,
            OffsetDateTime::parse(&self.fetched_at, &Rfc3339)?,
        ))
    }
}

#[derive(Deserialize)]
struct Row {
    card_id: Option<String>,
    tavern_tier: Option<u8>,
    normal: Option<NormalStats>,
}

#[derive(Deserialize)]
struct NormalStats {
    impact: Option<f64>,
    games_with_minion: Option<u32>,
    games_without_minion: Option<u32>,
}

fn fetch(agent: &Agent, patch: &LivePatch) -> Result<FeedState, Failure> {
    let slices: Envelope<Slice> = get_json(agent, SLICES_URL)?;
    let slice = current_slice(&slices)?;
    let stats = get_json(agent, STATS_URL)?;
    verified_meta(slice, patch, stats, OffsetDateTime::now_utc())
}

fn current_slice(envelope: &Envelope<Slice>) -> Result<&Slice, Failure> {
    if !envelope.complete() {
        return Err("Invalid Manacost minion slice catalogue".into());
    }
    // The envelope can be stale because of a different MMR slice. Check the selected row.
    envelope
        .data
        .iter()
        .find(|slice| slice.time_range == PERIOD && slice.mmr_percentile == MMR)
        .ok_or_else(|| "No current-patch, all-MMR minion slice".into())
}

fn verified_meta(
    slice: &Slice,
    patch: &LivePatch,
    stats: Envelope<Row>,
    now: OffsetDateTime,
) -> Result<FeedState, Failure> {
    let (as_of, fetched_at) = slice.stamps()?;
    let patch_start = patch.start(now)?;
    if as_of < patch_start {
        return Ok(FeedState::PreviousPatch);
    }
    if as_of > now + CLOCK_TOLERANCE
        || fetched_at > now + CLOCK_TOLERANCE
        || as_of > fetched_at + CLOCK_TOLERANCE
        || !stats.complete()
        || stats.meta.count != slice.minions_total
        || OffsetDateTime::parse(&stats.meta.fetched_at, &Rfc3339)? != fetched_at
    {
        return Err("Minion statistics and current-patch snapshot do not match".into());
    }

    let stale = slice.stale || stats.meta.stale;
    let mut seen = HashSet::new();
    let mut by_card = HashMap::new();
    for row in stats.data {
        let Some(id) = row.card_id.filter(|id| !id.is_empty()) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            return Err("Duplicate minion CardID in Manacost snapshot".into());
        }
        let Some(tier) = row.tavern_tier.filter(|tier| (1..=7).contains(tier)) else {
            continue;
        };
        if let Some(normal) = row.normal
            && let (Some(impact), Some(games), Some(comparison_games)) = (
                normal.impact,
                normal.games_with_minion,
                normal.games_without_minion,
            )
            && (-7.0..=7.0).contains(&impact)
            && games.min(comparison_games) >= MIN_SAMPLE
        {
            by_card.insert(
                id,
                (
                    tier,
                    MinionSignal {
                        source: if stale {
                            Source::Stale
                        } else {
                            Source::Manacost
                        },
                        impact,
                        games,
                        comparison_games,
                    },
                ),
            );
        }
    }
    if by_card.is_empty() {
        return Err("Manacost snapshot has no usable minion samples".into());
    }
    Ok(FeedState::Ready(MinionMeta {
        stale,
        backup: None,
        as_of,
        patch: patch.clone(),
        by_card,
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        purchase::{PurchaseHint, recommend},
        recruit::RecruitSnapshot,
    };

    fn timestamp(value: &str) -> OffsetDateTime {
        OffsetDateTime::parse(value, &Rfc3339).unwrap()
    }

    fn slice() -> Slice {
        Slice {
            stale: false,
            mmr_percentile: MMR.into(),
            time_range: PERIOD.into(),
            list_as_of: Some("2026-12-27T14:00:00Z".into()),
            fetched_at: "2026-12-27T15:20:00Z".into(),
            minions_total: 3,
        }
    }

    fn patch(start: &str) -> LivePatch {
        LivePatch {
            patch_version: "37.2.2".into(),
            period_start: timestamp(start).unix_timestamp() * 1_000,
        }
    }

    fn stats() -> Envelope<Row> {
        serde_json::from_value(json!({
            "data": [
                {"card_id": "BASE", "tavern_tier": 2, "normal": {"impact": -0.25, "games_with_minion": 3000, "games_without_minion": 10000}},
                {"card_id": "META", "tavern_tier": 2, "normal": {"impact": 0.31, "games_with_minion": 3000, "games_without_minion": 10000}},
                {"card_id": "THIN", "tavern_tier": 2, "normal": {"impact": 0.9, "games_with_minion": 40, "games_without_minion": 10000}}
            ],
            "meta": {"source_id": SOURCE, "count": 3, "stale": false, "fetched_at": "2026-12-27T15:20:00Z"}
        })).unwrap()
    }

    #[test]
    fn accepts_old_current_patch_data_and_rejects_previous_patch_and_mismatched_metadata() {
        let old = verified_meta(
            &slice(),
            &patch("2026-12-10T20:00:00Z"),
            stats(),
            timestamp("2026-12-29T13:00:00Z"),
        )
        .unwrap();
        assert!(matches!(old, FeedState::Ready(_)));

        let now = timestamp("2026-12-28T00:00:00Z");
        let previous =
            verified_meta(&slice(), &patch("2026-12-27T14:30:00Z"), stats(), now).unwrap();
        assert!(matches!(previous, FeedState::PreviousPatch));

        let mut moved = stats();
        moved.meta.fetched_at = "2026-12-27T16:00:00Z".into();
        assert!(verified_meta(&slice(), &patch("2026-12-10T20:00:00Z"), moved, now).is_err());
        let mut feed = MinionMetaFeed {
            state: old,
            ..MinionMetaFeed::default()
        };
        feed.apply_refresh(Refresh {
            patch: Some(patch("2026-12-10T20:00:00Z")),
            data: Err("offline".into()),
        });
        assert!(feed.current().is_some());
        feed.apply_refresh(Refresh {
            patch: Some(patch("2026-12-27T14:30:00Z")),
            data: Err("offline".into()),
        });
        assert!(feed.current().is_none());
    }

    #[test]
    fn only_stale_minions_with_matching_report_and_tier_switch() {
        let now = timestamp("2026-12-28T00:00:00Z");
        let patch = patch("2026-12-10T20:00:00Z");
        let backup = Arc::new(Report {
            patch: patch.clone(),
            through: now.date(),
            heroes: Default::default(),
            timewarp: Default::default(),
            minions: HashMap::from([("BASE".into(), (2, MinionSignal::community(0.15, 135, 250)))]),
        });
        let mut feed = MinionMetaFeed::default();
        for stale in [true, false] {
            let mut primary = slice();
            primary.stale = stale;
            feed.state = verified_meta(&primary, &patch, stats(), now).unwrap();
            feed.set_backup(Some(&backup));
            let meta = feed.current().unwrap();
            let card = |id: &str, tier| RecruitCard {
                card_id: Some(id.into()),
                tavern_tier: Some(tier),
                ..Default::default()
            };
            assert_eq!(
                meta.signal(&card("BASE", 2)).unwrap().games,
                if stale { 135 } else { 3000 }
            );
            assert_eq!(meta.signal(&card("META", 2)).unwrap().games, 3000);
            assert!(meta.signal(&card("BASE", 3)).is_none());
        }
    }

    #[test]
    fn meta_breaks_a_local_tie_without_overriding_gold_or_a_triple() {
        let result = verified_meta(
            &slice(),
            &patch("2026-12-10T20:00:00Z"),
            stats(),
            timestamp("2026-12-28T00:00:00Z"),
        )
        .unwrap();
        let FeedState::Ready(meta) = result else {
            panic!("expected usable minion stats");
        };
        let offer = |id: &str, slot| RecruitCard {
            card_id: Some(id.into()),
            slot,
            tavern_tier: Some(2),
            attack: Some(2),
            health: Some(2),
            buy_cost: Some(3),
            ..RecruitCard::default()
        };
        let mut snapshot = RecruitSnapshot {
            turn: 3,
            tier: Some(2),
            gold: Some(3),
            effective_health: None,
            upgrade: None,
            roll_cost: None,
            hero_power: None,
            board: vec![],
            shop: vec![offer("BASE", 1), offer("META", 2), offer("THIN", 3)],
            excavation_ready: false,
            actions: Default::default(),
            hand_triples: vec![],
        };
        assert!(meta.signal(&snapshot.shop[2]).is_none());
        assert!(
            matches!(recommend(&snapshot, None), PurchaseHint::Buy { card, .. } if card.slot == 1)
        );
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, meta_signal: Some(_), .. } if card.slot == 2)
        );

        snapshot.shop[1].tavern_tier = Some(3);
        assert!(meta.signal(&snapshot.shop[1]).is_none());
        snapshot.shop[1].tavern_tier = Some(2);
        snapshot.shop[1].buy_cost = Some(4);
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, .. } if card.slot != 2)
        );

        snapshot.shop[1].buy_cost = Some(3);
        snapshot.shop[0].triple_id = Some(500);
        snapshot.hand_triples = vec![500, 500];
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, reason, .. } if card.slot == 1 && reason.contains("triple"))
        );
    }

    #[test]
    #[ignore = "requires the public Manacost and HSReplay APIs"]
    fn verifies_the_live_minion_responses() -> Result<(), Failure> {
        let http = agent();
        let slices = get_json(&http, SLICES_URL)?;
        let slice = current_slice(&slices)?;
        let (as_of, _) = slice.stamps()?;
        let patch = LivePatch::fetch(&http)?;
        let stats: Envelope<Row> = get_json(&http, STATS_URL)?;
        assert!(stats.complete());
        assert_eq!(stats.data.len(), slice.minions_total);
        let verified = verified_meta(slice, &patch, stats, OffsetDateTime::now_utc())?;
        match verified {
            FeedState::PreviousPatch => {
                println!("Excluded previous-patch upstream snapshot {as_of}")
            }
            FeedState::Ready(meta) => println!(
                "Verified {} minions for patch {}",
                meta.by_card.len(),
                meta.patch.patch_version
            ),
            FeedState::Unavailable => panic!("the source returned no minion data"),
        }
        Ok(())
    }
}
