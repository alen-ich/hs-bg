use super::{CardFace, RecruitCard, Trigger, Unit, unit};
use crate::hero_stats::Aliases;
use Trigger::*;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub(super) enum Tribe {
    #[default]
    Neutral,
    All,
    Beast,
    Dragon,
    Demon,
    Elemental,
    Mech,
    Undead,
    Murloc,
    Pirate,
    Quilboar,
    Naga,
    Aberration,
}
impl Tribe {
    pub fn parse(s: &str) -> Self {
        match s {
            "ALL" | "All" => Self::All,
            "BEAST" | "Beast" => Self::Beast,
            "DRAGON" | "Dragon" => Self::Dragon,
            "DEMON" | "Demon" => Self::Demon,
            "ELEMENTAL" | "Elemental" => Self::Elemental,
            "MECHANICAL" | "Mech" => Self::Mech,
            "UNDEAD" | "Undead" => Self::Undead,
            "MURLOC" | "Murloc" => Self::Murloc,
            "PIRATE" | "Pirate" => Self::Pirate,
            "QUILBOAR" | "Quilboar" => Self::Quilboar,
            "NAGA" | "Naga" => Self::Naga,
            "ABERRATION" | "Aberration" => Self::Aberration,
            _ => Self::Neutral,
        }
    }
}
impl Unit {
    pub fn is(self, tribe: Tribe) -> bool {
        self.tribe == Tribe::All || self.tribe == tribe
    }
    pub fn buff(&mut self, a: i64, h: i64) {
        self.atk = self.atk.saturating_add(a).min(2_147_483_647);
        let h = if a > 0 {
            h.saturating_add(self.hp_per_gain)
        } else {
            h
        };
        self.hp = self.hp.saturating_add(h).min(2_147_483_647);
        self.max_hp = self.max_hp.saturating_add(h).min(2_147_483_647);
    }
    pub fn body(a: i64, h: i64, tribe: Tribe) -> Self {
        Self {
            atk: a,
            hp: h,
            base_attack: a,
            max_hp: h,
            base_hp: h,
            tribe,
            undead: tribe == Tribe::Undead,
            mech: tribe == Tribe::Mech,
            elemental: tribe == Tribe::Elemental,
            tier: Some(1),
            mult: 1,
            ..Default::default()
        }
    }
    pub fn copy_keywords(&mut self, source: Self) {
        self.taunt = source.taunt;
        self.reborn = source.reborn;
        self.shield = source.shield;
        self.wind = source.wind;
        self.venom = source.venom;
        self.resilient = source.resilient;
    }
    pub fn extra_rattle(&self) -> bool {
        self.sacrifice
            || self.golem
            || self.rituals > 0
            || self.assemblers != [0; 2]
            || self.frogs > 0
    }
}
pub(super) fn amount(t: Trigger, m: i64, data: [i32; 2]) -> i64 {
    let base = match t {
        Monkey | Evoker | Leviathan => 2 * m,
        Last => 10,
        Tormentor => 3 * m,
        Hammer => m,
        Goldrinn => 5 * m,
        PirateHealth | BattleGem => 2 * m,
        _ => return 0,
    };
    if t == Goldrinn {
        base
    } else {
        i64::from(data[0]).max(base)
    }
}

pub(super) fn ability(id: &str) -> Trigger {
    match id {
        "BG_CFM_315" | "TB_BaconUps_093" => Cat,
        "BG37_035" => BattleGem,
        "BG26_814" => PirateHealth,
        "BG31_149" => BattleKeyword,
        "BG26_159" => GemHealth,
        "BG36_110" => BattleDeity,
        "BGS_041" | "TB_BaconUps_109" => Kalec,
        "BG31_148" => Concert,
        "BG25_032" => RecruitPirate,
        "BG36_109" => RecruitDeity,
        "BG28_583" => GemRelay,
        "BG35_814" => ShieldMission,
        "BG25_013" => Gnoll,
        "BG37_876" => Shade,
        "BG26_802" => Slamma,
        "BG26_805" => Bird,
        "BG35_602" => Leviathan,
        "BG34_322" => Kodo,
        "BG27_556" => Forager,
        "BG37_018" => Builder,
        "BG_TTN_401" => Automaton,
        "BG37_510" => Warden,
        "BG37_054" => Preacher,
        "BG29_300" => Hungry,
        "BG37_049" => Tormentor,
        "BG37_050" => Eye,
        "BG37_887" => Djinni,
        "BG37_888" => Duelist,
        "BG37_034" => Priest,
        "BG33_883" => Bully,
        "BG33_884" => Banner,
        "BG33_885" => Refiner,
        "BG34_320" => Last,
        "BG34_604" => Underdog,
        "BG25_016" => Straight,
        "BG27_017" => Ravager,
        "BG36_333" => Golem,
        "BGS_126" | "TB_BaconUps_166" => Overkill,
        "BG32_822" => Evoker,
        "BG24_500" => Amber,
        "BG26_963" => Synth,
        "BG32_330" => Scout,
        "BG26_354" => Choral,
        "BG34_142" => Costume,
        "BG36_245" => Ring,
        "BG36_620" => Blast,
        "BG22_402" => Amalgam,
        "BG34_Giant_064" => Smuggler,
        _ => Trigger::None,
    }
}
pub(super) fn rattle(id: &str, text: &str) -> Trigger {
    match id {
        "BG26_160" => Piper,
        "BG34_Giant_306" => Jazzer,
        "BG26_867" => Gems,
        "BGS_018" | "TB_BaconUps_085" | "BG34_Giant_362" => Goldrinn,
        "BG35_604" => Sewer,
        "BG37_330" => Monkey,
        "BG32_172" => Assembler,
        "BGS_012" | "TB_BaconUps_087" => Kangor,
        "BGS_008" | "TB_BaconUps_057" => RandomDeath,
        "BG34_Giant_328" => Pirates,
        "BG34_Giant_071" => Bassgill,
        "BG31_999" => Salvager,
        "BG31_835" => Striker,
        "BG36_113" => Sacrifice,
        "BG34_Giant_010" => Transfer,
        "BG34_Giant_031" => Leapfrog,
        "BG34_Giant_017" => Scourfin,
        "TB_BaconShop_HERO_41_Buddy" => MakeGolden,
        // A resource for recruitment has no direct impact on this combat.
        "BG34_856" | "BG36_730" | "BG27_016" | "BG34_Giant_001" | "BG34_Giant_034" => Reward,
        _ if text.split_once("Deathrattle").is_some_and(|(_, v)| {
            v.starts_with(": Get ")
                || v.starts_with(", and Rally: Get ")
                || v.starts_with(" and Rally: Get ")
        }) =>
        {
            Reward
        }
        _ => Trigger::None,
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Inputs {
    pub growth: Option<u8>,
    pub preview: Option<crate::purchase::Preview>,
    pub hand_size: usize,
    pub banned: Vec<String>,
    pub hand: Vec<RecruitCard>,
    pub attached: Vec<(u32, String)>,
    pub powers: Vec<String>,
    pub spells: Vec<String>,
    pub beasts: [i32; 2],
    pub spells_bonus: [i32; 2],
}
#[derive(Clone, Default)]
pub(super) struct Side {
    pub hand_size: usize,
    pub hand: Vec<Unit>,
    pub powers: Vec<String>,
    pub spells: Vec<String>,
    pub beasts: [i64; 2],
    pub spell: [i64; 2],
    pub tribute: bool,
    pub beetles: u8,
    pub mechs: Vec<Unit>,
    pub saved: Vec<(u32, Unit)>,
    pub waiting: Vec<Unit>,
    pub next_id: u32,
    pub automata: i64,
    pub shots: Vec<i64>,
    pub fallen: i64,
}
impl Inputs {
    pub(super) fn attach(&self, u: &mut Unit) {
        for (_, id) in self.attached.iter().filter(|(target, _)| *target == u.id) {
            match id.as_str() {
                "BG25_HERO_103pe" => u.reanimate = true,
                "TB_BaconShop_HP_024e2" => u.reborn = true,
                // te3 is the stat gain on the recipient, not a new Deathrattle.
                "BG36_MidGameEffect_000te2" => u.sacrifice = true,
                "BG36_MidGameEffect_000t61e" => u.golem = true,
                "BG37_900e" => u.rituals = u.rituals.saturating_add(1),
                "BG32_172e" => u.assemblers[0] = u.assemblers[0].saturating_add(1),
                "BG32_172_Ge" => u.assemblers[1] = u.assemblers[1].saturating_add(1),
                _ => {}
            }
        }
        u.deathrattle |= u.extra_rattle();
    }
    pub(super) fn prepare<'a>(
        &self,
        face: impl Fn(&str) -> Option<&'a CardFace>,
        live: bool,
        partial: &mut bool,
    ) -> Side {
        let mut side = Side {
            hand_size: self.hand_size,
            beasts: self.beasts.map(i64::from),
            spell: self.spells_bonus.map(i64::from),
            tribute: self.spells.iter().any(|s| s == "BG28_843"),
            beetles: 2 * self
                .spells
                .iter()
                .filter(|s| *s == "BG28_603")
                .count()
                .min(10) as u8,
            ..Default::default()
        };
        for c in &self.hand {
            if let Some(mut u) = unit(c, c.card_id.as_deref().and_then(&face), partial, &mut false)
            {
                self.attach(&mut u);
                side.hand.push(u);
            }
        }
        if !live {
            side.powers = self.powers.clone();
            side.spells = self.spells.clone();
            *partial |= !side.powers.is_empty() || !side.spells.is_empty();
        }
        side
    }
}

#[derive(Default)]
pub(super) struct Pool {
    pub units: Vec<Unit>,
    pub banned: Vec<String>,
}
impl Pool {
    pub(super) fn build(db: &Aliases, banned: &[String]) -> Self {
        let mut units = Vec::new();
        for entry in &db.pool {
            if !entry.races.is_empty() && entry.races.iter().all(|r| banned.contains(r)) {
                continue;
            }
            let Some(face) = db.faces.get(&entry.id) else {
                continue;
            };
            let Some((a, h)) = face.stats else {
                continue;
            };
            let text = &face.text;
            let mut c = RecruitCard {
                card_id: Some(entry.id.clone()),
                attack: Some(a),
                health: Some(h),
                race: entry.races.first().cloned(),
                ..Default::default()
            };
            c.combat.taunt = keyword(text, "Taunt");
            c.combat.divine_shield = keyword(text, "Divine Shield");
            c.combat.reborn = keyword(text, "Reborn");
            c.combat.venomous = keyword(text, "Venomous");
            c.combat.windfury = keyword(text, "Windfury");
            c.combat.deathrattle = printed_rattle(text);
            if let Some(u) = unit(&c, Some(face), &mut false, &mut true) {
                units.push(u);
            }
        }
        Self {
            units,
            banned: banned.to_vec(),
        }
    }
}

pub(super) fn keyword(text: &str, word: &str) -> bool {
    text.split([',', '.'])
        .map(str::trim)
        .take_while(|v| {
            [
                "Divine Shield",
                "Taunt",
                "Magnetic",
                "Reborn",
                "Resilient",
                "Stealth",
                "Venomous",
                "Windfury",
            ]
            .iter()
            .any(|k| v.starts_with(k))
        })
        .any(|v| {
            v == word
                || v.strip_prefix(word)
                    .is_some_and(|tail| tail.starts_with(' '))
        })
}

fn printed_rattle(text: &str) -> bool {
    text.contains("Deathrattle:")
        || text.contains("Deathrattle, and Rally:")
        || text.contains("Deathrattle and Rally:")
}

#[cfg(test)]
pub(crate) fn check_catalogue(db: &Aliases) {
    let mut counts = [0; 4];
    let mut missing = Vec::new();
    for entry in &db.pool {
        let face = &db.faces[&entry.id];
        if !printed_rattle(&face.text) {
            continue;
        }
        for (i, id) in std::iter::once(&entry.id)
            .chain(entry.golden.iter())
            .enumerate()
        {
            let face = &db.faces[id];
            let mut c = RecruitCard {
                card_id: Some(id.clone()),
                attack: Some(1),
                health: Some(1),
                ..Default::default()
            };
            c.combat.deathrattle = true;
            let u = unit(&c, Some(face), &mut false, &mut true).unwrap();
            if !u.trigger.handles_deathrattle() && u.trigger != Reward {
                missing.push((id, &face.text));
            } else {
                counts[2 * i + usize::from(u.trigger == Reward)] += 1;
            }
        }
    }
    eprintln!(
        "Coverage catalogue {} normal/golden combat and resources {counts:?}, missing {missing:?}",
        db.pool.len()
    );
    assert!(missing.is_empty() && counts[0] > 0);
}
