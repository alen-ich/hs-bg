//! Offline timing and validation on the same first-attack inputs as the overlay.
use super::*;
use crate::{hero_log::MatchLog, hero_stats::Aliases, recruit::ReplayOutcome};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::File,
    io::{BufRead, BufReader},
    sync::Arc,
    time::{Duration, Instant},
};

fn summary(name: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let n = samples.len();
    if n == 0 {
        return;
    }
    let millis = |d: Duration| d.as_secs_f64() * 1000.;
    eprintln!(
        "{name}: n={n}, median={:.2} ms, p95={:.2} ms, max={:.2} ms",
        millis(samples[n / 2]),
        millis(samples[(95 * n).div_ceil(100) - 1]),
        millis(samples[n - 1])
    );
}

struct Replay {
    match_no: usize,
    build: Option<u32>,
    opening: Arc<Opening>,
    fight: Fight,
    actual: Option<usize>,
}

fn read_fights() -> Result<(Arc<Aliases>, Vec<Replay>), Box<dyn std::error::Error>> {
    let db: Aliases =
        serde_json::from_reader(BufReader::new(File::open(env::var("HS_BG_TEST_NAMES")?)?))?;
    let db = Arc::new(db);
    let mut fights: Vec<Replay> = Vec::new();
    let mut openings = 0;
    let mut matches = BTreeMap::new();
    for path in env::split_paths(&env::var_os("HS_BG_TEST_POWER_LOG").ok_or("Missing log path")?) {
        let mut game = MatchLog::default();
        let mut seen = BTreeSet::new();
        let mut pending = BTreeMap::new();
        let mut observed = ReplayOutcome::default();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            game.line(&line);
            if let Some((key, actual)) = observed.observe(&game, &line)
                && let Some(index) = pending.remove(&key)
            {
                let index: usize = index;
                fights[index].actual = Some(actual);
            }
            if !line.contains("BLOCK_START BlockType=ATTACK ") || game.recruit_view().is_none() {
                continue;
            }
            let Some(o) = game.recruit.strip_opening() else {
                continue;
            };
            if !o.live || !seen.insert((game.id, o.turn)) {
                continue;
            }
            openings += 1;
            // Group reconnects without writing the game seed to disk.
            let key = game.recruit.replay_seed().map_or(Err(game.id), Ok);
            let next = matches.len() + 1;
            let match_no = *matches.entry(key).or_insert(next);
            let Some(mut fight) = o.prepare(|id| db.faces.get(id)) else {
                let cards = o.rows.iter().flatten();
                let reason = if o.rows.iter().any(Vec::is_empty) {
                    "empty row"
                } else if cards.clone().any(|c| Some(c.entity_id) == o.attacker) {
                    if cards.clone().any(|c| crate::strength::stats(c).is_none()) {
                        "missing or invalid stats"
                    } else {
                        "incomplete card or invalid position"
                    }
                } else {
                    "attacker missing from rows"
                };
                eprintln!("Skipping game {match_no}, turn {} ({reason})", o.turn);
                continue;
            };
            fight.pool = Arc::new(Pool::build(&db, &o.inputs[0].banned));
            pending.insert((game.id, o.turn), fights.len());
            fights.push(Replay {
                match_no,
                build: game.pick.build,
                opening: Arc::new(o.clone()),
                fight,
                actual: None,
            });
        }
    }
    eprintln!("{} prepared / {openings} live openings", fights.len());
    eprintln!("{} Solo games with openings", matches.len());
    assert!(!fights.is_empty());
    Ok((db, fights))
}

#[test]
#[ignore = "requires HS_BG_TEST_NAMES and HS_BG_TEST_POWER_LOG (one or more Solo logs)"]
fn benchmark_live_combat() -> Result<(), Box<dyn std::error::Error>> {
    let (db, fights) = read_fights()?;
    for count in [PRACTICE_RUNS, LIVE_RUNS] {
        let mut times = vec![];
        let mut full = vec![];
        for Replay { fight, .. } in &fights {
            let start = Instant::now();
            let report = Report::run(fight, count, SEED).ok_or("Failed trial")?;
            let elapsed = start.elapsed();
            assert_eq!(report.outcomes.iter().sum::<u32>(), count);
            times.push(elapsed);
            if fight.rows.iter().all(|row| row.len() == 7) {
                full.push(elapsed);
            }
        }
        summary(&format!("{count} trials"), times);
        summary(&format!("{count} trials, 7v7"), full);
    }
    let ctx = eframe::egui::Context::default();
    let mut first = vec![];
    let mut final_times = vec![];
    let mut capped = 0;
    for Replay { opening, fight, .. } in &fights {
        let (initial, elapsed, result) = live::timed_run(opening.clone(), db.clone(), &ctx);
        first.push(initial);
        final_times.push(elapsed);
        capped += usize::from(result.trials < LIVE_RUNS);
        let reference = Report::run(fight, result.trials, SEED).unwrap();
        assert_eq!(reference.outcomes, result.outcomes);
        assert_eq!(
            Estimate::new(opening, fight, &reference).impact,
            result.impact
        );
    }
    summary("Worker first report", first);
    summary("Worker final report", final_times);
    eprintln!("Time-limited fights: {capped}/{}", fights.len());
    Ok(())
}

pub(super) fn favorite(counts: [u32; 3]) -> Option<usize> {
    (0..3).find(|&i| (0..3).all(|j| i == j || counts[i] > counts[j]))
}

pub(super) fn brier(probabilities: [f64; 3], actual: usize) -> f64 {
    probabilities
        .iter()
        .enumerate()
        .map(|(i, p)| (p - f64::from(i == actual)).powi(2))
        .sum()
}

#[test]
#[ignore = "requires Solo logs, a matching catalogue and HS_BG_EVALUATION_DIR"]
fn evaluate_solo_power_logs() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{BufWriter, Write};
    let (_, fights) = read_fights()?;
    let dir = std::path::PathBuf::from(env::var_os("HS_BG_EVALUATION_DIR").ok_or("Missing dir")?);
    let mut unique = BTreeMap::new();
    let mut labels = [0; 3];
    let mut correct = [0; 3];
    let mut score = 0.;
    let mut zeros = 0;
    for replay in &fights {
        assert_eq!(replay.build, Some(258741), "Expected build 258741");
        let Some(actual) = replay.actual else {
            continue;
        };
        let key = (replay.match_no, replay.opening.turn);
        let prior = unique.entry(key).or_insert((replay, actual));
        assert_eq!(prior.1, actual, "Conflicting results for {key:?}");
    }
    assert!(!unique.is_empty(), "No confirmed outcomes");
    let count = unique.len();
    let games = unique.keys().map(|k| k.0).collect::<BTreeSet<_>>().len();
    std::fs::create_dir_all(&dir)?;
    let mut file = BufWriter::new(File::create(dir.join("solo.jsonl"))?);
    for ((match_no, turn), (replay, actual)) in unique {
        let r = Report::run(&replay.fight, LIVE_RUNS, SEED).ok_or("Failed trial")?;
        assert_eq!(r.trials, LIVE_RUNS);
        labels[actual] += 1;
        let probs = r.outcomes.map(|n| f64::from(n) / f64::from(r.trials));
        let predicted = favorite(r.outcomes);
        let loss = brier(probs, actual);
        correct[actual] += usize::from(predicted == Some(actual));
        score += loss;
        zeros += usize::from(r.outcomes[actual] == 0);
        let row = serde_json::json!({
            "match_id": match_no, "build": replay.build, "turn": turn,
            "actual": actual, "outcomes": r.outcomes, "favorite": predicted,
            "p_actual": probs[actual], "brier": loss,
            "rounded": Estimate::new(&replay.opening, &replay.fight, &r).odds,
        });
        writeln!(file, "{row}")?;
    }
    file.flush()?;
    eprintln!("{games} games, wins/losses/draws {labels:?}, correct {correct:?}");
    eprintln!(
        "{}/{count} correct, mean Brier {:.8}, zero probability {zeros}",
        correct.iter().sum::<usize>(),
        score / count as f64
    );
    Ok(())
}

#[test]
#[ignore = "requires a matching catalogue and Solo logs"]
fn compare_combat_samples() -> Result<(), Box<dyn std::error::Error>> {
    let (_, fights) = read_fights()?;
    let sizes = [10_000, 100_000];
    let mut times = [vec![], vec![]];
    let mut full = [vec![], vec![]];
    let mut scores = [0.; 2];
    let mut matches = [0; 2];
    let mut labels = [0usize; 3];
    let mut win_changes = Vec::new();
    let mut max_changes = Vec::new();
    let mut favorite_changes = 0;
    let mut displayed_changes = 0;
    let mut better = [0; 2];
    for (
        index,
        Replay {
            opening,
            fight,
            actual,
            ..
        },
    ) in fights.iter().enumerate()
    {
        let mut probs = [[0.; 3]; 2];
        let mut favorites = [None; 2];
        let mut rounded = [[0; 3]; 2];
        // Alternate order to balance warm-up. Identical seeds give both runs
        // the same first 10,000 trials, with no live deadline truncating either.
        for j in [index % 2, 1 - index % 2] {
            let start = Instant::now();
            let r = Report::run(fight, sizes[j], SEED).ok_or("Failed trial")?;
            let elapsed = start.elapsed();
            assert_eq!(r.outcomes.iter().sum::<u32>(), sizes[j]);
            times[j].push(elapsed);
            if fight.rows.iter().all(|row| row.len() == 7) {
                full[j].push(elapsed);
            }
            probs[j] = r.outcomes.map(|n| f64::from(n) / f64::from(r.trials));
            favorites[j] = favorite(r.outcomes);
            rounded[j] = Estimate::new(opening, fight, &r).odds;
        }
        let delta = |i: usize| (probs[1][i] - probs[0][i]).abs() * 100.;
        win_changes.push(delta(0));
        max_changes.push(delta(0).max(delta(1)).max(delta(2)));
        favorite_changes += usize::from(favorites[0] != favorites[1]);
        displayed_changes += usize::from(rounded[0] != rounded[1]);
        if let Some(winner) = actual {
            labels[*winner] += 1;
            let loss = probs.map(|p| brier(p, *winner));
            for j in 0..2 {
                scores[j] += loss[j];
                matches[j] += usize::from(favorites[j] == *actual);
                better[j] += usize::from(loss[j] < loss[1 - j]);
            }
        }
    }
    let scored = labels.iter().sum::<usize>();
    assert!(scored > 0, "No confirmed outcomes");
    eprintln!("Confirmed wins/losses/draws {labels:?}, n={scored}");
    for j in 0..2 {
        let n = sizes[j];
        eprintln!(
            "{n}: correct {}, mean Brier {:.8}, better on {} fights",
            matches[j],
            scores[j] / scored as f64,
            better[j]
        );
        for limit in [100, 200, 300, 500] {
            let above = times[j]
                .iter()
                .filter(|&&d| d > Duration::from_millis(limit))
                .count();
            eprintln!("{n}: over {limit} ms: {above}");
        }
        summary(&format!("{n} trials"), std::mem::take(&mut times[j]));
        summary(&format!("{n} trials, 7v7"), std::mem::take(&mut full[j]));
    }
    eprintln!("Favorite changed {favorite_changes}, rounded odds changed {displayed_changes}");
    for (name, mut changes) in [("win", win_changes), ("max across three", max_changes)] {
        changes.sort_by(f64::total_cmp);
        let n = changes.len();
        eprintln!(
            "{name} absolute change (pp): mean {:.4}, median {:.4}, p95 {:.4}, max {:.4}, >=1 pp {}",
            changes.iter().sum::<f64>() / n as f64,
            changes[n / 2],
            changes[(95 * n).div_ceil(100) - 1],
            changes[n - 1],
            changes.iter().filter(|&&d| d >= 1.).count()
        );
    }
    Ok(())
}
