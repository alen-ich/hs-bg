//! Local Solo combat estimates. Historical boards are practice inputs only.
mod engine;
mod live;
pub(crate) use live::LiveForecast;
#[cfg(test)]
mod benchmark;
mod order;
mod rules;
use crate::{hero_stats::CardFace, recruit::RecruitCard};
use engine::Report;
#[cfg(test)]
pub(crate) use rules::check_catalogue;
pub(crate) use rules::{Inputs, Secret, Sigil};
use rules::{Pool, Tribe};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Opening {
    pub turn: u32,
    pub seen: u32,
    #[serde(skip)]
    pub player: u32,
    pub live: bool,
    pub rows: [Vec<RecruitCard>; 2],
    pub tier: [Option<i32>; 2],
    pub life: [Option<i32>; 2],
    pub cap: Option<i32>,
    pub attacker: Option<u32>,
    pub gems: [[i32; 2]; 2],
    pub undead: [i32; 2],
    pub inputs: [Inputs; 2],
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Trigger {
    #[default]
    None,
    Spawn {
        count: u8,
        attack: i64,
        health: i64,
        taunt: bool,
        reborn: bool,
        undead: bool,
        mech: bool,
    },
    Crasher,
    Saurolisk,
    JungleKing,
    Hydralisk,
    GemVolley,
    Nightmare,
    Abomination,
    Deflect,
    Camper,
    Leeroy,
    Hammer,
    Titus,
    Macaw,
    Colossus,
    Defense,
    Bonker,
    Champion,
    Underrot,
    Infestor,
    Warghoul,
    Upheaver([i32; 2]),
    Skull,
    Mummifier,
    Plague,
    Piper,
    Jazzer,
    Gems,
    Goldrinn,
    Sewer,
    Monkey,
    Automaton,
    Assembler,
    Replicator,
    Festergut,
    Spirit,
    Air,
    Converter,
    DeitySpawn,
    Harbinger,
    Nzoth,
    Yshaarj,
    Cthun,
    Gnawer,
    Magician,
    Generator,
    Mindbender,
    Ooze,
    OozeRattle,
    GrowingOoze,
    Rylak,
    Sergeant,
    Kangor,
    RandomDeath,
    Pirates,
    Bassgill,
    Salvager,
    Striker,
    Sacrifice,
    Reward,
    Transfer,
    Leapfrog,
    Scourfin,
    MakeGolden,
    Gnoll,
    Shade,
    Slamma,
    Bird,
    Leviathan,
    Kodo,
    Forager,
    Builder,
    Warden,
    Preacher,
    Hungry,
    Tormentor,
    Eye,
    Djinni,
    Duelist,
    Priest,
    Bully,
    Banner,
    Refiner,
    Last,
    Underdog,
    Straight,
    Ravager,
    Golem,
    Overkill,
    Evoker,
    Amber,
    Synth,
    Scout,
    Choral,
    Costume,
    Ring,
    Blast,
    Amalgam,
    Smuggler,
    Cat,
    BattleGem,
    PirateHealth,
    BattleKeyword,
    GemHealth,
    BattleDeity,
    Kalec,
    Concert,
    RecruitPirate,
    RecruitDeity,
    GemRelay,
    ShieldMission,
    UndeadMission,
    FullBoardMission,
    GemSplitter,
    EternalKnight,
    EternalSummoner,
    Landscaper,
    BrannEgg,
    ChoralNeighbours,
    Seaglass,
    UndeadAura,
    Nerubian,
    Defender,
    VoidRay,
    ProtossColossus,
    Collector,
    Illidari,
    Shadow,
    Hyena,
    Cruiser,
    Peggy,
    Pagle,
    Fish,
    Ghoulacabra,
    Gibling,
    Lurker,
    Mutalisk,
    Icehowl,
    Thornseer,
    TimewarpedPiper,
    Swarmguard,
    Lockbox,
    Bananas,
    Chicken,
    Chimera,
    JellyBelly,
    ArmsDealer,
    LostSpirit,
    Banshee,
    Nellie,
    Moroes,
}

impl Trigger {
    fn handles_deathrattle(self) -> bool {
        matches!(
            self,
            Self::Spawn { .. }
                | Self::Chicken
                | Self::Skull
                | Self::Fish
                | Self::Gibling
                | Self::LostSpirit
                | Self::Banshee
                | Self::Nellie
                | Self::Moroes
                | Self::Mummifier
                | Self::Plague
                | Self::Nightmare
                | Self::Champion
                | Self::Underrot
                | Self::Infestor
                | Self::Warghoul
                | Self::Upheaver(_)
                | Self::Leeroy
                | Self::Piper
                | Self::Jazzer
                | Self::Gems
                | Self::Goldrinn
                | Self::Sewer
                | Self::Monkey
                | Self::Assembler
                | Self::Replicator
                | Self::Festergut
                | Self::Spirit
                | Self::Air
                | Self::Converter
                | Self::DeitySpawn
                | Self::Nzoth
                | Self::Yshaarj
                | Self::Rylak
                | Self::Sergeant
                | Self::OozeRattle
                | Self::Kangor
                | Self::RandomDeath
                | Self::Pirates
                | Self::Bassgill
                | Self::Salvager
                | Self::Striker
                | Self::EternalSummoner
                | Self::BrannEgg
                | Self::Sacrifice
                | Self::Transfer
                | Self::Leapfrog
                | Self::Scourfin
                | Self::MakeGolden
        )
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Unit {
    id: u32,
    atk: i64,
    hp: i64,
    tier: Option<i32>,
    taunt: bool,
    shield: bool,
    extra_shields: u8,
    full_reborn: bool,
    earth: bool,
    inherited: bool,
    pending_automata: u8,
    reborn: bool,
    venom: bool,
    poison: bool,
    wind: bool,
    cleave: bool,
    returned: bool,
    base_attack: i64,
    base_shield: bool,
    base_taunt: bool,
    base_wind: bool,
    base_reborn: bool,
    base_resilient: bool,
    gained_all: bool,
    base_venom: bool,
    undead: bool,
    mech: bool,
    elemental: bool,
    deathrattle: bool,
    tribe: Tribe,
    other_tribe: Option<Tribe>,
    resilient: bool,
    stealth: bool,
    rally: bool,
    deity: bool,
    base_hp: i64,
    max_hp: i64,
    amount: i64,
    secondary: i64,
    gem_stats: [i64; 2],
    phylactery: bool,
    death_embrace: bool,
    nightmares: u8,
    wing: bool,
    progress: i64,
    sacrifice: bool,
    defensive_sacrifice: bool,
    golem: bool,
    battlecry: bool,
    grants_card: bool,
    rally_card: bool,
    hp_per_gain: i64,
    hand_slot: u32,
    rituals: u8,
    assemblers: [u8; 2],
    frogs: i64,
    reanimate: bool,
    trigger: Trigger,
    mult: i64,
}

#[derive(Clone)]
struct Fight {
    rows: [Vec<Unit>; 2],
    gems: [[i32; 2]; 2],
    undead: [i32; 2],
    tier: [Option<i32>; 2],
    life: [Option<i32>; 2],
    cap: Option<i32>,
    first: Option<(usize, usize)>,
    partial: bool,
    reorder: bool,
    growth: Option<u8>,
    sides: [rules::Side; 2],
    pool: std::sync::Arc<Pool>,
}

fn unit(
    c: &RecruitCard,
    face: Option<&CardFace>,
    partial: &mut bool,
    reorder: &mut bool,
) -> Option<Unit> {
    let id = c.card_id.as_deref().filter(|s| !s.is_empty())?;
    let (atk, hp) = crate::strength::stats(c)?;
    let text = face.map_or("", |f| f.text.as_str());
    let base = id.strip_suffix("_G").unwrap_or(id);
    let golden = base != id || id.starts_with("TB_BaconUps_") || id == "BG32_236";
    let mult = if golden { 2 } else { 1 };
    let t = c.combat;
    let spawn = |count, attack, health, taunt, reborn, undead, mech| Trigger::Spawn {
        count,
        attack,
        health,
        taunt,
        reborn,
        undead,
        mech,
    };
    let trigger = match base {
        "BG30_124" => Trigger::Abomination,
        "BG30_129" => Trigger::Crasher,
        "BG34_Giant_202" => Trigger::Saurolisk,
        "BG34_PreMadeChamp_004" => Trigger::JungleKing,
        "BG31_HERO_811t4" => Trigger::Hydralisk,
        "BG34_Giant_102" => Trigger::GemVolley,
        "BG37_Giant_822" => Trigger::Nightmare,
        "BGS_071" | "TB_BaconUps_123" => Trigger::Deflect,
        "BG33_886" => Trigger::Camper,
        "BG37_019" => Trigger::Hammer,
        "BG25_354" => Trigger::Titus,
        "BGS_078" | "TB_BaconUps_135" => Trigger::Macaw,
        "BG37_039" => Trigger::Colossus,
        "BG37_182" => Trigger::Defense,
        "BG20_104" => Trigger::Bonker,
        "BG34_Giant_041" => Trigger::Landscaper,
        "BG34_Giant_321" => Trigger::ChoralNeighbours,
        "TB_BaconShop_HERO_43_Buddy" => Trigger::BrannEgg,
        _ if rules::ability(base) != Trigger::None => rules::ability(base),
        _ if !t.deathrattle => Trigger::None,
        "BG23_318" => Trigger::Leeroy,
        // Only a ship with a discovered crew has the deathrattle tag.
        "BG34_Giant_074t" => Trigger::Nellie,
        "BG23_017" => Trigger::Champion,
        "BG36_116" => Trigger::Underrot,
        "BG37_051" => Trigger::Infestor,
        "BG34_Giant_331" => Trigger::Warghoul,
        "BG37_014" => c
            .elemental_buff
            .or_else(|| face.map(|_| [2, 2]))
            .map_or(Trigger::None, Trigger::Upheaver),
        "BG25_022" => Trigger::Skull,
        "BG28_309" => Trigger::Mummifier,
        "BG34_690" => Trigger::Plague,
        "BG28_300" => spawn(2 * mult as u8, 1, 1, false, false, true, false),
        "BG30_125" => spawn(3 * mult as u8, 1, 1, false, false, true, false),
        "BG25_010" => spawn(mult as u8, 2, 1, false, true, true, false),
        "BG26_RLK_833" => Trigger::Chicken,
        "BG29_611" => spawn(1, mult, mult, false, false, false, true),
        "BG19_010" => spawn(1, 2 * mult, 3 * mult, true, false, false, false),
        "BG26_800" => spawn(2 * mult as u8, 0, 1, true, false, false, false),
        "BG37_Giant_900" => spawn(2 * mult as u8, 1, 1, false, false, false, false),
        _ => rules::rattle(base, text),
    };
    let cleave = matches!(base, "BG26_817" | "BG_LOOT_078" | "BG34_Giant_680")
        || text.contains("Also damages the");
    let complex = [
        "Rally:",
        "Avenge",
        "Whenever",
        "After ",
        "When this",
        "At the start of combat",
        "Start of Combat:",
        "during combat",
        "adjacent",
        "left-most",
        "right-most",
        "Stealth",
        "Immune",
        "Aura:",
    ]
    .iter()
    .any(|s| text.contains(s));
    *partial |= face.is_none() || complex || t.deathrattle || t.reborn;
    *reorder &= face.is_some();
    let tribe = Tribe::parse(
        c.race
            .as_deref()
            .or_else(|| face.map(|f| f.tribe.as_str()))
            .unwrap_or(""),
    );
    let [first, second] = c.battle_values.map(i64::from);
    let (resolved, secondary) = match trigger {
        Trigger::Goldrinn if base == "BG34_Giant_362" => (2 * mult, 0),
        Trigger::UndeadMission => (first, second.max(10 * mult)),
        Trigger::FullBoardMission => (first, second.max(2 * mult)),
        Trigger::Thornseer => (first, 0),
        Trigger::TimewarpedPiper => (first, second.max(mult)),
        Trigger::Kalec => (first.max(2 * mult), second.max(2 * mult)),
        Trigger::Scourfin => (first.max(10 * mult), 0),
        Trigger::Hyena => (first.max(3 * mult), second.max(4 * mult)),
        Trigger::Ghoulacabra => (first.max(4 * mult), second.max(3 * mult)),
        Trigger::Peggy => (first.max(2), second.max(3)),
        Trigger::ProtossColossus => (second.max(first + 2 * mult), 0),
        Trigger::Crasher => (first.max(2 * mult), second.max(2 * mult)),
        Trigger::Abomination | Trigger::Plague | Trigger::GemVolley => (first.max(2 * mult), 0),
        Trigger::Saurolisk | Trigger::JungleKing => (first.max(4 * mult), second.max(3 * mult)),
        Trigger::Colossus => (first.max(10 * mult), second.max(10 * mult)),
        Trigger::Jazzer => (second.max(2 * mult), 0),
        _ => (rules::amount(trigger, mult, c.battle_values), 0),
    };
    Some(Unit {
        id: c.entity_id,
        atk: atk.into(),
        hp: hp.into(),
        tier: c
            .tavern_tier
            .or_else(|| face.map(|f| f.tier))
            .filter(|n| (1..=7).contains(n))
            .map(i32::from),
        taunt: t.taunt,
        shield: t.divine_shield,
        extra_shields: 0,
        full_reborn: false,
        earth: false,
        inherited: false,
        pending_automata: 0,
        reborn: t.reborn,
        venom: t.venomous || t.poisonous,
        poison: t.poisonous,
        wind: t.windfury,
        cleave,
        returned: false,
        base_attack: if matches!(base, "BGS_018" | "TB_BaconUps_085") {
            6 * mult
        } else if base == "BG37_014" {
            // Build 258741 returns 9/1 (golden 18/1) despite the 8/3 catalogue.
            9 * mult
        } else if matches!(
            base,
            "BG37_001" | "BG34_856" | "BG37_Giant_524" | "BG32_336"
        ) {
            // Build 258741 returns these as 3/1 despite older catalogue stats.
            3 * mult
        } else if matches!(base, "BG37_005" | "BG37_018") {
            2 * mult
        } else if matches!(base, "BG34_Giant_306" | "BG34_690" | "BG37_034") {
            6 * mult
        } else if matches!(base, "BG37_521" | "BG35_432") {
            4 * mult
        } else {
            face.and_then(|f| f.stats)
                .map_or(i64::from(atk), |(a, _)| i64::from(a))
        },
        base_shield: base == "BG37_173" || rules::keyword(text, "Divine Shield"),
        base_taunt: rules::keyword(text, "Taunt"),
        base_wind: rules::keyword(text, "Windfury"),
        base_reborn: rules::keyword(text, "Reborn"),
        base_resilient: rules::keyword(text, "Resilient")
            || matches!(base, "BG37_005" | "BG37_006" | "BG37_008"),
        gained_all: false,
        base_venom: rules::keyword(text, "Venomous") || t.poisonous,
        undead: matches!(tribe, Tribe::Undead | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Undead")),
        mech: matches!(tribe, Tribe::Mech | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Mech")),
        elemental: matches!(tribe, Tribe::Elemental | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Elemental")),
        deathrattle: t.deathrattle,
        tribe,
        other_tribe: face.and_then(|f| {
            f.tribe
                .split(" / ")
                .map(Tribe::parse)
                .find(|&t| t != tribe && t != Tribe::Neutral)
        }),
        resilient: c.resilient.unwrap_or_else(|| {
            rules::keyword(text, "Resilient")
                || matches!(base, "BG37_005" | "BG37_006" | "BG37_008")
        }),
        stealth: c.stealth.unwrap_or_else(|| rules::keyword(text, "Stealth")),
        rally: text.contains("Rally:")
            || matches!(
                trigger,
                Trigger::Camper
                    | Trigger::Bonker
                    | Trigger::Macaw
                    | Trigger::Bully
                    | Trigger::Refiner
                    | Trigger::Straight
                    | Trigger::Golem
                    | Trigger::Ravager
                    | Trigger::Last
                    | Trigger::Underdog
                    | Trigger::Collector
                    | Trigger::Cruiser
                    | Trigger::ProtossColossus
                    | Trigger::Hydralisk
                    | Trigger::GemVolley
                    | Trigger::Seaglass
                    | Trigger::Landscaper
            ),
        deity: base.starts_with("BGFYM_") && text.contains("Deity ("),
        base_hp: if base == "BG37_521" {
            6 * mult
        } else {
            face.and_then(|f| f.stats)
                .map_or(i64::from(hp), |(_, v)| i64::from(v))
        },
        max_hp: hp.into(),
        amount: resolved,
        secondary,
        gem_stats: [0; 2],
        phylactery: false,
        death_embrace: false,
        nightmares: 0,
        wing: false,
        progress: 0,
        sacrifice: false,
        defensive_sacrifice: false,
        golem: false,
        battlecry: text.contains("Battlecry:") || text.starts_with("Battlecry "),
        grants_card: matches!(base, "BG33_821" | "BG26_LOOT_534" | "BG34_694")
            || (text.contains("Get ") || trigger == Trigger::Festergut)
                && text.contains("Deathrattle"),
        rally_card: text.contains("Get ") && text.contains("Rally"),
        hp_per_gain: 0,
        hand_slot: 0,
        rituals: 0,
        assemblers: [0; 2],
        frogs: 0,
        reanimate: false,
        trigger,
        mult,
    })
}

impl Opening {
    fn prepare<'a>(&self, face: impl Fn(&str) -> Option<&'a CardFace>) -> Option<Fight> {
        let mut f = Fight {
            rows: Default::default(),
            gems: self.gems,
            undead: self.undead,
            tier: self.tier.map(|x| x.filter(|t| (1..=7).contains(t))),
            life: self.life.map(|x| x.filter(|n| *n > 0)),
            cap: self.cap.filter(|n| *n > 0),
            first: None,
            partial: false,
            reorder: !self.live,
            growth: self.inputs[1].growth.filter(|_| !self.live),
            sides: Default::default(),
            pool: Default::default(),
        };
        for (side, row) in self.rows.iter().enumerate() {
            if !(1..=7).contains(&row.len()) {
                return None;
            }
            for (index, c) in row.iter().enumerate() {
                if c.slot != index as u32 + 1
                    || c.entity_id == 0
                    || f.rows.iter().flatten().any(|u| u.id == c.entity_id)
                {
                    return None;
                }
                let mut u = unit(
                    c,
                    face(c.card_id.as_deref()?),
                    &mut f.partial,
                    &mut f.reorder,
                )?;
                if self.live && self.attacker == Some(c.entity_id) {
                    f.first = Some((side, index));
                }
                self.inputs[side].attach(&mut u);
                if u.trigger == Trigger::Hydralisk {
                    u.amount = i64::from(f.tier[side].unwrap_or(1));
                }
                f.rows[side].push(u);
            }
        }
        for (i, input) in self.inputs.iter().enumerate() {
            f.sides[i] = input.prepare(&face, self.live, &mut f.partial);
            let side = &mut f.sides[i];
            if input.pending_buffed
                && let Some(u) = side.waiting.first_mut()
            {
                // The public pre-death snapshot already contains the opening aura.
                if u.undead {
                    u.atk = (u.atk - i64::from(f.undead[i])).max(u.base_attack);
                }
                if u.is(Tribe::Beast) {
                    u.atk = (u.atk - side.beasts[0]).max(u.base_attack);
                    u.hp = (u.hp - side.beasts[1]).max(u.base_hp);
                }
            }
            side.tier = f.tier[i];
            for (id, u) in &mut side.saved {
                if u.undead && input.salvaged.contains(id) {
                    u.atk = (u.atk - i64::from(f.undead[i])).max(0);
                }
            }
            side.turn = self.turn;
            side.storm &= self.turn >= 7;
            side.frostwolf &= self.turn >= 7;
            if self.live && f.rows[i].len() < 7 && !f.rows.iter().flatten().any(|u| u.wing) {
                // A first ordinary attack with free slots means these powers already resolved.
                side.storm = false;
                side.frostwolf = false;
                side.tentacle = 0;
            }
            // When a live aura is on a non-Beast it also covers new tokens of that type.
            for u in &f.rows[i] {
                if !u.is(Tribe::Beast) && input.bird_targets.contains(&u.id) {
                    side.bird_types |= 1 << u.tribe as u32;
                }
            }
            side.hidden_hand = i == 1 && side.hand_size > 0;
            if side.hidden_hand {
                for u in &f.rows[i] {
                    if input.scouts.contains(&u.id) && side.hand.len() < side.hand_size {
                        let mut card = *u;
                        card.atk /= u.mult;
                        card.hp /= u.mult;
                        card.max_hp = card.hp;
                        side.hand.push(card);
                    }
                }
                f.partial |= f.rows.iter().flatten().any(|u| u.wing);
                // Choral's public buff reveals an aggregate, never the cards or their order.
                for (id, stats) in &input.choral {
                    if let Some(c) = f.rows[i]
                        .iter()
                        .find(|u| u.id == *id && u.trigger == Trigger::Choral)
                    {
                        let mut unseen = stats.map(|n| i64::from(n).max(0) / c.mult);
                        // Scout copies are already represented in hand. Their
                        // source stats are part of Choral's aggregate too.
                        // Start-of-combat summons have also left the hand
                        // since Choral counted it. Only use public bodies.
                        let summoned = f.rows[i]
                            .iter()
                            .filter(|u| input.forager_summons.contains(&u.id));
                        for card in side.hand.iter().chain(summoned) {
                            unseen[0] = (unseen[0] - card.atk).max(0);
                            unseen[1] = (unseen[1] - card.hp).max(0);
                        }
                        // Similar stats across several unrelated minions
                        // suggest a shared buff rather than a single carry.
                        let slots = side.hand_size.saturating_sub(side.hand.len()) as i64;
                        if slots >= 3 {
                            side.shared_hand_buff = f.rows[i]
                                .iter()
                                .filter(|u| {
                                    !u.is(Tribe::Murloc)
                                        && [u.atk, u.hp].into_iter().zip(unseen).all(
                                            |(value, sum)| (value * slots - sum).abs() * 4 <= sum,
                                        )
                                })
                                .count()
                                >= 3;
                        }
                        side.hand_total = Some(unseen);
                        break;
                    }
                }
                f.partial |= f.rows[i].iter().any(|u| {
                    matches!(
                        u.trigger,
                        Trigger::Bassgill | Trigger::Forager | Trigger::Scourfin
                    )
                });
            }
        }
        if self.live && f.first.is_none() {
            return None;
        }
        Some(f)
    }
}

impl Fight {
    fn stronger_opponent(&self) -> Option<Self> {
        let pct = i64::from(self.growth?);
        let mut test = self.clone();
        test.growth = None;
        let mut changed = false;
        for u in &mut test.rows[1] {
            let a = (u.atk * pct + 50) / 100;
            let h = (u.hp * pct + 50) / 100;
            changed |= a + h > 0;
            u.buff(a, h);
        }
        changed.then_some(test)
    }
}

pub(crate) const LIVE_RUNS: u32 = 10_000;
// Reordering and hypothetical purchases compare equal-sized, fixed samples.
const PRACTICE_RUNS: u32 = 1024;
const SEED: u64 = 0x493e_7127_026d_3bc5;

#[derive(Default)]
pub(crate) struct Cache {
    key: Option<(Opening, bool)>,
    language: crate::i18n::Language,
    search: order::Search,
    pub result: Option<Estimate>,
    pool: Option<std::sync::Arc<Pool>>,
}
pub(crate) struct Estimate {
    pub trials: u32,
    pub title: String,
    pub impact: [Impact; 2],
    pub outcomes: [u32; 3],
    pub odds: [u32; 3], // friendly wins, enemy wins, draws
    pub details: String,
    pub order: Option<order::Comparison>,
    pub partial: bool,
    pub rattles: [usize; 2],
    pub deferred: usize,
    #[cfg(test)]
    pub unknown: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Impact {
    pub damage_tenths: Option<[i64; 2]>,
    pub lethal_tenths: Option<[u32; 2]>,
}

impl Impact {
    pub fn damage_label(self) -> String {
        match self.damage_tenths {
            None => "—".into(),
            Some([0, 0]) => "0".into(),
            Some([lo, hi]) if lo != hi => format!("{}–{}", lo / 10, (hi + 9) / 10),
            Some([n, _]) => tf!("{},{}", "{}.{}", n / 10, n % 10),
        }
    }
    pub fn lethal_label(self) -> String {
        match self.lethal_tenths {
            None => "—".into(),
            Some([lo, hi]) if lo != hi => format!("{}–{}%", lo / 10, hi.div_ceil(10)),
            Some([p, _]) if p % 10 == 0 => format!("{}%", p / 10),
            Some([p, _]) => tf!("{},{}%", "{}.{}%", p / 10, p % 10),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CombatOdds {
    pub running: bool,
    pub impact: [Impact; 2],
    pub turn: u32,
    pub values: [u32; 3],
    pub partial: bool,
}

impl Estimate {
    fn live_odds(&self, opening: &Opening, running: bool) -> Option<CombatOdds> {
        opening.live.then(|| CombatOdds {
            turn: opening.turn,
            impact: self.impact,
            values: self.win_draw_loss(),
            partial: self.partial || self.trials < LIVE_RUNS,
            running,
        })
    }
}

impl Cache {
    pub(crate) fn order_odds(
        &self,
        s: &crate::recruit::RecruitSnapshot,
        slots: &[u32],
    ) -> Option<(u32, [u32; 2])> {
        let (opening, _) = self.key.as_ref()?;
        let result = self.result.as_ref()?;
        let order = result.order.as_ref()?;
        if opening.live
            || result.partial
            || opening.turn != s.turn
            || opening.rows[0] != s.board
            || order.slots != slots
        {
            return None;
        }
        Some((opening.seen, order.win?))
    }

    pub fn poll(&mut self) {
        if let Some(order) = self.search.poll()
            && let Some(r) = self.result.as_mut()
        {
            r.order = Some(order);
        }
    }
    pub fn refresh<'a>(
        &mut self,
        opening: Option<Opening>,
        catalogue: Option<&crate::hero_stats::Aliases>,
        face: impl Fn(&str) -> Option<&'a CardFace>,
    ) {
        let key = opening.map(|o| (o, catalogue.is_some()));
        if catalogue.is_none() {
            self.pool = None;
        }
        if self.key == key && self.language == crate::i18n::current() {
            return;
        }
        self.language = crate::i18n::current();
        self.key = key;
        self.search.reset(None);
        self.result = self.key.as_ref().and_then(|(o, _)| {
            let mut fight = o.prepare(&face)?;
            if let Some(db) = catalogue {
                let banned = &o.inputs[0].banned;
                if self.pool.as_ref().is_some_and(|old| old.banned != *banned) {
                    self.pool = None;
                }
                fight.pool = self
                    .pool
                    .get_or_insert_with(|| std::sync::Arc::new(Pool::build(db, banned)))
                    .clone();
            }
            // Offline replay checks use the full live sample without a wall-clock limit.
            let runs = if o.live { LIVE_RUNS } else { PRACTICE_RUNS };
            let r = Report::run(&fight, runs, SEED)?;
            let mut estimate = Estimate::new(o, &fight, &r);
            if !o.live
                && let Some(preview) = &o.inputs[0].preview
                && let Some(line) = preview.compare(&fight, &r, &face)
            {
                estimate.details.push_str(&format!("\n{line}"));
            }
            if let Some(growth) = fight.growth
                && let Some(test) = fight.stronger_opponent()
                && let Some(projected) = Report::run(&test, runs, SEED)
            {
                let pct = |k: u32| (100 * k + runs / 2) / runs;
                estimate.details.push_str(&tf!(
                    "\nЕсли враг вырос на {growth}% · победа {}%",
                    "\nIf they grow by {growth}% · win {}%",
                    pct(projected.outcomes[0])
                ));
            }
            if fight.reorder && fight.rows[0].len() >= 2 && r.score() < 0.96 {
                self.search.reset(Some(fight));
            }
            Some(estimate)
        });
    }
}
impl crate::purchase::Preview {
    fn compare<'a>(
        &self,
        f: &Fight,
        r: &Report,
        face: impl Fn(&str) -> Option<&'a CardFace>,
    ) -> Option<String> {
        let source = face(self.buy.card_id.as_deref()?)?;
        let mut trial = f.clone();
        let row = &mut trial.rows[0];
        if row.iter().any(|c| c.id == self.buy.entity_id) || self.buy.entity_id == 0 {
            return None;
        }
        let mut change = String::new();
        if let Some(id) = self.sell {
            let index = row.iter().position(|v| v.id == id)?;
            row.remove(index);
            change = tf!("Продажа №{} → ", "Sell #{} → ", index + 1);
        }
        if row.len() >= 7 {
            return None;
        }
        let bought = unit(&self.buy, Some(source), &mut trial.partial, &mut false)?;
        let suffix = if bought.battlecry {
            tr!(" · без боевого клича", " · no Battlecry")
        } else {
            ""
        };
        row.push(bought);
        let after = Report::run(&trial, r.trials, SEED)?;
        let pct = |result: &Report| (result.outcomes[0] * 100 + result.trials / 2) / result.trials;
        Some(tf!(
            "{change}Лавка №{} в конец · победа {}% → {}%{suffix}",
            "{change}Shop #{} last · win {}% → {}%{suffix}",
            self.buy.slot,
            pct(r),
            pct(&after)
        ))
    }
}

impl Estimate {
    pub fn win_draw_loss(&self) -> [u32; 3] {
        let [wins, losses, draws] = self.odds;
        [wins, draws, losses]
    }
    fn new(o: &Opening, f: &Fight, r: &Report) -> Self {
        let title = if o.live {
            tf!("Модель боя · ход {}", "Combat model · turn {}", o.turn)
        } else {
            tf!(
                "Пробный бой · соперник с хода {}",
                "Practice combat · opponent from turn {}",
                o.seen
            )
        };
        let pct = |x: u32, count: u32| (100 * x + count / 2) / count;
        let mut odds = r.outcomes.map(|n| pct(n, r.trials));
        let largest = (0..3).max_by_key(|&i| r.outcomes[i]).unwrap();
        odds[largest] = (odds[largest] + 100) - odds.iter().sum::<u32>();
        let mut lines = Vec::new();
        if !o.live {
            let [win, loss, draw] = odds;
            lines.push(tf!(
                "Победа {win}% · Ничья {draw}% · Поражение {loss}%",
                "Win {win}% · Tie {draw}% · Loss {loss}%"
            ));
            let hero = o.inputs[0].powers.len()
                + o.inputs[0]
                    .spells
                    .iter()
                    .filter(|s| s.starts_with("TB_BaconShop_HP"))
                    .count()
                + o.inputs[0]
                    .attached
                    .iter()
                    .filter(|(_, s)| {
                        matches!(s.as_str(), "BG25_HERO_103pe" | "TB_BaconShop_HP_024e2")
                    })
                    .count();
            let spells = o.inputs[0]
                .spells
                .iter()
                .filter(|s| !s.starts_with("TB_BaconShop_HP"))
                .count()
                + o.inputs[0]
                    .attached
                    .iter()
                    .filter(|(_, s)| s == "BG37_900e")
                    .count();
            if hero + spells > 0 {
                lines.push(tf!(
                    "Эффекты героя · {hero}   Заклинания · {spells}",
                    "Hero effects · {hero}   Spells · {spells}"
                ));
            }
        }
        // Damage is conditional on a win. Lethal is a risk for the whole fight.
        let impact = [0, 1].map(|winner| {
            let victim = 1 - winner;
            let wins = r.outcomes[winner];
            let count = i64::from(wins);
            Impact {
                damage_tenths: if wins == 0 {
                    Some([0; 2])
                } else {
                    r.damage[victim]
                        .map(|totals| totals.map(|total| (10 * total + count / 2) / count))
                },
                lethal_tenths: r.lethal[victim]
                    .map(|counts| counts.map(|n| (1000 * n + r.trials / 2) / r.trials)),
            }
        });
        Self {
            trials: r.trials,
            title,
            impact,
            odds,
            outcomes: r.outcomes,
            details: lines.join("\n"),
            order: None,
            partial: f.partial,
            #[cfg(test)]
            unknown: f
                .rows
                .iter()
                .flatten()
                .filter(|u| {
                    u.deathrattle
                        && !u.trigger.handles_deathrattle()
                        && !u.extra_rattle()
                        && u.trigger != Trigger::Reward
                })
                .filter_map(|u| {
                    o.rows
                        .iter()
                        .flatten()
                        .find(|c| c.entity_id == u.id)?
                        .card_id
                        .clone()
                })
                .collect(),
            deferred: f
                .rows
                .iter()
                .flatten()
                .filter(|u| u.deathrattle && !u.extra_rattle() && u.trigger == Trigger::Reward)
                .count(),
            rattles: f
                .rows
                .iter()
                .flatten()
                .filter(|u| u.deathrattle)
                .fold([0, 0], |mut n, u| {
                    n[1] += 1;
                    n[0] += usize::from(u.trigger.handles_deathrattle() || u.extra_rattle());
                    n
                }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn mirrored_opening() -> Opening {
        let card = |id| RecruitCard {
            card_id: Some("X".into()),
            entity_id: id,
            slot: 1,
            attack: Some(3),
            health: Some(3),
            ..Default::default()
        };
        Opening {
            turn: 4,
            seen: 4,
            player: 6,
            live: true,
            attacker: Some(1),
            gems: Default::default(),
            undead: Default::default(),
            inputs: Default::default(),
            rows: [vec![card(1)], vec![card(2)]],
            tier: [None; 2],
            life: [None; 2],
            cap: None,
        }
    }

    #[test]
    fn choral_budget_excludes_scout_and_existing_forager_summon() {
        let mut o = mirrored_opening();
        let mut card = o.rows[1][0].clone();
        o.rows[1].clear();
        for (slot, key, attack, health) in [
            (1, "BG26_354_G", 212, 252),
            (2, "BG32_330_G", 40, 60),
            (3, "BG27_556_G", 8, 10),
            (4, "BG22_403", 18, 25),
        ] {
            card.slot = slot;
            card.entity_id = slot + 1;
            card.card_id = Some(key.into());
            card.attack = Some(attack);
            card.health = Some(health);
            o.rows[1].push(card.clone());
        }
        let input = &mut o.inputs[1];
        input.hand_size = 2;
        input.choral.push((2, [200, 240]));
        input.scouts.push(3);
        input.from_hand.push(4);
        input.forager_summons.push(5);
        let f = o.prepare(|_| None).unwrap();
        assert_eq!(f.sides[1].hand_total, Some([62, 65]));
        assert_eq!(f.rows[1][2].progress, 1);
    }

    #[test]
    fn damage_uses_exact_outcome_counts_even_when_the_display_rounds_to_zero() {
        let o = mirrored_opening();
        let fight = o.prepare(|_| None).unwrap();
        for (outcomes, damage, expected) in [
            ([1, 0, 1023], [Some(0), Some(12)], [Some(120), Some(0)]),
            ([0, 1, 1023], [Some(8), Some(0)], [Some(0), Some(80)]),
            ([1, 1, 1022], [None, Some(9)], [Some(90), None]),
        ] {
            let rare = Report {
                outcomes,
                trials: 1024,
                damage: damage.map(|n| n.map(|v| [v; 2])),
                lethal: [None; 2],
            };
            let result = Estimate::new(&o, &fight, &rare);
            assert_eq!(result.win_draw_loss(), [0, 100, 0]);
            assert_eq!(
                result.impact.map(|v| v.damage_tenths),
                expected.map(|n| n.map(|v| [v; 2]))
            );
        }
    }

    #[test]
    fn hidden_survivor_tiers_bound_damage_and_lethal_without_hiding_zero() {
        let o = mirrored_opening();
        let fight = o.prepare(|_| None).unwrap();
        let r = Report {
            outcomes: [0, 10_000, 0],
            trials: 10_000,
            damage: [Some([286_882, 297_910]), Some([0; 2])],
            lethal: [Some([6630, 7288]), Some([0; 2])],
        };
        let estimate = Estimate::new(&o, &fight, &r);
        assert_eq!(estimate.impact.map(Impact::damage_label), ["0", "28–30"]);
        assert_eq!(estimate.impact.map(Impact::lethal_label), ["0%", "66–73%"]);
    }

    #[test]
    fn lethal_chance_uses_all_trials_even_when_damage_is_unavailable() {
        let o = mirrored_opening();
        let fight = o.prepare(|_| None).unwrap();
        for (outcomes, lethal, expected) in [
            (
                [6800, 2300, 900],
                [Some(115), Some(1428)],
                [Some(143), Some(12)],
            ),
            ([6, 3, 1], [Some(1), Some(4)], [Some(400), Some(100)]),
            ([6, 3, 991], [Some(1), Some(4)], [Some(4), Some(1)]),
            ([1, 0, 1023], [Some(0), Some(1)], [Some(1), Some(0)]),
            ([0, 1, 1023], [Some(1), Some(0)], [Some(0), Some(1)]),
            ([0, 0, 1024], [Some(0), Some(0)], [Some(0), Some(0)]),
            ([2, 5, 3], [None, Some(0)], [Some(0), None]),
        ] {
            let report = Report {
                outcomes,
                trials: outcomes.iter().sum(),
                damage: [Some([10; 2]); 2],
                lethal: lethal.map(|n| n.map(|v| [v; 2])),
            };
            let estimate = Estimate::new(&o, &fight, &report);
            assert_eq!(
                estimate.impact.map(|v| v.lethal_tenths),
                expected.map(|n| n.map(|v| [v; 2]))
            );
        }
    }

    #[test]
    fn practice_odds_require_the_same_turn_row_and_proposed_order() {
        let mut opening = mirrored_opening();
        opening.live = false;
        opening.attacker = None;
        opening.seen = 2;
        let mut other = opening.rows[0][0].clone();
        other.entity_id = 3;
        other.slot = 2;
        opening.rows[0].push(other);
        let mut s = crate::recruit::RecruitSnapshot {
            turn: opening.turn,
            board: opening.rows[0].clone(),
            tier: None,
            gold: None,
            effective_health: None,
            upgrade: None,
            roll_cost: None,
            hero_power: None,
            shop: vec![],
            excavation_ready: false,
            hand_triples: vec![],
            actions: Default::default(),
        };
        let mut cache = Cache::default();
        cache.refresh(Some(opening), None, |_| None);
        let estimate = cache.result.as_mut().unwrap();
        estimate.partial = false;
        estimate.order = Some(order::Comparison {
            slots: vec![2, 1],
            text: String::new(),
            win: Some([42, 55]),
        });
        assert_eq!(cache.order_odds(&s, &[2, 1]), Some((2, [42, 55])));
        assert_eq!(cache.order_odds(&s, &[1, 2]), None);
        s.turn += 1;
        assert_eq!(cache.order_odds(&s, &[2, 1]), None);
        s.turn -= 1;
        s.board.swap(0, 1);
        assert_eq!(cache.order_odds(&s, &[2, 1]), None);
        s.board.swap(0, 1);
        cache.result.as_mut().unwrap().partial = true;
        assert_eq!(cache.order_odds(&s, &[2, 1]), None);
        cache.result.as_mut().unwrap().partial = false;
        cache.key.as_mut().unwrap().0.live = true;
        assert_eq!(cache.order_odds(&s, &[2, 1]), None);
    }

    #[test]
    fn incomplete_and_cleared_snapshots_do_not_reuse_old_odds() {
        let mut o = mirrored_opening();
        let mut c = Cache::default();
        c.refresh(Some(o.clone()), None, |_| None);
        assert_eq!(c.result.as_ref().unwrap().win_draw_loss(), [0, 100, 0]);
        c.refresh(Some(o.clone()), None, |_| {
            panic!("unchanged input must hit cache")
        });
        let last = c.result.as_ref().unwrap().live_odds(&o, false).unwrap();
        assert_eq!(last.impact.map(Impact::damage_label), ["0", "0"]);
        assert_eq!(last.impact.map(Impact::lethal_label), ["—", "—"]);
        assert_eq!(Impact::default().damage_label(), "—");
        assert_eq!(Impact::default().lethal_label(), "—");
        let report = Report {
            outcomes: [6, 3, 1],
            trials: 10,
            damage: [Some([19; 2]), Some([55; 2])],
            lethal: [Some([1; 2]), Some([4; 2])],
        };
        let estimate = Estimate::new(&o, &o.prepare(|_| None).unwrap(), &report);
        assert_eq!(estimate.impact.map(Impact::damage_label), ["9,2", "6,3"]);
        assert_eq!(estimate.impact.map(Impact::lethal_label), ["40%", "10%"]);
        assert!(estimate.details.is_empty());
        assert_eq!((last.turn, last.values), (4, [0, 100, 0]));
        let mut practice = o.clone();
        practice.live = false;
        practice.attacker = None;
        let trial = Estimate::new(&practice, &practice.prepare(|_| None).unwrap(), &report);
        assert_eq!(trial.details, "Победа 60% · Ничья 10% · Поражение 30%");
        assert!(trial.live_odds(&practice, false).is_none());
        c.refresh(Some(practice), None, |_| None);
        o.rows[0][0].health = None;
        c.refresh(Some(o.clone()), None, |_| None);
        assert!(c.result.is_none());
        o.rows[0][0].health = Some(3);
        o.attacker = Some(99);
        assert!(o.prepare(|_| None).is_none());
        o.attacker = Some(2);
        o.rows[0][0].slot = 3;
        assert!(o.prepare(|_| None).is_none());
        c.refresh(None, None, |_| None);
        assert!(c.result.is_none());
    }

    #[test]
    fn shop_preview_is_hypothetical_and_requires_valid_sale() {
        let card = |id, n| RecruitCard {
            entity_id: id,
            slot: 1,
            attack: Some(n),
            health: Some(n),
            card_id: Some("body".into()),
            ..Default::default()
        };
        let o = Opening {
            turn: 6,
            seen: 5,
            player: 2,
            live: false,
            attacker: None,
            gems: Default::default(),
            undead: Default::default(),
            inputs: Default::default(),
            rows: [vec![card(1, 1)], vec![card(2, 3)]],
            tier: [Some(3); 2],
            life: [Some(20); 2],
            cap: Some(15),
        };
        let face = CardFace {
            name: "a".into(),
            tier: 1,
            text: String::new(),
            tribe: String::new(),
            stats: Some((1, 1)),
            price: None,
            health_price: false,
        };
        let f = o.prepare(|_| Some(&face)).unwrap();
        let r = Report::run(&f, PRACTICE_RUNS, SEED).unwrap();
        let mut preview = crate::purchase::Preview {
            buy: card(3, 10),
            sell: None,
        };
        assert!(
            preview
                .compare(&f, &r, |_| Some(&face))
                .unwrap()
                .contains("0% → 100%")
        );
        preview.sell = Some(42);
        assert!(preview.compare(&f, &r, |_| Some(&face)).is_none());
        assert_eq!(f.rows[0].len(), 1);
    }
}
