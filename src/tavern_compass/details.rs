use super::{Game, Results, SAMPLE};
use crate::{
    hero_advice::{CurvePoint, HeroAdvice, PowerPoint, RaceResult},
    hero_stats::Aliases,
    tribes::TRIBES,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
pub(super) struct Record {
    lobby: String,
    trace: Trace,
}
#[derive(Deserialize)]
struct Trace {
    v: u32,
    hero: String,
    build: String,
    place: Option<u8>,
    lacks: Option<Vec<String>>,
    decisions: Vec<Decision>,
}
#[derive(Deserialize)]
struct Decision {
    s: Delta,
    a: Action,
}
#[derive(Deserialize)]
struct Action {
    k: String,
    card: Option<String>,
}
#[derive(Deserialize)]
struct Delta {
    turn: Option<u32>,
    me: Option<Player>,
}
#[derive(Deserialize)]
struct Player {
    tier: Option<i32>,
    powers: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Usage {
    lobby: String,
    hero: String,
    build: String,
    place: Option<u8>,
    turns: Vec<(u32, i32, String, bool)>,
}
impl Record {
    pub(super) fn compact(self) -> Option<Usage> {
        let t = self.trace;
        // Early v22 records did not report gaps. Only count visibly completed turns.
        let legacy = t.v == 22 && t.lacks.is_none();
        if !(22..=24).contains(&t.v)
            || (!legacy && t.lacks.is_none())
            || t.lacks
                .unwrap_or_default()
                .iter()
                .any(|s| matches!(s.as_str(), "plays" | "turns"))
        {
            return None;
        }
        let (mut turn, mut tier, mut powers) = (0, 0, Vec::new());
        let mut points = BTreeMap::new();
        let mut complete = HashSet::new();
        for Decision { s, a } in t.decisions {
            if let Some(n) = s.turn {
                turn = n;
            }
            if let Some(me) = s.me {
                if let Some(n) = me.tier {
                    tier = n;
                }
                if let Some(p) = me.powers {
                    powers = p;
                }
            }
            if !(1..=100).contains(&turn) || !(1..=7).contains(&tier) {
                continue;
            }
            if a.k == "end" {
                complete.insert(turn);
            }
            for power in &powers {
                let used = a.k == "power" && a.card.as_ref() == Some(power);
                *points.entry((turn, tier, power.clone())).or_insert(false) |= used;
            }
        }
        if legacy {
            points.retain(|(turn, _, _), _| complete.contains(turn));
        }
        if points.is_empty() {
            return None;
        }
        Some(Usage {
            lobby: self.lobby,
            hero: t.hero,
            build: t.build,
            place: t.place,
            turns: points
                .into_iter()
                .map(|((t, l, p), u)| (t, l, p, u))
                .collect(),
        })
    }
}

pub(super) fn aggregate(
    games: &[Game],
    traces: &[Usage],
    aliases: &Aliases,
) -> HashMap<String, HeroAdvice> {
    let mut out = HashMap::<String, HeroAdvice>::new();
    let mut races = HashMap::<_, Results>::new();
    let mut cards_by_hero = HashMap::<_, Results>::new();
    let mut tiers = HashMap::<_, [u32; 8]>::new();
    let mut matches = HashMap::new();
    let mut types = HashMap::new();
    for c in &aliases.pool {
        for id in std::iter::once(&c.id).chain(&c.golden) {
            types.insert(id, &c.races);
        }
    }
    for g in games {
        let hero = aliases.base_hero(&g.hero);
        let mut seen = HashSet::new();
        for log in &g.turn_log {
            if (1..=100).contains(&log.turn) && (1..=7).contains(&log.tier) && seen.insert(log.turn)
            {
                tiers.entry((hero, log.turn)).or_default()[log.tier as usize] += 1;
            }
        }
        for (id, place, boards) in std::iter::once((&g.hero, g.place, &g.my_boards))
            .chain(g.lobby_heroes.iter().map(|p| (&p.hero, p.place, &p.boards)))
        {
            let base = aliases.base_hero(id);
            matches.insert((g.lobby.as_str(), base), (g.build.as_str(), place));
            let Some((_, cards)) = boards
                .iter()
                .filter(|(turn, _)| **turn >= 9)
                .max_by_key(|(turn, _)| *turn)
            else {
                continue;
            };
            for id in cards.iter().collect::<HashSet<_>>() {
                if types.contains_key(id) {
                    cards_by_hero
                        .entry((base, id))
                        .or_default()
                        .add(place.unwrap());
                }
            }
            for &(race, _) in TRIBES {
                if cards
                    .iter()
                    .filter(|c| types.get(c).is_some_and(|rs| rs.iter().any(|r| r == race)))
                    .count()
                    >= 3
                {
                    races.entry((base, race)).or_default().add(place.unwrap());
                }
            }
        }
    }
    for ((hero, id), r) in cards_by_hero {
        if r.games >= SAMPLE && r.avg() < 4.0 {
            out.entry(hero.into())
                .or_default()
                .keys
                .push(crate::hero_stats::KeyMinion {
                    id: id.clone(),
                    name_en: aliases.names.get(id).cloned(),
                });
        }
    }
    for ((hero, race), r) in races {
        if r.games >= SAMPLE {
            out.entry(hero.into()).or_default().races.insert(
                race,
                RaceResult {
                    num_games: r.games,
                    avg_placement: r.avg(),
                },
            );
        }
    }
    for ((hero, turn), counts) in tiers {
        let n = counts.iter().sum::<u32>();
        if n < 5 {
            continue;
        }
        let (tier, count) = counts.iter().enumerate().max_by_key(|(_, c)| *c).unwrap();
        out.entry(hero.into()).or_default().curves.push(CurvePoint {
            turn,
            recommended_tavern_tier: tier as i32,
            pct_at_tier: 100. * f64::from(*count) / f64::from(n),
            num_games: n,
        });
    }
    let mut traces: Vec<_> = traces.iter().collect();
    traces.sort_by_key(|t| std::cmp::Reverse(t.turns.len()));
    let mut seen = HashSet::new();
    let mut uses = HashMap::<_, (u32, u32)>::new();
    for t in traces {
        let hero = aliases.base_hero(&t.hero);
        let key = (t.lobby.as_str(), hero);
        if matches.get(&key) != Some(&(t.build.as_str(), t.place)) || !seen.insert(key) {
            continue;
        }
        let Some(original) = aliases.powers.get(hero) else {
            continue;
        };
        for (turn, tier, id, used) in &t.turns {
            if id != &original.id {
                continue;
            }
            let (n, hits) = uses.entry((hero, *turn, *tier)).or_default();
            *n += 1;
            *hits += u32::from(*used);
        }
    }
    for ((hero, turn, tavern_tier), (n, hits)) in uses {
        if n >= 5 {
            out.entry(hero.into()).or_default().powers.push(PowerPoint {
                turn,
                tavern_tier,
                invoked_rate: 100. * f64::from(hits) / f64::from(n),
                total_data_points: n,
            });
        }
    }
    out
}
