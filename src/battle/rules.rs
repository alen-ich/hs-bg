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
        self.tribe == Tribe::All || self.tribe == tribe || self.other_tribe == Some(tribe)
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
        self.extra_shields = source.extra_shields;
        self.wind = source.wind;
        self.venom = source.venom;
        self.resilient = source.resilient;
    }
    pub fn extra_rattle(&self) -> bool {
        self.sacrifice
            || self.defensive_sacrifice
            || self.earth
            || self.phylactery
            || self.nightmares > 0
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
        Shade => 3 * m,
        Converter => 4 * m,
        Sergeant => 3 * m,
        Harbinger => m,
        Mindbender => 4 * m,
        GrowingOoze => 2,
        Generator => 2 * m,
        Hammer => m,
        Goldrinn => 6 * m,
        PirateHealth | BattleGem => 2 * m,
        _ => return 0,
    };
    i64::from(data[0]).max(base)
}

pub(super) fn ability(id: &str) -> Trigger {
    match id {
        "BG33_115" => UndeadAura,
        "BG34_Giant_081" => Nerubian,
        "BG37_176" => Defender,
        "BG31_HERO_802pt5" => VoidRay,
        "BG31_HERO_802pt" => ProtossColossus,
        "BG34_Giant_680" => Collector,
        "TB_BaconShop_HERO_08_Buddy" => Illidari,
        "BG25_HERO_103_Buddy" => Shadow,
        "BG34_Giant_581" => Hyena,
        "BG31_HERO_801pt" => Cruiser,
        "BG34_Giant_327" => Peggy,
        "BG34_Giant_208" => Pagle,
        "TB_BaconShop_HP_105t" => Fish,
        "BG34_Giant_609" => Ghoulacabra,
        "BG31_HERO_811t5" => Gibling,
        "BG31_HERO_811t6" => Mutalisk,
        "BG20_HERO_100_Buddy" => Icehowl,
        "BG37_037" => Thornseer,
        "BG34_Giant_069" => TimewarpedPiper,
        "BG25_011" => Swarmguard,
        "BG36_521" | "BG37_Giant_230" | "BG36_520" => Lockbox,
        "BG37_326" => Bananas,
        "BG31_HERO_811t7" => Lurker,
        "BG34_Giant_679" => Chimera,
        "BG25_005" => JellyBelly,
        "BG26_RLK_824" => ArmsDealer,
        "BG28_304" => Moroes,
        "BG33_821" | "BG26_LOOT_534" | "BG34_694" => Reward,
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
        "BG37_042" => UndeadMission,
        "BG37_400" => FullBoardMission,
        "BG34_Giant_644" => GemSplitter,
        "BG25_008" => EternalKnight,
        "BG25_009" => EternalSummoner,
        "BG34_Giant_110" => Seaglass,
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
        "BGFYM_005" => Harbinger,
        "BGFYM_009" => Nzoth,
        "BGFYM_011" => Yshaarj,
        "BGFYM_000" => Cthun,
        "BG37_Giant_303" => Gnawer,
        "BG37_323" => Magician,
        "BG37_178" => Generator,
        "BG36_097" => Mindbender,
        "BG37_521" => Ooze,
        "BG37_514" => OozeRattle,
        "BG36_305" => GrowingOoze,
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
        "BG26_867" | "BG34_Giant_608" => Gems,
        "BG34_Giant_590" | "BG25_HERO_100_Buddy" => Festergut,
        "BG37_515" => Replicator,
        "BG28_306" => Spirit,
        "BG26_GIL_513" => LostSpirit,
        "BG_RLK_957" => Banshee,
        "BG37_Giant_528" => Converter,
        "BG37_Giant_531" => DeitySpawn,
        "BG37_Giant_300" => Rylak,
        "BG37_Giant_820" => Sergeant,
        "TB_BaconShop_HERO_76_Buddy" => Air,
        "BG21_HERO_030t" => Bassgill,
        "BG34_PreMadeChamp_067" | "BG34_PreMadeChamp_031" => Reward,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Secret {
    Venomstrike,
    RebornCobra,
    Matrix,
    Pack,
    Redemption,
    Snakes,
    Image,
    Avenge,
    Reckoning,
}

impl Secret {
    pub(crate) fn parse(id: &str) -> Option<Self> {
        Some(match id.strip_prefix("TB_Bacon_Secrets_")? {
            "01" => Self::Venomstrike,
            "01b" => Self::RebornCobra,
            "15b" => Self::Image,
            "02" => Self::Snakes,
            "04" => Self::Image,
            "07" => Self::Matrix,
            "08" => Self::Avenge,
            "10" => Self::Redemption,
            "14" => Self::Reckoning,
            "15" => Self::Pack,
            _ => return Option::None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Sigil {
    pub id: u32,
    pub remaining: i32,
    pub stats: [i64; 2],
}

#[derive(Default, Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Inputs {
    pub shields: Vec<(u32, u8)>,
    pub cannons: Vec<(u32, i32)>,
    pub stitched: Vec<(u32, u32)>,
    pub stored: Vec<(u32, RecruitCard)>,
    pub salvaged: Vec<u32>,
    pub souls: Vec<RecruitCard>,
    pub knights: i64,
    pub built: Vec<u32>,
    pub scouts: Vec<u32>,
    #[serde(default)]
    pub scout_buffs: [u8; 2],
    pub storm: bool,
    pub frostwolf: bool,
    pub glory: bool,
    pub tombs: bool,
    pub tentacle: i64,
    pub bird: i32,
    pub bird_targets: Vec<u32>,
    pub from_hand: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forager_summons: Vec<u32>,
    pub roots: bool,
    pub return_slot: Option<usize>,
    pub pending_buffed: bool,
    pub whelp: i64,
    pub launched: Option<u32>,
    #[serde(default)]
    pub loaded_cannon: bool,
    pub blood_golem: bool,
    pub beast_doublers: u8,
    pub gem_stats: Vec<(u32, [i32; 2])>,
    pub choral: Vec<(u32, [i32; 2])>,
    pub pending: Option<RecruitCard>,
    pub pending_id: Option<u32>,
    pub first_death: Option<RecruitCard>,
    pub ooze_level: i64,
    pub automata: i64,
    pub secrets: Vec<Secret>,
    pub sigil: Option<Sigil>,
    pub anomaly: Option<u32>,
    pub growth: Option<u8>,
    #[serde(skip)]
    pub preview: Option<crate::purchase::Preview>,
    pub hand_size: usize,
    #[serde(default)]
    pub lockbox_turns: u8,
    #[serde(default)]
    pub inspiration: u8,
    pub banned: Vec<String>,
    pub hand: Vec<RecruitCard>,
    pub attached: Vec<(u32, String)>,
    pub powers: Vec<String>,
    pub spells: Vec<String>,
    pub beasts: [i32; 2],
    pub spells_bonus: [i32; 2],
    #[serde(default)]
    pub tavern_casts: i32,
}
#[derive(Clone, Default)]
pub(super) struct Side {
    pub souls: Vec<Unit>,
    pub knights: i64,
    pub roots: bool,
    pub return_slot: Option<usize>,
    pub whelp: i64,
    pub storm: bool,
    pub frostwolf: bool,
    pub glory: bool,
    pub tentacle: i64,
    pub bird: i64,
    pub bird_types: u32,
    pub building: bool,
    pub random_shots: Vec<i64>,
    pub fish_rattles: Vec<(u32, Unit)>,
    pub immediate: Option<u32>,
    pub deferred_reborn: Vec<(usize, Unit)>,
    pub launched: Option<u32>,
    pub loaded_cannon: bool,
    pub blood_golem: bool,
    pub beast_doublers: u8,
    pub hidden_hand: bool,
    pub inspiration: u8,
    pub scout_buffs: [u8; 2],
    pub trap_pending: bool,
    pub lockbox_turns: u8,
    pub sampled_forager: bool,
    pub turn: u32,
    pub tier: Option<i32>,
    // Choral stats left in unobserved slots. Zero and unknown are distinct.
    pub hand_total: Option<[i64; 2]>,
    pub shared_hand_buff: bool,
    pub hidden_attack_cap: Option<i64>,
    pub ooze_level: i64,
    pub hand_size: usize,
    pub hand: Vec<Unit>,
    pub powers: Vec<String>,
    pub spells: Vec<String>,
    pub beasts: [i64; 2],
    pub spell: [i64; 2],
    pub tavern_casts: i64,
    pub extra_rattles: u8,
    pub beetles: u8,
    pub mechs: Vec<Unit>,
    pub saved: Vec<(u32, Unit)>,
    pub waiting: Vec<Unit>,
    pub next_id: u32,
    pub automata: i64,
    pub secrets: Vec<Secret>,
    pub sigil: Option<Sigil>,
    pub aberrations: Vec<Unit>,
    pub anomaly: Option<u32>,
    pub shots: Vec<(u32, i64)>,
    pub fallen: i64,
}
// Component DBF ID, attack, health and tier in build 258741.
pub(super) const STITCHED_BODIES: &[(u32, i64, i64, i32)] = &[
    (95246, 2, 1, 1),    // BG25_001
    (95253, 2, 7, 4),    // BG25_004
    (98735, 2, 2, 1),    // BG_EX1_059
    (99159, 1, 5, 2),    // BG26_OG_248
    (99160, 2, 2, 3),    // BG26_FP1_005
    (99161, 5, 4, 3),    // BG26_ICC_028
    (99201, 2, 4, 3),    // BG26_ICC_026
    (99524, 2, 5, 3),    // BG_ULD_275
    (99527, 2, 5, 6),    // BG_ICC_032
    (99577, 3, 2, 2),    // BG_ULD_205
    (99578, 2, 1, 1),    // BG_ICC_094
    (102938, 11, 11, 5), // BG_FP1_014t
    (103579, 7, 5, 5),   // BG_BT_703t
    (113913, 5, 1, 2),   // BG30_850
    (134593, 3, 3, 2),   // BG37_041
    (99162, 5, 1, 4),    // BG26_CFM_636
    (98867, 9, 9, 6),    // BG25_050
];

impl Inputs {
    pub(super) fn attach(&self, u: &mut Unit) {
        if let Some(&(_, n)) = self.shields.iter().find(|(id, _)| *id == u.id) {
            u.extra_shields = n.saturating_sub(1);
        }
        if let Some(&(_, n)) = self.cannons.iter().find(|(id, _)| *id == u.id) {
            u.amount = i64::from(n);
        }
        // A stitched minion's printed body includes the first component on Reborn.
        if let Some(&(_, body)) = self.stitched.iter().find(|(id, _)| *id == u.id) {
            if let Some(&(_, a, h, _)) = STITCHED_BODIES.iter().find(|v| v.0 == body) {
                u.base_attack += a;
                u.base_hp += h;
            }
        }
        if u.trigger == Forager {
            u.progress = self.from_hand.iter().filter(|&&id| id == u.id).count() as i64;
        }
        if u.trigger == Builder && self.built.contains(&u.id) {
            u.progress = 1;
        }
        if let Some((_, stats)) = self.gem_stats.iter().find(|(id, _)| *id == u.id) {
            u.gem_stats = stats.map(i64::from);
        }
        for (_, id) in self.attached.iter().filter(|(target, _)| *target == u.id) {
            match id.as_str() {
                "BG36_MidGameEffect_000t22e" if u.trigger == Amalgam => u.gained_all = true,
                "BG36_MidGameEffect_000t12e" => u.full_reborn = true,
                "BG22_HERO_001p_t1e" => u.earth = true,
                "BG20_HERO_282e2" => u.phylactery = true,
                "BG36_MidGameEffect_000t29e" => u.death_embrace = true,
                "TB_BaconShop_HP_069e" => u.wing = true,
                "BG25_HERO_103pe" => u.reanimate = true,
                "TB_BaconShop_HP_024e2" => u.reborn = true,
                // te3 is the stat gain on the recipient, not a new Deathrattle.
                "BG36_MidGameEffect_000te2" => u.sacrifice = true,
                "BG36_MidGameEffect_000t2e2" => u.defensive_sacrifice = true,
                // The remaining-space counter can reset on a later, smaller
                // board even though the permanent mission reward is visible.
                "BG37_400e" if u.trigger == FullBoardMission => u.amount = 0,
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
            roots: self.roots,
            knights: self.knights,
            storm: self.storm,
            frostwolf: self.frostwolf,
            glory: self.glory,
            tentacle: self.tentacle,
            bird: self.bird.into(),
            return_slot: self.return_slot,
            whelp: self.whelp,
            launched: self.launched,
            loaded_cannon: self.loaded_cannon && self.launched.is_none(),
            beast_doublers: self.beast_doublers,
            blood_golem: self.blood_golem,
            ooze_level: self.ooze_level,
            automata: self.automata,
            secrets: self.secrets.clone(),
            sigil: self.sigil,
            anomaly: self.anomaly,
            hand_size: self.hand_size,
            scout_buffs: self.scout_buffs,
            lockbox_turns: self.lockbox_turns,
            inspiration: self.inspiration,
            beasts: self.beasts.map(i64::from),
            spell: self.spells_bonus.map(i64::from),
            tavern_casts: self.tavern_casts.max(0).into(),
            extra_rattles: u8::from(self.tombs)
                + u8::from(self.spells.iter().any(|s| s == "BG28_843")),
            beetles: 2 * self
                .spells
                .iter()
                .filter(|s| *s == "BG28_603")
                .count()
                .min(10) as u8,
            ..Default::default()
        };
        for (creator, card) in &self.stored {
            if let Some(mut saved) = unit(
                card,
                card.card_id.as_deref().and_then(&face),
                partial,
                &mut false,
            ) {
                self.attach(&mut saved);
                side.saved.push((*creator, saved));
            }
        }
        for card in &self.souls {
            if let Some(mut saved) = unit(
                card,
                card.card_id.as_deref().and_then(&face),
                partial,
                &mut false,
            ) {
                self.attach(&mut saved);
                side.souls.push(saved);
            }
        }
        if self.return_slot.is_some()
            && let Some(c) = &self.pending
            && let Some(u) = unit(c, c.card_id.as_deref().and_then(&face), partial, &mut false)
        {
            let mut copy = u;
            if let Some(id) = self.pending_id {
                copy.id = id;
                self.attach(&mut copy);
            }
            side.waiting.push(copy);
        }
        // Teron has already killed this minion, even if its return also resolved.
        if let Some(c) = &self.first_death
            && let Some(u) = unit(c, c.card_id.as_deref().and_then(&face), partial, &mut false)
            && u.mech
        {
            side.mechs.push(u);
        }
        *partial |= self.sigil.is_some()
            || !self.secrets.is_empty()
            || self.anomaly.is_some()
            || side.loaded_cannon;
        for c in &self.hand {
            if let Some(mut u) = unit(c, c.card_id.as_deref().and_then(&face), partial, &mut false)
            {
                self.attach(&mut u);
                u.hand_slot = c.slot;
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
            let Some((a, mut h)) = face.stats else {
                continue;
            };
            // Unbuffed copies created by Ghastcoiler in build 258741.
            if entry.id == "BG36_116" {
                h = 1;
            }
            let text = &face.text;
            let mut c = RecruitCard {
                card_id: Some(entry.id.clone()),
                attack: Some(a),
                health: Some(h),
                // Pool eligibility includes associated tribes. A neutral support
                // card such as Kangor must not resurrect itself as a Mech.
                race: face.tribe.split(" / ").next().map(str::to_owned),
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
