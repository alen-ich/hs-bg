use super::{
    Fight, Trigger, Unit,
    rules::{Pool, Side, Tribe},
};
mod effects;
#[cfg(test)]
mod replay;
mod specials;
mod start;

// Each trial owns its rows. A cursor points to the next attack, not a
// particular minion, so deaths to the left must shift it along with the row.
#[derive(Default)]
struct Row {
    last_attacker: Option<u32>,
    defer_space: bool,
    defer_forager: bool,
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
            // Reborn sets current health to one without changing printed maximum.
            token.max_hp = if token.returned {
                token.max_hp.max(token.hp)
            } else {
                token.hp
            };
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
        let mut team = [0, 0];
        let mut colossi = [0; 7];
        let mut count = 0;
        let filled = fits && self.units.len() == 7 && !self.side.trap_pending;
        for (i, u) in self.units.iter_mut().enumerate() {
            if filled {
                u.finish_board_mission(&mut team);
            }
            if fits && i == index {
                continue;
            }
            match u.trigger {
                Trigger::Colossus if !fits => {
                    colossi[count] = u.amount.max(10 * u.mult);
                    count += 1;
                }
                Trigger::Abomination if token.undead => {
                    let bonus = (if fits { 1 } else { 3 }) * u.amount.max(2 * u.mult);
                    u.buff(bonus, bonus);
                }
                Trigger::Crasher if !fits => {
                    team[0] += u.amount.max(2 * u.mult);
                    team[1] += u.secondary.max(2 * u.mult);
                }
                Trigger::Deflect if fits && token.mech => {
                    u.buff(2 * u.mult, 0);
                    shields += i64::from(!u.shield);
                    u.shield = true;
                }
                _ => {}
            }
        }
        for u in &mut self.units {
            u.buff(team[0], team[1]);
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

    fn shields_lost(&mut self, before: usize, blocked: i64) {
        let lost = before.saturating_sub(self.shields());
        if blocked > 0 {
            for u in &mut self.units {
                if u.hp > 0 && u.trigger == Trigger::Defender {
                    u.buff(blocked * u.mult, 0);
                }
            }
        }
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
            if c.trigger == Trigger::Generator {
                self.side.spell[0] += lost as i64 * c.amount;
            }
            if c.trigger == Trigger::GemSplitter {
                self.gem_bonus[0] += lost as i64 * c.mult;
            }
            c.buff(bonus, bonus);
        }
    }

    #[cfg(test)]
    fn deaths(&mut self, rng: &mut Random) {
        self.resolve_deaths(rng, false);
    }

    fn resolve_deaths(&mut self, rng: &mut Random, defending: bool) {
        // Remove the whole damage batch before resolving friendly summons.
        let mut dead = [None; 7];
        let mut removed = 0;
        let mut chimera_buffs = 0;
        for (i, item) in dead.iter_mut().enumerate().take(self.units.len()) {
            let at = i - removed;
            if self.units[at].trigger == Trigger::TimewarpedPiper {
                let u = &mut self.units[at];
                self.gem_bonus[0] += std::mem::take(&mut u.progress) * u.secondary;
            }
            if self.units[at].trigger == Trigger::Chimera {
                chimera_buffs += std::mem::take(&mut self.units[at].progress);
            }
            if self.units[at].hp <= 0 {
                *item = Some((at, self.units.remove(at), defending && at < self.next));
                if at < self.next {
                    self.next -= 1;
                }
                removed += 1;
            }
        }
        // Lethal damage still triggers Chimera, before any death summons.
        for _ in 0..chimera_buffs {
            self.buff_types(2, 1, rng);
        }
        if removed == 0 {
            return;
        }
        if dead
            .iter()
            .flatten()
            .any(|(_, c, _)| c.trigger == Trigger::Smuggler)
        {
            self.gains();
        }
        // A Deity that reached zero on an earlier, full board waits for space
        // at the right edge. It doesn't replace the next minion to die.
        let waiting = self.side.sigil.is_some_and(|s| s.remaining <= 0);
        for (_, c, _) in dead.iter().flatten() {
            self.on_loss(*c);
        }
        let mut added = 0;
        let mut fallen = self.side.fallen - removed as i64;
        if self.units.is_empty() {
            for soul in std::mem::take(&mut self.side.souls) {
                added += usize::from(self.insert(added, soul, rng));
            }
            if added > 0 && !defending {
                self.next = added;
            }
        }
        for (slot, item) in dead.iter().enumerate() {
            let Some((at, c, passed)) = *item else {
                continue;
            };
            fallen += 1;
            // Cleave removes neighbours in the same batch. Warghoul still
            // resolves their rattles at the slots they occupied before death.
            if c.trigger == Trigger::Warghoul {
                let neighbours = [slot.checked_sub(1), Some(slot + 1)].map(|idx| {
                    idx.and_then(|i| dead.get(i).copied().flatten())
                        .map(|(_, u, _)| u)
                });
                added += self.rattles_with_neighbours(c, at + added, neighbours, rng);
            } else {
                added += self.rattles(c, at + added, rng);
            }
            added += self.death_secrets(c, at + added, rng);
            let god_slot = if waiting {
                self.units.len()
            } else {
                at + added
            };
            let awakened = self.awaken(god_slot, rng);
            if !waiting {
                added += awakened;
            }
            if self.side.blood_golem && c.is(Tribe::Quilboar) && c.gem_stats[1] > 0 {
                let [a, h] = c.gem_stats;
                added +=
                    usize::from(self.insert(at + added, Unit::body(a, h, Tribe::Neutral), rng));
            }
            let whelp = self.side.whelp > 0
                && fallen % 4 == 0
                && self.side.immediate.is_none()
                && self.units.len() < 7;
            // The Avenge attack resolves before the dead minion's Reborn.
            if c.reborn {
                let copy = if c.full_reborn {
                    let mut copy = self.without_aura(c);
                    copy.hp = copy.max_hp;
                    Unit {
                        returned: true,
                        reborn: false,
                        full_reborn: false,
                        ..copy
                    }
                } else {
                    Unit {
                        returned: true,
                        reborn: false,
                        hp: 1,
                        ..c.fresh()
                    }
                };
                if whelp {
                    self.side.deferred_reborn.push((at + added, copy));
                } else {
                    added += usize::from(self.insert(at + added, copy, rng));
                }
            }
            if awakened != 0 {
                let pos = if waiting {
                    self.units.len() - 1
                } else {
                    god_slot
                };
                if self.units[pos].trigger == Trigger::Cthun {
                    self.distribute(pos, rng);
                }
            }
            if whelp {
                let n = self.side.whelp;
                let pos = at + added;
                if self.insert(pos, Unit::body(n, n, Tribe::Dragon), rng) {
                    self.side.immediate = Some(self.units[pos].id);
                    self.side.whelp += 1;
                    added += 1;
                }
            }
            // If the last attacker itself dies while defending, its replacement
            // can attack next. Replacing an earlier slot must not rewind the row.
            if passed
                && (self.last_attacker != Some(c.id) || self.side.blood_golem && c.gem_stats[1] > 0)
            {
                self.next = self.next.max(at + added);
            }
        }
    }

    // Both death and Macaw use the same effect. Recompute free slots and
    // valid targets on every repeat. Only surviving copies of Titus count.
    fn rattles(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        self.rattles_with_neighbours(c, at, [None; 2], rng)
    }

    fn rattles_with_neighbours(
        &mut self,
        c: Unit,
        at: usize,
        fallen: [Option<Unit>; 2],
        rng: &mut Random,
    ) -> usize {
        if c.trigger == Trigger::Fish {
            // Replay each inherited rattle through the ordinary Titus path exactly once.
            let mut added = 0;
            for j in 0..self.side.fish_rattles.len() {
                let (fish, source) = self.side.fish_rattles[j];
                if fish == c.id {
                    for _ in 0..c.mult {
                        added += self.rattles(
                            Unit {
                                id: c.id,
                                atk: c.atk,
                                hp: c.hp,
                                max_hp: c.max_hp,
                                inherited: true,
                                ..source
                            },
                            at + added,
                            rng,
                        );
                    }
                }
            }
            if !c.extra_rattle() {
                return added;
            }
            return added
                + self.rattles(
                    Unit {
                        trigger: Trigger::None,
                        ..c
                    },
                    at + added,
                    rng,
                );
        }
        if !c.grants_card
            && !c.extra_rattle()
            && (!c.trigger.handles_deathrattle() || c.trigger == Trigger::Leeroy)
        {
            return 0;
        }
        let times = 1
            + i64::from(self.side.anomaly == Some(102177))
            + i64::from(self.side.extra_rattles)
            + self
                .units
                .iter()
                .filter(|u| u.trigger == Trigger::Titus)
                .map(|u| u.mult)
                .sum::<i64>();
        let mut added = 0;
        for _ in 0..times {
            if c.grants_card {
                self.gain_cards(c, rng);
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
                    let gain = c.amount.max(2 * c.mult);
                    self.undead_bonus += gain;
                    for u in self.units.iter_mut().filter(|c| c.undead) {
                        u.buff(gain, 0);
                    }
                }
                Trigger::Nightmare => {
                    if let Some(i) = self.choose(rng, |u| u.undead && u.id != c.id) {
                        let u = &mut self.units[i];
                        u.nightmares = u.nightmares.saturating_add(c.mult as u8);
                        u.deathrattle = true;
                    }
                }
                Trigger::Warghoul => {
                    // Macaw leaves the source in its slot. On death the
                    // source has already been removed, leaving a gap.
                    let present = self.units.iter().position(|u| u.id == c.id);
                    let left = present.unwrap_or(at).checked_sub(1);
                    let right = present.map_or(at + added, |i| i + 1);
                    let candidates = [0, 1].map(|side| {
                        let (pos, other) = if let Some(u) = fallen[side] {
                            (at + added, u)
                        } else {
                            let i = [left, Some(right)][side]?;
                            (i + 1, *self.units.get(i)?)
                        };
                        // Two Fish that both copied Warghoul cannot recursively
                        // trigger one another through the same borrowed rattle.
                        (other.deathrattle
                            && other.trigger != Trigger::Warghoul
                            && !(c.inherited && other.trigger == Trigger::Fish))
                            .then_some((pos, other))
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
                            shift += self.rattles(ally, i + shift, rng);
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
                            if u.trigger == Trigger::Nzoth {
                                u.secondary += c.mult;
                            }
                        }
                    }
                }
                _ => {
                    added += self.other_rattle(c, at + added, rng);
                }
            }
            let printed = c.trigger.handles_deathrattle() || c.grants_card;
            // Fish acquires the enchantments before the printed rattle.
            if printed && !c.inherited {
                self.after_rattle();
            }
            if c.extra_rattle() {
                added += self.attached_rattles(c, at + added, rng);
            }
            if printed && c.inherited {
                self.after_rattle();
            }
            if c.deathrattle {
                let effects = i64::from(c.trigger.handles_deathrattle() || c.grants_card)
                    + i64::from(c.rituals)
                    + i64::from(c.phylactery)
                    + i64::from(c.nightmares);
                for u in &mut self.units {
                    if u.trigger == Trigger::Saurolisk {
                        u.buff(u.amount, u.secondary);
                    }
                    if u.death_embrace {
                        u.buff(2 * effects, 2 * effects);
                    }
                }
            }
        }
        added
    }

    fn after_rattle(&mut self) {
        let mut team = [0, 0];
        for u in &self.units {
            if u.trigger == Trigger::Ghoulacabra {
                team[0] += u.amount;
                team[1] += u.secondary;
            }
        }
        if team != [0, 0] {
            for u in &mut self.units {
                u.buff(team[0], team[1]);
            }
        }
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
            if c.rally_card {
                self.gain_cards(c, rng);
            }
        }
        match c.trigger {
            Trigger::Landscaper => {
                for _ in 0..c.mult {
                    if let Some(i) = self.units.iter().rposition(|u| u.battlecry) {
                        self.battlecry_at(i, rng);
                    }
                    if let Some(i) = self.units.iter().rposition(|u| u.deathrattle) {
                        self.rattles(self.units[i], i + 1, rng);
                    }
                }
                return self
                    .units
                    .iter()
                    .position(|u| u.id == c.id)
                    .unwrap_or(attacker);
            }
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
            Trigger::Hydralisk => self.units[attacker].buff(c.amount * c.mult, 0),
            Trigger::Seaglass if c.progress < 2 => {
                self.units[attacker].progress += 1;
                self.units[attacker].buff(c.atk * c.mult, c.max_hp * c.mult);
            }
            Trigger::GemVolley => self.gems(c.amount, |u| u.id != c.id, rng),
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
        self.defending_secrets(target, rng);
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
    fn finish_board_mission(&mut self, bonus: &mut [i64; 2]) {
        if self.trigger == Trigger::FullBoardMission && self.amount > 0 {
            self.amount = 0;
            bonus[0] += self.secondary;
            bonus[1] += self.mult;
        }
    }

    // Return damage prevented by this hit, including non-final shield charges.
    fn damage(&mut self, n: i64) -> i64 {
        if n <= 0 {
            return 0;
        }
        if self.shield {
            self.shield = self.extra_shields > 0;
            self.extra_shields = self.extra_shields.saturating_sub(1);
            return n;
        }
        if self.trigger == Trigger::Chimera && self.hp > 0 {
            self.progress += self.mult;
        }
        if self.trigger == Trigger::TimewarpedPiper && self.hp > 0 && self.amount > 0 {
            self.amount -= 1;
            self.progress += 1;
        }
        self.hp -= n;
        0
    }
}

fn settle(us: &mut Row, them: &mut Row, rng: &mut Random) {
    // Avenge can cause another death batch. Never reprocess the same death.
    for _ in 0..32 {
        us.resolve_deaths(rng, false);
        them.resolve_deaths(rng, true);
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
        if us.side.shots.is_empty()
            && them.side.shots.is_empty()
            && us.side.random_shots.is_empty()
            && them.side.random_shots.is_empty()
        {
            break;
        }
        shots(us, them, rng);
        shots(them, us, rng);
    }
}
fn shots(from: &mut Row, to: &mut Row, rng: &mut Random) {
    let before = to.shields();
    let mut blocked = 0;
    for amount in from.side.random_shots.drain(..) {
        if let Some(i) = to.choose(rng, |u| u.hp > 0) {
            blocked += to.units[i].damage(amount);
        }
    }
    for (id, attack) in from.side.shots.drain(..) {
        // Awakening and the minion's own Deathrattle resolve before Avenge.
        let amount = from
            .units
            .iter()
            .find(|u| u.id == id)
            .map_or(attack, |u| u.atk);
        if let Some(high) = to.units.iter().map(|u| u.hp).max().filter(|&v| v > 0)
            && let Some(i) = to.choose(rng, |u| u.hp == high)
        {
            blocked += to.units[i].damage(amount);
        }
    }
    to.shields_lost(before, blocked);
}

fn hit(target: &mut Unit, source: &mut Unit) -> i64 {
    let blocked = target.damage(source.atk);
    if source.atk > 0 && blocked == 0 && source.venom {
        target.hp = 0;
        source.venom = source.poison;
    }
    blocked
}

fn strike(us: &mut Row, them: &mut Row, attacker: usize, rng: &mut Random) {
    let t = them.target(rng);
    strike_at(us, them, attacker, t, rng);
}

fn strike_at(us: &mut Row, them: &mut Row, attacker: usize, t: usize, rng: &mut Random) {
    for u in us.units.iter_mut().chain(&mut them.units) {
        if u.pending_automata > 0 {
            let n = i64::from(std::mem::take(&mut u.pending_automata)) * u.mult;
            u.buff(4 * n, 2 * n);
        }
    }
    let mut immune = false;
    let mut boost = 0;
    for u in &mut us.units {
        match u.trigger {
            Trigger::Illidari if u.progress < u.mult => {
                immune = true;
                u.progress += 1;
            }
            Trigger::VoidRay => {
                let n = 5 * u.mult;
                u.buff(n, 0);
                boost += n;
            }
            _ => {}
        }
    }
    if boost > 0 {
        us.units[attacker].buff(boost, 0);
    }
    // Heroic Inspiration delivers its reward before the attacking minion's Rally.
    if us.side.inspiration > 0 {
        us.side.inspiration -= 1;
        if us.side.inspiration == 0 {
            us.side.inspiration = 15;
            us.resource(1, rng);
        }
    }
    let attacker = us.rally(attacker, rng);
    us.units[attacker].stealth = false;
    let actor = us.units[attacker];
    match actor.trigger {
        Trigger::Collector
            if !actor.shield && us.units.iter().any(|u| u.id != actor.id && u.mult > 1) =>
        {
            us.units[attacker].shield = true;
            us.keywords(1, rng);
        }
        Trigger::Cruiser => {
            for u in &mut us.units {
                if u.id != actor.id {
                    u.buff(actor.amount, 0);
                }
            }
        }
        Trigger::ProtossColossus => {
            let before = them.shields();
            let mut blocked = 0;
            for j in [t.checked_sub(1), Some(t + 1)].into_iter().flatten() {
                if let Some(u) = them.units.get_mut(j) {
                    blocked += u.damage(actor.amount);
                }
            }
            them.shields_lost(before, blocked);
        }
        Trigger::Straight => {
            let d = &mut them.units[t];
            // Build 258741 consumes Divine Shield on the hit, after Rally.
            d.taunt = false;
            d.reborn = false;
            d.venom = false;
            d.wind = false;
            d.resilient = false;
        }
        Trigger::Underdog => us.units[attacker].buff(them.units[t].atk * actor.mult, 0),
        Trigger::Ravager | Trigger::Golem => {
            let before = them.shields();
            let mut blocked = 0;
            if actor.trigger == Trigger::Ravager {
                let mut neighbors = [
                    t.checked_sub(1),
                    (t + 1 < them.units.len()).then_some(t + 1),
                ];
                if actor.mult == 1 && neighbors.iter().all(Option::is_some) {
                    neighbors[rng.pick(2)] = None;
                }
                for j in neighbors.into_iter().flatten() {
                    blocked += them.units[j].damage(actor.atk);
                }
                blocked += them.units[t].damage(actor.atk);
            } else if us.units.len() < 7 {
                let golem = Unit::body(
                    actor.atk * actor.mult,
                    actor.hp * actor.mult,
                    Tribe::Neutral,
                );
                us.insert(attacker + 1, golem, rng);
                let a = &mut us.units[attacker + 1];
                let d = &mut them.units[t];
                blocked += hit(d, a);
                hit(a, d);
                if d.hp <= 0 && d.trigger == Trigger::Leeroy {
                    a.hp = 0;
                }
            }
            them.shields_lost(before, blocked);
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
    let mut blocked = hit(d, a);
    a.atk = power;
    let reflected = if immune { 0 } else { hit(a, d) };
    let counterkill = a.hp <= 0;
    let mut kills = i64::from(d.hp <= 0);
    if them.side.glory && a.hp <= 0 && d.hp > 0 {
        d.buff(1, 0);
    }
    let excess = (-d.hp).max(0);
    let nerubian = if d.trigger == Trigger::Nerubian && d.hp < initial_hp {
        d.mult
    } else {
        0
    };
    let own_nerubian = if a.trigger == Trigger::Nerubian && a.hp < actor.hp {
        a.mult
    } else {
        0
    };
    if a.trigger == Trigger::Hungry && a.hp < actor.hp && !us.side.hand.is_empty() {
        let n = us.side.hand.len();
        us.side.hand[rng.pick(n)].buff(2 * a.mult, a.mult);
    }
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
                blocked += hit(other, a);
                kills += i64::from(other.hp <= 0);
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
            let neighbour = &mut them.units[j];
            blocked += neighbour.damage(if neighbour.resilient {
                (excess + 1) / 2
            } else {
                excess
            });
        }
    }
    if kill_attacker {
        a.hp = 0;
    }
    if us.side.glory && kills > 0 && a.hp > 0 {
        a.buff(kills, 0);
    }
    if initial_hp - them.units[t].hp >= 3
        && us.units[attacker].hp > 0
        && let Some(i) = them
            .side
            .secrets
            .iter()
            .position(|s| *s == super::Secret::Reckoning)
    {
        them.side.secrets.remove(i);
        us.units[attacker].hp = 0;
    }
    for (row, n) in [(&mut *us, own_nerubian), (&mut *them, nerubian)] {
        if n > 0 {
            row.undead_bonus += n;
            for u in &mut row.units {
                if u.undead && u.hp > 0 {
                    u.buff(n, 0);
                }
            }
        }
    }
    us.shields_lost(initial[0], reflected);
    them.shields_lost(initial[1], blocked);
    if std::mem::take(&mut them.side.trap_pending)
        && them.units.len() == 7
        && them.units.iter().all(|u| u.hp > 0)
    {
        let mut gain = [0, 0];
        for u in &mut them.units {
            u.finish_board_mission(&mut gain);
        }
        for u in &mut them.units {
            u.buff(gain[0], gain[1]);
        }
    }
    if actor.trigger == Trigger::Pagle && actor.progress == 0 && them.units[t].hp <= 0 {
        us.units[attacker].progress = 1;
        us.resource(actor.mult, rng);
    }
    for (row, count) in [(&mut *us, kills), (&mut *them, i64::from(counterkill))] {
        if count > 0 {
            for u in &mut row.units {
                if u.trigger == Trigger::Mutalisk && u.hp > 0 {
                    u.buff(3 * u.mult * count, 0);
                }
                if u.trigger == Trigger::Icehowl && u.hp > 0 {
                    u.buff(0, 3 * u.mult * count);
                }
            }
        }
    }
    settle(us, them, rng);
}

// Winner index, survivor damage. A missing tier affects damage only.
fn trial(f: &Fight, rng: &mut Random) -> Option<(usize, Option<[i32; 2]>)> {
    trial_by(f, rng, |_, _, them, _, rng| Some(them.target(rng)))
}

fn trial_by(
    f: &Fight,
    rng: &mut Random,
    mut target: impl FnMut(usize, &Row, &Row, usize, &mut Random) -> Option<usize>,
) -> Option<(usize, Option<[i32; 2]>)> {
    let mut rows = f.rows.each_ref().map(|v| {
        let mut units = Vec::with_capacity(7);
        units.extend_from_slice(v);
        Row {
            units,
            defer_space: false,
            defer_forager: false,
            last_attacker: None,
            next: 0,
            undead_bonus: 0,
            gem_bonus: [0; 2],
            pool: f.pool.clone(),
            side: Side::default(),
        }
    });
    let opening_wings = f.first.is_some_and(|(s, i)| rows[s].units[i].wing);
    for (i, row) in rows.iter_mut().enumerate() {
        for u in &mut row.units {
            if u.trigger == Trigger::ShieldMission && (u.atk >= 6 || u.shield) {
                u.progress = 1;
            }
        }
        row.gains();
        row.side = f.sides[i].clone();
        let present = row
            .units
            .iter()
            .filter(|u| u.trigger == Trigger::Automaton)
            .count() as i64;
        row.side.automata = row.side.automata.max(present);
        if f.first.is_some() && row.units.len() < 7 && !opening_wings {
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
        us.anomaly_start(rng);
        start::prepare(us, them, f.tier[0], rng);
        match rows[0].units.len().cmp(&rows[1].units.len()) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            _ => rng.pick(2),
        }
    };
    if let Some((first, idx)) = f.first {
        let actor = rows[first].units[idx];
        if opening_wings {
            for row in &mut rows {
                row.sample_wings_hand(rng);
            }
        }
        let wings = actor.wing;
        if wings || rows[first].side.launched == Some(actor.id) {
            let [left, right] = &mut rows;
            let (us, them) = if first == 0 {
                (left, right)
            } else {
                (right, left)
            };
            let last = us
                .units
                .iter()
                .rev()
                .find(|u| u.wing && u.id != actor.id)
                .map(|u| u.id);
            us.next = 0;
            us.defer_space = wings;
            them.defer_space = wings;
            for id in [Some(actor.id), last.filter(|_| wings)]
                .into_iter()
                .flatten()
            {
                let Some(i) = us.units.iter().position(|u| u.id == id) else {
                    continue;
                };
                let swings = 1 + usize::from(wings && us.units[i].wind);
                for _ in 0..swings {
                    if them.units.is_empty() {
                        break;
                    }
                    let Some(i) = us.units.iter().position(|u| u.id == id) else {
                        break;
                    };
                    let t = target(first, us, them, i, rng)?;
                    strike_at(us, them, i, t, rng);
                }
            }
            if wings {
                us.defer_space = false;
                them.defer_space = false;
                us.finish_wings(rng);
                them.finish_wings(rng);
            }
            // The first ordinary attack after Wings is not determined by the
            // surviving board sizes. Either side can resume after the power.
            side = if wings {
                rng.pick(2)
            } else {
                match us.units.len().cmp(&them.units.len()) {
                    std::cmp::Ordering::Greater => first,
                    std::cmp::Ordering::Less => 1 - first,
                    _ => rng.pick(2),
                }
            };
        }
    }
    for _ in 0..256 {
        if rows.iter().any(|r| r.units.is_empty()) {
            let Some(win) = rows.iter().position(|r| !r.units.is_empty()) else {
                return Some((2, Some([0; 2])));
            };
            let dmg = f.tier[win].zip(f.cap).map(|(tier, cap)| {
                // A survivor from a hidden hand can be any tier. Bound each
                // trial before averaging: the cap can make both ends equal.
                let mut low = tier;
                let mut high = tier;
                for u in &rows[win].units {
                    low += u.tier.unwrap_or(1);
                    high += u.tier.unwrap_or(7);
                }
                [low.min(cap), high.min(cap)]
            });
            return Some((win, dmg));
        }
        let immediate = rows.iter_mut().enumerate().find_map(|(s, row)| {
            let id = row.side.immediate.take()?;
            row.units.iter().position(|u| u.id == id).map(|i| (s, i))
        });
        let active = immediate.map_or(side, |(s, _)| s);
        let [left, right] = &mut rows;
        let (us, them) = if active == 0 {
            (left, right)
        } else {
            (right, left)
        };
        if let Some((s, i)) = immediate {
            let t = target(s, us, them, i, rng)?;
            strike_at(us, them, i, t, rng);
            if let Some((pos, copy)) = us.side.deferred_reborn.pop() {
                us.insert(pos.min(us.units.len()), copy, rng);
            }
            continue;
        }
        side ^= 1;
        let Some(i) = us.attacker() else {
            if them.attacker().is_none() {
                return Some((2, Some([0; 2])));
            }
            continue;
        };
        let wind = us.units[i].wind;
        let returned = us.units[i].returned;
        let id = us.units[i].id;
        us.last_attacker = Some(id);
        us.next = i + 1;
        let t = target(side ^ 1, us, them, i, rng)?;
        // Diremuck Forager waits for the Windfury sequence to finish.
        us.defer_forager = wind;
        them.defer_forager = wind;
        strike_at(us, them, i, t, rng);
        us.defer_forager = false;
        them.defer_forager = false;
        if wind
            && !them.units.is_empty()
            && let Some(index) = us
                .units
                .iter()
                .position(|u| u.id == id && u.returned == returned)
        {
            let t = target(side ^ 1, us, them, index, rng)?;
            strike_at(us, them, index, t, rng);
        } else if wind {
            us.space(rng);
            them.space(rng);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Report {
    pub outcomes: [u32; 3],
    // Indexed by victim, then by lower and upper bound.
    pub damage: [Option<[i64; 2]>; 2],
    pub lethal: [Option<[u32; 2]>; 2],
    pub trials: u32,
}

impl Report {
    pub fn exact_lethal(&self, victim: usize) -> Option<u32> {
        let [low, high] = self.lethal[victim]?;
        (low == high).then_some(low)
    }
    pub fn run(f: &Fight, n: u32, seed: u64) -> Option<Self> {
        let mut sim = Simulation::new(f, seed);
        sim.advance(n)?;
        Some(sim.report)
    }
    pub fn score(&self) -> f64 {
        (self.outcomes[0] as f64 + self.outcomes[2] as f64 * 0.5) / self.trials as f64
    }
}

// One RNG stream per fight, independent of batch boundaries and repaint timing.
pub(super) struct Simulation<'a> {
    fight: &'a Fight,
    rng: Random,
    report: Report,
}

impl<'a> Simulation<'a> {
    pub(super) fn new(f: &'a Fight, seed: u64) -> Self {
        let report = Report {
            outcomes: [0; 3],
            damage: [Some([0; 2]); 2],
            lethal: f.life.map(|hp| hp.map(|_| [0; 2])),
            trials: 0,
        };
        Self {
            fight: f,
            rng: Random(seed),
            report,
        }
    }

    pub(super) fn advance(&mut self, n: u32) -> Option<&Report> {
        let r = &mut self.report;
        for _ in 0..n {
            let (win, dmg) = trial(self.fight, &mut self.rng)?;
            r.outcomes[win] += 1;
            if win == 2 {
                continue;
            }
            let victim = 1 - win;
            r.damage[victim] = r.damage[victim]
                .zip(dmg)
                .map(|(total, d)| [0, 1].map(|i| total[i] + i64::from(d[i])));
            r.lethal[victim] = r.lethal[victim]
                .zip(dmg)
                .zip(self.fight.life[victim])
                .map(|((total, d), hp)| [0, 1].map(|i| total[i] + u32::from(d[i] >= hp)));
        }
        r.trials += n;
        Some(r)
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
    fn scourfin_respects_public_hand_total_over_scout_estimates() {
        let mut r = row(vec![]);
        r.pool = std::sync::Arc::new(Pool {
            units: vec![Unit::body(3, 3, Tribe::Murloc)],
            banned: vec![],
        });
        r.side.hidden_hand = true;
        r.side.hand_size = 1;
        r.side.scout_buffs = [5, 1];
        r.side.hand_total = Some([8, 7]);
        r.rattles(effect(1, "BG34_Giant_017", true), 0, &mut Random(3));
        assert_eq!((r.units[0].atk, r.units[0].hp), (18, 17));
        assert_eq!(r.side.hand_total, Some([0, 0]));
    }

    #[test]
    fn heroic_inspiration_and_rally_each_add_one_card_before_damage() {
        let mut r = row(vec![
            Unit {
                rally: true,
                rally_card: true,
                tribe: Tribe::Pirate,
                ..unit(1, 4, 6)
            },
            Unit {
                amount: 2,
                secondary: 3,
                ..effect(2, "BG34_Giant_327", false)
            },
        ]);
        r.side.inspiration = 1;
        let mut enemy = row(vec![unit(3, 40, 12)]);
        strike_at(&mut r, &mut enemy, 0, 0, &mut Random(8));
        assert_eq!(enemy.units[0].hp, 4);
        assert_eq!((r.side.hand_size, r.side.inspiration), (2, 15));
    }

    #[test]
    fn rally_alone_does_not_grant_a_second_card_on_death() {
        let mut r = row(vec![
            Unit {
                rally: true,
                rally_card: true,
                ..unit(1, 2, 1)
            },
            unit(2, 1, 3),
        ]);
        let mut rng = Random(8);
        strike_at(&mut r, &mut row(vec![unit(3, 5, 5)]), 0, 0, &mut rng);
        assert_eq!(r.side.hand_size, 1);
    }

    #[test]
    fn pack_copy_keeps_three_three_as_the_original_deity_grows() {
        let mut r = row(vec![
            Unit {
                deity: true,
                ..Unit::body(17, 9, Tribe::Aberration)
            },
            effect(2, "BG37_050", false),
        ]);
        r.side.secrets.push(crate::battle::Secret::Pack);
        r.defending_secrets(0, &mut Random(1));
        assert_eq!((r.units[0].atk, r.units[0].hp), (19, 10));
        assert_eq!((r.units[1].atk, r.units[1].hp), (3, 3));
    }

    #[test]
    fn thornseer_upgrades_gems_in_the_middle_of_the_first_wave() {
        let mut r = row(vec![
            unit(1, 3, 3),
            Unit {
                amount: 1,
                ..effect(2, "BG37_037", false)
            },
            unit(3, 3, 3),
        ]);
        r.gem_bonus = [3, 0];
        r.gems(3, |_| true, &mut Random(1));
        assert_eq!(r.gem_bonus, [5, 3]);
        assert_eq!(r.units[0].gem_stats, [16, 9]);
        assert_eq!(r.units[1].gem_stats, [16, 9]);
        assert_eq!(r.units[2].gem_stats, [18, 12]);
    }

    #[test]
    fn piper_needs_real_damage_and_stops_after_three_hits() {
        let mut r = row(vec![Unit {
            amount: 3,
            shield: true,
            ..effect(1, "BG34_Giant_069", false)
        }]);
        for expected in [0, 1, 2, 3, 3] {
            r.units[0].damage(1);
            r.deaths(&mut Random(4));
            assert_eq!(r.gem_bonus, [expected, 0]);
        }
    }

    #[test]
    fn defensive_sacrifice_gives_maximum_health_only_once() {
        let input = crate::battle::Inputs {
            attached: vec![
                (1, "BG36_MidGameEffect_000t2e2".into()),
                (1, "BG36_MidGameEffect_000t2e3".into()),
            ],
            ..Default::default()
        };
        let mut r = row(vec![
            Unit {
                max_hp: 23,
                ..unit(1, 12, -15)
            },
            unit(2, 46, 38),
        ]);
        input.attach(&mut r.units[0]);
        assert!(!r.units[0].fresh().defensive_sacrifice);
        r.deaths(&mut Random(3));
        assert_eq!((r.units[0].atk, r.units[0].hp), (46, 61));
    }

    #[test]
    fn egg_on_opening_board_summons_the_same_chicken_as_a_generated_egg() {
        let mut r = row(vec![]);
        r.rattles(effect(1, "BG26_RLK_833", true), 0, &mut Random(2));
        assert!(r.units[0].undead);
        assert_eq!((r.units[0].atk, r.units[0].hp), (3, 3));
        r.side.beasts = [4, 4];
        r.undead_bonus = 2;
        r.rattles(effect(2, "BG26_RLK_833", true), 1, &mut Random(3));
        assert_eq!((r.units[1].atk, r.units[1].hp), (9, 7));
    }

    #[test]
    fn lockbox_advancement_is_not_another_card_for_peggy() {
        let mut r = row(vec![
            effect(1, "BG25_032", false),
            Unit::body(2, 2, Tribe::Pirate),
        ]);
        let mut rng = Random(3);
        let box_card = effect(3, "BG36_521", true);
        r.gain_cards(box_card, &mut rng);
        r.gain_cards(box_card, &mut rng);
        assert_eq!((r.units[1].atk, r.side.hand_size), (4, 1));
        r.gain_cards(effect(4, "BG37_326", true), &mut rng);
        assert_eq!((r.units[1].atk, r.side.hand_size), (8, 3));
        r.side.lockbox_turns = 1;
        r.gain_cards(box_card, &mut rng);
        assert_eq!(
            (r.units[1].atk, r.side.hand_size, r.side.lockbox_turns),
            (10, 3, 0)
        );
    }

    #[test]
    fn full_board_mission_waits_for_the_trap_exchange() {
        for (damage, expected) in [(1, 3), (5, 1)] {
            let mut r = row((1..=6).map(|id| unit(id, 1, 3)).collect());
            r.units[0] = Unit {
                amount: 1,
                secondary: 2,
                ..effect(1, "BG37_400", false)
            };
            r.side.secrets.push(crate::battle::Secret::Venomstrike);
            strike_at(
                &mut row(vec![unit(8, damage, 5)]),
                &mut r,
                0,
                1,
                &mut Random(9),
            );
            assert_eq!(r.units[2].atk, expected);
        }
    }

    #[test]
    fn full_board_mission_includes_the_last_summon_and_cannot_repeat() {
        let mut r = row((1..=6).map(|id| unit(id, 1, 1)).collect());
        r.units[0] = Unit {
            amount: 1,
            secondary: 2,
            ..effect(1, "BG37_400", false)
        };
        r.insert(6, unit(7, 1, 1), &mut Random(1));
        assert_eq!((r.units[6].atk, r.units[6].hp), (3, 2));
        r.units.pop();
        r.insert(6, unit(8, 1, 1), &mut Random(1));
        assert_eq!((r.units[6].atk, r.units[6].hp), (1, 1));
    }

    #[test]
    fn landscaper_uses_rightmost_rattle_without_dying() {
        let mut r = row(vec![
            effect(1, "BG34_Giant_041", false),
            effect(2, "BG28_300", true),
            effect(3, "BG37_051", true),
        ]);
        assert_eq!(r.rally(0, &mut Random(1)), 0);
        assert_eq!(r.units.len(), 5);
        assert_eq!(r.units[3].atk, 5);
        assert!(r.units[4].is(Tribe::Aberration));
    }

    #[test]
    fn seaglass_scales_maximum_health_only_twice() {
        let mut r = row(vec![effect(1, "BG34_Giant_110", false)]);
        r.units[0].hp -= 2;
        for _ in 0..3 {
            r.rally(0, &mut Random(1));
        }
        assert_eq!((r.units[0].atk, r.units[0].hp), (16, 18));
    }

    #[test]
    fn undead_mission_buffs_survivors_and_future_summons_once() {
        let mut r = row(vec![
            Unit {
                amount: 1,
                secondary: 10,
                ..effect(1, "BG37_042", false)
            },
            Unit::body(3, 2, Tribe::Undead),
        ]);
        r.on_loss(unit(3, 1, 0));
        r.on_loss(unit(4, 1, 0));
        r.insert(2, Unit::body(2, 1, Tribe::Undead), &mut Random(1));
        assert_eq!((r.units[1].atk, r.units[2].atk), (13, 12));
    }

    #[test]
    fn eternal_knights_share_death_count_across_summons() {
        let mut r = Row::default();
        let mut rng = Random(1);
        r.side.knights = 8;
        r.undead_bonus = 12;
        r.rattles(effect(1, "BG25_009_G", true), 0, &mut rng);
        assert_eq!((r.units[0].atk, r.units[0].hp), (48, 18));
        r.units[0].hp = 0;
        r.deaths(&mut rng);
        assert_eq!((r.units[0].atk, r.units[0].hp), (52, 20));
    }

    #[test]
    fn frostwolf_copies_highest_attack_only_once_when_space_opens() {
        let mut r = row(vec![unit(1, 9, 1), unit(2, 2, 18)]);
        r.side.frostwolf = true;
        let mut rng = Random(1);
        r.space(&mut rng);
        r.space(&mut rng);
        assert_eq!(r.units.len(), 3);
        assert_eq!((r.units[1].atk, r.units[1].hp), (9, 1));
        assert_ne!(r.units[1].id, 1);
    }

    #[test]
    fn glory_counts_kills_on_attack_and_defense_after_damage() {
        let mut us = row(vec![unit(1, 3, 8)]);
        us.side.glory = true;
        let mut them = row(vec![unit(2, 2, 3), unit(3, 1, 4)]);
        strike_at(&mut us, &mut them, 0, 0, &mut Random(1));
        assert_eq!(us.units[0].atk, 4);
        strike_at(&mut them, &mut us, 0, 0, &mut Random(1));
        assert_eq!((us.units[0].atk, us.units[0].hp), (5, 5));
    }

    #[test]
    fn shield_charges_prevent_damage_but_only_last_triggers_hammer() {
        let mut r = row(vec![
            Unit {
                shield: true,
                extra_shields: 2,
                ..effect(1, "BG37_176", false)
            },
            effect(2, "BG37_019", false),
        ]);
        for (damage, attack, hp, shield) in [
            (7, 11, 5, true),
            (9, 20, 5, true),
            (3, 24, 6, false),
            (2, 24, 4, false),
        ] {
            let before = r.shields();
            let blocked = r.units[0].damage(damage);
            r.shields_lost(before, blocked);
            let u = r.units[0];
            assert_eq!((u.atk, u.hp, u.shield), (attack, hp, shield));
        }
    }

    #[test]
    fn collector_hits_both_neighbors_and_counts_each_shield() {
        let mut us = row(vec![
            effect(1, "BG34_Giant_680", false),
            Unit {
                mult: 2,
                ..unit(2, 1, 2)
            },
        ]);
        let mut foes = row(vec![
            Unit {
                shield: true,
                ..effect(3, "BG37_176", false)
            },
            unit(4, 2, 4),
            Unit {
                shield: true,
                ..unit(5, 1, 4)
            },
        ]);
        strike_at(&mut us, &mut foes, 0, 1, &mut Random(3));
        assert_eq!(us.units[0].hp, 5);
        assert_eq!(foes.units.len(), 2);
        assert_eq!(foes.units[0].atk, 12);
        assert!(foes.units.iter().all(|u| !u.shield));
    }

    #[test]
    fn fish_remembers_a_rattle_after_the_skeletons_die() {
        let mut r = row(vec![
            Unit {
                hp: 0,
                ..effect(1, "BG28_300", true)
            },
            effect(2, "TB_BaconShop_HP_105t", false),
        ]);
        r.deaths(&mut Random(1));
        assert!(r.units[2].deathrattle);
        for u in &mut r.units {
            u.hp = 0;
        }
        r.deaths(&mut Random(2));
        assert_eq!(r.units.len(), 2);
        assert!(r.units.iter().all(|u| u.undead));
    }

    #[test]
    fn full_reborn_preserves_stats_and_consumes_reborn() {
        let mut r = row(vec![Unit {
            hp: -8,
            max_hp: 217,
            atk: 177,
            reborn: true,
            full_reborn: true,
            taunt: true,
            ..unit(1, 3, 2)
        }]);
        r.deaths(&mut Random(1));
        let u = r.units[0];
        assert_eq!((u.atk, u.hp, u.taunt, u.reborn), (177, 217, true, false));
        r.units[0].hp = 0;
        r.deaths(&mut Random(2));
        assert!(r.units.is_empty());
    }

    #[test]
    fn wings_finish_defending_hand_and_delayed_power_after_both_attacks() {
        let mut f = fight(
            vec![
                Unit {
                    wing: true,
                    ..unit(1, 2, 2)
                },
                Unit {
                    wing: true,
                    ..unit(2, 2, 2)
                },
            ],
            vec![effect(3, "BG26_354", false)],
        );
        f.first = Some((0, 0));
        f.sides[1].hand.push(unit(4, 10, 20));
        f.sides[1].tentacle = 3;
        let mut frames = vec![];
        trial_by(&f, &mut Random(1), |_, _, them, _, _| {
            frames.push((them.units.len(), them.units[0].atk));
            Some(0)
        })
        .unwrap();
        assert_eq!(frames, [(1, 4), (1, 4)]);
        let mut r = row(f.rows[1].clone());
        r.side = f.sides[1].clone();
        r.finish_wings(&mut Random(1));
        assert_eq!((r.units[0].atk, r.units[0].hp, r.units[1].atk), (14, 25, 3));
        r.space(&mut Random(1));
        assert_eq!(r.units.len(), 2);
    }

    #[test]
    fn phylactery_buffs_summoned_skeletons_using_pre_damage_health() {
        let mut skull = effect(1, "BG28_300", true);
        skull.phylactery = true;
        skull.hp = -20;
        let mut r = row(vec![skull]);
        r.deaths(&mut Random(1));
        assert_eq!(r.units.len(), 2);
        assert!(r.units.iter().all(|u| (u.atk, u.hp) == (5, 6)));
    }

    #[test]
    fn wings_use_both_attacks_before_choral_and_the_normal_turn() {
        let mut f = fight(
            vec![unit(1, 1, 2), effect(2, "BG26_354", false), unit(3, 1, 2)],
            vec![unit(4, 3, 200)],
        );
        f.rows[0][0].wing = true;
        f.rows[0][2].wing = true;
        f.first = Some((0, 0));
        f.sides[0].hand.push(unit(5, 100, 10));
        let mut attacks = vec![];
        trial_by(&f, &mut Random(1), |_, us, _, i, _| {
            attacks.push((us.units[i].id, us.units[i].atk));
            Some(0)
        })
        .unwrap();
        assert_eq!(&attacks[..2], &[(1, 1), (3, 1)]);
        assert!(attacks.contains(&(2, 104)));
    }

    #[test]
    fn fourth_death_summons_an_immediate_whelp_before_reborn() {
        let mut r = row(vec![Unit {
            reborn: true,
            ..unit(1, 2, 0)
        }]);
        r.side.whelp = 7;
        r.side.fallen = 3;
        r.deaths(&mut Random(3));
        assert_eq!(r.side.immediate, Some(r.units[0].id));
        assert_eq!((r.units[0].atk, r.units[0].hp), (7, 7));
        assert_eq!(r.side.deferred_reborn.len(), 1);
        assert_eq!(r.side.whelp, 8);
    }

    #[test]
    fn enhanced_cobra_activates_gems_on_allies_and_leaves_pack_for_later() {
        use crate::battle::Secret;
        let mut r = row((1..=5).map(|i| unit(i, 1, 1)).collect());
        r.units.push(effect(6, "BG37_034", false));
        r.side.secrets = vec![
            Secret::parse("TB_Bacon_Secrets_01b").unwrap(),
            Secret::parse("TB_Bacon_Secrets_15b").unwrap(),
        ];
        r.defending_secrets(5, &mut Random(8));
        assert_eq!(r.side.secrets, [Secret::Image]);
        assert!(r.units[6].reborn && r.units[6].poison);
        assert_eq!((r.units[6].atk, r.units[6].hp), (4, 5));
        assert_eq!(r.units[5].atk, 4);
    }

    #[test]
    fn roots_and_bird_apply_once_to_new_beasts() {
        let mut r = row(vec![]);
        r.side.beasts = [1, 0];
        r.side.roots = true;
        r.insert(0, Unit::body(2, 3, Tribe::Beast), &mut Random(5));
        assert_eq!((r.units[0].atk, r.units[0].hp), (4, 5));
        assert!(r.units[0].taunt);
    }

    #[test]
    fn automaton_history_only_buffs_new_bodies_and_existing_allies_once() {
        let mut r = row(vec![effect(1, "BG_TTN_401_G", false)]);
        r.side.automata = 6;
        let mut rng = Random(2);
        r.rattles(effect(2, "BG32_172", true), 1, &mut rng);
        assert_eq!(r.side.automata, 7);
        assert_eq!((r.units[0].atk, r.units[0].hp), (12, 9));
        assert_eq!((r.units[1].atk, r.units[1].hp), (27, 16));
    }

    #[test]
    fn secrets_wait_for_space_and_are_consumed_once() {
        use crate::battle::Secret;
        let mut r = row((1..=7).map(|id| unit(id, 2, 2)).collect());
        let mut rng = Random(3);
        r.side.secrets = vec![Secret::Venomstrike, Secret::Matrix];
        r.attacked(0, &mut rng);
        assert!(r.units[0].shield);
        assert_eq!(r.side.secrets, [Secret::Venomstrike]);
        r.units.pop();
        r.attacked(0, &mut rng);
        assert!(r.units[6].poison && r.side.secrets.is_empty());
        r.units.truncate(1);
        r.side.secrets = vec![Secret::Pack, Secret::Redemption];
        r.attacked(0, &mut rng);
        assert_eq!((r.units[1].atk, r.units[1].hp), (3, 3));
        r.units[0].hp = 0;
        r.deaths(&mut rng);
        assert_eq!((r.units[0].atk, r.units[0].hp), (2, 1));
        assert!(r.side.secrets.is_empty());
    }

    #[test]
    fn deathrattles_spend_cards_and_obey_summon_limits() {
        let mut r = Row::default();
        let mut rng = Random(5);
        r.side.hand_size = 3;
        r.side.anomaly = Some(102177);
        assert_eq!(r.rattles(effect(1, "BG37_515", true), 0, &mut rng), 1);
        assert_eq!(r.side.hand_size, 1);
        assert_eq!(
            r.rattles(effect(2, "BG34_Giant_590_G", true), 1, &mut rng),
            4
        );
        assert!(r.units[1..].iter().all(|u| u.undead));
        r.rattles(effect(3, "BG34_Giant_590_G", true), 5, &mut rng);
        assert_eq!(r.units.len(), 7);
        let stats = (r.units[0].atk, r.units[0].hp);
        r.rattles(effect(4, "BG28_306", true), 0, &mut rng);
        assert_eq!((r.units[0].atk, r.units[0].hp), (stats.0 + 2, stats.1 + 2));
    }

    #[test]
    fn deferred_deity_appears_on_the_right_after_space_opens() {
        let mut r = row((1..=7).map(|id| unit(id, 1, 1)).collect());
        r.side.sigil = Some(crate::battle::Sigil {
            id: 132532,
            remaining: 0,
            stats: [49, 35],
        });
        r.units[0].hp = 0;
        r.deaths(&mut Random(4));
        assert_eq!(r.units[0].id, 2);
        assert!(r.units[6].deity);
        assert!(r.side.sigil.is_none());
    }

    #[test]
    fn tavish_fires_one_eligible_minion_when_a_slot_opens() {
        let mut r = row((1..=7).map(|id| unit(id, 1, 1)).collect());
        r.pool = std::sync::Arc::new(Pool {
            units: vec![
                unit(44, 6, 3),
                Unit {
                    tier: Some(4),
                    ..unit(45, 20, 20)
                },
            ],
            banned: vec![],
        });
        r.side.tier = Some(3);
        r.side.loaded_cannon = true;
        let mut rng = Random(7);
        r.space(&mut rng);
        assert!(r.side.loaded_cannon);
        r.units.remove(0);
        r.space(&mut rng);
        assert_eq!(r.units[6].atk, 6);
        assert_eq!(r.side.immediate.take(), Some(r.units[6].id));
        r.units.pop();
        r.space(&mut rng);
        assert_eq!(r.units.len(), 6);
    }

    #[test]
    fn windfury_defers_forager_until_both_hits() {
        let mut f = fight(
            vec![Unit {
                wind: true,
                ..unit(1, 3, 100)
            }],
            // The first enemy survives its own attack, then dies to swing one.
            vec![
                unit(2, 1, 5),
                unit(5, 1, 5),
                unit(6, 1, 5),
                unit(7, 1, 5),
                unit(8, 1, 5),
                unit(9, 1, 5),
                effect(3, "BG27_556", false),
            ],
        );
        f.sides[1].hand = vec![Unit {
            tribe: Tribe::Murloc,
            ..unit(4, 1, 2)
        }];
        f.sides[1].hand_size = 1;
        let mut rows = vec![];
        trial_by(&f, &mut Random(17), |s, us, them, _, _| {
            rows.push((s, us.units.len(), them.units.len()));
            Some(0)
        });
        assert_eq!(rows[..3], [(1, 7, 1), (0, 1, 7), (0, 1, 6)]);
        assert_eq!(rows[3], (1, 7, 1));
    }

    #[test]
    fn goldrinn_casts_improve_monkey_and_reborn_uses_live_attack() {
        let mut r = row(vec![Unit {
            amount: 90,
            ..effect(1, "BG37_330", true)
        }]);
        r.rattles(
            Unit {
                amount: 2,
                ..effect(2, "BG34_Giant_362", true)
            },
            0,
            &mut Random(2),
        );
        assert_eq!(r.units[0].amount, 94);
        for (key, atk) in [("BG37_014", 9), ("BG37_014_G", 18)] {
            let mut r = row(vec![Unit {
                reborn: true,
                hp: 0,
                ..effect(1, key, true)
            }]);
            r.deaths(&mut Random(1));
            assert_eq!((r.units[0].atk, r.units[0].hp), (atk, 1));
        }
    }

    #[test]
    fn random_deathrattle_monkey_uses_prior_spells_and_in_combat_casts_once() {
        let mut r = row(vec![]);
        r.side.tavern_casts = 11;
        r.pool = std::sync::Arc::new(Pool {
            units: vec![effect(1, "BG37_330", true)],
            banned: vec![],
        });
        let mut rng = Random(9);
        r.rattles(effect(2, "BG34_Giant_362", true), 0, &mut rng);
        r.rattles(effect(3, "BGS_008", true), 0, &mut rng);
        assert_eq!(r.units[0].amount, 28);
        r.units[0].hp = 0;
        r.deaths(&mut rng);
        assert_eq!((r.units[0].atk, r.units[0].hp), (32, 32));
    }

    #[test]
    fn nzoth_keeps_deity_upgrades_but_drops_tormentors_summon_attack() {
        let mut r = row(vec![Unit {
            amount: 33,
            ..effect(1, "BG37_049", false)
        }]);
        r.side.sigil = Some(crate::battle::Sigil {
            id: 132510,
            remaining: 0,
            stats: [17, 13],
        });
        let mut rng = Random(4);
        r.awaken(1, &mut rng);
        assert_eq!(r.units[1].atk, 50);
        r.deity(2, 1);
        r.units[1].hp = 0;
        r.deaths(&mut rng);
        assert_eq!(r.side.sigil.unwrap().stats, [19, 14]);
    }

    #[test]
    fn chimera_requires_damage_and_can_buff_allies_on_lethal() {
        let mut r = row(vec![
            Unit {
                shield: true,
                tribe: Tribe::All,
                ..effect(1, "BG34_Giant_679", false)
            },
            Unit::body(3, 4, Tribe::Pirate),
            Unit::body(2, 3, Tribe::Pirate),
            Unit::body(1, 1, Tribe::Mech),
        ]);
        let mut rng = Random(4);
        r.units[0].damage(1);
        r.deaths(&mut rng);
        assert_eq!(r.units[3].atk, 1);
        r.units[0].damage(5);
        r.deaths(&mut rng);
        assert_eq!(r.units.len(), 3);
        assert_eq!((r.units[2].atk, r.units[2].hp), (3, 2));
        assert_eq!(r.units[0].atk + r.units[1].atk, 7);
    }

    #[test]
    fn nellie_requires_a_crew_and_scourfin_can_use_a_hidden_hand() {
        let mut r = row(vec![]);
        r.pool = std::sync::Arc::new(Pool {
            units: vec![Unit::body(3, 4, Tribe::Pirate)],
            banned: vec![],
        });
        let mut rng = Random(4);
        r.rattles(effect(1, "BG34_Giant_074t", false), 0, &mut rng);
        assert!(r.units.is_empty());
        r.rattles(effect(1, "BG34_Giant_074t", true), 0, &mut rng);
        assert_eq!((r.units.len(), r.side.hand_size), (1, 1));
        r.side.hidden_hand = true;
        r.side.hand_size = 2;
        r.rattles(effect(2, "BG34_Giant_017", true), 1, &mut rng);
        assert_eq!(r.side.hand_size, 1);
        assert_eq!((r.units[1].atk, r.units[1].hp), (13, 14));
    }

    #[test]
    fn stitched_undead_apply_their_component_effects() {
        let mut r = row(vec![
            effect(1, "BG26_RLK_824", false),
            effect(2, "BG25_005", false),
        ]);
        let mut rng = Random(10);
        let token = Unit {
            returned: true,
            ..Unit::body(3, 1, Tribe::Undead)
        };
        r.insert(2, token, &mut rng);
        assert_eq!(r.units[2].atk, 4);
        assert_eq!((r.units[1].atk, r.units[1].hp), (6, 8));
        r.rattles(effect(3, "BG26_GIL_513", true), 0, &mut rng);
        r.rattles(effect(4, "BG_RLK_957", true), 0, &mut rng);
        assert_eq!((r.units[2].atk, r.units[2].hp), (7, 2));
    }

    #[test]
    fn sigils_count_aberrations_and_return_the_first_fallen_at_max_health() {
        let mut r = row(vec![
            unit(1, 1, 0),
            Unit {
                hp: 0,
                ..Unit::body(6, 7, Tribe::Aberration)
            },
        ]);
        r.side.sigil = Some(crate::battle::Sigil {
            id: 132532,
            remaining: 1,
            stats: [2, 4],
        });
        r.deity(3, 2);
        let mut rng = Random(1);
        r.deaths(&mut rng);
        assert_eq!(r.units.len(), 1);
        assert_eq!((r.units[0].atk, r.units[0].hp), (5, 6));
        assert!(r.units[0].deity);
        r.units[0].hp = 0;
        r.deaths(&mut rng);
        assert_eq!(r.units.len(), 1);
        assert_eq!((r.units[0].atk, r.units[0].hp), (6, 7));
    }

    #[test]
    fn anomaly_twin_copies_highest_health_only_in_practice() {
        let mut f = fight(vec![unit(1, 2, 2)], vec![unit(2, 2, 2)]);
        f.sides[0].anomaly = Some(106498);
        assert_eq!(trial(&f, &mut Random(2)).unwrap().0, 0);
        f.first = Some((0, 0));
        assert_eq!(trial(&f, &mut Random(2)).unwrap().0, 2);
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
        assert_eq!(r.damage, [Some([0; 2]), Some([160; 2])]);
        assert_eq!(r.lethal, [Some([0; 2]); 2]);
        f.cap = Some(i32::MAX);
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.damage[1], Some([256; 2]));
        assert_eq!(r.exact_lethal(1), Some(32));
        f.rows[0][0].tier = None;
        f.life[1] = Some(7);
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.damage[1], Some([6 * 32, 12 * 32]));
        assert_eq!(r.lethal[1], Some([0, 32]));
        assert_eq!(r.exact_lethal(1), None);
        f.cap = Some(5);
        let r = Report::run(&f, 32, 2).unwrap();
        assert_eq!(r.damage[1], Some([160; 2]));
        assert_eq!(r.exact_lethal(1), Some(0));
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
        assert_eq!(r.damage[1], Some([11 * 32; 2]));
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
        row.shields_lost(1, 0);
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
            rituals: 2,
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
            attached: vec![(1, "BG37_900e".into()); 2],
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
    fn golden_forager_compares_scout_with_remaining_choral_stats_once() {
        for (known, hidden) in [(20, 90), (90, 20)] {
            let mut r = row(vec![effect(1, "BG27_556_G", false)]);
            r.side.hidden_hand = true;
            r.side.hand_size = 2;
            r.side.hand.push(Unit::body(known, 10, Tribe::Murloc));
            r.side.hand_total = Some([hidden, 40]);
            r.space(&mut Random(7));
            // The second summon goes immediately to the right of Forager.
            assert_eq!((r.units[2].atk, r.units[1].atk), (90, 20));
            assert_eq!(r.units[2].hp + r.units[1].hp, 50);
            assert_eq!(r.side.hand_size, 0);
            assert_eq!(r.side.hand_total, Some([0, 0]));
        }
    }

    #[test]
    fn hidden_forager_pulls_descend_and_conserve_the_aggregate() {
        for seed in 1..=100 {
            let mut r = row(vec![effect(1, "BG27_556_G", false)]);
            r.side.hidden_hand = true;
            r.side.hand_size = 5;
            r.side.hand_total = Some([503, 491]);
            r.side.shared_hand_buff = seed % 2 == 0;
            r.space(&mut Random(seed));
            assert_eq!(r.units.len(), 3);
            assert!(r.units[2].atk >= r.units[1].atk);
            let [a, h] = r.side.hand_total.unwrap();
            assert!(a >= 0 && h >= 0);
            assert_eq!(a + r.units[1].atk + r.units[2].atk, 503);
            assert_eq!(h + r.units[1].hp + r.units[2].hp, 491);
        }
    }

    #[test]
    fn exhausted_choral_budget_cannot_spawn_another_hidden_murloc() {
        let mut r = row(vec![effect(1, "BG27_556_G", false)]);
        r.side.hidden_hand = true;
        r.side.hand_size = 3;
        r.side.hand_total = Some([1, 1]);
        r.space(&mut Random(1));
        r.space(&mut Random(2));
        assert_eq!(r.units.len(), 2);
        assert_eq!(r.side.hand_size, 2);
        assert_eq!(r.side.hand_total, Some([0, 0]));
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
                assert!(!result.text.is_empty());
                assert_eq!(result.win.is_some(), !result.slots.is_empty());
                if let Some([before, after]) = result.win {
                    assert!(before < after && after <= 100);
                    let mut order = result.slots;
                    order.sort_unstable();
                    assert_eq!(order, (1..=7).collect::<Vec<_>>());
                }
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
        assert_eq!(
            Report::run(&projected, 12, 1).unwrap().exact_lethal(0),
            Some(0)
        );
        projected.cap = Some(15);
        assert_eq!(
            Report::run(&projected, 12, 1).unwrap().exact_lethal(0),
            Some(12)
        );
    }
}
