use super::{Random, Row, Tribe, Trigger, Unit};
use crate::battle::{Secret, Sigil};

impl Row {
    pub(super) fn anomaly_start(&mut self, rng: &mut Random) {
        // Anomalous Twin has already resolved in a first-attack snapshot.
        if self.side.anomaly == Some(106498)
            && self.units.len() < 7
            && let Some(high) = self.units.iter().map(|u| u.hp).max()
            && let Some(i) = self.choose(rng, |u| u.hp == high)
        {
            self.insert(i + 1, self.units[i], rng);
        }
    }

    pub(super) fn defending_secrets(&mut self, pos: usize, rng: &mut Random) {
        let mut index = 0;
        while index < self.side.secrets.len() {
            let secret = self.side.secrets[index];
            let room = self.units.len() < 7;
            match secret {
                Secret::Matrix if !self.units[pos].shield => {
                    self.units[pos].shield = true;
                    self.keywords(1, rng);
                }
                Secret::Venomstrike | Secret::RebornCobra if room => {
                    let cobra = Unit {
                        poison: true,
                        venom: true,
                        base_venom: true,
                        ..Unit::body(2, 3, Tribe::Beast)
                    };
                    // A defending trap can fill the last slot only until
                    // damage is dealt. Check the mission after that exchange.
                    self.side.trap_pending = true;
                    self.insert(self.units.len(), cobra, rng);
                    if secret == Secret::RebornCobra {
                        self.units.last_mut().unwrap().reborn = true;
                        self.keywords(1, rng);
                    }
                }
                Secret::Pack | Secret::Image if room => {
                    let mut copy = self.units[pos];
                    if secret == Secret::Pack {
                        copy.atk = 3;
                        copy.hp = 3;
                    }
                    self.insert(pos + 1, copy, rng);
                    // Pack's fixed body takes precedence over the deity aura.
                    if secret == Secret::Pack && copy.deity {
                        let token = &mut self.units[pos + 1];
                        token.atk = 3;
                        token.hp = 3;
                        token.max_hp = 3;
                    }
                    if self.last_attacker.is_some() && self.next == pos && !copy.deity {
                        self.next = pos + 2;
                    }
                }
                Secret::Snakes if room => {
                    for _ in 0..3 {
                        self.insert(self.units.len(), Unit::body(1, 1, Tribe::Beast), rng);
                    }
                }
                _ => {
                    index += 1;
                    continue;
                }
            }
            self.side.secrets.remove(index);
        }
    }

    pub(super) fn death_secrets(&mut self, c: Unit, pos: usize, rng: &mut Random) -> usize {
        let mut added = 0;
        let mut index = 0;
        while index < self.side.secrets.len() {
            match self.side.secrets[index] {
                Secret::Redemption if self.units.len() < 7 => {
                    let mut copy = c.fresh();
                    copy.hp = 1;
                    added += usize::from(self.insert(pos, copy, rng));
                }
                Secret::Avenge if !self.units.is_empty() => {
                    let i = rng.pick(self.units.len());
                    self.units[i].buff(3, 2);
                }
                _ => {
                    index += 1;
                    continue;
                }
            }
            self.side.secrets.remove(index);
        }
        added
    }

    pub(super) fn awaken(&mut self, at: usize, rng: &mut Random) -> usize {
        let Some(s) = self.side.sigil.filter(|s| s.remaining <= 0) else {
            return 0;
        };
        if self.units.len() >= 7 {
            return 0;
        }
        let trigger = match s.id {
            130610 | 134633 => Trigger::Cthun,
            132510 | 135991 => Trigger::Nzoth,
            132532 | 134634 => Trigger::Yshaarj,
            _ => return 0,
        };
        self.side.sigil = None;
        let [atk, hp] = s.stats;
        let mult = if matches!(s.id, 134633 | 135991 | 134634) {
            2
        } else {
            1
        };
        let god = Unit {
            mult,
            trigger,
            deity: true,
            taunt: trigger == Trigger::Nzoth,
            deathrattle: trigger != Trigger::Cthun,
            ..Unit::body(atk, hp, Tribe::Aberration)
        };
        self.insert(at, god, rng);
        1
    }

    pub(super) fn distribute(&mut self, at: usize, rng: &mut Random) {
        if self.units.len() > 1 {
            let mult = self.units[at].mult;
            let n = (self.units.len() - 1) as i64;
            let [a, h] = [self.units[at].atk, self.units[at].hp];
            // Split with bounded cost even on boards with millions of stats.
            let mut left = [a * mult, h * mult];
            let mut count = n;
            for (i, u) in self.units.iter_mut().enumerate() {
                if i == at {
                    continue;
                }
                let shares = left.map(|v| {
                    v / count
                        + i64::from(v % count > 0 && (rng.pick(count as usize) as i64) < v % count)
                });
                u.buff(shares[0], shares[1]);
                left[0] -= shares[0];
                left[1] -= shares[1];
                count -= 1;
            }
        }
    }

    pub(super) fn sleep(&mut self, c: Unit) {
        // A second copy may die while the original is already asleep.
        if self.side.sigil.is_some() {
            return;
        }
        self.side.sigil = Some(Sigil {
            id: if c.mult == 2 { 135991 } else { 132510 },
            remaining: 3,
            // Keep deity upgrades but drop Tormentor's temporary summon buff.
            stats: [(c.atk - c.secondary).max(0), c.max_hp],
        });
    }

    pub(super) fn replicate(&mut self, c: Unit, at: usize, rng: &mut Random) -> usize {
        if self.side.hand_size < 2 {
            return 0;
        }
        self.side.hand_size -= 2;
        let mut ooze = [0, 0];
        self.side.hand.retain(|card| {
            if card.hand_slot as usize <= self.side.hand_size {
                return true;
            }
            if card.trigger == Trigger::GrowingOoze {
                self.side.ooze_level += 1;
                ooze[0] += card.amount;
                ooze[1] += card.amount / 2;
            }
            false
        });
        let mind: i64 = self
            .units
            .iter()
            .filter(|u| u.trigger == Trigger::Mindbender)
            .map(|u| 2 * u.amount)
            .sum();
        let mut gain = 0;
        for u in &mut self.units {
            let team = mind
                - if u.trigger == Trigger::Mindbender {
                    2 * u.amount
                } else {
                    0
                };
            u.buff(team + ooze[0], team + ooze[1]);
            match u.trigger {
                Trigger::Harbinger => {
                    gain += 2 * u.amount + u.mult;
                    u.amount += 2 * u.mult;
                }
                Trigger::Converter | Trigger::Tormentor => u.amount += 2 * u.mult,
                _ => {}
            }
        }
        if self.side.sigil.is_some() {
            self.deity(gain + ooze[0], gain + ooze[1]);
        } else {
            self.deity(gain, gain);
        }
        usize::from(self.insert(at, c.fresh(), rng))
    }
}

impl Unit {
    // Recreate the printed body, without attached summon effects.
    pub(super) fn fresh(self) -> Self {
        Self {
            atk: self.base_attack,
            hp: self.base_hp,
            max_hp: self.base_hp,
            shield: self.base_shield,
            pending_automata: 0,
            taunt: self.base_taunt,
            reborn: self.base_reborn,
            wind: self.base_wind,
            resilient: self.base_resilient,
            tribe: if self.gained_all {
                Tribe::Neutral
            } else {
                self.tribe
            },
            undead: self.undead && !self.gained_all,
            mech: self.mech && !self.gained_all,
            elemental: self.elemental && !self.gained_all,
            gained_all: false,
            extra_shields: 0,
            earth: false,
            full_reborn: false,
            venom: self.base_venom,
            progress: 0,
            returned: false,
            sacrifice: false,
            defensive_sacrifice: false,
            phylactery: false,
            death_embrace: false,
            nightmares: 0,
            wing: false,
            gem_stats: [0; 2],
            golem: false,
            rituals: 0,
            assemblers: [0; 2],
            frogs: 0,
            reanimate: false,
            deathrattle: self.trigger.handles_deathrattle()
                || self.trigger == Trigger::Reward
                || self.grants_card,
            ..self
        }
    }

    // Putricide's Creation combines two Undead. Approximate the pools from
    // the component pairs (tags 471/472) seen in build 258741. Use one RNG
    // choice per half, independent of which card the actual replay rolled.
    pub(super) fn creation(rng: &mut Random) -> Self {
        use crate::battle::rules::STITCHED_BODIES;
        const EFFECTS: &[(u32, i64, i64, i32)] = &[
            (95251, 6, 1, 3),  // BG25_003
            (95263, 8, 1, 5),  // BG25_009
            (95265, 2, 1, 3),  // BG25_010
            (99116, 0, 2, 1),  // BG26_RLK_833
            (99118, 1, 2, 1),  // BG26_RLK_824
            (99156, 1, 1, 1),  // BG26_GIL_513
            (99166, 5, 4, 4),  // BG_LOE_012
            (99167, 3, 3, 2),  // BG26_tt_004
            (99200, 2, 2, 3),  // BG26_LOOT_534
            (99202, 5, 5, 6),  // BG26_ICC_065
            (104551, 1, 1, 1), // BG28_300
            (105440, 3, 1, 4), // BG28_306
            (122479, 6, 3, 5), // BG33_111
            (122481, 4, 2, 4), // BG33_113
            (126947, 2, 5, 2), // BG34_697
            (126955, 5, 3, 5), // BG34_694
            (95255, 2, 3, 3),  // BG25_005
            (95273, 4, 5, 5),  // BG25_014
            (104612, 6, 4, 5), // BG28_304
            (122485, 3, 2, 2), // BG33_115
            (99117, 2, 1, 1),  // BG_RLK_957
            (96780, 3, 4, 2),  // BG_GIL_681
            (102340, 2, 7, 4), // BG26_361
        ];
        let (body, a, h, t) = STITCHED_BODIES[rng.pick(STITCHED_BODIES.len())];
        let (effect, b, k, s) = EFFECTS[rng.pick(EFFECTS.len())];
        let trigger = match effect {
            99116 => Trigger::Chicken,
            95265 | 104551 => Trigger::Spawn {
                count: if effect == 104551 { 2 } else { 1 },
                attack: if effect == 95265 { 2 } else { 1 },
                health: 1,
                taunt: false,
                reborn: effect == 95265,
                undead: true,
                mech: false,
            },
            99166 | 99200 | 99202 | 122479 | 126955 => Trigger::Reward,
            122485 => Trigger::UndeadAura,
            99118 => Trigger::ArmsDealer,
            99156 => Trigger::LostSpirit,
            99117 => Trigger::Banshee,
            95255 => Trigger::JellyBelly,
            104612 => Trigger::Moroes,
            105440 => Trigger::Spirit,
            _ => Trigger::None,
        };
        let taunt = matches!(body, 95246 | 99524);
        let reborn = taunt
            || matches!(body, 99577 | 98867)
            || matches!(effect, 95263 | 122485 | 105440 | 104612);
        Self {
            taunt,
            base_taunt: taunt,
            reborn,
            base_reborn: reborn,
            shield: body == 98867,
            base_shield: body == 98867,
            tribe: if effect == 96780 {
                Tribe::All
            } else {
                Tribe::Undead
            },
            mech: effect == 96780,
            elemental: effect == 96780,
            stealth: matches!(body, 99160 | 103579 | 99162),
            poison: body == 99527,
            venom: body == 99527 || effect == 102340,
            base_venom: body == 99527 || effect == 102340,
            tier: Some(t.max(s)),
            trigger,
            deathrattle: trigger.handles_deathrattle()
                || trigger == Trigger::Reward
                || effect == 95263,
            grants_card: trigger == Trigger::Reward,
            ..Self::body(a + b, h + k, Tribe::Undead)
        }
    }
}
