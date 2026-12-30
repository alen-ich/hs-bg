//! Local Solo combat estimates. Historical boards are practice inputs only.
mod engine;
mod order;
mod rules;
use crate::{hero_stats::CardFace, recruit::RecruitCard};
use engine::Report;
pub(crate) use rules::Inputs;
#[cfg(test)]
pub(crate) use rules::check_catalogue;
use rules::{Pool, Tribe};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Opening {
    pub turn: u32,
    pub seen: u32,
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
}

impl Trigger {
    fn handles_deathrattle(self) -> bool {
        matches!(
            self,
            Self::Spawn { .. }
                | Self::Skull
                | Self::Mummifier
                | Self::Plague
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
                | Self::Kangor
                | Self::RandomDeath
                | Self::Pirates
                | Self::Bassgill
                | Self::Salvager
                | Self::Striker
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
    reborn: bool,
    venom: bool,
    poison: bool,
    wind: bool,
    cleave: bool,
    returned: bool,
    base_attack: i64,
    base_shield: bool,
    base_venom: bool,
    undead: bool,
    mech: bool,
    elemental: bool,
    deathrattle: bool,
    tribe: Tribe,
    resilient: bool,
    stealth: bool,
    rally: bool,
    deity: bool,
    base_hp: i64,
    max_hp: i64,
    amount: i64,
    progress: i64,
    sacrifice: bool,
    golem: bool,
    battlecry: bool,
    grants_card: bool,
    hp_per_gain: i64,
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
    let golden = base != id || id.starts_with("TB_BaconUps_");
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
        "BGS_071" | "TB_BaconUps_123" => Trigger::Deflect,
        "BG33_886" => Trigger::Camper,
        "BG37_019" => Trigger::Hammer,
        "BG25_354" => Trigger::Titus,
        "BGS_078" | "TB_BaconUps_135" => Trigger::Macaw,
        "BG37_039" => Trigger::Colossus,
        "BG37_182" => Trigger::Defense,
        "BG20_104" => Trigger::Bonker,
        _ if rules::ability(base) != Trigger::None => rules::ability(base),
        _ if !t.deathrattle => Trigger::None,
        "BG23_318" => Trigger::Leeroy,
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
        "BG29_611" => spawn(1, mult, mult, false, false, false, true),
        "BG19_010" => spawn(1, 2 * mult, 3 * mult, true, false, false, false),
        "BG26_800" => spawn(2 * mult as u8, 0, 1, true, false, false, false),
        "BG37_Giant_900" => spawn(2 * mult as u8, 1, 1, false, false, false, false),
        _ => rules::rattle(base, text),
    };
    let cleave = matches!(base, "BG26_817" | "BG_LOOT_078") || text.contains("Also damages the");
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
    let resolved = if trigger == Trigger::Goldrinn && base == "BG34_Giant_362" {
        2 * mult
    } else {
        rules::amount(trigger, mult, c.battle_values)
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
        reborn: t.reborn,
        venom: t.venomous || t.poisonous,
        poison: t.poisonous,
        wind: t.windfury,
        cleave,
        returned: false,
        base_attack: face
            .and_then(|f| f.stats)
            .map_or(i64::from(atk), |(a, _)| i64::from(a)),
        base_shield: rules::keyword(text, "Divine Shield"),
        base_venom: rules::keyword(text, "Venomous") || t.poisonous,
        undead: matches!(tribe, Tribe::Undead | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Undead")),
        mech: matches!(tribe, Tribe::Mech | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Mech")),
        elemental: matches!(tribe, Tribe::Elemental | Tribe::All)
            || face.is_some_and(|v| v.tribe.split(" / ").any(|r| r == "Elemental")),
        deathrattle: t.deathrattle,
        tribe,
        resilient: c.resilient.unwrap_or_else(|| {
            rules::keyword(text, "Resilient")
                || matches!(base, "BG37_005" | "BG37_006" | "BG37_008")
        }),
        stealth: c.stealth.unwrap_or_else(|| rules::keyword(text, "Stealth")),
        rally: text.contains("Rally")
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
            ),
        deity: base.starts_with("BGFYM_") && text.contains("Deity ("),
        base_hp: face
            .and_then(|f| f.stats)
            .map_or(i64::from(hp), |(_, v)| i64::from(v)),
        max_hp: hp.into(),
        amount: resolved,
        progress: 0,
        sacrifice: false,
        golem: false,
        battlecry: text.contains("Battlecry:") || text.starts_with("Battlecry "),
        grants_card: text.contains("Get ")
            && (text.contains("Deathrattle") || text.contains("Rally")),
        hp_per_gain: 0,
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
                f.rows[side].push(u);
            }
        }
        for (i, input) in self.inputs.iter().enumerate() {
            f.sides[i] = input.prepare(&face, self.live, &mut f.partial);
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

const RUNS: u32 = 1024;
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
    pub title: String,
    pub impact: [Impact; 2],
    #[cfg(test)]
    pub outcomes: [u32; 3],
    pub odds: [u32; 3], // friendly wins, enemy wins, draws
    pub details: String,
    pub order: Option<String>,
    pub partial: bool,
    pub rattles: [usize; 2],
    pub deferred: usize,
    #[cfg(test)]
    pub unknown: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Impact {
    pub damage_tenths: Option<i64>,
    pub lethal_pct: Option<u32>,
}

impl Impact {
    pub fn label(self, target: &str, compact: bool) -> String {
        let damage = self
            .damage_tenths
            .map_or("—".into(), |n| tf!("{},{}", "{}.{}", n / 10, n % 10));
        let lethal = self.lethal_pct.map_or("—".into(), |p| format!("{p}%"));
        if compact {
            tf!(
                "{target} {damage} · летал {lethal}",
                "{target} {damage} · lethal {lethal}"
            )
        } else {
            tf!(
                "Ср. урон {} {damage}  ·  Летал {lethal}",
                "Avg. damage {} {damage}  ·  Lethal {lethal}",
                target.to_lowercase()
            )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CombatOdds {
    pub impact: [Impact; 2],
    pub turn: u32,
    pub values: [u32; 3],
    pub partial: bool,
}

impl Cache {
    // The persistent HUD strip must never switch to a practice simulation.
    pub(crate) fn live_odds(&self) -> Option<CombatOdds> {
        let (opening, _) = self.key.as_ref()?;
        let result = self.result.as_ref()?;
        opening.live.then(|| CombatOdds {
            turn: opening.turn,
            impact: result.impact,
            values: result.win_draw_loss(),
            partial: result.partial,
        })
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
            let r = Report::run(&fight, RUNS, SEED)?;
            let mut estimate = Estimate::new(o, &fight, &r);
            if !o.live
                && let Some(preview) = &o.inputs[0].preview
                && let Some(line) = preview.compare(&fight, &r, &face)
            {
                estimate.details.push_str(&format!("\n{line}"));
            }
            if let Some(growth) = fight.growth
                && let Some(test) = fight.stronger_opponent()
                && let Some(projected) = Report::run(&test, RUNS, SEED)
            {
                let pct = |k: u32| (100 * k + RUNS / 2) / RUNS;
                let risk = projected.lethal[0].map_or(String::new(), |k| {
                    tf!(" · вылет {}%", " · eliminated {}%", pct(k))
                });
                estimate.details.push_str(&tf!(
                    "\nЕсли враг вырос на {growth}% · победа {}%{risk}",
                    "\nIf they grow by {growth}% · win {}%{risk}",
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
        let after = Report::run(&trial, RUNS, SEED)?;
        let pct = |result: &Report| (result.outcomes[0] * 100 + RUNS / 2) / RUNS;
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
        let pct = |x: u32| (100 * x + r.trials / 2) / r.trials;
        let mut odds = r.outcomes.map(pct);
        let largest = (0..3).max_by_key(|&i| r.outcomes[i]).unwrap();
        odds[largest] = (odds[largest] + 100) - odds.iter().sum::<u32>();
        let mut lines = Vec::new();
        if !o.live {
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
        // Engine arrays are indexed by victim. Present outgoing damage first.
        let trials = i64::from(r.trials);
        let impact = [1, 0].map(|victim| Impact {
            damage_tenths: r.damage[victim].map(|n| (10 * n + trials / 2) / trials),
            lethal_pct: r.lethal[victim].map(pct),
        });
        lines.push(impact[0].label(tr!("Врагу", "To them"), false));
        lines.push(impact[1].label(tr!("Нам", "To us"), false));
        Self {
            title,
            impact,
            odds,
            #[cfg(test)]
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
    #[test]
    fn incomplete_and_cleared_snapshots_do_not_reuse_old_odds() {
        let card = |id| RecruitCard {
            card_id: Some("X".into()),
            entity_id: id,
            slot: 1,
            attack: Some(3),
            health: Some(3),
            ..Default::default()
        };
        let mut o = Opening {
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
        };
        let mut c = Cache::default();
        c.refresh(Some(o.clone()), None, |_| None);
        assert_eq!(c.result.as_ref().unwrap().win_draw_loss(), [0, 100, 0]);
        c.refresh(Some(o.clone()), None, |_| {
            panic!("unchanged input must hit cache")
        });
        let last = c.live_odds().unwrap();
        assert_eq!(
            last.impact[0],
            Impact {
                damage_tenths: Some(0),
                lethal_pct: None
            }
        );
        assert_eq!(Impact::default().label("Нам", true), "Нам — · летал —");
        let report = Report {
            outcomes: [6, 3, 1],
            trials: 10,
            damage: [Some(19), Some(55)],
            lethal: [Some(1), Some(4)],
        };
        let estimate = Estimate::new(&o, &o.prepare(|_| None).unwrap(), &report);
        assert_eq!(
            estimate.impact[0].label("Врагу", false),
            "Ср. урон врагу 5,5  ·  Летал 40%"
        );
        assert_eq!(
            estimate.impact[1].label("Нам", false),
            "Ср. урон нам 1,9  ·  Летал 10%"
        );
        assert_eq!((last.turn, last.values), (4, [0, 100, 0]));
        let mut practice = o.clone();
        practice.live = false;
        practice.attacker = None;
        c.refresh(Some(practice), None, |_| None);
        assert!(c.live_odds().is_none());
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
        let r = Report::run(&f, RUNS, SEED).unwrap();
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
