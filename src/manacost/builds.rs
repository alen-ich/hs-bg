use super::{
    API, Arc, CLOCK_TOLERANCE, Client, Deserialize, Failure, HashSet, LivePatch, MAX_AGE,
    OffsetDateTime, Rfc3339, Stamp, get_json, source, summaries,
};
use crate::compositions::Build;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Strategy {
    comp_id: String,
    patch_number: Value,
    cards: Vec<Card>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    card_id: String,
    status: String,
}

struct Archetype {
    race: String,
    core: HashSet<String>,
    average: f64,
    games: u32,
}
pub(crate) struct Archetypes {
    day: time::Date,
    rows: Vec<Archetype>,
}

fn season(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

impl Archetypes {
    // Manacost and TavernCompass describe different archetypes. Only show
    // context when one core is contained in the other and the tribe matches.
    pub(crate) fn label(&self, b: &Build) -> Option<String> {
        let ids = b
            .core
            .iter()
            .map(|name| b.id(name))
            .collect::<Option<HashSet<_>>>()?;
        let mut hits = self.rows.iter().filter(|row| {
            let smaller = ids.len().min(row.core.len());
            let larger = ids.len().max(row.core.len());
            b.has_race(&row.race)
                && smaller >= 3
                && 5 * smaller >= 3 * larger
                && ids.iter().filter(|id| row.core.contains(**id)).count() == smaller
        });
        let row = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some(tf!(
            "Похожая сборка Manacost · ср. {:.2} · n={} · {}",
            "Similar Manacost build · avg. {:.2} · n={} · {}",
            row.average,
            row.games,
            self.day
        ))
    }
}

pub(super) fn load(
    client: &Client,
    patch: &LivePatch,
) -> Result<(Stamp, Arc<Archetypes>), Failure> {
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
        let Some((tribe, _)) = s.comp_id.split_once('_') else {
            continue;
        };
        let race = match tribe {
            "mech" => "MECHANICAL".into(),
            _ => tribe.to_ascii_uppercase(),
        };
        let core = s
            .cards
            .into_iter()
            .filter(|c| c.status == "CORE" && !c.card_id.is_empty())
            .map(|c| c.card_id)
            .collect();
        rows.push(Archetype {
            race,
            core,
            average,
            games,
        });
    }
    Ok((
        stamp,
        Arc::new(Archetypes {
            day: stamp.updated.date(),
            rows,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn similar_build_needs_a_unique_core_and_compatible_tribe() {
        let row = || Archetype {
            race: "DEMON".into(),
            core: ["A", "B", "C"].map(String::from).into(),
            average: 3.8,
            games: 500,
        };
        let mut comps = Archetypes {
            rows: vec![row()],
            day: OffsetDateTime::UNIX_EPOCH.date(),
        };
        let mut b = Build {
            guide: None,
            description: None,
            card_ids: ["A", "B", "C", "D"].map(|id| (id.into(), id.into())).into(),
            title: "Demo".into(),
            tier: None,
            difficulty: None,
            race: Some("DEMON"),
            core: ["A", "B", "C", "D"].map(String::from).into(),
            synergy: vec![],
            commit: vec![],
        };
        assert!(comps.label(&b).is_some());
        b.race = Some("PIRATE");
        assert!(comps.label(&b).is_none());
        b.race = Some("DEMON");
        comps.rows.push(row());
        assert!(comps.label(&b).is_none());
        assert_ne!(season("37.2.0"), season("37.20.1"));
        assert_eq!(season("251952"), None);
        let legacy: Strategy =
            serde_json::from_str(r#"{"compId":"old","patchNumber":251952,"cards":[]}"#).unwrap();
        assert!(legacy.patch_number.as_str().is_none());
    }
}
