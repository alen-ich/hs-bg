use super::{
    Fight, Trigger, Unit,
    rules::{Pool, Side, Tribe},
};
mod effects;
mod start;

// Each trial owns its rows. A cursor points to the next attack, not a
// particular minion, so deaths to the left must shift it along with the row.
#[derive(Default)]
struct Row {
    side: Side,
    pool: std::sync::Arc<Pool>,
    units: Vec<Unit>,
    next: usize,
    undead_bonus: i64,
    gem_bonus: [i64; 2],
}

struct Random(u64);
impl Random {
    fn pick(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize % n
    }
}

impl Row {
    fn attacker(&self) -> Option<usize> {
        (0..self.units.len())
            .map(|i| (self.next + i) % self.units.len())
            .find(|&i| self.units[i].atk > 0)
    }

    fn target(&self, rng: &mut Random) -> usize {
        let exposed = self.units.iter().any(|u| !u.stealth);
        let taunt = self
            .units
            .iter()
            .any(|u| u.taunt && (!exposed || !u.stealth));
        self.choose(rng, |u| (!exposed || !u.stealth) && (!taunt || u.taunt))
            .unwrap()
    }

    fn shields(&self) -> usize {
        self.units.iter().filter(|u| u.shield).count()
    }

    fn insert(&mut self, index: usize, mut token: Unit, rng: &mut Random) -> bool {
        let fits = self.units.len() < 7;
        if fits {
            self.side.next_id += 1;
            token.id = u32::MAX - self.side.next_id;
            token.max_hp = token.hp;
            self.on_summon(&mut token);
            if token.undead {
                token.atk += self.undead_bonus;
            }
            self.units.insert(index, token);
            if token.trigger == Trigger::Smuggler {
                self.gains();
            }
            if index < self.next {
                self.next += 1;
            }
        }
        let mut shields = 0;
        let mut team = 0;
        let mut colossi = [0; 7];
        let mut count = 0;
        for (i, u) in self.units.iter_mut().enumerate() {
            if fits && i == index {
                continue;
            }
            match u.trigger {
                Trigger::Colossus if !fits => {
                    colossi[count] = 10 * u.mult;
                    count += 1;
                }
                Trigger::Abomination if token.undead => {
                    let bonus = (if fits { 2 } else { 6 }) * u.mult;
                    u.buff(bonus, bonus);
                }
                Trigger::Crasher if !fits => team += 2 * u.mult,
                Trigger::Deflect if fits && token.mech => {
                    u.buff(2 * u.mult, 0);
                    shields += i64::from(!u.shield);
                    u.shield = true;
                }
                _ => {}
            }
        }
        for u in &mut self.units {
            u.buff(team, team);
        }
        self.keywords(shields, rng);
        for bonus in &colossi[..count] {
            let high = self.units.iter().map(|u| u.hp).max().unwrap();
            if let Some(i) = self.choose(rng, |u| u.hp == high) {
                self.units[i].buff(*bonus, *bonus);
            }
        }
        fits
    }

    fn choose(&self, rng: &mut Random, filter: impl Fn(&Unit) -> bool) -> Option<usize> {
        let mut choices = [0; 7];
        let mut n = 0;
        for (i, u) in self.units.iter().enumerate() {
            if filter(u) {
                choices[n] = i;
                n += 1;
            }
        }
        (n > 0).then(|| choices[rng.pick(n)])
    }

    fn shields_lost(&mut self, before: usize) {
        let lost = before.saturating_sub(self.shields());
        if lost == 0 {
            return;
        }
        let bonus = self
            .units
            .iter()
            .filter(|c| c.hp > 0 && c.trigger == Trigger::Hammer)
            .map(|c| c.amount.max(c.mult))
            .sum::<i64>()
            * lost as i64;
        for c in self.units.iter_mut().filter(|c| c.hp > 0) {
            c.buff(bonus, bonus);
        }
    }

    fn deaths(&mut self, rng: &mut Random) {
        // Remove the whole damage batch before resolving friendly summons.
        let mut dead = [None; 7];
        let mut removed = 0;
        for (i, item) in dead.iter_mut().enumerate().take(self.units.len()) {
            let at = i - removed;
            if self.units[at].hp <= 0 {
                *item = Some((at, self.units.remove(at)));
                if at < self.next {
                    self.next -= 1;
                }
                removed += 1;
            }
        }
        if removed == 0 {
            return;
        }
        if dead
            .iter()
            .flatten()
            .any(|(_, c)| c.trigger == Trigger::Smuggler)
        {
            self.gains();
        }
        for (_, c) in dead.iter().flatten() {
            self.on_loss(*c);
        }
        let mut added = 0;
        for (at, c) in dead.into_iter().flatten() {
            added += self.rattles(c, at + added, rng);
            // Reborn is a single return even when Titus repeats a Deathrattle.
            if c.reborn {
                let copy = Unit {
                    sacrifice: false,
                    golem: false,
                    rituals: 0,
                    assemblers: [0; 2],
                    frogs: 0,
                    progress: 0,
                    deathrattle: c.trigger.handles_deathrattle() || c.trigger == Trigger::Reward,
                    returned: true,
                    reborn: false,
                    hp: 1,
                    atk: c.base_attack,
                    shield: c.base_shield,
                    venom: c.base_venom,
                    ..c
                };
                added += usize::from(self.insert(at + added, copy, rng));
            }
        }
    }

    // Both death and Macaw use the same effect. Recompute free slots and
    // valid targets on every repeat. Only surviving copies of Titus count.
    fn rattles(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        if !c.grants_card
            && !c.extra_rattle()
            && (!c.trigger.handles_deathrattle() || c.trigger == Trigger::Leeroy)
        {
            return 0;
        }
        let times = 1
            + i64::from(self.side.tribute)
            + self
                .units
                .iter()
                .filter(|u| u.trigger == Trigger::Titus)
                .map(|u| u.mult)
                .sum::<i64>();
        let mut added = 0;
        for _ in 0..times {
            if c.grants_card {
                self.resource(c.mult, rng);
            }
            match c.trigger {
                Trigger::Skull | Trigger::Mummifier => {
                    let reborn = c.trigger == Trigger::Mummifier;
                    for _ in 0..if reborn { c.mult } else { 1 } {
                        let Some(i) = self.choose(rng, |u| {
                            u.undead && (!reborn || (!u.reborn && u.id != c.id))
                        }) else {
                            break;
                        };
                        let u = &mut self.units[i];
                        if reborn {
                            u.reborn = true;
                            self.keywords(1, rng);
                        } else {
                            u.buff(c.mult, 2 * c.mult);
                        }
                    }
                }
                Trigger::Plague => {
                    self.undead_bonus += 2 * c.mult;
                    for u in self.units.iter_mut().filter(|c| c.undead) {
                        u.buff(2 * c.mult, 0);
                    }
                }
                Trigger::Warghoul => {
                    // Macaw leaves the source in its slot. On death the
                    // source has already been removed, leaving a gap.
                    let present = self.units.iter().position(|u| u.id == c.id);
                    let left = present.unwrap_or(at).checked_sub(1);
                    let right = present.map_or(at + added, |i| i + 1);
                    let candidates = [left, Some(right)].map(|idx| {
                        let i = idx?;
                        let other = *self.units.get(i)?;
                        (other.deathrattle && other.trigger != Trigger::Warghoul)
                            .then_some((i, other))
                    });
                    let both = candidates.iter().all(Option::is_some);
                    let choice = if both && c.mult == 1 {
                        Some(rng.pick(2))
                    } else {
                        None
                    };
                    let mut shift = 0;
                    for (side, pair) in candidates.into_iter().enumerate() {
                        if let Some((i, ally)) = pair
                            && choice.is_none_or(|v| v == side)
                        {
                            shift += self.rattles(ally, i + 1 + shift, rng);
                        }
                    }
                    added += shift;
                }
                Trigger::Upheaver([a, h]) => {
                    for u in self.units.iter_mut().filter(|u| u.elemental) {
                        u.buff(i64::from(a) * c.mult, i64::from(h) * c.mult);
                    }
                }
                Trigger::Champion => {
                    for stat in &mut self.gem_bonus {
                        *stat += c.mult;
                    }
                }
                Trigger::Spawn {
                    count,
                    attack,
                    health,
                    taunt,
                    reborn,
                    undead,
                    mech,
                } => {
                    let token = Unit {
                        atk: attack,
                        hp: health,
                        taunt,
                        reborn,
                        base_hp: health,
                        base_attack: attack,
                        undead,
                        mech,
                        tribe: if undead {
                            Tribe::Undead
                        } else if mech {
                            Tribe::Mech
                        } else if c.tribe == Tribe::Beast || taunt {
                            Tribe::Beast
                        } else {
                            Tribe::Neutral
                        },
                        tier: Some(1),
                        mult: 1,
                        ..Default::default()
                    };
                    for _ in 0..count {
                        added += usize::from(self.insert(at + added, token, rng));
                    }
                }
                Trigger::Underrot | Trigger::Infestor => {
                    let infestor = c.trigger == Trigger::Infestor;
                    let attack = if infestor { 1 + c.atk } else { 1 };
                    let tentacle = Unit {
                        atk: attack,
                        tribe: Tribe::Aberration,
                        hp: 1,
                        base_attack: 1,
                        base_hp: 1,
                        tier: Some(1),
                        mult: 1,
                        ..Default::default()
                    };
                    for _ in 0..c.mult * if infestor { 2 } else { 1 } {
                        added += usize::from(self.insert(at + added, tentacle, rng));
                    }
                    if !infestor {
                        for u in &mut self.units {
                            u.buff(c.mult, 0);
                        }
                    }
                }
                _ => {
                    added += self.other_rattle(c, at + added, rng);
                }
            }
            if c.extra_rattle() {
                added += self.attached_rattles(c, at + added, rng);
            }
        }
        added
    }

    fn rally(&mut self, attacker: usize, rng: &mut Random) -> usize {
        let c = self.units[attacker];
        if c.rally {
            let gems = self
                .units
                .iter()
                .filter(|u| u.trigger == Trigger::Banner)
                .map(|u| u.mult * 3)
                .sum();
            self.gems(gems, |_| true, rng);
            if c.grants_card {
                self.resource(c.mult, rng);
            }
        }
        match c.trigger {
            Trigger::Macaw => {
                // An unsupported leftmost Deathrattle still occupies its place.
                let Some((i, &source)) = self
                    .units
                    .iter()
                    .enumerate()
                    .find(|(i, u)| *i != attacker && u.deathrattle)
                else {
                    return attacker;
                };
                let mut added = 0;
                for _ in 0..c.mult {
                    added += self.rattles(source, i + 1 + added, rng);
                }
                if i < attacker {
                    return attacker + added;
                }
            }
            Trigger::Bully => self.gems(4 * c.mult, |u| u.id == c.id, rng),
            Trigger::Refiner => {
                for v in &mut self.gem_bonus {
                    *v += c.mult;
                }
            }
            Trigger::Last => self.menagerie(attacker, rng),
            Trigger::Camper | Trigger::Bonker => self.gems(
                c.mult,
                |u| (u.id == c.id) == (c.trigger == Trigger::Camper),
                rng,
            ),
            _ => {}
        }
        attacker
    }

    fn attacked(&mut self, target: usize, rng: &mut Random) {
        let d = self.units[target];
        if d.trigger == Trigger::Defense {
            for _ in 0..d.mult {
                let Some(i) = self.choose(rng, |u| u.id != d.id && !u.shield) else {
                    break;
                };
                self.units[i].shield = true;
                self.keywords(1, rng);
            }
        }
    }
}

impl Unit {
    fn damage(&mut self, n: i64) {
        if n <= 0 {
            return;
        }
        if self.shield {
            self.shield = false;
        } else {
            self.hp -= n;
        }
    }
}

fn settle(us: &mut Row, them: &mut Row, rng: &mut Random) {
    // Avenge can cause another death batch. Never reprocess the same death.
    for _ in 0..32 {
        us.deaths(rng);
        them.deaths(rng);
        us.space(rng);
        them.space(rng);
        for row in [&mut *us, &mut *them] {
            let mut count = 0;
            for c in &mut row.units {
                if c.trigger == Trigger::ShieldMission && c.progress == 0 && c.atk >= 6 && !c.shield
                {
                    c.progress = 1;
                    c.shield = true;
                    count += 1;
                }
            }
            if count > 0 {
                row.keywords(count, rng);
            }
        }
        if us.side.shots.is_empty() && them.side.shots.is_empty() {
            break;
        }
        shots(us, them, rng);
        shots(them, us, rng);
    }
}
fn shots(from: &mut Row, to: &mut Row, rng: &mut Random) {
    let before = to.shields();
    for amount in from.side.shots.drain(..) {
        if let Some(high) = to.units.iter().map(|u| u.hp).max().filter(|&v| v > 0)
            && let Some(i) = to.choose(rng, |u| u.hp == high)
        {
            to.units[i].damage(amount);
        }
    }
    to.shields_lost(before);
}

fn hit(target: &mut Unit, source: &mut Unit) {
    if source.atk <= 0 {
        return;
    }
    if target.shield {
        target.shield = false;
        return;
    }
    target.hp -= source.atk;
    if source.venom {
        target.hp = 0;
        source.venom = source.poison;
    }
}

fn strike(us: &mut Row, them: &mut Row, attacker: usize, rng: &mut Random) {
    let t = them.target(rng);
    let attacker = us.rally(attacker, rng);
    us.units[attacker].stealth = false;
    let actor = us.units[attacker];
    match actor.trigger {
        Trigger::Straight => {
            let d = &mut them.units[t];
            d.shield = false;
            d.taunt = false;
            d.reborn = false;
            d.venom = false;
            d.wind = false;
            d.resilient = false;
        }
        Trigger::Underdog => us.units[attacker].buff(them.units[t].atk * actor.mult, 0),
        Trigger::Ravager | Trigger::Golem => {
            let before = them.shields();
            if actor.trigger == Trigger::Ravager {
                let mut neighbors = [
                    t.checked_sub(1),
                    (t + 1 < them.units.len()).then_some(t + 1),
                ];
                if actor.mult == 1 && neighbors.iter().all(Option::is_some) {
                    neighbors[rng.pick(2)] = None;
                }
                for j in neighbors.into_iter().flatten() {
                    them.units[j].damage(actor.atk);
                }
                them.units[t].damage(actor.atk);
            } else if us.units.len() < 7 {
                let golem = Unit::body(
                    actor.atk * actor.mult,
                    actor.hp * actor.mult,
                    Tribe::Neutral,
                );
                us.insert(attacker + 1, golem, rng);
                let a = &mut us.units[attacker + 1];
                let d = &mut them.units[t];
                hit(d, a);
                hit(a, d);
                if d.hp <= 0 && d.trigger == Trigger::Leeroy {
                    a.hp = 0;
                }
            }
            them.shields_lost(before);
            if them.units[t].hp <= 0 {
                settle(us, them, rng);
                return;
            }
        }
        _ => {}
    }
    them.attacked(t, rng);
    let shields = |row: &Row| row.units.iter().filter(|c| c.shield).count();
    let initial = [shields(us), shields(them)];
    let a = &mut us.units[attacker];
    let d = &mut them.units[t];
    let power = a.atk;
    let initial_hp = d.hp;
    if d.resilient {
        a.atk = (power + 1) / 2;
    }
    hit(d, a);
    a.atk = power;
    hit(a, d);
    let excess = (-d.hp).max(0);
    if d.trigger == Trigger::Hungry && d.hp < initial_hp && !them.side.hand.is_empty() {
        let n = them.side.hand.len();
        them.side.hand[rng.pick(n)].buff(2 * d.mult, d.mult);
    }
    let mut kill_attacker = d.hp <= 0 && d.trigger == Trigger::Leeroy;
    if a.hp <= 0 && a.trigger == Trigger::Leeroy {
        d.hp = 0;
    }
    if a.cleave {
        for j in [t.checked_sub(1), Some(t + 1)].into_iter().flatten() {
            if let Some(other) = them.units.get_mut(j) {
                hit(other, a);
                kill_attacker |= other.hp <= 0 && other.trigger == Trigger::Leeroy;
            }
        }
    }
    if excess > 0 && a.trigger == Trigger::Overkill {
        let mut near = [
            t.checked_sub(1),
            (t + 1 < them.units.len()).then_some(t + 1),
        ];
        if a.mult == 1 && near.iter().all(Option::is_some) {
            near[rng.pick(2)] = None;
        }
        for j in near.into_iter().flatten() {
            them.units[j].damage(excess);
        }
    }
    if kill_attacker {
        a.hp = 0;
    }
    us.shields_lost(initial[0]);
    them.shields_lost(initial[1]);
    settle(us, them, rng);
}

// Winner index, survivor damage. A missing tier affects damage only.
fn trial(f: &Fight, rng: &mut Random) -> Option<(usize, Option<i32>)> {
    let mut rows = f.rows.each_ref().map(|v| {
        let mut units = Vec::with_capacity(7);
        units.extend_from_slice(v);
        Row {
            units,
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            pool: f.pool.clone(),
            side: Side::default(),
        }
    });
    for (i, row) in rows.iter_mut().enumerate() {
        for u in &mut row.units {
            if u.trigger == Trigger::ShieldMission && (u.atk >= 6 || u.shield) {
                u.progress = 1;
            }
        }
        row.gains();
        row.side = f.sides[i].clone();
        row.side.automata = row
            .units
            .iter()
            .filter(|u| u.trigger == Trigger::Automaton)
            .count() as i64;
        if f.first.is_some() && row.units.len() < 7 {
            for u in &mut row.units {
                if matches!(u.trigger, Trigger::Forager | Trigger::Builder) {
                    u.progress = u.mult;
                }
            }
        }
        row.undead_bonus = i64::from(f.undead[i].max(0));
        row.gem_bonus = f.gems[i].map(|v| i64::from(v.max(0)));
    }
    let mut side = if let Some((side, index)) = f.first {
        rows[side].next = index;
        side
    } else {
        let [us, them] = &mut rows;
        start::prepare(us, them, f.tier[0], rng);
        match rows[0].units.len().cmp(&rows[1].units.len()) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            _ => rng.pick(2),
        }
    };
    for _ in 0..256 {
        if rows.iter().any(|r| r.units.is_empty()) {
            let Some(win) = rows.iter().position(|r| !r.units.is_empty()) else {
                return Some((2, Some(0)));
            };
            let dmg = f.tier[win].zip(f.cap).and_then(|(tier, cap)| {
                let stars = rows[win]
                    .units
                    .iter()
                    .map(|u| u.tier)
                    .sum::<Option<i32>>()?;
                Some((tier + stars).min(cap))
            });
            return Some((win, dmg));
        }
        let [left, right] = &mut rows;
        let (us, them) = if side == 0 {
            (left, right)
        } else {
            (right, left)
        };
        side ^= 1;
        let Some(i) = us.attacker() else {
            if them.attacker().is_none() {
                return Some((2, Some(0)));
            }
            continue;
        };
        let wind = us.units[i].wind;
        let returned = us.units[i].returned;
        let id = us.units[i].id;
        us.next = i + 1;
        strike(us, them, i, rng);
        if wind
            && !them.units.is_empty()
            && let Some(index) = us
                .units
                .iter()
                .position(|u| u.id == id && u.returned == returned)
        {
            strike(us, them, index, rng);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Report {
    pub outcomes: [u32; 3],
    pub damage: [Option<i64>; 2],
    pub lethal: [Option<u32>; 2],
    pub trials: u32,
}

impl Report {
    pub fn run(f: &Fight, n: u32, seed: u64) -> Option<Self> {
        let mut rng = Random(seed);
        let mut r = Self {
            outcomes: [0; 3],
            damage: [Some(0); 2],
            lethal: f.life.map(|hp| hp.map(|_| 0)),
            trials: n,
        };
        for _ in 0..n {
            let (win, dmg) = trial(f, &mut rng)?;
            r.outcomes[win] += 1;
            if win == 2 {
                continue;
            }
            let victim = 1 - win;
            r.damage[victim] = r.damage[victim]
                .zip(dmg)
                .map(|(total, d)| total + i64::from(d));
            r.lethal[victim] = r.lethal[victim]
                .zip(dmg)
                .zip(f.life[victim])
                .map(|((total, d), hp)| total + u32::from(d >= hp));
        }
        Some(r)
    }
    pub fn score(&self) -> f64 {
        (self.outcomes[0] as f64 + self.outcomes[2] as f64 * 0.5) / self.trials as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn unit(id: u32, atk: i64, hp: i64) -> Unit {
        Unit {
            id,
            atk,
            hp,
            base_attack: atk,
            mult: 1,
            tier: Some(3),
            ..Default::default()
        }
    }
    fn fight(left: Vec<Unit>, right: Vec<Unit>) -> Fight {
        Fight {
            rows: [left, right],
            gems: Default::default(),
            undead: Default::default(),
            tier: [Some(5), Some(6)],
            life: [Some(30), Some(6)],
            cap: Some(5),
            first: None,
            partial: false,
            reorder: true,
            growth: None,
            pool: Default::default(),
            sides: Default::default(),
        }
    }
    fn row(units: Vec<Unit>) -> Row {
        Row {
            units,
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            ..Default::default()
        }
    }
    fn effect(id: u32, key: &str, dr: bool) -> Unit {
        let card = crate::recruit::RecruitCard {
            entity_id: id,
            card_id: Some(key.into()),
            attack: Some(4),
            health: Some(5),
            combat: crate::recruit::CombatTraits {
                deathrattle: dr,
                ..Default::default()
            },
            ..Default::default()
        };
        super::super::unit(&card, None, &mut false, &mut true).unwrap()
    }

    #[test]
    fn surviving_titus_repeats_only_the_rattle() {
        let mut source = effect(1, "BG29_611", true);
        source.reborn = true;
        source.hp = 0;
        let mut r = row(vec![
            source,
            effect(2, "BG25_354_G", false),
            effect(3, "BG25_354", false),
        ]);
        r.units[2].hp = 0;
        r.deaths(&mut Random(7));
        assert_eq!(r.units.len(), 5);
        assert!(r.units[..3].iter().all(|u| u.mech && u.atk == 1));
        assert!(r.units[3].returned && !r.units[3].reborn);
        assert_eq!(r.units[4].id, 2);
    }

    #[test]
    fn warghoul_triggers_neighbors_and_never_another_warghoul() {
        let mut r = row(vec![
            effect(1, "BG29_611", true),
            effect(2, "BG34_Giant_331_G", true),
            effect(3, "BG28_300", true),
        ]);
        r.units[1].hp = 0;
        r.deaths(&mut Random(9));
        assert_eq!(r.units.len(), 5);
        assert!(r.units[1].mech && r.units[3].undead && r.units[4].undead);
        let mut r = row(vec![
            effect(1, "BG34_Giant_331", true),
            effect(2, "BG34_Giant_331", true),
            effect(3, "BG28_300", true),
        ]);
        r.units[0].hp = 0;
        r.deaths(&mut Random(9));
        assert_eq!(r.units.len(), 2);
    }

    #[test]
    fn opposing_undead_bonus_affects_summons_only() {
        let mut f = fight(vec![unit(1, 5, 10)], vec![effect(2, "BG28_300", true)]);
        f.first = Some((0, 0));
        assert_eq!(trial(&f, &mut Random(2)).unwrap().0, 0);
        f.undead[1] = 34;
        assert_eq!(trial(&f, &mut Random(2)).unwrap().0, 1);
        f.rows[1][0] = unit(2, 1, 1);
        f.rows[1][0].undead = true;
        assert_eq!(trial(&f, &mut Random(2)).unwrap().0, 0);
    }

    #[test]
    fn macaw_replays_the_observed_elemental_buff_with_titus() {
        let mut source = effect(1, "BG37_014", true);
        assert!(!source.trigger.handles_deathrattle());
        source.trigger = Trigger::Upheaver([15, 10]);
        source.elemental = true;
        let mut r = row(vec![
            effect(2, "BGS_078", false),
            source,
            Unit {
                elemental: true,
                ..unit(3, 1, 2)
            },
            effect(4, "BG25_354", false),
        ]);
        r.rally(0, &mut Random(1));
        assert_eq!((r.units[2].atk, r.units[2].hp), (31, 22));
        assert_eq!(r.units[1].atk, 34);
        assert_eq!(r.units[0].atk, 4);
        assert_eq!(r.units[3].atk, 4);
    }

    #[test]
    fn macaw_preserves_attacker_after_leftward_summons_and_does_not_skip_unknowns() {
        let mut r = row(vec![
            effect(1, "BG29_611", true),
            effect(2, "TB_BaconUps_135", false),
            effect(3, "BG25_354", false),
        ]);
        let mut enemy = row(vec![unit(4, 2, 10)]);
        r.next = 2;
        strike(&mut r, &mut enemy, 1, &mut Random(4));
        assert_eq!(r.units.len(), 7);
        assert_eq!(r.next, 6);
        assert_eq!((r.units[5].id, r.units[5].hp, enemy.units[0].hp), (2, 3, 6));
        assert!(r.units[1..5].iter().all(|u| u.mech));
        let mut blocked = row(vec![
            effect(1, "BGS_078", false),
            effect(2, "UNKNOWN", true),
            effect(3, "BG28_300", true),
        ]);
        blocked.rally(0, &mut Random(1));
        assert_eq!(blocked.units.len(), 3);
    }

    #[test]
    fn overflow_selects_highest_health_without_fitting_an_eighth_body() {
        let mut r = row(vec![
            effect(1, "BG28_300_G", true),
            effect(2, "BG37_039", false),
            unit(3, 2, 30),
            unit(4, 2, 2),
            unit(5, 2, 2),
            unit(6, 2, 2),
            unit(7, 2, 2),
        ]);
        r.undead_bonus = 5;
        r.units[0].hp = 0;
        r.deaths(&mut Random(1));
        assert_eq!(r.units.len(), 7);
        assert_eq!(r.units[0].atk, 6);
        assert_eq!((r.units[2].atk, r.units[2].hp), (32, 60));
        assert_eq!(r.units[1].hp, 5);
    }

    #[test]
    fn tentacles_scale_from_the_dying_body_and_receive_team_attack_after_summoning() {
        let mut r = row(vec![
            effect(1, "BG37_051", true),
            effect(2, "BG36_116_G", true),
            unit(3, 1, 1),
        ]);
        r.units[0].atk = 11;
        r.units[0].hp = 0;
        r.units[1].hp = 0;
        r.deaths(&mut Random(2));
        assert_eq!(
            r.units.iter().map(|c| c.atk).collect::<Vec<_>>(),
            [14, 14, 3, 3, 3]
        );
        assert!(r.units.iter().all(|c| c.hp == 1));
    }

    #[test]
    fn blood_gem_modifiers_apply_to_allies_and_respect_golden_rally() {
        let mut r = row(vec![
            effect(1, "BG23_017", true),
            effect(2, "BG20_104_G", false),
            unit(3, 3, 3),
        ]);
        r.gem_bonus = [2, 3];
        r.units[0].hp = 0;
        r.deaths(&mut Random(2));
        r.rally(0, &mut Random(2));
        assert_eq!((r.units[0].atk, r.units[0].hp), (4, 5));
        assert_eq!((r.units[1].atk, r.units[1].hp), (11, 13));
    }

    #[test]
    fn defense_grants_shields_before_cleave_and_hammer_counts_only_losses() {
        let mut us = row(vec![Unit {
            cleave: true,
            ..unit(1, 3, 30)
        }]);
        let mut enemy = row(vec![
            unit(2, 1, 1),
            effect(3, "BG37_182_G", false),
            effect(4, "BG37_019", false),
        ]);
        enemy.units[1].taunt = true;
        strike(&mut us, &mut enemy, 0, &mut Random(7));
        assert_eq!(enemy.units.len(), 3);
        assert!(enemy.units.iter().all(|c| !c.shield));
        assert_eq!(enemy.units[0].hp, 3);
        assert_eq!(enemy.units[1].hp, 4);
    }

    #[test]
    fn damage_uses_survivors_tier_and_observed_cap() {
        let mut f = fight(vec![unit(1, 10, 20)], vec![unit(2, 1, 1)]);
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.outcomes, [32, 0, 0]);
        assert_eq!(r.damage, [Some(0), Some(160)]);
        assert_eq!(r.lethal, [Some(0), Some(0)]);
        f.cap = Some(i32::MAX);
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.damage[1], Some(256));
        assert_eq!(r.lethal[1], Some(32));
        f.tier[0] = None;
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.damage[1], None);
        assert_eq!(r.lethal[1], None);
        assert_eq!(r.outcomes, [32, 0, 0]);
    }
    #[test]
    fn simultaneous_damage_draws_and_zero_attack_stalls() {
        for a in [0, 4] {
            let f = fight(vec![unit(1, a, 4)], vec![unit(2, a, 4)]);
            assert_eq!(Report::run(&f, 10, 1).unwrap().outcomes, [0, 0, 10]);
        }
    }
    #[test]
    fn venom_is_consumed_after_damage_not_after_shield() {
        let mut v = Unit {
            venom: true,
            ..unit(1, 1, 1)
        };
        let mut d = Unit {
            shield: true,
            ..unit(2, 5, 50)
        };
        hit(&mut d, &mut v);
        assert!(v.venom && !d.shield && d.hp == 50);
        hit(&mut d, &mut v);
        assert!(!v.venom && d.hp == 0);
        let mut permanent = Unit {
            venom: true,
            poison: true,
            ..v
        };
        hit(&mut unit(3, 1, 1), &mut permanent);
        assert!(permanent.venom);
    }
    #[test]
    fn taunt_draws_cleave_and_reborn_uses_base_attack() {
        let mut us = Row {
            units: vec![Unit {
                cleave: true,
                ..unit(1, 9, 9)
            }],
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            ..Default::default()
        };
        let mut them = Row {
            units: vec![
                unit(2, 1, 1),
                Unit {
                    taunt: true,
                    reborn: true,
                    base_attack: 2,
                    ..unit(3, 7, 7)
                },
                unit(4, 2, 2),
            ],
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            ..Default::default()
        };
        strike(&mut us, &mut them, 0, &mut Random(5));
        assert_eq!(us.units[0].hp, 2);
        assert_eq!(them.units.len(), 1);
        assert_eq!(
            (them.units[0].atk, them.units[0].hp, them.units[0].reborn),
            (2, 1, false)
        );
    }
    #[test]
    fn excess_skeleton_buffs_both_abominations_and_team() {
        let mut row = Row {
            units: (1..=7).map(|n| unit(n, 1, 1)).collect(),
            next: 1,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            ..Default::default()
        };
        row.units[0].hp = 0;
        row.units[0].trigger = Trigger::Spawn {
            count: 2,
            attack: 1,
            health: 1,
            undead: true,
            mech: false,
            taunt: false,
            reborn: false,
        };
        row.units[4].trigger = Trigger::Abomination;
        row.units[5].trigger = Trigger::Abomination;
        row.units[6].trigger = Trigger::Crasher;
        row.deaths(&mut Random(5));
        assert_eq!(row.units.len(), 7);
        assert_eq!(row.units[0].atk, 3);
        assert_eq!(row.units[4].hp, 11);
        assert_eq!(row.units[5].atk, 11);
    }
    #[test]
    fn second_windfury_attack_precedes_enemy_turn() {
        let a = Unit {
            wind: true,
            ..unit(1, 5, 6)
        };
        let f = fight(vec![a, unit(2, 0, 1)], vec![unit(3, 1, 4), unit(4, 1, 4)]);
        let mut fixed = f;
        fixed.first = Some((0, 0));
        fixed.cap = Some(15);
        let r = Report::run(&fixed, 32, 7).unwrap();
        assert_eq!(r.damage[1], Some(11 * 32));
    }
    #[test]
    fn rally_precedes_damage_and_leeroy_kills_the_attacker() {
        let mut f = fight(
            vec![Unit {
                trigger: Trigger::Camper,
                ..unit(1, 2, 3)
            }],
            vec![unit(2, 3, 3)],
        );
        f.first = Some((0, 0));
        assert_eq!(trial(&f, &mut Random(7)).unwrap().0, 0);
        f.rows[1][0].trigger = Trigger::Leeroy;
        assert_eq!(trial(&f, &mut Random(7)).unwrap().0, 2);
    }

    #[test]
    fn hammer_does_not_revive_dead_units() {
        let mut row = Row {
            units: vec![
                Unit {
                    trigger: Trigger::Hammer,
                    ..unit(1, 4, 4)
                },
                unit(2, 1, 0),
            ],
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            ..Default::default()
        };
        row.shields_lost(1);
        assert_eq!((row.units[0].hp, row.units[1].hp), (5, 0));
    }

    #[test]
    fn practice_verifies_a_better_opener_with_a_second_sample() {
        let f = fight(
            vec![unit(1, 1, 1), unit(2, 12, 10)],
            vec![unit(3, 9, 10), unit(4, 1, 1)],
        );
        let test = Report::run(&f, 256, 23).unwrap();
        assert_eq!(test, Report::run(&f, 256, 23).unwrap());
        let mut f = fight(
            vec![unit(1, 2, 1), unit(2, 15, 7)],
            vec![
                Unit {
                    taunt: true,
                    ..unit(3, 4, 15)
                },
                unit(4, 5, 1),
                unit(5, 0, 1),
            ],
        );
        f.rows[0].extend([unit(6, 0, 1), unit(7, 0, 1)]);

        assert!(super::super::order::best(&f).unwrap().contains("→"));
        f.reorder = false;
        assert!(super::super::order::best(&f).is_none());
    }

    #[test]
    fn sewer_rats_spawn_turtles_in_two_distinct_death_batches() {
        for (card, m) in [("BG35_604", 1), ("BG35_604_G", 2)] {
            let mut r = row(vec![effect(1, card, true)]);
            let mut rng = Random(1);
            r.units[0].hp = 0;
            r.deaths(&mut rng);
            assert_eq!(r.units.len(), 2);
            assert!(r.units.iter().all(|u| u.deathrattle && u.atk == 3 * m));
            for u in &mut r.units {
                u.hp = 0;
            }
            r.deaths(&mut rng);
            assert_eq!(r.units.len(), 2);
            assert!(
                r.units
                    .iter()
                    .all(|u| u.taunt && u.atk == 2 * m && u.hp == 3 * m && !u.deathrattle)
            );
        }
    }

    #[test]
    fn kangor_returns_plain_mechs_in_order_without_attached_effects() {
        let mech = |i| Unit {
            id: i,
            atk: 88,
            hp: 0,
            rituals: 1,
            ..Unit::body(i.into(), 3, Tribe::Mech)
        };
        let mut r = row(vec![mech(1), mech(2), effect(3, "BGS_012", true)]);
        let mut rng = Random(2);
        r.deaths(&mut rng);
        r.units.last_mut().unwrap().hp = 0;
        r.deaths(&mut rng);
        assert_eq!(r.units.len(), 6);
        assert_eq!((r.units[4].atk, r.units[5].atk), (1, 2));
        assert!(r.units[4..].iter().all(|u| u.hp == 3 && !u.extra_rattle()));
    }

    #[test]
    fn attached_ritual_and_tribute_combine_and_reborn_does_not_keep_enchantments() {
        let mut c = Unit {
            reborn: true,
            ..unit(1, 3, 0)
        };
        let input = crate::battle::Inputs {
            attached: vec![(1, "BG37_900e".into())],
            spells: vec!["BG28_843".into()],
            ..Default::default()
        };
        input.attach(&mut c);
        let mut r = row(vec![c]);
        r.side = input.prepare(|_| None, true, &mut false);
        r.deaths(&mut Random(3));
        assert_eq!(r.units.len(), 5);
        assert!(r.units[..4].iter().all(|u| u.undead));
        assert!(r.units[4].returned && !r.units[4].deathrattle);
    }

    #[test]
    fn golem_uses_maximum_health_not_lethal_damage() {
        let mut r = row(vec![Unit {
            golem: true,
            max_hp: 42,
            ..unit(1, 30, -10)
        }]);
        r.deaths(&mut Random(4));
        assert_eq!((r.units[0].atk, r.units[0].hp), (30, 42));
        assert!(!r.units[0].extra_rattle());
    }

    #[test]
    fn delayed_beetles_wait_until_both_slots_open() {
        let mut r = row((1..=7).map(|i| unit(i, 3, 3)).collect());
        let mut rng = Random(4);
        r.side.beetles = 2;
        for left in [2, 1, 0] {
            if left < 2 {
                r.units[0].hp = 0;
            }
            settle(&mut r, &mut Row::default(), &mut rng);
            assert_eq!((r.units.len(), r.side.beetles), (7, left));
        }
        assert!(r.units[5..].iter().all(|u| u.taunt && u.is(Tribe::Beast)));
    }

    #[test]
    fn hero_and_spell_apply_in_practice_only_and_scout_copies_the_hand() {
        let input = crate::battle::Inputs {
            powers: vec!["TB_BaconShop_HP_086".into()],
            spells: vec!["BG28_519".into(), "BG28_573".into()],
            ..Default::default()
        };
        let mut r = row(vec![unit(1, 2, 3)]);
        let mut other = row(vec![unit(2, 8, 8)]);
        r.side = input.prepare(|_| None, false, &mut false);
        r.side.hand.push(effect(3, "BG32_330", false));
        start::prepare(&mut r, &mut other, Some(1), &mut Random(5));
        assert!(r.units[0].shield && r.units[0].wind && r.units[0].taunt);
        assert_eq!(
            (r.units[0].atk, r.units[0].hp, other.units[0].hp),
            (4, 4, 1)
        );
        assert_eq!((r.units.len(), r.side.hand.len()), (2, 1));
        let live = input.prepare(|_| None, true, &mut false);
        assert!(live.spells.is_empty() && live.powers.is_empty());
    }

    #[test]
    fn avenge_fires_at_highest_health_and_resolves_the_next_death_batch() {
        let mut us = row(vec![
            effect(1, "BG37_510", false),
            unit(2, 1, 0),
            unit(3, 1, 0),
            unit(4, 1, 0),
            unit(5, 1, 0),
        ]);
        let mut them = row(vec![
            unit(6, 2, 2),
            Unit {
                hp: 4,
                ..effect(7, "BG28_300", true)
            },
        ]);
        settle(&mut us, &mut them, &mut Random(2));
        assert_eq!(them.units.len(), 3);
        assert_eq!(them.units[0].hp, 2);
        assert!(them.units[1..].iter().all(|u| u.undead));
    }

    #[test]
    fn reanimation_runs_the_rattle_before_returning_the_exact_body() {
        let mut us = row(vec![Unit {
            reanimate: true,
            ..effect(1, "BG28_300", true)
        }]);
        start::prepare(&mut us, &mut Row::default(), Some(1), &mut Random(1));
        assert_eq!(us.units.len(), 3);
        assert_eq!((us.units[2].atk, us.units[2].hp), (4, 5));
        assert!(!us.units[2].reanimate);
    }

    #[test]
    fn protected_scalers_cannot_jump_ahead_of_their_deathrattles() {
        let f = fight(
            vec![effect(1, "BG28_300", true), effect(2, "BG30_124", false)],
            vec![unit(3, 3, 3)],
        );
        assert!(super::super::order::best(&f).is_none());
    }

    #[test]
    fn gem_relay_buffs_a_different_unit_without_recursive_chains() {
        let mut r = row(vec![effect(1, "BG28_583", false), unit(2, 1, 1)]);
        r.gem_bonus = [1, 2];
        r.gems(3, |u| u.id == 1, &mut Random(2));
        assert_eq!((r.units[1].atk, r.units[1].hp), (7, 10));
    }

    #[test]
    fn combat_spell_triggers_battlecry_rattle_and_rally() {
        let mut r = row(vec![
            Unit {
                battlecry: true,
                ..effect(1, "BG_CFM_315", false)
            },
            effect(2, "BG28_300", true),
            Unit {
                rally: true,
                ..effect(3, "BG33_885", false)
            },
        ]);
        r.side.spells.push("BG34_991".into());
        start::prepare(&mut r, &mut Row::default(), None, &mut Random(1));
        assert_eq!(r.units.len(), 6);
        assert_eq!(r.gem_bonus, [1, 1]);
        assert!(r.units.iter().any(|u| u.is(Tribe::Beast)));
    }

    #[test]
    fn hand_summons_do_not_reuse_the_same_minion() {
        let mut r = row(vec![
            Unit {
                hp: 0,
                ..effect(1, "BG34_Giant_071", true)
            },
            effect(2, "BG25_354", false),
        ]);
        r.side.hand = vec![unit(3, 2, 1), unit(4, 1, 8)];
        r.deaths(&mut Random(1));
        assert!(r.side.hand.is_empty());
        assert_eq!(r.units.len(), 3);
        assert!(r.units[0].shield && r.units[1].shield);
        assert_eq!((r.units[0].hp, r.units[1].hp), (8, 1));
    }

    #[test]
    fn practice_search_finishes_off_thread_without_reusing_stale_results() {
        let f = fight(
            (1..=7).map(|i| unit(i, i.into(), 5)).collect(),
            (8..=14).map(|i| unit(i, 3, i.into())).collect(),
        );
        let mut search = super::super::order::Search::default();
        search.reset(Some(f.clone()));
        assert!(search.poll().is_none());
        search.reset(None);
        search.reset(Some(f));
        let start = std::time::Instant::now();
        loop {
            if let Some(result) = search.poll() {
                assert!(!result.is_empty());
                break;
            }
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn illidan_attacks_both_flanks_and_the_assassin_is_venomous() {
        let mut us = row(vec![unit(1, 1, 4), unit(2, 1, 4)]);
        us.side.powers.push("TB_BaconShop_HP_069".into());
        let mut them = row(vec![unit(3, 1, 30)]);
        start::prepare(&mut us, &mut them, None, &mut Random(1));
        assert_eq!(them.units[0].hp, 24);
        assert_eq!(us.units[1].hp, 4);
        us.side.spells.push("BG28_641".into());
        start::prepare(&mut us, &mut them, None, &mut Random(2));
        assert!(them.units.is_empty());
        assert_eq!(us.units.len(), 2);
    }

    #[test]
    fn random_tier_summon_obeys_tier_and_empty_pool() {
        let mut us = row(vec![unit(1, 1, 4)]);
        us.pool = std::sync::Arc::new(Pool {
            units: vec![unit(2, 4, 3)],
            ..Default::default()
        });
        for (tier, n) in [(4, 1), (3, 2)] {
            us.side.spells.push("TB_BaconShop_HP_103".into());
            start::prepare(&mut us, &mut Row::default(), Some(tier), &mut Random(2));
            assert_eq!(us.units.len(), n);
        }
    }

    #[test]
    fn stealth_skips_hidden_taunt_and_resilience_halves_direct_damage() {
        let mut us = row(vec![unit(1, 5, 3)]);
        let mut them = row(vec![
            Unit {
                stealth: true,
                taunt: true,
                ..unit(2, 2, 8)
            },
            Unit {
                resilient: true,
                ..unit(3, 1, 8)
            },
        ]);
        strike(&mut us, &mut them, 0, &mut Random(2));
        assert_eq!((them.units[0].hp, them.units[1].hp), (8, 5));
    }

    #[test]
    fn offensive_sacrifice_transfers_attack_once_without_copying_the_effect() {
        let input = crate::battle::Inputs {
            attached: vec![
                (1, "BG36_MidGameEffect_000te2".into()),
                (2, "BG36_MidGameEffect_000te3".into()),
            ],
            ..Default::default()
        };
        let mut r = row(vec![
            Unit {
                hp: 0,
                ..effect(1, "BG37_039", false)
            },
            unit(2, 3, 5),
        ]);
        for u in &mut r.units {
            input.attach(u);
        }
        r.deaths(&mut Random(2));
        assert_eq!(r.units[0].atk, 7);
        assert!(!r.units[0].deathrattle);
    }

    #[test]
    fn projected_opponent_does_not_mutate_observed_board_or_ignore_cap() {
        let mut f = fight(vec![unit(1, 10, 10)], vec![unit(2, 8, 8)]);
        f.growth = Some(50);
        f.life[0] = Some(6);
        let mut projected = f.stronger_opponent().unwrap();
        assert_eq!(f.rows[1][0].hp, 8);
        assert_eq!(projected.rows[1][0].hp, 12);
        assert_eq!(Report::run(&projected, 12, 1).unwrap().lethal[0], Some(0));
        projected.cap = Some(15);
        assert_eq!(Report::run(&projected, 12, 1).unwrap().lethal[0], Some(12));
    }
}
