use super::{Random, Row, Tribe, Trigger, Unit, settle, strike};
use Trigger::*;

// Only the local recruitment row is pre-combat. The opponent was captured
// at an earlier first attack, so its starting effects are already reflected.
pub(super) fn prepare(us: &mut Row, them: &mut Row, tier: Option<i32>, rng: &mut Random) {
    for power in std::mem::take(&mut us.side.powers) {
        match power.as_str() {
            "TB_BaconShop_HP_086" => {
                if let Some(u) = us.units.first_mut() {
                    let n = i64::from(!u.shield) + i64::from(!u.wind) + i64::from(!u.taunt);
                    u.shield = true;
                    u.taunt = true;
                    u.wind = true;
                    us.keywords(n, rng);
                }
            }
            "TB_BaconShop_HP_069" => {
                let first = us.units.first().map(|u| u.id);
                let last = us
                    .units
                    .last()
                    .map(|u| u.id)
                    .filter(|id| Some(*id) != first);
                for id in [first, last].into_iter().flatten() {
                    if them.units.is_empty() {
                        break;
                    }
                    if let Some(i) = us.units.iter().position(|u| u.id == id) {
                        us.units[i].buff(2, 1);
                        strike(us, them, i, rng);
                    }
                }
            }
            _ => {}
        }
    }
    for spell in std::mem::take(&mut us.side.spells) {
        match spell.as_str() {
            "BG28_519" => us.ring(2, 1, 1),
            "BG28_573" => {
                if !them.units.is_empty() {
                    let i = rng.pick(them.units.len());
                    them.units[i].hp = 1;
                    them.units[i].max_hp = 1;
                }
            }
            "BG34_889" => {
                if let Some(u) = us.units.first_mut() {
                    u.buff(u.atk, 0);
                }
            }
            "BG31_889" => {
                if let Some((a, b)) = us.units.first_mut().zip(them.units.first()) {
                    a.buff(b.atk, b.hp);
                }
            }
            "BG28_641" if us.units.len() < 7 && !them.units.is_empty() => {
                let i = us.units.len();
                us.insert(
                    i,
                    Unit {
                        venom: true,
                        ..Unit::body(1, 1, Tribe::Neutral)
                    },
                    rng,
                );
                strike(us, them, i, rng);
            }
            "TB_BaconShop_HP_103" if tier.is_some() && us.units.len() < 7 => {
                if let Some(t) = us.draw(rng, |v| v.tier == tier) {
                    us.insert(us.units.len(), t, rng);
                }
            }
            "BG34_991" => {
                us.battlecry(rng);
                if let Some(i) = us.choose(rng, |u| u.deathrattle) {
                    us.rattles(us.units[i], i + 1, rng);
                }
                if let Some(i) = us.choose(rng, |u| u.rally) {
                    us.rally(i, rng);
                }
            }
            _ => {}
        }
    }
    let ids: Vec<_> = us.units.iter().map(|u| u.id).collect();
    for id in ids {
        let Some(i) = us.units.iter().position(|u| u.id == id) else {
            continue;
        };
        let c = us.units[i];
        if c.reanimate {
            us.side.waiting.push(Unit {
                reanimate: false,
                ..c
            });
            us.units[i].hp = 0;
            settle(us, them, rng);
            continue;
        }
        match c.trigger {
            Bird => {
                us.side.beasts[0] += c.mult;
                us.side.bird += c.mult;
                us.side.bird_types = u32::MAX;
                for u in &mut us.units {
                    u.buff(c.mult, 0);
                }
            }
            Amber => {
                let mut picked = [false; 7];
                for _ in 0..c.mult {
                    let valid = |j: usize| !picked[j] && j != i && us.units[j].is(Tribe::Dragon);
                    let count = (0..us.units.len()).filter(|&j| valid(j)).count();
                    if count == 0 {
                        break;
                    }
                    let j = (0..us.units.len())
                        .filter(|&j| valid(j))
                        .nth(rng.pick(count))
                        .unwrap();
                    picked[j] = true;
                    us.units[j].buff(2, 2);
                    if !us.units[j].shield {
                        us.units[j].shield = true;
                        us.keywords(1, rng);
                    }
                }
            }
            Synth | Evoker => {
                for u in &mut us.units {
                    if u.is(Tribe::Dragon) && (u.id != id || c.trigger == Evoker) {
                        let amt = if c.trigger == Synth { c.mult } else { c.amount };
                        u.buff(amt, amt);
                    }
                }
            }
            Ring => us.ring(1, 1, 2 * c.mult),
            Choral => {
                for h in &us.side.hand {
                    us.units[i].buff(h.atk * c.mult, h.hp * c.mult);
                }
            }
            ChoralNeighbours => us.choral_neighbours(i),
            Costume => {
                if let Some(a) = us.side.hand.iter().map(|h| h.atk).max() {
                    us.units[i].buff(a * c.mult, 0);
                }
            }
            Blast => {
                for row in [&mut *us, &mut *them] {
                    let old = row.shields();
                    let mut blocked = 0;
                    for u in &mut row.units {
                        if u.id != id {
                            blocked += u.damage(3 * c.mult);
                        }
                    }
                    row.shields_lost(old, blocked);
                }
                settle(us, them, rng);
            }
            Salvager => {
                for at in [i.checked_sub(1), (c.mult > 1).then_some(i + 1)]
                    .into_iter()
                    .flatten()
                {
                    if let Some(v) = us.units.get_mut(at).filter(|v| v.trigger != Salvager) {
                        us.side.saved.push((id, *v));
                        v.hp = 0;
                    }
                }
                settle(us, them, rng);
            }
            Amalgam => {
                let mut types = Vec::new();
                for u in &us.units {
                    if u.tribe != Tribe::Neutral && !types.contains(&u.tribe) {
                        types.push(u.tribe);
                    }
                }
                for _ in types {
                    let u = &mut us.units[i];
                    u.buff(5 * c.mult, 5 * c.mult);
                    us.random_keyword(i, rng);
                }
            }
            _ => {}
        }
    }
    for j in 0..us.side.hand.len() {
        let mut h = us.side.hand[j];
        if h.trigger == Scout && us.units.len() < 7 {
            h.atk *= h.mult;
            h.hp *= h.mult;
            us.insert(us.units.len(), h, rng);
        }
    }
    us.space(rng);
}
impl Row {
    // Wings can hit a hand-buff minion before the enemy Scout is visible.
    // Sample eligible minions from the public pool, never from later attack frames.
    pub(super) fn sample_wings_hand(&mut self, rng: &mut Random) {
        if !self.side.hidden_hand || !self.side.hand.is_empty() {
            return;
        }
        let tier = self.side.tier.unwrap_or(1);
        let murlocs = self
            .units
            .iter()
            .any(|u| matches!(u.trigger, Forager | Hungry | Scourfin));
        let scaling =
            self.side.turn >= 9 && self.units.iter().any(|u| u.trigger == ChoralNeighbours);
        for slot in 1..=self.side.hand_size.min(10) {
            if let Some(mut card) = self.draw(rng, |u| {
                u.tier.is_some_and(|t| t <= tier) && (!murlocs || u.is(Tribe::Murloc))
            }) {
                card.hand_slot = slot as u32;
                if scaling && card.is(Tribe::Murloc) {
                    // Late Murloc hands can be much larger than the visible row.
                    let (a, h) = self.estimate_murloc(rng);
                    let slots = self.side.hand_size.max(1) as i64;
                    card.buff(a / slots, h / slots);
                }
                self.side.hand.push(card);
            }
        }
    }
    fn choral_neighbours(&mut self, i: usize) {
        let m = self.units[i].mult;
        for j in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
            if let Some(u) = self.units.get_mut(j)
                && u.is(Tribe::Murloc)
            {
                for h in &self.side.hand {
                    u.buff(h.atk * m, h.hp * m);
                }
            }
        }
    }

    // A first attack made by a hero power can precede ordinary start effects.
    // Only finish the hand effects still pending at this point.
    pub(super) fn finish_wings(&mut self, rng: &mut Random) {
        // In 258741 the delayed Humming Bird buff covers the whole row.
        if self.side.bird == 0 {
            let n: i64 = self
                .units
                .iter()
                .filter(|u| u.trigger == Bird)
                .map(|u| u.mult)
                .sum();
            if n > 0 {
                self.side.bird = n;
                self.side.beasts[0] += n;
                self.side.bird_types = u32::MAX;
                for u in &mut self.units {
                    u.buff(n, 0);
                }
            }
        }
        for u in &mut self.units {
            if u.trigger == Choral {
                for h in &self.side.hand {
                    u.buff(h.atk * u.mult, h.hp * u.mult);
                }
            }
        }
        for j in 0..self.side.hand.len() {
            let mut h = self.side.hand[j];
            if h.trigger == Scout && self.units.len() < 7 {
                h.atk *= h.mult;
                h.hp *= h.mult;
                self.insert(self.units.len(), h, rng);
            }
        }
        for i in 0..self.units.len() {
            if self.units[i].trigger == ChoralNeighbours {
                self.choral_neighbours(i);
            }
        }
        self.space(rng);
    }

    fn battlecry(&mut self, rng: &mut Random) {
        let Some(i) = self.choose(rng, |u| u.battlecry) else {
            return;
        };
        self.battlecry_at(i, rng);
    }
    pub(super) fn battlecry_at(&mut self, i: usize, rng: &mut Random) {
        for _ in 0..1 + usize::from(self.side.anomaly == Some(102177)) {
            self.battlecry_once(i, rng);
        }
    }
    fn battlecry_once(&mut self, i: usize, rng: &mut Random) {
        let c = self.units[i];
        let m = c.mult;
        match c.trigger {
            OozeRattle => self.gain_cards(c, rng),
            Lockbox => self.gain_cards(c, rng),
            Swarmguard => {
                self.undead_bonus += m;
                for u in self.units.iter_mut().filter(|u| u.undead) {
                    u.buff(m, 0);
                }
            }
            Cat => {
                self.insert(i + 1, Unit::body(m, m, Tribe::Beast), rng);
            }
            GemHealth => self.gem_bonus[1] += m,
            Champion => {
                self.gem_bonus[0] += m;
                self.gem_bonus[1] += m;
            }
            BattleDeity => self.deity(2 * m, m),
            BattleGem => {
                if let Some(j) = self.choose(rng, |u| u.is(Tribe::Quilboar)) {
                    let id = self.units[j].id;
                    self.gems(c.amount, |v| v.id == id, rng);
                }
            }
            PirateHealth => {
                if let Some(j) = self.choose(rng, |u| u.is(Tribe::Pirate) && u.id != c.id) {
                    self.units[j].buff(0, c.amount);
                }
            }
            BattleKeyword => self.random_keyword(i, rng),
            Concert => {
                let mut keywords = [false; 7];
                for u in &self.units {
                    for (v, active) in keywords.iter_mut().zip([
                        u.taunt,
                        u.wind,
                        u.venom,
                        u.shield,
                        u.reborn,
                        u.stealth,
                        u.resilient,
                    ]) {
                        *v |= active;
                    }
                }
                let n = m * (1 + keywords.iter().filter(|&&v| v).count() as i64);
                for u in &mut self.units {
                    if u.id != c.id {
                        u.buff(3 * n, 2 * n);
                    }
                }
            }
            Synth => {
                for u in &mut self.units {
                    if u.id != c.id && u.is(Tribe::Dragon) {
                        u.buff(m, m);
                    }
                }
            }
            _ => {}
        }
        let bonus = self
            .units
            .iter()
            .filter(|u| u.trigger == Kalec)
            .fold([0, 0], |[a, h], u| [a + u.amount, h + u.secondary]);
        if bonus != [0, 0] {
            for u in &mut self.units {
                if u.is(Tribe::Dragon) {
                    u.buff(bonus[0], bonus[1]);
                }
            }
        }
    }

    fn random_keyword(&mut self, i: usize, rng: &mut Random) {
        let u = &mut self.units[i];
        let choices = [
            !u.taunt,
            !u.shield,
            !u.wind,
            !u.reborn,
            !u.resilient,
            !u.venom,
        ];
        let n = choices.iter().filter(|&&v| v).count();
        if n == 0 {
            return;
        }
        match (0..6).filter(|&idx| choices[idx]).nth(rng.pick(n)).unwrap() {
            0 => u.taunt = true,
            1 => u.shield = true,
            2 => u.wind = true,
            3 => u.reborn = true,
            4 => u.resilient = true,
            _ => u.venom = true,
        }
        self.keywords(1, rng);
    }

    fn ring(&mut self, a: i64, h: i64, n: i64) {
        let [x, y] = self.side.spell;
        for u in &mut self.units {
            u.buff((a + x) * n, (h + y) * n);
        }
    }
}
