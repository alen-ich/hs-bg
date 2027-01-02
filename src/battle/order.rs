use super::{Fight, PRACTICE_RUNS as RUNS, Report, SEED, Trigger};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

pub(crate) struct Comparison {
    pub text: String,
    pub slots: Vec<u32>,
    pub win: Option<[u32; 2]>,
}

impl Comparison {
    fn note(text: String) -> Self {
        Self {
            text,
            slots: Vec::new(),
            win: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Search {
    active: Option<JoinHandle<Option<Comparison>>>,
    pending: Option<Fight>,
    cancel: Arc<AtomicBool>,
}

impl Search {
    pub(super) fn reset(&mut self, fight: Option<Fight>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.pending = fight;
    }

    pub(super) fn poll(&mut self) -> Option<Comparison> {
        if self.active.as_ref().is_some_and(|t| !t.is_finished()) {
            return None;
        }
        if let Some(done) = self.active.take() {
            let result = done.join().ok().flatten();
            if !self.cancel.load(Ordering::Relaxed) {
                return result;
            }
        }
        // Coalesce rapid shop updates. Never queue more than the newest board.
        if let Some(f) = self.pending.take() {
            self.cancel = Arc::default();
            let cancel = self.cancel.clone();
            let language = crate::i18n::current();
            self.active = std::thread::Builder::new()
                .name("bg-order".into())
                .spawn(move || {
                    crate::i18n::set(language);
                    search(&f, &cancel)
                })
                .ok();
        }
        None
    }
}

fn next(p: &mut [usize]) -> bool {
    let Some(i) = (1..p.len()).rev().find(|&i| p[i - 1] < p[i]) else {
        return false;
    };
    let j = (i..p.len()).rev().find(|&j| p[j] > p[i - 1]).unwrap();
    p.swap(i - 1, j);
    p[i..].reverse();
    true
}

fn protects_core(f: &Fight, order: &[usize]) -> bool {
    order.iter().enumerate().all(|(pos, &idx)| {
        !matches!(
            f.rows[0][idx].trigger,
            Trigger::Abomination
                | Trigger::Titus
                | Trigger::Crasher
                | Trigger::Colossus
                | Trigger::Slamma
        ) || (pos >= idx
            && order[pos + 1..]
                .iter()
                .all(|&behind| behind >= idx || !f.rows[0][behind].deathrattle))
    })
}

fn describe(f: &Fight, p: &[usize]) -> String {
    let mut order: Vec<_> = (0..p.len()).collect();
    let mut steps = Vec::new();
    let label = |idx: usize| {
        let u = f.rows[0][idx];
        format!("№{} ({}/{})", idx + 1, u.atk, u.hp)
    };
    for (i, &idx) in p.iter().enumerate() {
        if order[i] == idx {
            continue;
        }
        let j = order.iter().position(|&v| v == idx).unwrap();
        let end = p.iter().position(|&v| v == order[i]).unwrap();
        if end > i && order[i + 1..=end] == p[i..end] {
            steps.push(tf!(
                "{} на {}-е место",
                "{} to slot {}",
                label(order[i]),
                end + 1
            ));
            order[i..=end].rotate_left(1);
        } else {
            steps.push(tf!("{} на {}-е место", "{} to slot {}", label(idx), i + 1));
            order[i..=j].rotate_right(1);
        }
    }
    tf!(
        "Перемести по очереди (№ до перестановки)\n{}",
        "Move in order (original slots)\n{}",
        steps.join("\n")
    )
}

// Seven slots fit inline. No heap allocation for individual permutations.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Candidate {
    score: std::cmp::Reverse<u32>,
    changes: u8,
    slots: [u8; 7],
}

fn rank(
    f: &Fight,
    candidates: &mut Vec<Candidate>,
    n: u32,
    seed: u64,
    keep: usize,
    cancel: &AtomicBool,
) -> Option<()> {
    let mut test = f.clone();
    for candidate in candidates.iter_mut() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        for (u, i) in test.rows[0].iter_mut().zip(candidate.slots) {
            *u = f.rows[0][usize::from(i)];
        }
        candidate.score = std::cmp::Reverse(
            Report::run(&test, n, seed).map_or(0, |r| 2 * r.outcomes[0] + r.outcomes[2]),
        );
    }
    if candidates.len() > keep {
        candidates.select_nth_unstable(keep);
        candidates.truncate(keep);
    }
    Some(())
}

#[cfg(test)]
pub(super) fn best(f: &Fight) -> Option<String> {
    search(f, &AtomicBool::new(false)).map(|result| result.text)
}

fn search(f: &Fight, cancel: &AtomicBool) -> Option<Comparison> {
    let n = f.rows[0].len();
    if !f.reorder || f.first.is_some() || !(2..=7).contains(&n) || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut order: Vec<_> = (0..n).collect();
    let mut candidates = Vec::with_capacity((1..=n).product::<usize>());
    while next(&mut order) {
        if protects_core(f, &order) {
            let mut c = Candidate::default();
            for (i, &slot) in order.iter().enumerate() {
                c.slots[i] = slot as u8;
                c.changes += u8::from(i != slot);
            }
            candidates.push(c);
        }
    }
    let count = candidates.len();
    if count > 120 {
        rank(f, &mut candidates, 12, SEED + 1, 120, cancel)?;
    }
    rank(f, &mut candidates, 96, SEED + 2, 8, cancel)?;
    rank(f, &mut candidates, 512, SEED + 3, 1, cancel)?;
    let slots = candidates.first()?.slots.map(usize::from);
    let winner = &slots[..n];
    let mut test = f.clone();
    test.rows[0] = winner.iter().map(|&i| f.rows[0][i]).collect();
    let before = Report::run(f, 2 * RUNS, SEED + 33)?;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let after = Report::run(&test, 2 * RUNS, SEED + 33)?;
    let pct = |r: &Report| 100.0 * f64::from(r.outcomes[0]) / f64::from(r.trials);
    if after.score() <= before.score() + 0.04
        || pct(&after) <= pct(&before) + 5.0
        || after
            .exact_lethal(0)
            .zip(before.exact_lethal(0))
            .is_some_and(|(a, b)| a > b + 40)
    {
        return Some(Comparison::note(tf!(
            "Проверено вариантов · {count}\nУверенного прироста нет",
            "Checked {count} options\nNo clear gain"
        )));
    }
    if let Some(grown) = f.stronger_opponent() {
        let reordered = test.stronger_opponent()?;
        let a = Report::run(&grown, RUNS, SEED + 37)?;
        let b = Report::run(&reordered, RUNS, SEED + 37)?;
        if b.score() + 0.02 < a.score()
            || b.exact_lethal(0)
                .zip(a.exact_lethal(0))
                .is_some_and(|(x, y)| x > y + 20)
        {
            return Some(Comparison::note(
                tr!(
                    "После усиления соперника перестановка рискованна",
                    "Risky after opponent growth"
                )
                .into(),
            ));
        }
    }
    Some(Comparison {
        slots: winner.iter().map(|&i| i as u32 + 1).collect(),
        win: Some([pct(&before).round() as u32, pct(&after).round() as u32]),
        text: tf!(
            "Пробный бой · победа {:.0}% → {:.0}%\n{}",
            "Practice combat · win {:.0}% → {:.0}%\n{}",
            pct(&before),
            pct(&after),
            describe(f, winner)
        ),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn enumerates_every_seven_slot_order_once() {
        let mut p = [0, 1, 2, 3, 4, 5, 6];
        let mut n = 1;
        while super::next(&mut p) {
            n += 1;
        }
        assert_eq!(n, 5040);
        assert_eq!(p, [6, 5, 4, 3, 2, 1, 0]);
    }
}
