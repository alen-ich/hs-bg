//! Incremental live combat. Practice and order comparisons have their own cache.
use super::{
    CombatOdds, Estimate, Fight, LIVE_RUNS, Opening, Pool, Report, SEED, engine::Simulation,
};
use crate::hero_stats::Aliases;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

const BATCH: u32 = 64;
const FIRST: u32 = 512;
const UPDATE: Duration = Duration::from_millis(32);
const MIN_TIME: Duration = Duration::from_millis(100);
const MAX_TIME: Duration = Duration::from_millis(500);

// Check the deadline and cancellation between small batches. After the first
// sample allow 60% headroom over its projected cost, within fixed bounds.
pub(super) fn simulate(
    fight: &Fight,
    cancel: &AtomicBool,
    elapsed: impl Fn() -> Duration,
    mut publish: impl FnMut(&Report, bool),
) -> Option<()> {
    let mut sim = Simulation::new(fight, SEED);
    let mut deadline = MAX_TIME;
    let mut last = None;
    let mut remaining = LIVE_RUNS;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let r = sim.advance(remaining.min(BATCH))?;
        remaining = LIVE_RUNS - r.trials;
        let now = elapsed();
        let done = remaining == 0 || now >= deadline;
        let ready = match last {
            None => r.trials >= FIRST || now >= Duration::from_millis(16),
            Some(t) => now.saturating_sub(t) >= UPDATE,
        };
        if ready || done {
            if last.is_none() {
                deadline = now
                    .mul_f64(1.6 * f64::from(LIVE_RUNS) / f64::from(r.trials))
                    .clamp(MIN_TIME, MAX_TIME);
            }
            publish(r, done);
            if done {
                return Some(());
            }
            last = Some(now);
        }
    }
}

struct Job {
    cancel: Arc<AtomicBool>,
    updates: Receiver<(Estimate, bool)>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct LiveForecast {
    opening: Option<Arc<Opening>>,
    catalogue: Option<Arc<Aliases>>,
    language: crate::i18n::Language,
    job: Option<Job>,
    pub result: Option<Estimate>,
}

impl LiveForecast {
    pub(crate) fn odds(&self) -> Option<CombatOdds> {
        self.result
            .as_ref()?
            .live_odds(self.opening.as_deref()?, self.job.is_some())
    }

    // Each job owns its channel. Late messages from an old board cannot be
    // applied to a replacement, even on a reconnect in the same turn.
    pub(crate) fn update(
        &mut self,
        opening: Option<&Opening>,
        catalogue: Option<&Arc<Aliases>>,
        ctx: &eframe::egui::Context,
    ) -> bool {
        let opening = opening.filter(|o| o.live);
        let changed = self.opening.as_deref() != opening
            || (opening.is_some()
                && (self.catalogue.as_ref().map(Arc::as_ptr) != catalogue.map(Arc::as_ptr)
                    || self.language != crate::i18n::current()));
        if changed {
            *self = Self::default();
            if let Some(o) = opening {
                let o = Arc::new(o.clone());
                self.opening = Some(o.clone());
                self.catalogue = catalogue.cloned();
                self.language = crate::i18n::current();
                self.job = Job::start(o, self.catalogue.clone(), self.language, ctx.clone());
            }
        }
        while let Some(job) = &self.job {
            match job.updates.try_recv() {
                Ok((estimate, done)) => {
                    self.result = Some(estimate);
                    if done {
                        self.job = None;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // A failed trial invalidates even a previously published prefix.
                    self.job = None;
                    self.result = None;
                }
            }
        }
        changed
    }
}

impl Job {
    fn start(
        o: Arc<Opening>,
        catalogue: Option<Arc<Aliases>>,
        language: crate::i18n::Language,
        ctx: eframe::egui::Context,
    ) -> Option<Self> {
        let (tx, updates) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new()
            .name("bg-live".into())
            .spawn(move || {
                crate::i18n::set(language);
                let Some(mut fight) = o.prepare(|id| catalogue.as_ref()?.faces.get(id)) else {
                    return;
                };
                if let Some(db) = catalogue {
                    fight.pool = Arc::new(Pool::build(&db, &o.inputs[0].banned));
                }
                let start = Instant::now();
                simulate(
                    &fight,
                    &stop,
                    || start.elapsed(),
                    |report, done| {
                        if tx.send((Estimate::new(&o, &fight, report), done)).is_ok() {
                            ctx.request_repaint();
                        }
                    },
                );
            });
        if let Err(err) = spawned {
            eprintln!("Live forecast worker: {err}");
            return None;
        }
        Some(Self { cancel, updates })
    }
}

#[cfg(test)]
pub(super) fn timed_run(
    opening: Arc<Opening>,
    db: Arc<Aliases>,
    ctx: &eframe::egui::Context,
) -> (Duration, Duration, Estimate) {
    let start = Instant::now();
    let job = Job::start(opening, Some(db), crate::i18n::current(), ctx.clone()).unwrap();
    let mut first = None;
    loop {
        let (result, done) = job.updates.recv_timeout(Duration::from_secs(3)).unwrap();
        let elapsed = start.elapsed();
        let initial = *first.get_or_insert(elapsed);
        if done {
            return (initial, elapsed, result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn fight() -> Fight {
        super::super::tests::mirrored_opening()
            .prepare(|_| None)
            .unwrap()
    }

    #[test]
    fn fast_fight_publishes_a_prefix_then_completes_without_reseeding() {
        let mut f = fight();
        let mut extra = f.rows[1][0];
        extra.id = 3;
        extra.atk = 1;
        extra.hp = 1;
        f.rows[1].push(extra);
        let mut updates = Vec::new();
        simulate(
            &f,
            &AtomicBool::new(false),
            || Duration::ZERO,
            |r, done| {
                updates.push((r.clone(), done));
            },
        )
        .unwrap();
        assert_eq!(
            updates,
            vec![
                (Report::run(&f, FIRST, SEED).unwrap(), false),
                (Report::run(&f, LIVE_RUNS, SEED).unwrap(), true),
            ]
        );
    }

    #[test]
    fn slow_fights_extend_the_budget_and_stop_at_a_batch_boundary() {
        let f = fight();
        // First 512 trials take 2, 8 and 24 ms. Slow down after the pilot
        // so that even the fast case hits its deadline.
        for (pilot_ms, limit_ms) in [(2, 100), (8, 250), (24, 500)] {
            let batches = Cell::new(0_u64);
            let clock = || {
                let n = batches.get() + 1;
                batches.set(n);
                Duration::from_micros(n.min(8) * pilot_ms * 125 + n.saturating_sub(8) * 8000)
            };
            let mut updates = vec![];
            simulate(&f, &AtomicBool::new(false), clock, |r, done| {
                updates.push((r.trials, done));
            })
            .unwrap();
            let elapsed = pilot_ms + (batches.get() - 8) * 8;
            assert!((limit_ms..limit_ms + 8).contains(&elapsed));
            assert!(updates.len() >= 3);
            assert!(
                updates
                    .windows(2)
                    .all(|pair| !pair[0].1 && pair[0].0 < pair[1].0)
            );
            let &(n, done) = updates.last().unwrap();
            assert!(done && n < LIVE_RUNS);
            assert_eq!(n, batches.get() as u32 * BATCH);
        }
    }

    #[test]
    fn cancellation_stops_after_the_first_update() {
        let stop = AtomicBool::new(false);
        let mut seen = vec![];
        let result = simulate(
            &fight(),
            &stop,
            || Duration::ZERO,
            |r, done| {
                seen.push((r.trials, done));
                stop.store(true, Ordering::Relaxed);
            },
        );
        assert!(result.is_none());
        assert_eq!(seen, [(FIRST, false)]);
    }

    #[test]
    fn a_new_board_discards_stale_results_even_on_the_same_turn() {
        let ctx = eframe::egui::Context::default();
        let mut o = super::super::tests::mirrored_opening();
        let estimate = || {
            let f = fight();
            Estimate::new(&o, &f, &Report::run(&f, FIRST, SEED).unwrap())
        };
        let (tx, updates) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut live = LiveForecast {
            opening: Some(Arc::new(o.clone())),
            job: Some(Job {
                cancel: cancel.clone(),
                updates,
            }),
            ..Default::default()
        };
        tx.send((estimate(), false)).unwrap();
        assert!(!live.update(Some(&o), None, &ctx));
        let odds = live.odds().unwrap();
        assert!(odds.running && odds.partial);
        assert_eq!(live.result.as_ref().unwrap().trials, FIRST);
        tx.send((estimate(), true)).unwrap();
        o.rows[0][0].health = None;
        assert!(live.update(Some(&o), None, &ctx));
        assert!(cancel.load(Ordering::Relaxed));
        assert!(live.odds().is_none());
        o.live = false;
        live.update(Some(&o), None, &ctx);
        assert!(live.opening.is_none() && live.job.is_none());
    }
}
