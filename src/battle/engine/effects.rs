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

    pub(super) fn gain_cards(&mut self, c: Unit, rng: &mut Random) {
        let old = self.side.hand_size;
        let count = match c.trigger {
            Bananas => 2 * c.mult,
            Lockbox if self.side.lockbox_turns > 0 => {
                self.side.lockbox_turns -= 1;
                if self.side.lockbox_turns == 0 {
                    // The golden reward replaces the opened box in hand.
                    self.side.hand_size = old.saturating_sub(1);
                    1
                } else {
                    0
                }
            }
            Lockbox => {
                // An existing Lockbox advances instead of adding a card.
                // In replays with a nonempty hidden hand this was observed
                // on 160/245 first triggers (55/75 for the Rally version).
                if self.side.hidden_hand && old > 0 {
                    let (hits, total) = if c.rally { (55, 75) } else { (160, 245) };
                    if rng.pick(total) < hits {
                        self.side.lockbox_turns = 4;
                        return;
                    }
                }
                if old < 10 {
                    self.side.lockbox_turns = 5;
                }
                1
            }
            _ => c.mult,
        };
        self.resource(count, rng);
        if matches!(c.trigger, Ooze | OozeRattle) {
            for slot in old + 1..=self.side.hand_size {
                self.side.hand.push(Unit {
                    trigger: GrowingOoze,
                    hand_slot: slot as u32,
                    amount: 2 * (1 + self.side.ooze_level),
                    ..Unit::body(1, 1, Tribe::Aberration)
                });
            }
        }
    }

    pub(super) fn resource(&mut self, n: i64, rng: &mut Random) {
        for _ in 0..n {
            if self.side.hand_size >= 10 {
                break;
            }
            self.side.hand_size += 1;
            let mut deity = 0;
            let mut pirates = [0, 0];
            for i in 0..self.units.len() {
                let c = self.units[i];
                if c.trigger == RecruitPirate
                    && let Some(j) = self.choose(rng, |u| u.id != c.id && u.is(Tribe::Pirate))
                {
                    self.units[j].buff(2 * c.mult, 2 * c.mult);
                }
                if c.trigger == Peggy {
                    pirates[0] += c.amount * c.mult;
                    pirates[1] += c.secondary * c.mult;
                }
                if c.trigger == RecruitDeity {
                    deity += c.mult;
                }
            }
            if pirates != [0, 0] {
                for u in &mut self.units {
                    if u.is(Tribe::Pirate) {
                        u.buff(pirates[0], pirates[1]);
                    }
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
        // A volley resolves one wave at a time. A completed mission upgrades
        // even the recipients to its right in that same wave.
        if self
            .units
            .iter()
            .any(|u| u.trigger == Thornseer && u.amount > 0 && filter(u))
        {
            for _ in 0..n {
                self.gem_wave(1, &filter, rng);
            }
        } else {
            self.gem_wave(n, filter, rng);
        }
    }

    fn gem_wave(&mut self, n: i64, filter: impl Fn(&Unit) -> bool, rng: &mut Random) {
        for i in 0..self.units.len() {
            if !filter(&self.units[i]) {
                continue;
            }
            let c = self.units[i];
            let [a, h] = self.gem_bonus;
            self.units[i].buff(n * (a + 1), n * (h + 1) + (n - 1) * c.hp_per_gain);
            self.units[i].gem_stats[0] += n * (a + 1);
            self.units[i].gem_stats[1] += n * (h + 1);
            if c.trigger == Thornseer && c.amount > 0 {
                self.units[i].amount -= 1;
                if c.amount == 1 {
                    self.gem_bonus[0] += 2 * c.mult;
                    self.gem_bonus[1] += 3 * c.mult;
                }
            }
            if c.trigger == GemRelay {
                for _ in 0..n * c.mult {
                    if let Some(j) = self.choose(rng, |v| v.id != c.id) {
                        self.units[j].buff(a + 1, h + 1);
                        self.units[j].gem_stats[0] += a + 1;
                        self.units[j].gem_stats[1] += h + 1;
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
        let mut priests = [Option::None; 7];
        let mut count = 0;
        for u in &mut self.units {
            match u.trigger {
                Djinni => u.buff(3 * u.mult * n, 4 * u.mult * n),
                Duelist => team += 6 * u.mult * n,
                Priest => {
                    priests[count] = Some((u.id, 2 * u.mult * n));
                    count += 1;
                }
                _ => {}
            }
        }
        if team > 0 {
            for u in &mut self.units {
                u.buff(team, team);
            }
        }
        for (id, gems) in priests[..count].iter().flatten() {
            self.gems(*gems, |u| u.id != *id, rng);
        }
    }
    pub(super) fn without_aura(&self, mut u: Unit) -> Unit {
        let mut atk = if u.undead { self.undead_bonus } else { 0 };
        if u.is(Tribe::Beast) {
            atk += self.side.beasts[0];
            u.hp -= self.side.beasts[1];
            u.max_hp -= self.side.beasts[1];
        } else if self.side.bird_types & (1 << u.tribe as u32) != 0 {
            atk += self.side.bird;
        }
        u.atk = (u.atk - atk).max(0);
        u
    }
    pub(super) fn on_summon(&mut self, t: &mut Unit) {
        // Build 258741's BG_TTN_401e grants +4/+2 despite the older tooltip.
        let automaton_attack = 4;
        t.hp_per_gain = self.units.first().map_or(0, |v| v.hp_per_gain);
        if self.side.roots {
            t.buff(1, 2);
            t.taunt = true;
        }
        if t.is(Tribe::Beast) {
            t.buff(self.side.beasts[0], self.side.beasts[1]);
        } else if self.side.bird_types & (1 << t.tribe as u32) != 0 {
            t.buff(self.side.bird, 0);
        }
        if t.undead {
            if t.trigger == EternalKnight {
                let n = self.side.knights * t.mult;
                t.buff(4 * n, 2 * n);
            }
            for u in &mut self.units {
                if matches!(u.trigger, UndeadAura | ArmsDealer) {
                    t.buff(u.mult, 0);
                }
                if t.trigger == UndeadAura && u.undead {
                    u.buff(t.mult, 0);
                }
            }
        }
        if t.trigger == Automaton {
            t.buff(
                self.side.automata * automaton_attack * t.mult,
                self.side.automata * 2 * t.mult,
            );
            self.side.automata += 1;
        }
        let mut deity = 0;
        for u in &mut self.units {
            match u.trigger {
                Slamma if t.is(Tribe::Beast) => t.buff(t.atk * u.mult, 0),
                JungleKing if t.is(Tribe::Beast) => t.buff(u.amount, u.secondary),
                Leviathan if t.is(Tribe::Beast) => {
                    t.buff(u.amount, 0);
                    u.amount += u.mult;
                }
                Tormentor if t.is(Tribe::Aberration) => {
                    t.buff(u.amount, 0);
                    if t.trigger == Nzoth {
                        t.secondary += u.amount;
                    }
                }
                JellyBelly if t.returned => u.buff(2 * u.mult, 3 * u.mult),
                Eye if t.is(Tribe::Aberration) => {
                    u.buff(2 * u.mult, u.mult);
                    deity += u.mult;
                }
                Kodo if u.progress < 3 => {
                    t.buff(u.atk * (1 + u.mult), u.max_hp * (1 + u.mult));
                    u.progress += 1;
                }
                Automaton if t.trigger == Automaton => {
                    if self.side.building {
                        u.pending_automata = u.pending_automata.saturating_add(1);
                    } else {
                        u.buff(automaton_attack * u.mult, 2 * u.mult);
                    }
                }
                _ => {}
            }
        }
        if t.is(Tribe::Beast) {
            for _ in 0..self.side.beast_doublers {
                t.buff(t.atk, 0);
            }
        }
        if deity > 0 {
            self.deity(2 * deity, deity);
            if t.deity {
                t.buff(2 * deity, deity);
            }
        }
    }
    pub(super) fn deity(&mut self, a: i64, h: i64) {
        if let Some(sigil) = &mut self.side.sigil {
            sigil.stats[0] = (sigil.stats[0] + a).min(i64::from(i32::MAX));
            sigil.stats[1] = (sigil.stats[1] + h).min(i64::from(i32::MAX));
        }
        for u in self.units.iter_mut().filter(|u| u.deity) {
            u.buff(a, h);
        }
    }
    pub(super) fn on_loss(&mut self, dead: Unit) {
        if dead.is(Tribe::Aberration)
            && !dead.deity
            && let Some(sigil) = &mut self.side.sigil
        {
            sigil.remaining -= 1;
            let limit = match sigil.id {
                132532 => 2,
                134634 => 4,
                _ => 0,
            };
            if self.side.aberrations.len() < limit {
                self.side.aberrations.push(dead);
            }
        }
        if dead.mech && self.side.mechs.len() < 4 {
            self.side.mechs.push(dead);
        }
        self.side.fallen += 1;
        if dead.trigger == EternalKnight {
            self.side.knights += 1;
            for u in &mut self.units {
                if u.trigger == EternalKnight {
                    u.buff(4 * u.mult, 2 * u.mult);
                }
            }
        }
        let mut blessings = 0;
        let mut shade = 0;
        let mut deity = 0;
        for u in &mut self.units {
            if dead.trigger == UndeadAura && u.undead {
                u.atk = (u.atk - dead.mult).max(0);
            }
            match u.trigger {
                Gnawer | Magician => {
                    u.progress += 1;
                    if u.progress % 3 == 0 {
                        if u.trigger == Gnawer {
                            blessings += u.mult;
                        } else {
                            self.side.spell[0] += 2 * u.mult;
                            self.side.spell[1] += u.mult;
                        }
                    }
                }
                Hyena if dead.is(Tribe::Beast) => u.buff(u.amount, u.secondary),
                Shadow if u.progress == 0 => {
                    u.progress = 1;
                    u.buff(dead.atk * u.mult, dead.max_hp * u.mult);
                }
                Fish if dead.deathrattle && dead.trigger != Fish => {
                    self.side.fish_rattles.push((u.id, dead));
                    u.deathrattle = true;
                }
                Gnoll => u.buff(u.mult, 0),
                Lurker => u.buff(u.mult, u.mult),
                Shade if dead.deathrattle => shade += u.amount,
                UndeadMission if u.amount > 0 => {
                    u.amount -= 1;
                    if u.amount == 0 {
                        shade += u.secondary;
                    }
                }
                Warden | Preacher | Striker => {
                    u.progress += 1;
                    if u.trigger == Warden && u.progress % 4 == 0 {
                        for _ in 0..u.mult {
                            self.side.shots.push((u.id, u.atk));
                        }
                    } else if u.trigger == Preacher && u.progress % 3 == 0 {
                        deity += 7 * u.mult;
                    }
                }
                _ => {}
            }
        }
        if blessings > 0 {
            self.bless_beasts(blessings);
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
    // Marginal mid-deciles from opponent Forager summons in the original
    // 700 games, without Choral. Draw a shared rank to keep stats correlated.
    pub(super) fn estimate_murloc(&self, rng: &mut Random) -> (i64, i64) {
        const EARLY: [(i64, i64); 10] = [
            (1, 1),
            (2, 2),
            (3, 3),
            (3, 3),
            (6, 5),
            (8, 6),
            (12, 11),
            (25, 19),
            (33, 24),
            (74, 76),
        ];
        const MID: [(i64, i64); 10] = [
            (3, 3),
            (8, 7),
            (16, 13),
            (32, 20),
            (47, 55),
            (69, 71),
            (116, 98),
            (142, 107),
            (221, 150),
            (362, 288),
        ];
        const LATE: [(i64, i64); 10] = [
            (4, 4),
            (16, 14),
            (48, 42),
            (67, 74),
            (120, 116),
            (168, 134),
            (396, 360),
            (601, 554),
            (976, 682),
            (2210, 2242),
        ];
        let estimates = match self.side.turn {
            0..=8 => &EARLY,
            9..=10 => &MID,
            _ => &LATE,
        };
        estimates[rng.pick(estimates.len())]
    }

    fn reveal_forager_target(&mut self, rng: &mut Random) {
        let Some(total) = self.side.hand_total else {
            return;
        };
        let slots = self.side.hand_size.saturating_sub(self.side.hand.len());
        if slots == 0
            || total[1] <= 0
            || self
                .side
                .hand
                .iter()
                .any(|u| u.is(Tribe::Murloc) && u.atk >= total[0])
        {
            return;
        }
        let slots = slots.min(10);
        // Matching bodies favor equal shares, but spells and individual
        // buffs can still concentrate the stats in one slot.
        let [a, h] = if self.side.shared_hand_buff && rng.pick(4) != 0 {
            total.map(|v| v / slots as i64)
        } else {
            let mut cuts = [0; 11];
            for cut in &mut cuts[1..slots] {
                *cut = rng.pick(10_000) as i64;
            }
            cuts[slots] = 10_000;
            cuts[..=slots].sort_unstable();
            let weight = cuts[..=slots]
                .windows(2)
                .map(|w| w[1] - w[0])
                .max()
                .unwrap();
            total.map(|v| (v * weight + 9999) / 10_000)
        };
        // Each sampled candidate was the strongest unseen Murloc at the
        // time. Resampling the remainder must not produce a stronger one.
        let a = a.min(self.side.hidden_attack_cap.unwrap_or(a));
        self.side.hidden_attack_cap = Some(a);
        let h = h.max(1);
        self.side.hand_total = Some([total[0] - a, total[1] - h]);
        self.side.hand.push(Unit {
            tier: Option::None,
            ..Unit::body(a, h, Tribe::Murloc)
        });
    }

    fn take_from_hand(&mut self, rng: &mut Random, mode: Trigger) -> Option<Unit> {
        if mode == Forager && self.side.hidden_hand {
            self.reveal_forager_target(rng);
        }
        // A visible Scout reveals one possible target, not every hand slot.
        if mode == Scourfin
            && self.side.hidden_hand
            && self.side.hand.len() < self.side.hand_size
            && (self.side.hand.is_empty() || rng.pick(self.side.hand_size) >= self.side.hand.len())
        {
            // A single hidden card can be a spell. Five of sixteen such
            // opponent hands had no visible summon in the replay archive.
            if self.side.hand_size == 1 && self.side.hand_total.is_none() && rng.pick(16) < 5 {
                return Option::None;
            }
            let tier = self.side.tier.unwrap_or(1);
            // Triple rewards can put a minion one tier above the tavern in hand.
            let mut card = self.draw(rng, |u| u.tier.is_some_and(|n| n <= tier + 1))?;
            if let Some(total) = &mut self.side.hand_total {
                if total[1] <= 0 {
                    return Option::None;
                }
                let slots = (self.side.hand_size - self.side.hand.len()) as i64;
                card.atk = total[0] / slots;
                card.hp = (total[1] / slots).max(1);
                card.max_hp = card.hp;
                total[0] -= card.atk;
                total[1] -= card.hp;
            } else {
                // The other hidden slots could have received some of the
                // same repeatable buffs. Choral's known total takes priority.
                let [hungry, scourfin] = self.side.scout_buffs.map(|n| {
                    if n == 0 {
                        0
                    } else {
                        rng.pick(usize::from(n) + 1) as i64
                    }
                });
                card.buff(2 * hungry + 10 * scourfin, hungry + 10 * scourfin);
            }
            self.side.hand_size -= 1;
            return Some(card);
        }
        if self.side.hidden_hand && self.side.hand_size > 0 && self.side.hand.is_empty() {
            let mut card = match mode {
                Forager if self.side.hand_total.is_some() => return Option::None,
                Bassgill => {
                    let tier = self.side.tier.unwrap_or(1);
                    self.draw(rng, |u| u.tier.is_some_and(|n| n <= tier))?
                }
                Forager => {
                    // With no visible hand total, use the original cohort's
                    // distribution only once. A second large summon cannot
                    // be inferred just from the remaining hand size.
                    if self.side.sampled_forager {
                        return Option::None;
                    }
                    self.side.sampled_forager = true;
                    // The visible hand count includes spells. In the reference
                    // games with a full opening board, 5/12 early one-card
                    // hands and roughly 1/10 larger hands never triggered.
                    let one = self.side.hand_size == 1;
                    if (one && self.side.turn <= 8 && rng.pick(12) < 5)
                        || (!one && rng.pick(10) == 0)
                    {
                        return Option::None;
                    }
                    let (a, h) = self.estimate_murloc(rng);
                    Unit::body(a, h, Tribe::Murloc)
                }
                _ => return Option::None,
            };
            self.side.hand_size -= 1;
            card.tier = Option::None;
            return Some(card);
        }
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
        let mut card = self.side.hand.remove(i);
        // A visible Undead in hand already includes the player's attack aura.
        if card.undead && !self.side.hidden_hand {
            card.atk = (card.atk - self.undead_bonus).max(card.base_attack);
        }
        self.side.hand_size = self.side.hand_size.saturating_sub(1);
        for other in &mut self.side.hand {
            if other.hand_slot > card.hand_slot {
                other.hand_slot -= 1;
            }
        }
        Some(card)
    }
    pub(super) fn space(&mut self, rng: &mut Random) {
        if self.defer_space {
            return;
        }
        // Tavish's removed shop card is hidden until the shot. Sample the
        // eligible pool once, never the card revealed by a later log event.
        if self.side.loaded_cannon && self.units.len() < 7 && self.side.immediate.is_none() {
            self.side.loaded_cannon = false;
            let tier = self.side.tier.unwrap_or(1);
            if let Some(card) = self.draw(rng, |u| u.tier.is_some_and(|t| t <= tier)) {
                let slot = self.units.len();
                self.insert(slot, card, rng);
                self.side.immediate = Some(self.units[slot].id);
            }
        }
        for attack in [false, true] {
            let ready = if attack {
                self.side.frostwolf
            } else {
                self.side.storm
            };
            let stat = |u: &Unit| if attack { u.atk } else { u.hp };
            if ready
                && self.units.len() < 7
                && let Some(high) = self.units.iter().map(stat).max()
                && let Some(index) = self.choose(rng, |u| stat(u) == high)
            {
                if attack {
                    self.side.frostwolf = false;
                } else {
                    self.side.storm = false;
                }
                let copy = self.without_aura(self.units[index]);
                self.insert(index + 1, copy, rng);
            }
        }
        if self.side.tentacle > 0 && self.units.len() < 7 {
            let n = std::mem::take(&mut self.side.tentacle);
            self.insert(
                self.units.len(),
                Unit {
                    taunt: true,
                    ..Unit::body(n, n, Tribe::Neutral)
                },
                rng,
            );
        }
        while self.units.len() < 7 && !self.side.waiting.is_empty() {
            let next = self.side.waiting.remove(0);
            let slot = self.side.return_slot.take().unwrap_or(self.units.len());
            self.insert(slot.min(self.units.len()), next, rng);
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
                Forager if !self.defer_forager && c.progress < c.mult => {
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
                    // The new body has the current bonus immediately. Existing
                    // automatons update after the following attack is selected.
                    self.side.building = true;
                    self.insert(i + 1, u, rng);
                    self.side.building = false;
                    // The Automaton is inserted beside its builder, not as
                    // a Deathrattle replacement for the previous attacker.
                    if self.next == i + 1 && self.last_attacker.is_some_and(|id| id != c.id) {
                        self.next += 1;
                    }
                    let gained = [u.taunt, u.reborn, u.shield, u.wind, u.venom, u.resilient]
                        .into_iter()
                        .filter(|&x| x)
                        .count();
                    self.keywords(gained as i64, rng);
                }
                _ => {}
            }
            i += 1;
        }
    }
    pub(super) fn attached_rattles(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        let mut n = 0;
        if c.earth {
            n += usize::from(self.insert(at, Unit::body(1, 1, Tribe::Elemental), rng));
        }
        if c.sacrifice
            && let Some(i) = self.choose(rng, |v| v.id != c.id)
        {
            self.units[i].buff(c.atk, 0);
        }
        if c.defensive_sacrifice
            && let Some(i) = self.choose(rng, |v| v.id != c.id)
        {
            self.units[i].buff(0, c.max_hp);
        }
        if c.golem {
            n += usize::from(self.insert(at, Unit::body(c.atk, c.max_hp, Tribe::Neutral), rng));
        }
        // A single ritual can create multiple BG37_900e enchantments.
        // Each entity represents one skeleton in the recorded build.
        for _ in 0..c.rituals {
            self.after_rattle();
            n += usize::from(self.insert(at + n, Unit::body(1, 1, Tribe::Undead), rng));
        }
        for _ in 0..c.nightmares {
            let token = Unit {
                trigger: Nightmare,
                deathrattle: true,
                tier: Some(5),
                ..Unit::body(8, 5, Tribe::Undead)
            };
            n += usize::from(self.insert(at + n, token, rng));
        }
        if c.phylactery {
            for u in self.units.iter_mut().filter(|u| u.id != c.id) {
                u.buff(c.atk, c.max_hp);
            }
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
    fn bless_beasts(&mut self, n: i64) {
        self.side.tavern_casts += n;
        let [a, h] = self.side.spell.map(|bonus| n * (2 + bonus));
        self.side.beasts[0] += a;
        self.side.beasts[1] += h;
        for u in &mut self.units {
            // Each cast improves U'cha's next Monkey, including casts in combat.
            if u.trigger == Monkey {
                u.amount += 2 * u.mult * n;
            }
            if u.is(Tribe::Beast) {
                u.buff(a, h);
            }
        }
    }

    pub(super) fn other_rattle(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        let m = c.mult;
        let mut added = 0;
        match c.trigger {
            Chicken => {
                let chicken = Unit {
                    other_tribe: Some(Tribe::Beast),
                    ..Unit::body(3 * m, 3 * m, Tribe::Undead)
                };
                added += usize::from(self.insert(at, chicken, rng));
            }
            Gibling => {
                for _ in 0..m {
                    self.side.random_shots.push(c.atk);
                }
            }
            Moroes => {
                for u in &mut self.units {
                    if u.undead {
                        u.buff(4 * m, 6 * m);
                    }
                }
            }
            Piper => self.gem_bonus[0] += m,
            Spirit | LostSpirit => {
                for u in &mut self.units {
                    u.buff(m, if c.trigger == Spirit { m } else { 0 });
                }
            }
            Banshee => {
                if let Some(i) = self.choose(rng, |u| u.undead) {
                    self.units[i].buff(2 * m, m);
                }
            }
            Sergeant => {
                for u in &mut self.units {
                    if u.id != c.id {
                        u.buff(0, c.amount);
                    }
                }
            }
            Air => {
                for _ in 0..m {
                    if let Some(i) = self.choose(rng, |u| !u.shield || !u.wind || !u.taunt) {
                        let u = &mut self.units[i];
                        let n = i64::from(!u.shield) + i64::from(!u.wind) + i64::from(!u.taunt);
                        u.shield = true;
                        u.taunt = true;
                        u.wind = true;
                        self.keywords(n, rng);
                    }
                }
            }
            Converter => self.deity(c.amount, c.amount),
            DeitySpawn => self.deity(c.atk * m, c.max_hp * m),
            Replicator => added += self.replicate(c, at, rng),
            Nzoth if c.hp <= 0 => self.sleep(c),
            Yshaarj => {
                for j in 0..self.side.aberrations.len() {
                    let old = self.side.aberrations[j];
                    let token = Unit {
                        atk: old.atk,
                        hp: old.max_hp,
                        ..old.fresh()
                    };
                    added += usize::from(self.insert(at + added, token, rng));
                }
            }
            Rylak => {
                let pos = self.units.iter().position(|u| u.id == c.id);
                let left = pos.unwrap_or(at).checked_sub(1);
                let right = pos.map_or(at, |i| i + 1);
                let neighbors = [left, Some(right)]
                    .map(|j| self.units.get(j?).filter(|u| u.battlecry).map(|u| u.id));
                let before = self.units.len();
                for id in neighbors.into_iter().flatten() {
                    for _ in 0..m {
                        if let Some(i) = self.units.iter().position(|u| u.id == id) {
                            self.battlecry_at(i, rng);
                        }
                    }
                }
                added += self.units.len() - before;
            }
            Jazzer => self.gem_bonus[1] += c.amount,
            Gems => self.gems(3 * m, |u| u.is(Tribe::Quilboar), rng),
            Sacrifice => self.deity(2 * m, m),
            Goldrinn if c.amount == 2 * m => self.bless_beasts(2 * m),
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
                    Bassgill | Festergut | EternalSummoner | BrannEgg | Nellie => m,
                    Scourfin => 1,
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
                        Festergut => Unit::creation(rng),
                        EternalSummoner => Unit {
                            trigger: EternalKnight,
                            tier: Some(2),
                            ..Unit::body(4, 2, Tribe::Undead)
                        },
                        Assembler => Self::automaton(m),
                        Kangor => {
                            let Some(&old) = self.side.mechs.get(j as usize) else {
                                break;
                            };
                            old.fresh()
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
                                h.buff(c.amount, c.amount);
                            }
                            h
                        }
                        RandomDeath | Pirates | Striker | BrannEgg | Nellie => {
                            let Some(mut t) = self.draw(rng, |v| match c.trigger {
                                RandomDeath => v.deathrattle && v.trigger != RandomDeath,
                                BrannEgg => v.battlecry,
                                Pirates | Nellie => v.is(Tribe::Pirate),
                                _ => v.undead,
                            }) else {
                                break;
                            };
                            // A newly rolled U'cha has no live script values.
                            // Existing copies already include the opening count.
                            if c.trigger == RandomDeath && t.trigger == Monkey {
                                t.amount = 2 * (1 + self.side.tavern_casts) * t.mult;
                            }
                            t
                        }
                        _ => break,
                    };
                    added += usize::from(self.insert(at + added, t, rng));
                    if c.trigger == Nellie {
                        self.resource(1, rng);
                    }
                }
            }
        }
        added
    }
    pub(super) fn menagerie(&mut self, index: usize, rng: &mut Random) {
        for _ in 0..self.units[index].mult {
            let a = self.units[index].amount;
            self.buff_types(a, a, rng);
            self.units[index].amount += 8;
        }
    }

    pub(super) fn buff_types(&mut self, a: i64, h: i64, rng: &mut Random) {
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
            if let Some(i) = self.choose(rng, |u| u.hp > 0 && u.tribe == tribe) {
                self.units[i].buff(a, h);
            }
        }
        for u in &mut self.units {
            if u.hp > 0 && u.tribe == Tribe::All {
                u.buff(a, h);
            }
        }
    }
}
