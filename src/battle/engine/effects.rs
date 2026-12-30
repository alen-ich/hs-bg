use super::{Random, Row, Tribe, Trigger, Unit};
use Trigger::*;

impl Row {
    pub(super) fn gains(&mut self) {
        let health: i64 = self
            .units
            .iter()
            .filter(|u| u.trigger == Smuggler)
            .map(|u| 3 * u.mult)
            .sum();
        for u in &mut self.units {
            u.hp_per_gain = health;
        }
    }

    pub(super) fn resource(&mut self, n: i64, rng: &mut Random) {
        for _ in 0..n {
            if self.side.hand_size >= 10 {
                break;
            }
            self.side.hand_size += 1;
            let mut deity = 0;
            for i in 0..self.units.len() {
                let c = self.units[i];
                if c.trigger == RecruitPirate
                    && let Some(j) = self.choose(rng, |u| u.id != c.id && u.is(Tribe::Pirate))
                {
                    self.units[j].buff(2 * c.mult, 2 * c.mult);
                }
                if c.trigger == RecruitDeity {
                    deity += c.mult;
                }
            }
            if deity > 0 {
                self.deity(4 * deity, 5 * deity);
            }
        }
    }

    pub(super) fn gems(&mut self, n: i64, filter: impl Fn(&Unit) -> bool, rng: &mut Random) {
        if n <= 0 {
            return;
        }
        let [a, h] = self.gem_bonus;
        for i in 0..self.units.len() {
            if !filter(&self.units[i]) {
                continue;
            }
            let c = self.units[i];
            self.units[i].buff(n * (a + 1), n * (h + 1) + (n - 1) * c.hp_per_gain);
            if c.trigger == GemRelay {
                for _ in 0..n * c.mult {
                    if let Some(j) = self.choose(rng, |v| v.id != c.id) {
                        self.units[j].buff(a + 1, h + 1);
                    }
                }
            }
        }
    }
    pub(super) fn keywords(&mut self, n: i64, rng: &mut Random) {
        if n == 0 {
            return;
        }
        let mut team = 0;
        let mut gems = 0;
        for u in &mut self.units {
            match u.trigger {
                Djinni => u.buff(3 * u.mult * n, 4 * u.mult * n),
                Duelist => team += 6 * u.mult * n,
                Priest => gems += 2 * u.mult * n,
                _ => {}
            }
        }
        if team > 0 {
            for u in &mut self.units {
                u.buff(team, team);
            }
        }
        self.gems(gems, |_| true, rng);
    }
    pub(super) fn on_summon(&mut self, t: &mut Unit) {
        t.hp_per_gain = self.units.first().map_or(0, |v| v.hp_per_gain);
        if t.is(Tribe::Beast) {
            t.buff(self.side.beasts[0], self.side.beasts[1]);
        }
        if t.trigger == Automaton {
            t.buff(
                self.side.automata * 3 * t.mult,
                self.side.automata * 2 * t.mult,
            );
            self.side.automata += 1;
        }
        let mut deity = 0;
        for u in &mut self.units {
            match u.trigger {
                Slamma if t.is(Tribe::Beast) => t.buff(t.atk * u.mult, 0),
                Leviathan if t.is(Tribe::Beast) => {
                    t.buff(u.amount, 0);
                    u.amount += u.mult;
                }
                Tormentor if t.is(Tribe::Aberration) => t.buff(u.amount, 0),
                Eye if t.is(Tribe::Aberration) => {
                    u.buff(2 * u.mult, u.mult);
                    deity += u.mult;
                }
                Kodo if u.progress < 3 => {
                    t.buff(u.atk * (1 + u.mult), u.max_hp * (1 + u.mult));
                    u.progress += 1;
                }
                Automaton if t.trigger == Automaton => u.buff(3 * u.mult, 2 * u.mult),
                _ => {}
            }
        }
        if deity > 0 {
            self.deity(2 * deity, deity);
        }
    }
    pub(super) fn deity(&mut self, a: i64, h: i64) {
        for u in self.units.iter_mut().filter(|u| u.deity) {
            u.buff(a, h);
        }
    }
    pub(super) fn on_loss(&mut self, dead: Unit) {
        if dead.mech && self.side.mechs.len() < 4 {
            self.side.mechs.push(dead);
        }
        self.side.fallen += 1;
        let mut shade = 0;
        let mut deity = 0;
        for u in &mut self.units {
            match u.trigger {
                Gnoll => u.buff(u.mult, 0),
                Shade if dead.deathrattle => shade += 2 * u.mult,
                Warden | Preacher | Striker => {
                    u.progress += 1;
                    if u.trigger == Warden && u.progress % 4 == 0 {
                        for _ in 0..u.mult {
                            self.side.shots.push(u.atk);
                        }
                    } else if u.trigger == Preacher && u.progress % 3 == 0 {
                        deity += 7 * u.mult;
                    }
                }
                _ => {}
            }
        }
        if shade > 0 {
            self.undead_bonus += shade;
            for u in &mut self.units {
                if u.undead {
                    u.buff(shade, 0);
                }
            }
        }
        if deity > 0 {
            self.deity(deity, deity);
        }
    }
    fn automaton(m: i64) -> Unit {
        Unit {
            trigger: Automaton,
            mult: m,
            tier: Some(2),
            ..Unit::body(m * 3, m * 4, Tribe::Mech)
        }
    }
    pub(super) fn draw(&self, rng: &mut Random, f: impl Fn(&Unit) -> bool) -> Option<Unit> {
        let mut pick = std::option::Option::None;
        for (n, u) in self.pool.units.iter().filter(|u| f(u)).enumerate() {
            if rng.pick(n + 1) == 0 {
                pick = Some(*u);
            }
        }
        pick
    }
    fn take_from_hand(&mut self, rng: &mut Random, mode: Trigger) -> Option<Unit> {
        let i = match mode {
            Forager => {
                self.side
                    .hand
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.is(Tribe::Murloc))
                    .max_by_key(|(_, u)| u.atk)?
                    .0
            }
            Scourfin if !self.side.hand.is_empty() => rng.pick(self.side.hand.len()),
            _ => {
                self.side
                    .hand
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, u)| u.hp)?
                    .0
            }
        };
        Some(self.side.hand.remove(i))
    }
    pub(super) fn space(&mut self, rng: &mut Random) {
        while self.units.len() < 7 && !self.side.waiting.is_empty() {
            let next = self.side.waiting.remove(0);
            self.insert(self.units.len(), next, rng);
        }
        while self.units.len() < 7 && self.side.beetles > 0 {
            self.side.beetles -= 1;
            self.insert(
                self.units.len(),
                Unit {
                    taunt: true,
                    ..Unit::body(2, 2, Tribe::Beast)
                },
                rng,
            );
        }
        let mut i = 0;
        while self.units.len() < 7 && i < self.units.len() {
            let c = self.units[i];
            match c.trigger {
                Forager if c.progress < c.mult => {
                    if let Some(u) = self.take_from_hand(rng, Forager) {
                        self.units[i].progress += 1;
                        self.insert(i + 1, u, rng);
                        continue;
                    }
                }
                Builder if c.progress == 0 => {
                    self.units[i].progress = 1;
                    let mut u = Self::automaton(c.mult);
                    u.copy_keywords(c);
                    self.insert(i + 1, u, rng);
                }
                _ => {}
            }
            i += 1;
        }
    }
    pub(super) fn attached_rattles(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        let mut n = 0;
        if c.sacrifice
            && let Some(i) = self.choose(rng, |v| v.id != c.id)
        {
            self.units[i].buff(c.atk, 0);
        }
        if c.golem {
            n += usize::from(self.insert(at, Unit::body(c.atk, c.max_hp, Tribe::Neutral), rng));
        }
        for _ in 0..2 * usize::from(c.rituals) {
            n += usize::from(self.insert(at + n, Unit::body(1, 1, Tribe::Undead), rng));
        }
        for (j, count) in c.assemblers.into_iter().enumerate() {
            for _ in 0..count {
                n += usize::from(self.insert(at + n, Self::automaton(1 + j as i64), rng));
            }
        }
        self.frogs(c.frogs, rng);
        n
    }
    fn frogs(&mut self, count: i64, rng: &mut Random) {
        if count == 0 {
            return;
        }
        // Batch very large stacks so repeated triggers stay bounded.
        let batches = count.min(32);
        for n in 0..batches {
            let Some(i) = self.choose(rng, |u| u.is(Tribe::Beast)) else {
                break;
            };
            let v = count / batches + i64::from(n < count % batches);
            let u = &mut self.units[i];
            u.buff(v, v);
            u.frogs = (u.frogs + v).min(2_147_483_647);
            u.deathrattle = true;
        }
    }
    pub(super) fn other_rattle(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        let m = c.mult;
        let mut added = 0;
        match c.trigger {
            Piper => self.gem_bonus[0] += m,
            Jazzer => self.gem_bonus[1] += 2 * m,
            Gems => self.gems(3 * m, |u| u.is(Tribe::Quilboar), rng),
            Sacrifice => self.deity(2 * m, m),
            Goldrinn => {
                self.side.beasts[0] += c.amount;
                self.side.beasts[1] += c.amount;
                for u in &mut self.units {
                    if u.is(Tribe::Beast) {
                        u.buff(c.amount, c.amount);
                    }
                }
            }
            Leapfrog => self.frogs(m, rng),
            Transfer => {
                if let Some(i) = self.choose(rng, |u| u.id != c.id) {
                    self.units[i].buff(c.atk * m, c.max_hp * m);
                }
            }
            MakeGolden => {
                if let Some(u) = self.units.last_mut().filter(|u| u.mult == 1) {
                    u.buff(u.base_attack, u.base_hp);
                    u.mult = 2;
                }
            }
            _ => {
                let count = match c.trigger {
                    Sewer => 2,
                    Kangor | RandomDeath => 2 * m,
                    Pirates => 4 * m,
                    Bassgill | Scourfin => m,
                    Striker => m * (c.progress / 4),
                    Salvager => 2,
                    Monkey | Assembler => 1,
                    _ => 0,
                };
                for j in 0..count {
                    let t = match c.trigger {
                        Sewer => Unit {
                            trigger: Spawn {
                                count: 1,
                                attack: 2 * m,
                                health: 3 * m,
                                taunt: true,
                                reborn: false,
                                undead: false,
                                mech: false,
                            },
                            deathrattle: true,
                            mult: m,
                            tier: Some(2),
                            ..Unit::body(3 * m, 2 * m, Tribe::Beast)
                        },
                        Monkey => Unit::body(c.amount, c.amount, Tribe::Beast),
                        Assembler => Self::automaton(m),
                        Kangor => {
                            let Some(&old) = self.side.mechs.get(j as usize) else {
                                break;
                            };
                            Unit {
                                atk: old.base_attack,
                                hp: old.base_hp,
                                shield: old.base_shield,
                                venom: old.base_venom,
                                progress: 0,
                                deathrattle: old.trigger.handles_deathrattle()
                                    || old.trigger == Reward,
                                sacrifice: false,
                                golem: false,
                                rituals: 0,
                                assemblers: [0; 2],
                                frogs: 0,
                                ..old
                            }
                        }
                        Salvager => {
                            let Some(&(_, saved)) = self
                                .side
                                .saved
                                .iter()
                                .filter(|(id, _)| *id == c.id)
                                .nth(j as usize)
                            else {
                                break;
                            };
                            saved
                        }
                        Scourfin | Bassgill => {
                            if self.units.len() >= 7 {
                                break;
                            }
                            let Some(mut h) = self.take_from_hand(rng, c.trigger) else {
                                break;
                            };
                            if c.trigger == Bassgill {
                                h.shield = true;
                            } else {
                                h.buff(7, 7);
                            }
                            h
                        }
                        RandomDeath | Pirates | Striker => {
                            let Some(t) = self.draw(rng, |v| match c.trigger {
                                RandomDeath => v.deathrattle && v.trigger != RandomDeath,
                                Pirates => v.is(Tribe::Pirate),
                                _ => v.undead,
                            }) else {
                                break;
                            };
                            t
                        }
                        _ => break,
                    };
                    added += usize::from(self.insert(at + added, t, rng));
                }
            }
        }
        added
    }
    pub(super) fn menagerie(&mut self, index: usize, rng: &mut Random) {
        for _ in 0..self.units[index].mult {
            let a = self.units[index].amount;
            let mut seen = [false; 7];
            let tribes = [
                Tribe::Mech,
                Tribe::Beast,
                Tribe::Quilboar,
                Tribe::Naga,
                Tribe::Pirate,
                Tribe::Undead,
                Tribe::Murloc,
                Tribe::Aberration,
                Tribe::Dragon,
                Tribe::Elemental,
                Tribe::Demon,
            ];
            for tribe in tribes {
                if let Some(i) = self.choose(rng, |u| u.tribe == tribe) {
                    self.units[i].buff(a, a);
                    seen[i] = true;
                }
            }
            for (i, u) in self.units.iter_mut().enumerate() {
                if u.tribe == Tribe::All && !seen[i] {
                    u.buff(a, a);
                }
            }
            self.units[index].amount += 10;
        }
    }
}
