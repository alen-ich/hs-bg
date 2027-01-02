//! One public Solo snapshot backs both minion and Timewarp statistics.
use super::{
    Aliases, CARD_AGE, CLOCK_TOLERANCE, Card, CardFeeds, CardSource, Cards, Failure, LivePatch,
    OffsetDateTime, Rfc3339, Stamp, Warps, placement, weighted_average,
};
use crate::hero_stats::{cache_folder, persist_cache, read_cache};
use flate2::read::GzDecoder;
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::HashSet, io::Read};

const STATS: &str = "https://static.zerotoheroes.com/api/bgs/card-stats/mmr-100/last-patch/overview-from-hourly.gz.json";
const REFERENCE: &str = "https://static.zerotoheroes.com/data/cards/cards_enUS.gz.json";

fn decode<T: DeserializeOwned>(bytes: &[u8], limit: u64) -> Result<T, Failure> {
    let mut expanded = Vec::new();
    let data = if bytes.starts_with(&[0x1f, 0x8b]) {
        GzDecoder::new(bytes)
            .take(limit + 1)
            .read_to_end(&mut expanded)?;
        expanded.as_slice()
    } else {
        bytes
    };
    if data.len() as u64 > limit {
        return Err("Direct card data too large".into());
    }
    Ok(serde_json::from_slice(data)?)
}

fn fetch<T: DeserializeOwned>(url: &str, limit: u64) -> Result<T, Failure> {
    let bytes = crate::stats_http::agent()
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?;
    decode(&bytes, limit)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    last_update_date: String,
    time_period: String,
    data_points: u64,
    card_stats: Vec<Card>,
}

impl Overview {
    fn verify(self, patch: &LivePatch, now: OffsetDateTime) -> Result<(Stamp, Cards), Failure> {
        let updated = OffsetDateTime::parse(&self.last_update_date, &Rfc3339)?;
        let count = self.card_stats.len();
        let mut ids = HashSet::new();
        if self.time_period != "last-patch"
            || self.data_points == 0
            || updated < patch.start(now)?
            || updated > now + CLOCK_TOLERANCE
            || now - updated > CARD_AGE
            || !(1..=5000).contains(&count)
            || self
                .card_stats
                .iter()
                .any(|row| row.card_id.trim().is_empty() || !ids.insert(row.card_id.as_str()))
        {
            return Err("Unusable direct Solo card snapshot".into());
        }
        Ok((
            Stamp {
                source: CardSource::Direct,
                fetched: now,
                updated,
                count,
            },
            Cards {
                rows: self.card_stats,
            },
        ))
    }
}

pub(super) fn load(patch: &LivePatch) -> Result<(Stamp, Cards), Failure> {
    fetch::<Overview>(STATS, 8 * 1024 * 1024)?.verify(patch, OffsetDateTime::now_utc())
}

#[derive(Deserialize)]
struct ReferenceCard {
    id: String,
    mechanics: Option<Vec<String>>,
}

fn timewarp_ids(cards: Vec<ReferenceCard>) -> Result<HashSet<String>, Failure> {
    let ids: HashSet<_> = cards
        .into_iter()
        .filter(|c| {
            c.mechanics
                .iter()
                .flatten()
                .any(|m| m == "BACON_TIMEWARPED")
        })
        .map(|c| c.id)
        .collect();
    if ids.is_empty() || ids.contains("") {
        return Err("Invalid direct Timewarp catalogue".into());
    }
    Ok(ids)
}

pub(super) fn catalogue(build: u32, patch: &LivePatch) -> Result<HashSet<String>, Failure> {
    // Only the ID set is needed between refreshes, never the full reference file.
    let folder = if cfg!(test) {
        Some(std::path::PathBuf::from("target/tc-test-cache"))
    } else {
        cache_folder()
    };
    let path = folder.map(|d| d.join(format!("timewarp-ids-{build}.json")));
    let now = OffsetDateTime::now_utc();
    if let Some((timestamp, ids)) = read_cache::<(i64, HashSet<String>)>(path.as_deref())
        && let Ok(fetched) = OffsetDateTime::from_unix_timestamp(timestamp)
        && fetched >= patch.start(now)?
        && fetched <= now + CLOCK_TOLERANCE
        && now - fetched <= CARD_AGE
        && !ids.is_empty()
        && !ids.contains("")
    {
        return Ok(ids);
    }
    let ids = timewarp_ids(fetch(REFERENCE, 64 * 1024 * 1024)?)?;
    if let Some(path) = path
        && let Err(e) = persist_cache(&path, &(now.unix_timestamp(), &ids))
    {
        log_error!("Timewarp catalogue cache: {e}");
    }
    Ok(ids)
}

fn warps(cards: &Cards, ids: &HashSet<String>) -> Result<Warps, Failure> {
    let rows = cards
        .rows
        .iter()
        .filter(|c| ids.contains(&c.card_id))
        .filter_map(|c| {
            Some((
                c.card_id.clone(),
                (
                    placement(c.average_placement)?,
                    c.total_played.filter(|&n| n >= 100)?,
                ),
            ))
        })
        .collect::<super::Averages>();
    if rows.is_empty() {
        return Err("No eligible direct Timewarp cards".into());
    }
    Ok(Warps {
        baseline: weighted_average(&rows),
        rows,
    })
}

pub(super) fn resolve(
    mut feeds: CardFeeds,
    aliases: &Aliases,
    snapshot: impl FnOnce() -> Result<(Stamp, Cards), Failure>,
    reference: impl FnOnce() -> Result<HashSet<String>, Failure>,
) -> CardFeeds {
    // Ok(None) means unchanged and verified. Only replace failed sections.
    if feeds.minions.is_ok() && feeds.warp.is_ok() {
        return feeds;
    }
    let (stamp, cards) = match snapshot() {
        Ok(data) => data,
        Err(e) => {
            log_error!("Direct Solo cards: {e}");
            return feeds;
        }
    };
    if feeds.minions.is_err() {
        feeds.minions = cards.parse(stamp, aliases).map(|rows| Some((stamp, rows)));
    }
    if feeds.warp.is_err() {
        feeds.warp = reference()
            .and_then(|ids| warps(&cards, &ids))
            .map(|w| Some((stamp, w)));
    }
    feeds
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use serde_json::json;
    use std::io::Write;

    fn patch() -> LivePatch {
        LivePatch {
            period_start: 1_000,
            patch_version: "37.2.2".into(),
        }
    }
    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(100).unwrap()
    }
    fn overview() -> Overview {
        serde_json::from_value(json!({
            "lastUpdateDate":"1970-01-01T00:01:30Z","timePeriod":"last-patch","dataPoints":1000,
            "cardStats":[
                {"cardId":"M","turnStats":[{"turn":4,"totalPlayed":120,"totalOther":200,
                    "averagePlacement":3.5,"averagePlacementOther":4.0}],"totalPlayed":500,"averagePlacement":4.8},
                {"cardId":"W","turnStats":[],"totalPlayed":100,"averagePlacement":3.0},
                {"cardId":"X","turnStats":[],"totalPlayed":300,"averagePlacement":4.0},
                {"cardId":"small","turnStats":[],"totalPlayed":99,"averagePlacement":1.0}
            ]
        })).unwrap()
    }
    fn aliases() -> Aliases {
        serde_json::from_value(json!({"skins":{},"names":{},"pool":[{"id":"M","races":[]}],
            "faces":{"M":{"name":"Minion","tier":2,"text":"","tribe":"","health_price":false}}
        }))
        .unwrap()
    }
    fn unavailable() -> CardFeeds {
        CardFeeds {
            minions: Err("stale".into()),
            warp: Err("unavailable".into()),
        }
    }
    fn snapshot() -> Result<(Stamp, Cards), Failure> {
        overview().verify(&patch(), now())
    }

    #[test]
    fn accepts_plain_json_and_gzip_but_bounds_inflated_data() {
        let body = br#"["sample"]"#;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(body).unwrap();
        let gzip = encoder.finish().unwrap();
        for bytes in [body.as_slice(), &gzip] {
            assert_eq!(decode::<Vec<String>>(bytes, 10).unwrap(), ["sample"]);
            assert!(decode::<Vec<String>>(bytes, 9).is_err());
        }
        assert!(decode::<Vec<String>>(&gzip[..gzip.len() - 3], 20).is_err());
    }

    #[test]
    fn rejects_wrong_period_previous_patch_future_stale_and_duplicate_rows() {
        for date in ["1970-01-01T00:00:00Z", "1970-01-01T01:00:00Z", "invalid"] {
            let mut bad = overview();
            bad.last_update_date = date.into();
            assert!(bad.verify(&patch(), now()).is_err());
        }
        assert!(overview().verify(&patch(), now() + CARD_AGE).is_err());
        let mut bad = overview();
        bad.time_period = "last-7-days".into();
        assert!(bad.verify(&patch(), now()).is_err());
        let mut bad = overview();
        bad.card_stats[2].card_id = "W".into();
        assert!(bad.verify(&patch(), now()).is_err());
    }

    #[test]
    fn one_snapshot_recovers_both_feeds_with_independent_turn_and_warp_filters() {
        let ids = timewarp_ids(
            serde_json::from_value(json!([
                {"id":"M","mechanics":["BATTLECRY"]},
                {"id":"X","mechanics":["BACON_TIMEWARPED"]},
                {"id":"W","mechanics":["BACON_TIMEWARPED"]},
                {"id":"small","mechanics":["BACON_TIMEWARPED"]}
            ]))
            .unwrap(),
        )
        .unwrap();
        let result = resolve(unavailable(), &aliases(), snapshot, || Ok(ids));
        let (stamp, minions) = result.minions.unwrap().unwrap();
        let (warp_stamp, warps) = result.warp.unwrap().unwrap();
        assert_eq!(stamp.source, CardSource::Direct);
        assert!(stamp == warp_stamp);
        assert_eq!(minions.len(), 1);
        assert_eq!(minions["M"].1[&4].impact, 0.5);
        assert_eq!(warps.rows.len(), 2);
        assert_eq!(warps.baseline, 3.75);
    }

    #[test]
    fn skips_unneeded_requests_and_preserves_each_healthy_section() {
        let healthy = CardFeeds {
            minions: Ok(None),
            warp: Ok(None),
        };
        let result = resolve(
            healthy,
            &aliases(),
            || panic!("unnecessary snapshot"),
            || panic!("unnecessary catalogue"),
        );
        assert!(result.minions.unwrap().is_none() && result.warp.unwrap().is_none());
        let fresh = Stamp {
            source: CardSource::Manacost,
            ..snapshot().unwrap().0
        };
        let mut mixed = unavailable();
        mixed.warp = Ok(Some((
            fresh,
            Warps {
                rows: Default::default(),
                baseline: 4.5,
            },
        )));
        let result = resolve(mixed, &aliases(), snapshot, || {
            panic!("unnecessary catalogue")
        });
        assert_eq!(
            result.minions.unwrap().unwrap().0.source,
            CardSource::Direct
        );
        assert_eq!(result.warp.unwrap().unwrap().0.source, CardSource::Manacost);
        let mut mixed = unavailable();
        mixed.minions = Ok(None);
        let result = resolve(mixed, &aliases(), snapshot, || Ok(["W".into()].into()));
        assert!(result.minions.unwrap().is_none());
        assert_eq!(result.warp.unwrap().unwrap().0.source, CardSource::Direct);
        let result = resolve(unavailable(), &aliases(), snapshot, || {
            Err("reference offline".into())
        });
        assert!(result.minions.is_ok() && result.warp.is_err());
        let result = resolve(
            unavailable(),
            &aliases(),
            || Err("stale".into()),
            || panic!("unnecessary catalogue"),
        );
        assert!(result.minions.is_err() && result.warp.is_err());
    }
}
