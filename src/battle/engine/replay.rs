//! Offline replay diagnostics. Forecasts see only the first frame. A separate
//! run follows recorded attack targets and checks each subsequent board.
use super::*;
use crate::{
    battle::{
        Estimate, LIVE_RUNS, SEED,
        benchmark::{brier, favorite},
    },
    hero_stats::Aliases,
    recruit::{ReplayBoard, recording::Attack},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::PathBuf,
    sync::Arc,
};

#[derive(Deserialize)]
struct Combat {
    match_id: String,
    turn: u32,
    #[serde(flatten)]
    board: ReplayBoard,
    attacks: Vec<Attack>,
    actual: Option<usize>,
}

#[derive(Debug)]
struct Check {
    matched: usize,
    kind: &'static str,
    detail: Value,
}

impl Attack {
    fn check(
        &self,
        side: usize,
        us: &Row,
        them: &Row,
        index: usize,
    ) -> Result<usize, (&'static str, Value)> {
        for (s, row) in [(side, us), (1 - side, them)] {
            let expected = &self.rows[s];
            if row.units.len() != expected.len() {
                return Err(("count", json!([s, row.units.len(), expected.len()])));
            }
            for (pos, (u, &(id, atk, hp, shield))) in row.units.iter().zip(expected).enumerate() {
                // Generated tokens have simulator-local IDs. Their slots and stats are comparable.
                if u.id < u32::MAX / 2 && u.id != id {
                    return Err(("identity", json!([s, pos, u.id, id])));
                }
                if (u.atk, u.hp, u.shield) != (atk, hp, shield != 0) {
                    return Err((
                        "stats",
                        json!([s, pos, [u.atk, u.hp, u.shield], [atk, hp, shield != 0]]),
                    ));
                }
            }
        }
        if self.rows[side][index].0 != self.attacker {
            return Err((
                "order",
                json!([side, index, self.rows[side][index].0, self.attacker]),
            ));
        }
        let Some(t) = self.rows[1 - side].iter().position(|c| c.0 == self.target) else {
            return Err(("target_missing", json!(self.target)));
        };
        let exposed = them.units.iter().any(|u| !u.stealth);
        let legal = |u: &Unit| !exposed || !u.stealth;
        if !legal(&them.units[t])
            || (!them.units[t].taunt && them.units.iter().any(|u| u.taunt && legal(u)))
        {
            return Err(("target_rule", json!(self.target)));
        }
        Ok(t)
    }
}

fn trace(fight: &Fight, attacks: &[Attack], actual: Option<usize>, seed: u64) -> Check {
    trace_branch(fight, attacks, actual, seed, &[])
}

fn trace_branch(
    fight: &Fight,
    attacks: &[Attack],
    actual: Option<usize>,
    seed: u64,
    branches: &[(usize, u64)],
) -> Check {
    let mut matched = 0;
    let mut error = None;
    let mut changes = branches.iter().peekable();
    let result = trial_by(fight, &mut Random(seed), |side, us, them, index, rng| {
        let Some(a) = attacks.get(matched) else {
            error = Some(("extra_attack", Value::Null));
            return None;
        };
        match a.check(side, us, them, index) {
            Ok(t) => {
                matched += 1;
                if let Some(&&(at, next)) = changes.peek()
                    && at == matched
                {
                    rng.0 = next;
                    changes.next();
                }
                Some(t)
            }
            Err(reason) => {
                error = Some(reason);
                None
            }
        }
    });
    let (kind, detail) = error.unwrap_or_else(|| match result {
        None => ("trial_limit", Value::Null),
        Some(_) if matched < attacks.len() => ("ended_early", Value::Null),
        Some((winner, _)) if actual.is_some_and(|v| v != winner) => ("outcome", json!(winner)),
        Some(_) if actual.is_none() => ("unconfirmed", Value::Null),
        Some(_) => ("matched", Value::Null),
    });
    Check {
        matched,
        kind,
        detail,
    }
}

fn diagnose(c: &Combat, db: &Aliases, pool: &Arc<Pool>) -> Result<Value, &'static str> {
    let first = c.attacks.first().ok_or("no_attack")?;
    let o = c.board.opening(first.attacker).ok_or("missing_board")?;
    if o.turn != c.turn || c.actual.is_some_and(|v| v > 2) {
        return Err("invalid_metadata");
    }
    diagnose_opening(&o, &c.attacks, c.actual, db, pool)
}

fn diagnose_opening(
    o: &crate::battle::Opening,
    attacks: &[Attack],
    actual: Option<usize>,
    db: &Aliases,
    pool: &Arc<Pool>,
) -> Result<Value, &'static str> {
    let mut f = o
        .prepare(|id| db.faces.get(id))
        .ok_or("incomplete_opening")?;
    f.pool = pool.clone();
    // Keep the rare-event diagnostic independent of the 10k forecast.
    let (runs, seed) = if env::var_os("HS_BG_REPLAY_REROLL").is_some() {
        (200_000, SEED ^ 0x9e37_79b9_7f4a_7c15)
    } else {
        (LIVE_RUNS, SEED)
    };
    let report = Report::run(&f, runs, seed).ok_or("simulation_limit")?;
    let estimate = Estimate::new(o, &f, &report);
    let probs = report
        .outcomes
        .map(|n| f64::from(n) / f64::from(report.trials));
    let mut best = trace(&f, attacks, actual, SEED);
    if best.matched == 0 && matches!(best.kind, "count" | "identity" | "stats") {
        return Err("inconsistent_opening");
    }
    // Other random effects (e.g. a buff's recipient) are unobserved by the
    // engine. Try alternative seeds only for diagnosis, never for scoring.
    let attempts = if env::var_os("HS_BG_DEEP_TRACE").is_some() {
        262_144
    } else if env::var_os("HS_BG_EXTENDED_TRACE").is_some() {
        4096
    } else {
        16
    };
    let mut best_seed = SEED;
    let mut branches = Vec::new();
    for i in 1..attempts {
        if best.kind == "matched" || best.kind == "unconfirmed" {
            break;
        }
        // Preserve the standard diagnostic sequence for paired comparisons.
        let offset = if i < 16 {
            i
        } else {
            0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(i)
        };
        // Only in the opt-in deep diagnostic, also retry the last random
        // effect without having to roll the whole matching prefix again.
        let branch = i >= 4096 && i % 2 == 1 && best.matched > 1;
        let seed = SEED ^ offset;
        let mut alternative = Vec::new();
        let run = if branch {
            // Identical stats may hide different types or Reborn. Back up
            // a few attacks as well to explore alternative summons.
            let at = best.matched.saturating_sub(((i >> 1) % 5) as usize).max(1);
            alternative.extend(branches.iter().copied().take_while(|&(j, _)| j < at));
            alternative.push((at, seed));
            trace_branch(&f, attacks, actual, best_seed, &alternative)
        } else {
            trace(&f, attacks, actual, seed)
        };
        if run.matched > best.matched || matches!(run.kind, "matched" | "unconfirmed") {
            if branch {
                branches = alternative;
            } else {
                best_seed = seed;
                branches.clear();
            }
            best = run;
        }
    }
    let previous = best.matched.checked_sub(1).and_then(|i| attacks.get(i));
    let next = attacks.get(best.matched);
    let cards = o.rows.each_ref().map(|r| {
        r.iter()
            .map(|u| (u.entity_id, u.card_id.as_deref()))
            .collect::<Vec<_>>()
    });
    Ok(json!({
        "cards":cards, "unknown":estimate.unknown, "partial":estimate.partial,
        "outcomes":report.outcomes, "favorite":favorite(report.outcomes),
        "brier":actual.map(|i| brier(probs,i)), "p_actual":actual.map(|i| probs[i]),
        "rounded": estimate.odds, "trace":best.kind, "matched_attacks":best.matched,
        "difference":best.detail, "previous":previous.map(|a| &a.card),
        "triggers":previous.map(|a| &a.triggers), "next":next.map(|a| &a.card),
    }))
}

#[test]
fn kangor_pool_eligibility_does_not_make_it_a_mech() {
    let db: Aliases = serde_json::from_value(json!({
        "pool":[{"id":"BGS_012","races":["MECHANICAL"]}],
        "faces":{"BGS_012":{"name":"Kangor","text":"Deathrattle: Summon plain copies.",
            "tribe":"","stats":[3,6],"tier":5,"health_price":false}},
        "skins":{},"names":{}
    }))
    .unwrap();
    let pool = Pool::build(&db, &[]);
    let mut r = Row::default();
    let mut kangor = pool.units[0];
    assert_eq!(kangor.trigger, Trigger::Kangor);
    assert!(!kangor.mech);
    kangor.hp = 0;
    r.units.push(kangor);
    r.deaths(&mut Random(1));
    assert!(r.units.is_empty() && r.side.mechs.is_empty());
    assert!(Pool::build(&db, &["MECHANICAL".into()]).units.is_empty());
}

#[test]
fn trace_checks_the_recorded_target_and_next_board() {
    let mut o = crate::battle::tests::mirrored_opening();
    let mut other = o.rows[1][0].clone();
    other.entity_id = 3;
    other.slot = 2;
    other.attack = Some(1);
    other.health = Some(1);
    o.rows[1].push(other);
    let f = o.prepare(|_| None).unwrap();
    let mut attacks = [
        Attack {
            attacker: 1,
            target: 3,
            card: "X".into(),
            triggers: vec![],
            rows: [vec![(1, 3, 3, 0)], vec![(2, 3, 3, 0), (3, 1, 1, 0)]],
        },
        Attack {
            attacker: 2,
            target: 1,
            card: "X".into(),
            triggers: vec![],
            rows: [vec![(1, 3, 2, 0)], vec![(2, 3, 3, 0)]],
        },
    ];
    for seed in 1..10 {
        assert_eq!(trace(&f, &attacks, Some(2), seed).kind, "matched");
    }
    assert_eq!(trace(&f, &attacks, Some(0), 1).kind, "outcome");
    attacks[1].rows[0][0].2 = 1;
    let mismatch = trace(&f, &attacks, Some(2), 1);
    assert_eq!((mismatch.matched, mismatch.kind), (1, "stats"));
    attacks[0].target = 0;
    assert_eq!(trace(&f, &attacks, Some(2), 1).kind, "target_missing");
}

#[test]
#[ignore = "requires HS_BG_RECORD_DIR, HS_BG_TEST_NAMES and HS_BG_EVALUATION_DIR"]
fn evaluate_recorded_combats() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::var_os("HS_BG_RECORD_DIR").ok_or("Missing archive root")?);
    let names = PathBuf::from(env::var_os("HS_BG_TEST_NAMES").ok_or("Missing catalogue")?);
    let build: u32 = names
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("bg-names-"))
        .ok_or("Expected bg-names-<build>.json")?
        .parse()?;
    let db: Aliases = serde_json::from_reader(BufReader::new(File::open(names)?))?;
    let dir = PathBuf::from(env::var_os("HS_BG_EVALUATION_DIR").ok_or("Missing output")?);
    std::fs::create_dir_all(&dir)?;
    let mut out = BufWriter::new(File::create(dir.join("recorded.jsonl"))?);
    let mut files = std::fs::read_dir(root.join("combats-v1").join(build.to_string()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.sort();
    let mut counts = BTreeMap::new();
    let (mut n, mut correct, mut score) = (0, 0, 0.);
    for path in files
        .iter()
        .filter(|p| p.extension().is_some_and(|s| s == "json"))
    {
        let c: crate::recruit::recording::Combat =
            serde_json::from_reader(BufReader::new(File::open(path)?))?;
        assert_eq!((c.schema, c.build), (1, build));
        let actual = c.actual.filter(|&a| a < 3).ok_or("Invalid label")?;
        let o = &c.opening;
        let pool = Arc::new(Pool::build(&db, &o.inputs[0].banned));
        let mut row = match diagnose_opening(o, &c.attacks, Some(actual), &db, &pool) {
            Ok(row) => row,
            Err(reason) => json!({"skip":reason}),
        };
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split_once('-'))
            .ok_or("Invalid name")?
            .0;
        row["match_id"] = json!(id);
        row["turn"] = json!(o.turn);
        row["actual"] = json!(actual);
        row["attacks"] = json!(c.attacks.len());
        row["forecast"] = json!(c.forecast);
        let kind = row["trace"].as_str().or(row["skip"].as_str()).unwrap();
        *counts.entry(kind.to_owned()).or_insert(0) += 1;
        if let Some(loss) = row["brier"].as_f64() {
            correct += i32::from(row["favorite"] == row["actual"]);
            n += 1;
            score += loss;
        }
        writeln!(out, "{row}")?;
    }
    out.flush()?;
    assert!(n > 0);
    eprintln!(
        "{counts:?} Correct {correct}/{n}, Brier {:.8}",
        score / f64::from(n)
    );
    Ok(())
}

#[test]
#[ignore = "requires imported HSReplay combats and a matching catalogue"]
fn analyze_bg_replays() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(
        env::var_os("HS_BG_REPLAYS").unwrap_or_else(|| "target/replays-258741".into()),
    );
    let db: Aliases = serde_json::from_reader(BufReader::new(File::open(
        env::var_os("HS_BG_TEST_NAMES")
            .unwrap_or_else(|| "target/release/bg-names-258741.json".into()),
    )?))?;
    let pool = Arc::new(Pool::build(&db, &[]));
    let output_path = folder.join(if env::var_os("HS_BG_REPLAY_REROLL").is_some() {
        "reroll.jsonl"
    } else {
        "analysis.jsonl"
    });
    let mut output = BufWriter::new(File::create(output_path.with_extension("tmp"))?);
    let mut counts = BTreeMap::new();
    let mut total = 0;
    let mut correct = 0;
    let mut score = 0.;
    for line in BufReader::new(File::open(folder.join("combats.jsonl"))?).lines() {
        let c: Combat = serde_json::from_str(&line?)?;
        let mut record = match diagnose(&c, &db, &pool) {
            Ok(r) => r,
            Err(reason) => json!({"skip":reason}),
        };
        record["match_id"] = json!(c.match_id);
        record["turn"] = json!(c.turn);
        record["attacks"] = json!(c.attacks.len());
        record["actual"] = json!(c.actual);
        let kind = record["trace"]
            .as_str()
            .or(record["skip"].as_str())
            .unwrap();
        *counts.entry(kind.to_owned()).or_insert(0) += 1;
        if let Some(loss) = record["brier"].as_f64() {
            total += 1;
            correct += i32::from(record["favorite"] == record["actual"]);
            score += loss;
        }
        serde_json::to_writer(&mut output, &record)?;
        writeln!(output)?;
    }
    output.flush()?;
    drop(output);
    eprintln!("{counts:?}");
    assert!(total > 0);
    std::fs::rename(output_path.with_extension("tmp"), output_path)?;
    eprintln!(
        "Matched favorite {correct}/{total}, Brier {:.6}",
        score / f64::from(total)
    );
    Ok(())
}
