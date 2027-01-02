use super::{
    API, Arc, CLOCK_TOLERANCE, Client, Deserialize, Failure, LivePatch, MAX_AGE, OffsetDateTime,
    Rfc3339, Stamp, get_json, source, summaries,
};
use crate::{
    compositions::{Build, Builds, grade},
    hero_stats::Aliases,
    tavern_compass::guides::Info,
    tribes::TRIBES,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Strategy {
    comp_id: String,
    name: String,
    patch_number: Value,
    power_level: Option<String>,
    difficulty: Option<String>,
    #[serde(default)]
    forced_tribes: Vec<String>,
    cards: Vec<Card>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    card_id: String,
    status: String,
}

#[derive(Clone)]
pub(crate) struct Rating {
    pub(crate) title: String,
    pub(crate) tier: Option<&'static str>,
    pub(crate) average: f64,
    pub(crate) games: u32,
    pub(crate) day: time::Date,
}

fn tribe(key: &str) -> Option<&'static str> {
    let key = if key.eq_ignore_ascii_case("mech") {
        "MECHANICAL"
    } else {
        key
    };
    TRIBES.iter().find_map(|&(id, label)| {
        (id.eq_ignore_ascii_case(key) || label.eq_ignore_ascii_case(key)).then_some(id)
    })
}

impl Strategy {
    fn build(self, aliases: &Aliases, average: f64, games: u32, day: time::Date) -> Option<Build> {
        let race = tribe(self.comp_id.split_once('_')?.0)?;
        let mut races = vec![race];
        for key in self.forced_tribes {
            let id = tribe(&key)?;
            if !races.contains(&id) {
                races.push(id);
            }
        }
        let mut card_ids = BTreeMap::new();
        let mut core = Vec::new();
        let mut synergy = Vec::new();
        let mut warp = Vec::new();
        for card in self.cards {
            let id = card.card_id;
            let target = match card.status.as_str() {
                "CORE" => {
                    let minion = aliases.pool.iter().find(|m| m.id == id)?;
                    // Single-tribe core cards can require a second tribe (e.g. Pirate + Undead).
                    if let [other] = minion.races.as_slice()
                        && let Some(other) = tribe(other)
                        && !races.contains(&other)
                    {
                        races.push(other);
                    }
                    &mut core
                }
                "ADDON" | "RECOMMENDED" | "CYCLE" => &mut synergy,
                "TIMEWARP" => &mut warp,
                _ => continue,
            };
            let Some(name) = aliases.names.get(&id) else {
                if card.status == "CORE" {
                    return None;
                }
                continue;
            };
            if !target.contains(name) {
                target.push(name.clone());
                card_ids.insert(name.clone(), id);
            }
        }
        if core.len() < 2 || self.name.trim().is_empty() {
            return None;
        }
        synergy.retain(|name| !core.contains(name));
        let tier = self.power_level.as_deref().and_then(grade);
        let title = self.name.trim().replace('_', " ");
        Some(Build {
            title: title.clone(),
            race: Some(race),
            core,
            synergy,
            card_ids,
            commit: vec![],
            tier: tier.map(str::to_owned),
            description: None,
            difficulty: self.difficulty,
            guide: Some(Info {
                races,
                warp,
                manacost: Some(Rating {
                    title,
                    tier,
                    average,
                    games,
                    day,
                }),
                ..Default::default()
            }),
        })
    }
}

fn season(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

pub(super) fn load(
    client: &Client,
    patch: &LivePatch,
    aliases: &Aliases,
) -> Result<(Stamp, Arc<Builds>), Failure> {
    let (stamp, stats) = summaries(client, patch, "compositions")?;
    let feed = "composition-strategies";
    let strategies_id = source(&client.provider, feed);
    let summary: Value = get_json(&client.http, &format!("{}?limit=1", client.route(feed)))?;
    let meta = &summary["meta"];
    let now = OffsetDateTime::now_utc();
    let fetched = OffsetDateTime::parse(
        meta["fetched_at"]
            .as_str()
            .ok_or("Missing Manacost strategy date")?,
        &Rfc3339,
    )?;
    if meta["source_id"] != strategies_id
        || meta["provider"] != client.provider
        || meta["feed"] != feed
        || meta["stale"] != false
        || fetched < patch.start(now)?
        || fetched > now + CLOCK_TOLERANCE
        || now - fetched > MAX_AGE
    {
        return Err("Unusable Manacost strategies".into());
    }
    let mut raw: Value = get_json(&client.http, &format!("{API}/datasets/{strategies_id}"))?;
    if raw["source_id"] != strategies_id
        || raw["publication"]["channel"] != "stable"
        || raw["fetched_at"] != meta["fetched_at"]
        || raw["data"]["structured"]["source_id"] != strategies_id
    {
        return Err("Mismatched Manacost strategies".into());
    }
    let strategies: Vec<Strategy> =
        serde_json::from_value(raw["data"]["structured"]["payload"].take())?;
    let current = season(&patch.patch_version).ok_or("Unknown patch season")?;
    let mut rows = Vec::new();
    for s in strategies {
        let Some(&(average, games)) = stats.get(&s.comp_id) else {
            continue;
        };
        // Legacy rows use a numeric build rather than a patch version.
        if s.patch_number.as_str().and_then(season) != Some(current) {
            continue;
        }
        if let Some(row) = s.build(aliases, average, games, stamp.updated.date()) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Err("No compatible Manacost builds".into());
    }
    // Expire the joint snapshot when either input expires.
    let stamp = Stamp {
        updated: stamp.updated.min(fetched),
        ..stamp
    };
    Ok((
        stamp,
        Arc::new(Builds {
            patch: patch.clone(),
            fetched_at: stamp.fetched,
            rows,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_requires_current_core_and_tracks_secondary_tribes() {
        let aliases = serde_json::from_value(serde_json::json!({
            "skins":{}, "names":{"a":"A","b":"B","c":"C","w":"Warp"},
            "pool":[{"id":"a","races":["MECHANICAL"]},{"id":"b","races":["PIRATE"]}]
        }))
        .unwrap();
        let data = serde_json::json!({"compId":"mech_example","name":"Mech_Example","patchNumber":"37.2.0","powerLevel":"A","cards":[
            {"cardId":"a","status":"ADDON"},{"cardId":"a","status":"CORE"},
            {"cardId":"b","status":"CORE"},{"cardId":"c","status":"CYCLE"},
            {"cardId":"w","status":"TIMEWARP"}]});
        let parse = |data| {
            serde_json::from_value::<Strategy>(data).unwrap().build(
                &aliases,
                3.5,
                100,
                OffsetDateTime::UNIX_EPOCH.date(),
            )
        };
        let b = parse(data.clone()).unwrap();
        assert_eq!(b.title, "Mech Example");
        assert_eq!(b.tier.as_deref(), Some("A"));
        assert_eq!(b.core, ["A", "B"]);
        assert_eq!(b.synergy, ["C"]);
        assert!(!b.allowed(&[("PIRATE".into(), false)].into()));
        assert_eq!(b.guide.unwrap().warp, ["Warp"]);
        let mut invalid = data;
        invalid["cards"][2]["cardId"] = "c".into();
        assert!(parse(invalid).is_none());
        assert_ne!(season("37.2.0"), season("37.20.1"));
        assert_eq!(season("251952"), None);
    }
}
