use crate::{
    hero_advice::HeroContext,
    minion_meta::{MinionMeta, MinionSignal},
    planner::{Focus, Role},
    recruit::{RecruitCard, RecruitSnapshot},
};

pub(crate) mod impact;
mod power;
pub(crate) mod sale;
use power::sell_for_power;

const BOARD_CAPACITY: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IncomeSource {
    Hand,
    Sale,
    Health(i32),
}

#[derive(Clone)]
pub(crate) enum PurchaseHint<'a> {
    Buy {
        card: &'a RecruitCard,
        cost: i32,
        gold_left: i32,
        needs_slot: bool,
        reason: String,
        meta_signal: Option<MinionSignal>,
    },
    Income {
        card: &'a RecruitCard,
        source: IncomeSource,
        gain: i32,
        left: i32,
    },
    Coins {
        minion: &'a RecruitCard,
        coins: i32,
        bounties: i32,
        cost: i32,
        left: i32,
    },
    Excavate {
        // None means the spell is already playable from hand.
        spell: Option<(&'a RecruitCard, i32)>,
        minion: &'a RecruitCard,
        cost: i32,
    },
    BuySpell {
        card: &'a RecruitCard,
        cost: i32,
        gold_left: i32,
        reason: String,
    },
    Upgrade {
        tier: i32,
        cost: i32,
        gold_left: i32,
        reason: &'static str,
    },
    Roll {
        cost: i32,
        gold_left: i32,
        reason: &'static str,
    },
    HeroPower {
        name: &'a str,
        cost: i32,
        gold_left: i32,
        reason: String,
    },
    SellForPower {
        sell: &'a RecruitCard,
        second: Option<&'a RecruitCard>,
        name: &'a str,
        cost: i32,
        left: i32,
    },
    SellFor {
        triple: bool,
        sell: &'a RecruitCard,
        target: &'a RecruitCard,
        cost: i32,
        left: i32,
    },
    MakeRoom {
        sell: &'a RecruitCard,
        play: &'a RecruitCard,
    },
    Freeze(&'a RecruitCard),
    Play(&'a RecruitCard),
    KeepInHand {
        card: &'a RecruitCard,
        reason: &'static str,
    },
    Stop,
    HandFull,
    BoardFull,
    NoAffordableMinion,
    WaitingForGold,
}

#[cfg(test)]
pub(crate) fn recommend<'a>(
    snapshot: &'a RecruitSnapshot,
    meta: Option<&MinionMeta>,
) -> PurchaseHint<'a> {
    recommend_with_hero(snapshot, meta, None)
}

#[cfg(test)]
pub(crate) fn recommend_with_hero<'a>(
    snapshot: &'a RecruitSnapshot,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
) -> PurchaseHint<'a> {
    let plan = crate::planner::evaluate(snapshot, &[], None, |_| "");
    recommend_action(snapshot, meta, hero, &plan.focus)
}

// A legal PLAY option is not a reason to give up an in-hand summon.
pub(crate) fn hand_summon(card: &RecruitCard, s: &RecruitSnapshot) -> Option<&'static str> {
    if card.spell {
        return None;
    }
    match card.card_id.as_deref()? {
        "BG32_330" => Some(tr!(
            "В начале боя призовёт свою копию.",
            "Summons a copy of itself at combat start."
        )),
        "BG32_330_G" => Some(tr!(
            "В начале боя призовёт копию с удвоенными характеристиками.",
            "Summons a copy with double stats at combat start."
        )),
        "BG27_014" | "BG27_014_G"
            if s.board
                .iter()
                .any(|c| matches!(c.race.as_deref(), Some("BEAST" | "ALL"))) =>
        {
            Some(tr!(
                "Выйдет из руки в бою, когда погибнет твой зверь.",
                "Joins from hand in combat when your Beast dies."
            ))
        }
        _ => None,
    }
}

pub(crate) fn recommend_action<'a>(
    snapshot: &'a RecruitSnapshot,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
    focus: &Focus,
) -> PurchaseHint<'a> {
    let hint = choose(snapshot, meta, hero, focus, None, |_, _| {});
    finalize(snapshot, focus, hint)
}

fn finalize<'a>(
    snapshot: &'a RecruitSnapshot,
    focus: &Focus,
    hint: PurchaseHint<'a>,
) -> PurchaseHint<'a> {
    let s = snapshot;
    let Some(gold) = s.gold else {
        return hint;
    };
    if let Some(activation) = power::activation(s, &hint, focus) {
        return activation;
    }
    let hand = s
        .actions
        .playable
        .iter()
        .filter(|c| {
            c.slot > 0
                && c.card_id.is_some()
                && currency(c) == 0
                && hand_summon(c, s).is_none()
                && (!focus.menagerie
                    || c.spell
                    || focus.role(c) >= Role::Support
                    || c.combat.venomous)
                && ((!c.spell && s.board.len() < BOARD_CAPACITY && !c.combat.magnetic)
                    || (c.spell && rate_spell(c, 0, s, focus).is_some()))
        })
        .max_by_key(|c| (focus.role(c), c.tavern_tier, std::cmp::Reverse(c.slot)));
    if let Some(c) = hand
        && (s.actions.hand_size >= 10
            || matches!(
                hint,
                PurchaseHint::BoardFull
                    | PurchaseHint::NoAffordableMinion
                    | PurchaseHint::Roll { .. }
            ))
    {
        return PurchaseHint::Play(c);
    }
    if s.board.len() == BOARD_CAPACITY
        && matches!(
            hint,
            PurchaseHint::Roll { .. } | PurchaseHint::NoAffordableMinion | PurchaseHint::BoardFull
        )
        && let Some((play, sell, _)) = s
            .actions
            .playable
            .iter()
            .filter(|c| {
                !c.spell && !c.combat.magnetic && c.slot > 0 && focus.role(c) >= Role::MissingCore
            })
            .filter_map(|c| impact::replacement(s, c, focus).map(|(old, gain)| (c, old, gain)))
            .max_by(|a, b| a.2.total_cmp(&b.2))
    {
        return PurchaseHint::MakeRoom { sell, play };
    }
    if s.actions.hand_size >= 10 {
        return PurchaseHint::HandFull;
    }
    if matches!(
        hint,
        PurchaseHint::NoAffordableMinion | PurchaseHint::Roll { .. } | PurchaseHint::BoardFull
    ) {
        let important = s
            .shop
            .iter()
            .filter(|c| !c.spell && c.card_id.is_some() && c.short_cost.is_some_and(|p| p > gold))
            .filter_map(|c| {
                let fit = BoardFit::new(c, s);
                let triple = fit.copies_in_hand + fit.copies_on_board >= 2;
                (triple || focus.role(c) >= Role::Core).then_some(((triple, focus.role(c)), c))
            })
            .max_by_key(|(k, _)| *k);
        if let Some(((triple, _), card)) = important {
            if let Some(cost) = card.short_cost
                && (triple || hand_summon(card, s).is_none())
                && let Some(gap) = cost.checked_sub(gold)
                && let Some(sell) = sale::for_target(s, card, focus, gap, !triple)
            {
                return PurchaseHint::SellFor {
                    triple,
                    sell,
                    target: card,
                    cost,
                    left: sale::proceeds(sell) - gap,
                };
            }
            if s.actions.freeze {
                return PurchaseHint::Freeze(card);
            }
        }
        if let Some(sale) = sell_for_power(s, focus) {
            return sale;
        }
        // Explain passive summons only after checking purchases, rolls and freezes.
        if matches!(hint, PurchaseHint::NoAffordableMinion)
            && s.board.len() < BOARD_CAPACITY
            && let Some((card, reason)) = s
                .actions
                .playable
                .iter()
                .filter(|c| c.slot > 0)
                .find_map(|c| hand_summon(c, s).map(|reason| (c, reason)))
        {
            return PurchaseHint::KeepInHand { card, reason };
        }
        if matches!(hint, PurchaseHint::NoAffordableMinion)
            && s.actions.freeze
            && (0..=1).contains(&gold)
            && s.roll_cost != Some(0)
        {
            return PurchaseHint::Stop;
        }
    }
    with_sale(hint, s, focus)
}

fn with_sale<'a>(
    hint: PurchaseHint<'a>,
    s: &'a RecruitSnapshot,
    focus: &Focus,
) -> PurchaseHint<'a> {
    if let PurchaseHint::Buy {
        card,
        needs_slot: true,
        cost,
        gold_left,
        ..
    } = hint
        && let Some((sell, _)) = impact::replacement(s, card, focus)
    {
        return PurchaseHint::SellFor {
            triple: false,
            sell,
            target: card,
            cost,
            left: gold_left.saturating_add(sale::proceeds(sell)),
        };
    }
    hint
}

fn currency(c: &RecruitCard) -> i32 {
    if !c.spell || c.slot == 0 {
        return 0;
    }
    match c.card_id.as_deref() {
        Some("BG28_810") => 1,
        Some("BG33_815") => 2,
        _ => 0,
    }
}

#[derive(Default)]
struct Wallet {
    ones: i32,
    twos: i32,
}
impl Wallet {
    fn from_hand(s: &RecruitSnapshot) -> Self {
        let mut wallet = Self::default();
        let mut seen = std::collections::BTreeSet::new();
        for card in &s.actions.playable {
            if card.entity_id == 0 || !seen.insert(card.entity_id) {
                continue;
            }
            match currency(card) {
                1 => wallet.ones += 1,
                2 => wallet.twos += 1,
                _ => {}
            }
        }
        wallet
    }
    fn payment(&self, gap: i32) -> Option<(i32, i32)> {
        if gap <= 0 || gap > self.ones + 2 * self.twos {
            return None;
        }
        let mut twos = self.twos.min(gap / 2);
        let mut ones = gap - 2 * twos;
        if ones > self.ones {
            twos += 1;
            ones = 0;
        }
        Some((ones, twos))
    }
}

fn sale_candidate<'a>(
    s: &'a RecruitSnapshot,
    target: &RecruitCard,
    focus: &Focus,
) -> Option<&'a RecruitCard> {
    sale::for_target(s, target, focus, 0, false)
}

// Discover has no shop cost. Score only actual minions or supported spells,
// never relics, hero powers or options with an unknown effect.
pub(crate) fn discover<'a>(
    choices: &'a [RecruitCard],
    s: &RecruitSnapshot,
    focus: &Focus,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
) -> Option<(&'a RecruitCard, String)> {
    if choices.len() < 2
        || choices
            .iter()
            .enumerate()
            .any(|(i, c)| c.slot != i as u32 + 1 || c.card_id.is_none())
    {
        return None;
    }
    let mut best = None;
    for c in choices {
        let fit = BoardFit::for_plan(c, s, focus);
        let copies = fit.copies_in_hand + fit.copies_on_board;
        let role = focus.role(c);
        let (priority, score, reason) = if c.spell {
            let Some(rule) = rate_spell(c, 0, s, focus) else {
                continue;
            };
            (1, rule.score, rule.reason.to_owned())
        } else {
            if c.tavern_tier.is_none() || c.attack.zip(c.health).is_none() {
                continue;
            }
            if focus.menagerie && role == Role::Other && copies == 0 && !c.combat.venomous {
                continue;
            }
            let engine = crate::planner::is_engine(c);
            let aligned = role >= Role::Tribe || fit.matching_race.is_some_and(|(_, n)| n >= 2);
            let (priority, why) = if copies >= 2 {
                (9, tr!("Завершает триплет", "Completes a triple"))
            } else if role == Role::MissingCore {
                (
                    8,
                    tr!(
                        "Закрывает недостающую карту основы",
                        "Fills a missing core slot"
                    ),
                )
            } else if role == Role::Core {
                (7, tr!("Усиливает основу сборки", "Strengthens your core"))
            } else if engine && aligned {
                (
                    6,
                    tr!("Ключевая карта для твоего стола", "Key card for your board"),
                )
            } else if role == Role::Support {
                (
                    5,
                    tr!(
                        "Поддерживает выбранное направление",
                        "Supports your direction"
                    ),
                )
            } else if copies == 1 {
                (4, tr!("Даёт пару", "Makes a pair"))
            } else if fit.magnetic_target {
                (
                    4,
                    tr!("Есть цель для магнетизма", "Magnetic target available"),
                )
            } else if aligned {
                (3, tr!("Подходит к расе стола", "Matches your board’s type"))
            } else if engine && !focus.active() {
                (
                    2,
                    tr!("Открывает новое направление", "Opens a new direction"),
                )
            } else if c.combat.venomous {
                (
                    2,
                    tr!("Яд против крупных существ", "Venomous against big minions"),
                )
            } else {
                (
                    0,
                    tr!(
                        "По характеристикам и боевым эффектам",
                        "Based on stats and combat effects"
                    ),
                )
            };
            let (value, _) = fit.rate(c, 0);
            let synergy = if !focus.active() || aligned {
                hero.map_or(0., |h| h.minion_bonus(c, s).0)
            } else {
                0.
            };
            let signal = meta
                .and_then(|m| m.signal(c))
                .map_or(0., MinionSignal::weight);
            (priority, value + signal + synergy, why.to_owned())
        };
        let rank = (priority, score);
        if best
            .as_ref()
            .is_none_or(|(previous, _, _)| rank > *previous)
        {
            best = Some((rank, c, reason));
        }
    }
    best.map(|(_, card, reason)| (card, reason))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Preview {
    pub buy: RecruitCard,
    pub sell: Option<u32>,
}
impl Preview {
    pub fn new(s: &RecruitSnapshot, h: &PurchaseHint<'_>) -> Option<Self> {
        let (card, sell) = match h {
            PurchaseHint::Buy {
                card,
                needs_slot: false,
                ..
            } if s.board.len() < 7 => (*card, None),
            PurchaseHint::SellFor {
                target,
                sell,
                triple: false,
                ..
            } => (*target, Some(sell.entity_id)),
            _ => return None,
        };
        let fit = BoardFit::new(card, s);
        if card.spell
            || card.combat.magnetic
            || hand_summon(card, s).is_some()
            || fit.copies_in_hand + fit.copies_on_board >= 2
            || card.health_cost.is_some()
        {
            return None;
        }
        Some(Self {
            buy: card.clone(),
            sell,
        })
    }
}

mod turn;
#[cfg(test)]
pub(crate) use turn::continuations;
pub(crate) use turn::{Advice, TurnPlan, balance};

#[cfg(test)]
pub(crate) fn follow_up<'a>(
    s: &'a RecruitSnapshot,
    first: &PurchaseHint<'a>,
    focus: &Focus,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
) -> Option<PurchaseHint<'a>> {
    continuations(s, first, focus, meta, hero)
        .into_iter()
        .next()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Exclude {
    Card(u32),
    Level,
    Power,
    Roll,
}

pub(crate) fn alternative<'a>(
    snapshot: &'a RecruitSnapshot,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
    focus: &Focus,
    primary: &PurchaseHint<'_>,
) -> Option<PurchaseHint<'a>> {
    let excluded = match primary {
        PurchaseHint::Buy { card, .. }
        | PurchaseHint::BuySpell { card, .. }
        | PurchaseHint::SellFor { target: card, .. }
        | PurchaseHint::Coins { minion: card, .. } => Exclude::Card(card.entity_id),
        PurchaseHint::Excavate {
            spell: Some((card, _)),
            ..
        } => Exclude::Card(card.entity_id),
        PurchaseHint::Upgrade { .. } => Exclude::Level,
        PurchaseHint::HeroPower { .. } | PurchaseHint::SellForPower { .. } => Exclude::Power,
        PurchaseHint::Roll { .. } => Exclude::Roll,
        _ => return None,
    };
    let other = choose(snapshot, meta, hero, focus, Some(excluded), |_, _| {});
    if matches!(
        other,
        PurchaseHint::NoAffordableMinion | PurchaseHint::BoardFull | PurchaseHint::Roll { .. }
    ) && matches!(
        primary,
        PurchaseHint::BuySpell { cost: 1.., .. } | PurchaseHint::Buy { cost: 1.., .. }
    ) && let Some(sale) = sell_for_power(snapshot, focus)
    {
        return Some(sale);
    }
    match other {
        PurchaseHint::BoardFull
        | PurchaseHint::NoAffordableMinion
        | PurchaseHint::WaitingForGold => None,
        _ => Some(with_sale(other, snapshot, focus)),
    }
}

// Re-evaluate the same board and budget, excluding only the primary action.
// Don't remove the target from the physical shop when evaluating spells.
fn choose<'a>(
    snapshot: &'a RecruitSnapshot,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
    focus: &Focus,
    exclude: Option<Exclude>,
    mut offer: impl FnMut(&PurchaseHint<'a>, f64),
) -> PurchaseHint<'a> {
    let Some(gold) = snapshot.gold else {
        return PurchaseHint::WaitingForGold;
    };
    if snapshot.actions.hand_size >= 10 {
        // A playable hand card is considered by recommend_action before buying again.
        return PurchaseHint::NoAffordableMinion;
    }
    let board_full = snapshot.board.len() >= BOARD_CAPACITY;
    // Only spend health to close an exact one-gold gap. The first step
    // must itself be a confirmed legal purchase or a playable hand option.
    let excavation = if snapshot.excavation_ready {
        Some(None)
    } else if snapshot.actions.threatened {
        None
    } else {
        snapshot.shop.iter().find_map(|card| {
            let hp = card.health_cost?;
            (card.spell
                && card.card_id.as_deref() == Some(crate::recruit::EXCAVATION)
                && exclude != Some(Exclude::Card(card.entity_id))
                && hp >= 0
                && snapshot.effective_health? > hp)
                .then_some(Some((card, hp)))
        })
    };
    let wallet = Wallet::from_hand(snapshot);
    let affordable = snapshot.shop.iter().filter_map(|card| {
        let cost = card.buy_cost.or(card.short_cost)?;
        let projected = card.buy_cost.is_none()
            && gold >= 0
            && ((excavation.is_some() && gold.checked_add(1) == Some(cost))
                || wallet.payment(cost.saturating_sub(gold)).is_some());
        (!card.spell
            && card.card_id.is_some()
            && (projected || (card.buy_cost.is_some() && (0..=gold).contains(&cost)))
            && exclude != Some(Exclude::Card(card.entity_id)))
        .then_some((card, cost))
    });

    #[derive(PartialEq, PartialOrd)]
    struct Rank {
        triple: bool,
        role: Role,
        playable: bool,
        score: f64,
        hero_tiebreak: f64,
    }
    let mut best = None::<(Rank, PurchaseHint<'_>)>;
    let mut board_blocked = false;
    for (card, cost) in affordable {
        let fit = BoardFit::for_plan(card, snapshot, focus);
        let needs_slot = board_full && !fit.can_play_on_full_board();
        let role = focus.role(card);
        if needs_slot && card.buy_cost.is_none() {
            continue;
        }
        let copies = fit.copies_on_board + fit.copies_in_hand;
        let upgrade = needs_slot
            .then(|| impact::replacement(snapshot, card, focus))
            .flatten();
        let counter = focus.counters_enemy(card) && (!needs_slot || upgrade.is_some());
        // A pair or a core may be worth holding. Do not recommend a sale
        // just to activate a tribe match, hero bonus or a generic support.
        if needs_slot && upgrade.is_none() && copies == 0 && role < Role::Core {
            board_blocked = true;
            continue;
        }
        let payment = if card.buy_cost.is_none() {
            wallet.payment(cost - gold)
        } else {
            None
        };
        if payment.is_some()
            && (needs_slot
                || (role < Role::Support && !fit.has_board_fit() && !fit.magnetic_target))
        {
            continue;
        }
        // A raw hero bonus or generic stats are not enough to break a committed board.
        if focus.established
            && role == Role::Other
            && copies == 0
            && !fit.magnetic_target
            && !card.combat.venomous
            && !counter
        {
            continue;
        }
        let (mut score, mut reason) = fit.rate(card, cost);
        if let Some((_, delta)) = upgrade {
            // A gain of six balanced stats at three gold clears the ordinary
            // refresh threshold. Tiny upgrades still compete with a roll.
            score = 3.1 * delta.ln_1p() - f64::from(cost) * 1.1;
        }
        let title = if role == Role::Support {
            focus.direction_title.as_ref().or(focus.title.as_ref())
        } else {
            focus.title.as_ref()
        };
        if let Some(title) = title {
            let explanation = match role {
                Role::MissingCore => Some(tr!("Для основы сборки", "For your core")),
                Role::Core => Some(tr!("Основа сборки", "Build core")),
                Role::Support => Some(tr!("Поддержка сборки", "Build support")),
                Role::Tribe => Some(tr!("Подходит по расе", "Type match")),
                Role::Other => None,
            };
            if let Some(why) = explanation
                && copies < 2
            {
                reason = format!("{why} · {title} | {reason}");
            }
            score += match role {
                Role::MissingCore => 8.,
                Role::Core | Role::Support => 4.,
                Role::Tribe => 1.,
                Role::Other => 0.,
            };
        } else if let Some(hero) = hero {
            let (bonus, why) = hero.minion_bonus(card, snapshot);
            score += bonus;
            if let Some(why) = why {
                reason.push_str(" | ");
                reason.push_str(why);
            }
        }
        if counter && let Some(tech) = &focus.counter {
            reason = tf!(
                "Против следующего · ход {} · {} | {reason}",
                "Against next · turn {} · {} | {reason}",
                tech.turn,
                tech.threat
            );
            score += 3.0;
        }
        let meta_signal = meta.and_then(|meta| meta.signal(card));
        let rank = Rank {
            triple: copies >= 2,
            role: if counter { role.max(Role::Tribe) } else { role },
            playable: !needs_slot || upgrade.is_some(),
            score: score + meta_signal.map_or(0.0, MinionSignal::weight),
            // After committing, the hero may only separate equally strong on-plan offers.
            hero_tiebreak: if role != Role::Other {
                hero.map_or(0., |h| h.minion_bonus(card, snapshot).0)
            } else {
                0.
            },
        };
        let hint = if let Some((coins, bounties)) = payment {
            PurchaseHint::Coins {
                minion: card,
                coins,
                bounties,
                cost,
                left: gold + coins + 2 * bounties - cost,
            }
        } else if let Some(spell) = excavation
            && card.buy_cost.is_none()
        {
            PurchaseHint::Excavate {
                spell,
                minion: card,
                cost,
            }
        } else {
            PurchaseHint::Buy {
                card,
                cost,
                gold_left: gold - cost,
                needs_slot,
                reason,
                meta_signal,
            }
        };
        offer(&hint, rank.score);
        // The shop is sorted by slot. Keep the leftmost offer on equal scores.
        if best.as_ref().is_none_or(|(highest, _)| rank > *highest) {
            best = Some((rank, hint));
        }
    }

    if best.as_ref().is_some_and(|(rank, hint)| {
        rank.triple
            || matches!(
                hint,
                PurchaseHint::Excavate { .. } | PurchaseHint::Coins { .. }
            )
    }) {
        return best.unwrap().1;
    }

    let minion_price = minion_price(snapshot);
    let missing_core = best
        .as_ref()
        .is_some_and(|(rank, _)| rank.role == Role::MissingCore);
    let spell_hero = hero.filter(|_| !focus.active());
    let spell_hint = |rule: SpellRule, card, cost| PurchaseHint::BuySpell {
        card,
        cost,
        gold_left: gold - cost,
        reason: if let Some(target) = focus.spell_target(snapshot, card) {
            tf!(
                "На амальгаму №{} на столе · усилит разные расы | {}",
                "Target Amalgam #{} on board · buffs multiple types | {}",
                target.slot,
                rule.reason
            )
        } else if card.card_id.as_deref() == Some("BG28_814")
            && let Some(target) = echoing_roar_target(snapshot, focus)
            && target.slot > 0
        {
            tf!(
                "На существо №{} на столе · {}",
                "Target minion #{} on board · {}",
                target.slot,
                rule.reason
            )
        } else if spell_hero.is_some_and(|hero| hero.spell_bonus(snapshot) > 0.0) {
            tf!(
                "{} | Синергия с силой героя",
                "{} | Hero Power synergy",
                rule.reason
            )
        } else {
            rule.reason.to_owned()
        },
    };
    let spell = snapshot
        .shop
        .iter()
        .filter_map(|card| {
            let cost = card.buy_cost?;
            if !card.spell
                || exclude == Some(Exclude::Card(card.entity_id))
                || !(0..=gold).contains(&cost)
            {
                return None;
            }
            let mut rule = rate_spell(card, cost, snapshot, focus)?;
            rule.score += spell_hero.map_or(0.0, |hero| hero.spell_bonus(snapshot));
            offer(&spell_hint(rule, card, cost), rule.score);
            Some((rule, card, cost))
        })
        .max_by(|a, b| {
            a.0.priority
                .cmp(&b.0.priority)
                .then_with(|| a.0.score.total_cmp(&b.0.score))
                .then_with(|| b.1.slot.cmp(&a.1.slot))
        });
    if exclude != Some(Exclude::Power)
        && let Some(hint) =
            hero.and_then(|hero| hero_power_hint(snapshot, hero, gold, minion_price))
        && (!missing_core || matches!(hint, PurchaseHint::HeroPower { cost: 0, .. }))
    {
        return hint;
    }

    if let Some((rule, card, cost)) = spell
        && rule.priority
    {
        return spell_hint(rule, card, cost);
    }

    if missing_core {
        return best.unwrap().1;
    }
    if exclude != Some(Exclude::Level)
        && let Some(level) = level_hint(snapshot, hero)
    {
        return level;
    }

    // Fill an underdeveloped board before spending gold on buffs or a paid refresh.
    let filling_board = snapshot.board.len() < (snapshot.turn as usize).min(4);
    if let Some((rule, card, cost)) = spell
        && (!filling_board || rule.adds_minion || best.is_none())
        && best
            .as_ref()
            .is_none_or(|(rank, _)| rule.score > rank.score)
    {
        return spell_hint(rule, card, cost);
    }

    let weak_offer = best.as_ref().is_none_or(|(rank, hint)| {
        if let PurchaseHint::Buy {
            card, needs_slot, ..
        } = hint
        {
            let fit = BoardFit::for_plan(card, snapshot, focus);
            let no_pair = fit.copies_on_board + fit.copies_in_hand == 0;
            no_pair
                && rank.role < Role::Support
                && !fit.magnetic_target
                && ((*needs_slot && !rank.playable && rank.score < 5.0)
                    || (!filling_board && rank.score < 2.5))
        } else {
            false
        }
    });
    if exclude != Some(Exclude::Roll)
        && weak_offer
        && let Some(hint) = roll_hint(snapshot, focus, best.is_none(), board_blocked)
    {
        return hint;
    }

    match best {
        Some((_, hint)) => hint,
        None if board_blocked => PurchaseHint::BoardFull,
        None => PurchaseHint::NoAffordableMinion,
    }
}

/// Concise, factual local fit for an offer. Independent of the chosen next action.
pub(crate) fn offer_fit(
    card: &RecruitCard,
    snapshot: &RecruitSnapshot,
    hero: Option<&HeroContext<'_>>,
    focus: &Focus,
) -> Option<&'static str> {
    if card.spell {
        let cost = card.buy_cost?;
        if !(0..=snapshot.gold?).contains(&cost) {
            return None;
        }
        return rate_spell(card, cost, snapshot, focus).map(|rule| {
            if rule.supports_plan {
                "Build support"
            } else if rule.priority {
                "Priority spell"
            } else {
                "Known spell fit"
            }
        });
    }
    let fit = BoardFit::for_plan(card, snapshot, focus);
    if snapshot.board.len() >= BOARD_CAPACITY
        && !fit.can_play_on_full_board()
        && fit.copies_on_board + fit.copies_in_hand == 0
        && focus.role(card) < Role::Core
        && impact::replacement(snapshot, card, focus).is_none()
    {
        return None;
    }
    match fit.copies_on_board + fit.copies_in_hand {
        2.. => Some("Triple"),
        1 => Some("Pair"),
        _ if focus.role(card) >= Role::Core => Some("Build core"),
        _ if focus.role(card) == Role::Support => Some("Build support"),
        _ if focus.counters_enemy(card) => Some("Counter"),
        _ if fit.magnetic_target => Some("Magnetic"),
        _ if !focus.active()
            && hero.is_some_and(|hero| hero.minion_bonus(card, snapshot).0 > 0.0) =>
        {
            Some("Hero fit")
        }
        _ if (!focus.active() || focus.role(card) == Role::Tribe)
            && fit.matching_race.is_some_and(|(_, count)| count >= 2) =>
        {
            Some("Tribe fit")
        }
        _ => None,
    }
}

fn minion_price(snapshot: &RecruitSnapshot) -> i32 {
    snapshot
        .shop
        .iter()
        .filter(|card| !card.spell)
        .filter_map(|card| card.buy_cost)
        .min()
        .filter(|cost| *cost > 0)
        .unwrap_or(3)
}

fn level_hint<'a>(
    snapshot: &'a RecruitSnapshot,
    hero: Option<&HeroContext<'_>>,
) -> Option<PurchaseHint<'a>> {
    let gold = snapshot.gold?;
    let upgrade = snapshot.upgrade?;
    if !(0..=gold).contains(&upgrade.cost) {
        return None;
    }
    let gold_left = gold - upgrade.cost;
    Some(PurchaseHint::Upgrade {
        tier: upgrade.tier,
        cost: upgrade.cost,
        gold_left,
        reason: level_reason(snapshot, gold_left, hero)?,
    })
}

fn roll_hint<'a>(
    snapshot: &'a RecruitSnapshot,
    focus: &Focus,
    no_buy: bool,
    board_blocked: bool,
) -> Option<PurchaseHint<'a>> {
    let gold = snapshot.gold?;
    let cost = snapshot.roll_cost.filter(|c| (0..=gold).contains(c))?;
    let minion_price = minion_price(snapshot);
    let left = gold - cost;
    // With less than a minion's price, one remaining gold can still buy
    // a spell. Never turn a real purchase into a speculative refresh.
    let search_spell = cost > 0 && no_buy && gold < minion_price && left >= 1;
    if cost == 0 || left >= minion_price || search_spell {
        let mut pair = false;
        let protect = snapshot.shop.iter().filter(|c| !c.spell).any(|card| {
            let fit = BoardFit::new(card, snapshot);
            let copies = fit.copies_on_board + fit.copies_in_hand;
            pair |= copies == 1;
            copies >= 2 || focus.role(card) >= Role::Core
        });
        if !protect {
            return Some(PurchaseHint::Roll {
                cost,
                gold_left: left,
                reason: if search_spell && pair {
                    tr!(
                        "Можно искать дешёвый спелл, но пара из лавки уйдёт",
                        "You could look for a cheap spell, but the shop pair will disappear"
                    )
                } else if search_spell {
                    tr!(
                        "Ищи дешёвый спелл или заморозь находку на следующий ход",
                        "Look for a cheap spell or freeze this find for next turn"
                    )
                } else if board_blocked && no_buy {
                    tr!(
                        "Нет безопасной замены, которая сразу усилит стол",
                        "No safe swap to immediately improve the board"
                    )
                } else if cost == 0 {
                    tr!(
                        "Бесплатное обновление сменит магазин",
                        "Free refresh replaces the shop"
                    )
                } else {
                    tr!(
                        "После ролла хватит золота на покупку",
                        "Enough gold to buy after refreshing"
                    )
                },
            });
        }
    }
    None
}

pub(crate) fn power_cost(
    snapshot: &RecruitSnapshot,
    hero: Option<&HeroContext<'_>>,
) -> Option<i32> {
    let p = snapshot.hero_power.as_ref()?;
    if p.card_id.is_empty()
        || snapshot.actions.hand_size >= 10
        || p.card_id == power::EMBRACE_YOUR_RAGE && snapshot.board.len() >= BOARD_CAPACITY
    {
        return None;
    }
    if let crate::recruit::PowerTargets::Required(ids) = &snapshot.actions.power_targets
        && !snapshot
            .board
            .iter()
            .chain(&snapshot.shop)
            .any(|c| ids.contains(&c.entity_id))
    {
        return None;
    }
    // Missing COST may only be filled by a verified original zero-cost power.
    let cost = p.cost.or_else(|| {
        let hero = hero.filter(|h| h.original_power(&p.card_id))?;
        hero.stats.hero_power.as_ref()?.cost.filter(|n| *n == 0)
    })?;
    (0..=snapshot.gold?).contains(&cost).then_some(cost)
}

fn hero_power_hint<'a>(
    snapshot: &'a RecruitSnapshot,
    hero: &HeroContext<'_>,
    gold: i32,
    minion_price: i32,
) -> Option<PurchaseHint<'a>> {
    let power = snapshot.hero_power.as_ref()?;
    if !hero.original_power(&power.card_id) {
        return None;
    }
    let cost = power_cost(snapshot, Some(hero))?;
    let point = hero
        .detail
        .and_then(|detail| detail.power(snapshot.turn, snapshot.tier?));
    let cenarius = power.card_id == "BG32_HERO_001p"
        && snapshot.turn <= 3
        && snapshot.effective_health.is_some_and(|hp| hp >= 20);
    let frequently_used = point.is_some_and(|point| {
        point.invoked_rate >= 85.0
            && (cost == 0
                || gold - cost >= minion_price
                || (snapshot.turn <= 4
                    && point.invoked_rate >= 90.0
                    && snapshot.effective_health.is_some_and(|hp| hp >= 20)))
    });
    if !cenarius && !frequently_used {
        return None;
    }
    let reason = if cenarius {
        tr!(
            "Рано увеличит запас золота Кенария",
            "Increases Cenarius’s gold early"
        )
        .into()
    } else {
        let point = point?;
        tf!(
            "На этом ходу и уровне силу применяли в {:.0}% случаев (игр: {})",
            "Hero Power used {:.0}% of the time on this turn and Tier (games: {})",
            point.invoked_rate,
            point.total_data_points
        )
    };
    Some(PurchaseHint::HeroPower {
        name: &power.name,
        cost,
        gold_left: gold - cost,
        reason,
    })
}

fn level_reason(
    snapshot: &RecruitSnapshot,
    gold_left: i32,
    hero: Option<&HeroContext<'_>>,
) -> Option<&'static str> {
    if snapshot.actions.threatened && gold_left < 3 && snapshot.upgrade.is_some_and(|u| u.cost > 0)
    {
        return None;
    }
    let tier = snapshot.tier?;
    let (earliest, min_board, min_stats, min_health) = match tier {
        1 => (2, 1, 3, 10),
        2 => (4, 3, 15, 16),
        3 => (6, 4, 28, 18),
        4 => (8, 5, 45, 20),
        5 => (10, 5, 65, 24),
        _ => return None,
    };
    let stats = crate::strength::total(&snapshot.board);
    let hero_curve = hero
        .and_then(|hero| hero.curve(snapshot.turn))
        .filter(|point| point.pct_at_tier >= 60.0);
    if hero_curve.is_some_and(|curve| curve.recommended_tavern_tier <= tier)
        && snapshot.upgrade.is_some_and(|upgrade| upgrade.cost > 0)
    {
        return None;
    }
    let accelerated = hero_curve.is_some_and(|curve| curve.recommended_tavern_tier > tier);
    // On the earliest upgrade only, a high-confidence hero curve may support
    // leveling without a minion (e.g. an economy hero). Later safety gates stay.
    if accelerated
        && tier == 1
        && snapshot.turn >= 2
        && snapshot.effective_health.is_some_and(|health| health >= 20)
    {
        return Some(tr!(
            "По статистике героя пора поднять уровень",
            "Hero stats suggest leveling now"
        ));
    }
    if snapshot.turn < earliest - u32::from(accelerated)
        || snapshot.board.len() < min_board
        || stats.is_none_or(|p| p.round() < f64::from(min_stats))
        || snapshot
            .effective_health
            .is_some_and(|health| health < min_health)
        || (tier > 1 && snapshot.effective_health.is_none() && gold_left < 3)
    {
        return None;
    }
    Some(if accelerated {
        tr!(
            "Подходит по силе стола и темпу героя",
            "Fits your board strength and hero tempo"
        )
    } else if gold_left >= 3 {
        tr!(
            "Стол развился, останется золото на существо",
            "Developed board, enough gold left for a minion"
        )
    } else {
        tr!(
            "Стол достаточно развит для этого хода",
            "Board strong enough for this turn"
        )
    })
}

#[derive(Clone, Copy)]
struct SpellRule {
    score: f64,
    reason: &'static str,
    priority: bool,
    adds_minion: bool,
    supports_plan: bool,
}

// Prefer a long-term target on the current plan. Divine Shield lets a
// growing attacker retain its attack for another hit.
fn echoing_roar_target<'a>(
    snapshot: &'a RecruitSnapshot,
    focus: &Focus,
) -> Option<&'a RecruitCard> {
    snapshot.board.iter().filter(|c| !c.spell).max_by_key(|c| {
        (
            focus.role(c),
            c.combat.divine_shield,
            c.tavern_tier.unwrap_or_default(),
            c.attack.unwrap_or_default(),
            std::cmp::Reverse(c.slot),
        )
    })
}

fn rate_spell(
    card: &RecruitCard,
    cost: i32,
    snapshot: &RecruitSnapshot,
    focus: &Focus,
) -> Option<SpellRule> {
    let n = snapshot.board.len();
    let tier = snapshot.tier.unwrap_or(0);
    let healthy = snapshot.effective_health.is_some_and(|hp| hp >= 18);
    let race_count = |race| {
        snapshot
            .board
            .iter()
            .filter(|card| card.race.as_deref() == Some(race))
            .count()
    };
    let (value, reason, priority, adds_minion) = match card.card_id.as_deref()? {
        "BG28_810" | "BG33_815" => {
            let gain = if card.card_id.as_deref() == Some("BG28_810") {
                1
            } else {
                2
            };
            if cost > gain {
                return None;
            }
            (
                if cost < gain { 9.0 } else { 1.5 },
                tr!(
                    "Возвращает золото при розыгрыше",
                    "Returns gold when played"
                ),
                cost < gain,
                false,
            )
        }
        "BG28_814" if snapshot.board.iter().any(|c| !c.spell) => (
            if snapshot.board.iter().any(|c| c.combat.divine_shield) {
                8.0
            } else {
                6.0
            },
            tr!(
                "+3/+3 в конце каждого твоего хода",
                "+3/+3 at the end of each turn"
            ),
            false,
            false,
        ),
        "BG28_845"
            if snapshot
                .board
                .iter()
                .any(|c| c.race.as_deref().is_some_and(|race| race_count(race) >= 2)) =>
        {
            (
                7.0,
                tr!(
                    "Дай +2/+2 существам самой частой расы на столе",
                    "Give +2/+2 to your most common minion type"
                ),
                false,
                false,
            )
        }
        "BG28_888"
            if n >= 2
                && snapshot
                    .board
                    .iter()
                    .filter_map(|c| c.race.as_deref())
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    >= 2 =>
        {
            (
                7.0,
                tr!(
                    "По +3/+3 одному существу каждой расы",
                    "Give +3/+3 to one minion of each type"
                ),
                false,
                false,
            )
        }
        "BG28_520" if n > 0 => (
            4.0,
            tr!(
                "+1/+2 и смена провокации у цели",
                "+1/+2 and toggle Taunt on the target"
            ),
            false,
            false,
        ),
        "BG32_815" if n > 0 => (
            4.0,
            tr!(
                "Дважды даёт +1/+1, для наги повторяется",
                "Gives +1/+1 twice, repeated for Naga"
            ),
            false,
            false,
        ),
        "BG33_817" if snapshot.board.iter().any(|c| c.combat.divine_shield) => (
            5.0,
            tr!(
                "+4 атаки существам с божественным щитом",
                "+4 Attack to minions with Divine Shield"
            ),
            false,
            false,
        ),
        "BG35_922" if n >= 2 => (
            n as f64 * 2.0,
            tr!(
                "+2/+2 всему столу, нагам ещё +2/+2",
                "+2/+2 to your board, another +2/+2 to Naga"
            ),
            false,
            false,
        ),
        "BG36_883" if n > 0 => (
            5.0,
            tr!(
                "+2/+3 сейчас и ещё +4/+6 после победы",
                "+2/+3 now and another +4/+6 after a win"
            ),
            false,
            false,
        ),
        "BG28_800" if snapshot.turn <= 9 && healthy && cost < 2 => (
            5.0,
            tr!(
                "Дополнительное золото на следующем ходу",
                "Extra gold next turn"
            ),
            false,
            false,
        ),
        "BG28_805" if snapshot.turn <= 7 && healthy && n >= 3 => (
            8.0,
            tr!("Раннее увеличение запаса золота", "Early increase to gold"),
            false,
            false,
        ),
        "BG28_827" if snapshot.turn >= 3 && n >= 2 && snapshot.roll_cost.is_some_and(|r| r > 0) => {
            (
                5.5,
                tr!(
                    "Два бесплатных обновления магазина",
                    "Two free shop refreshes"
                ),
                false,
                false,
            )
        }
        "BG28_504" if tier <= 2 => (
            6.0,
            tr!(
                "Даёт ещё одно существо на старте",
                "Gives an extra minion early"
            ),
            false,
            true,
        ),
        "BG28_512"
            if snapshot
                .shop
                .iter()
                .any(|c| !c.spell && c.card_id.is_some()) =>
        {
            (
                6.0,
                tr!(
                    "Даёт случайное существо из магазина",
                    "Gives a random shop minion"
                ),
                false,
                true,
            )
        }
        "BG28_518" | "BG33_814" if n > 0 && snapshot.board.iter().any(|c| c.race.is_some()) => (
            6.0,
            tr!(
                "Даёт существо одной из рас на столе",
                "Gives a minion of a type on your board"
            ),
            false,
            true,
        ),
        // A paid discover of the most common type is a poor default for a full mixed board.
        "BG28_521" if focus.menagerie && n == BOARD_CAPACITY && cost > 0 => return None,
        "BG28_521" if n >= 3 => (
            8.0,
            tr!(
                "Находит существо распространённой расы",
                "Finds a minion of a common type"
            ),
            false,
            true,
        ),
        "BG34_330" if tier >= 4 && healthy => (
            7.0,
            tr!(
                "Даёт существо выше уровнем на будущее",
                "Gives a higher-Tier minion for later"
            ),
            false,
            true,
        ),
        "BG28_503" if n > 0 && snapshot.board.iter().all(|c| !c.combat.taunt) => (
            4.0,
            tr!("Добавляет провокацию и здоровье", "Adds Taunt and Health"),
            false,
            false,
        ),
        "BG28_897" | "BG31_880" | "EBG_Spell_014" if n > 0 => (
            4.0,
            tr!("Недорогое усиление существа", "Low-cost minion buff"),
            false,
            false,
        ),
        "BG28_885" if n > 0 && tier >= 2 => (
            f64::from(tier) * 2.0,
            tr!("Эффект растёт с уровнем таверны", "Scales with Tavern Tier"),
            false,
            false,
        ),
        "BG37_891" | "BG37_892" | "BG37_893" | "BG37_890" if n > 0 => (
            6.0 + race_count("ELEMENTAL").min(1) as f64 * 2.0,
            tr!(
                "Усиление и дополнительный эффект для элементаля",
                "Buff and extra effect for an Elemental"
            ),
            false,
            false,
        ),
        "BG28_168" | "BG28_169" | "BG34_990" | "BG31_886" if n >= 3 => (
            n as f64 * 2.0,
            tr!(
                "Усилит несколько существ на столе",
                "Buffs multiple minions on your board"
            ),
            false,
            false,
        ),
        "BG35_951" if n >= 3 => (
            n.min(4) as f64 * 2.0,
            tr!("Усилит до четырёх существ", "Buffs up to four minions"),
            false,
            false,
        ),
        "BG28_825" | "BG36_624" | "BG33_813" | "BG35_952" if n > 0 => (
            8.0,
            tr!("Сильно усилит одно существо", "Large buff for one minion"),
            false,
            false,
        ),
        "BG28_838"
            if snapshot
                .board
                .iter()
                .any(|c| c.attack.is_some_and(|a| a < 20) && c.health.is_some_and(|h| h < 20)) =>
        {
            (
                12.0,
                tr!(
                    "Можно улучшить существо до 20/20",
                    "Can upgrade a minion to 20/20"
                ),
                false,
                false,
            )
        }
        "BG28_886" if healthy && snapshot.turn <= 8 && n >= 3 => (
            7.0,
            tr!(
                "Постоянно усиливает таверну",
                "Permanently buffs the Tavern"
            ),
            false,
            false,
        ),
        "BG35_149" if race_count("MURLOC") >= 2 => (
            5.0 + race_count("MURLOC") as f64,
            tr!("Усилит мурлоков на столе", "Buffs your Murlocs"),
            false,
            false,
        ),
        "BG37_320" if race_count("BEAST") >= 3 => (
            5.0,
            tr!("Постоянное усиление зверей", "Permanent Beast buff"),
            false,
            false,
        ),
        "BG36_880"
            if race_count("DEMON") > 0
                && snapshot.shop.iter().filter(|c| !c.spell).count() >= 2 =>
        {
            (
                8.0,
                tr!(
                    "Демон может поглотить существ из магазина",
                    "A Demon can consume shop minions"
                ),
                false,
                false,
            )
        }
        "BG37_900" if race_count("UNDEAD") > 0 && n < BOARD_CAPACITY => (
            4.5,
            tr!("Добавит призыв нежити", "Adds an Undead summon"),
            false,
            false,
        ),
        _ => return None,
    };
    let supports_plan = focus.spell_target(snapshot, card).is_some()
        || (focus.menagerie && card.card_id.as_deref() == Some("BG28_888"));
    let bonus = if supports_plan { 5.0 } else { 0.0 };
    let score = value + bonus - f64::from(cost) * 1.1;
    (priority || score > 0.0).then_some(SpellRule {
        score,
        reason,
        priority,
        adds_minion,
        supports_plan,
    })
}

struct BoardFit<'a> {
    copies_on_board: usize,
    copies_in_hand: usize,
    magnetic_target: bool,
    first_taunt: bool,
    matching_race: Option<(&'a str, usize)>,
}

impl<'a> BoardFit<'a> {
    // Physical eligibility for Magnetize is separate from strategic value.
    // Strip incidental bonuses consistently for purchases, discovers and labels.
    fn for_plan(card: &'a RecruitCard, s: &RecruitSnapshot, focus: &Focus) -> Self {
        let mut fit = Self::new(card, s);
        if focus.menagerie {
            fit.matching_race = None;
        }
        if focus.active() && !focus.matches_race("MECHANICAL") && focus.role(card) < Role::Support {
            fit.magnetic_target = false;
        }
        fit
    }
    fn new(card: &'a RecruitCard, snapshot: &RecruitSnapshot) -> Self {
        let board = &snapshot.board;
        let (copies_on_board, copies_in_hand) = card.triple_id.map_or((0, 0), |id| {
            (
                board
                    .iter()
                    .filter(|other| other.triple_id == Some(id))
                    .count(),
                snapshot
                    .hand_triples
                    .iter()
                    .filter(|&&other| other == id)
                    .count(),
            )
        });
        let matching_race = card
            .race
            .as_deref()
            .filter(|&race| race != "ALL")
            .and_then(|race| {
                let count = board
                    .iter()
                    .filter(|other| other.race.as_deref() == Some(race))
                    .count();
                (count > 0).then_some((race, count))
            });
        Self {
            copies_on_board,
            copies_in_hand,
            magnetic_target: card.combat.magnetic
                && board
                    .iter()
                    .any(|other| matches!(other.race.as_deref(), Some("MECHANICAL" | "ALL"))),
            first_taunt: card.combat.taunt
                && !board.is_empty()
                && board.iter().all(|other| !other.combat.taunt),
            matching_race,
        }
    }

    fn can_play_on_full_board(&self) -> bool {
        self.magnetic_target || self.copies_on_board + self.copies_in_hand >= 2
    }

    fn has_board_fit(&self) -> bool {
        self.copies_on_board + self.copies_in_hand > 0
            || self.matching_race.is_some_and(|(_, count)| count >= 2)
    }

    fn rate(&self, card: &RecruitCard, cost: i32) -> (f64, String) {
        let traits = card.combat;
        let stats = card.attack.zip(card.health);
        let stats_score = stats.map_or(0.0, |(attack, health)| {
            (f64::from(attack.max(0)).ln_1p() + f64::from(health.max(0)).ln_1p()) * 2.0
        });
        let combat_score = f64::from(u8::from(traits.divine_shield)) * 1.8
            + f64::from(u8::from(traits.reborn)) * 1.5
            + f64::from(u8::from(traits.venomous)) * 1.3;
        let copies = self.copies_on_board + self.copies_in_hand;
        let pair_score = match copies {
            0 => 0.0,
            1 => 2.5,
            _ => 8.0,
        };
        let race_score = self
            .matching_race
            .map_or(0.0, |(_, count)| count.min(3) as f64 * 0.55);
        let magnetic_score = if self.magnetic_target { 2.5 } else { 0.0 };
        let taunt_score = if self.first_taunt { 0.8 } else { 0.0 };
        let score =
            stats_score + combat_score + pair_score + race_score + magnetic_score + taunt_score
                - f64::from(cost) * 1.1;

        let reason = match copies {
            2.. => "Completes a triple with your two copies".into(),
            1 => "Makes a pair with your copy".into(),
            _ if self.magnetic_target => tr!(
                "На столе есть цель для магнетизма",
                "Magnetic target on board"
            )
            .into(),
            _ if self.first_taunt => tr!(
                "Первая провокация для защиты стола",
                "First Taunt to protect the board"
            )
            .into(),
            _ if traits.divine_shield => tr!(
                "Божественный щит поглотит первый удар",
                "Divine Shield absorbs the first hit"
            )
            .into(),
            _ if traits.reborn => tr!(
                "Перерождение вернёт существо в бой",
                "Reborn brings a minion back"
            )
            .into(),
            _ if traits.venomous => tr!(
                "Яд поможет убрать крупное существо",
                "Venomous helps remove a large minion"
            )
            .into(),
            _ if let Some((race, count)) = self.matching_race => {
                tf!(
                    "На столе уже есть существа той же расы: {count} ({})",
                    "Minions of this type on board: {count} ({})",
                    race_name(race)
                )
            }
            _ if stats.is_some() => tr!("Сразу усилит стол", "Immediate board upgrade").into(),
            _ => tr!("Хватает золота на покупку", "Enough gold to buy").into(),
        };
        let reason = match stats {
            Some((attack, health)) => format!("{reason} · {attack}/{health}"),
            None => reason,
        };
        (score, reason)
    }
}

fn race_name(race: &str) -> &str {
    match race {
        "BEAST" => "Beast",
        "DEMON" => "Demon",
        "DRAGON" => "Dragon",
        "ELEMENTAL" => "Elemental",
        "MECHANICAL" => "Mech",
        "MURLOC" => "Murloc",
        "NAGA" => "Naga",
        "PIRATE" => "Pirate",
        "QUILBOAR" => "Quilboar",
        "UNDEAD" => "Undead",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recruit::TavernUpgrade;

    fn minion() -> RecruitCard {
        RecruitCard {
            card_id: Some("MINION".into()),
            attack: Some(3),
            health: Some(3),
            buy_cost: Some(3),
            ..Default::default()
        }
    }

    pub(super) fn snapshot() -> RecruitSnapshot {
        RecruitSnapshot {
            turn: 4,
            tier: Some(2),
            gold: Some(7),
            effective_health: Some(35),
            upgrade: Some(TavernUpgrade { tier: 3, cost: 5 }),
            roll_cost: Some(1),
            hero_power: None,
            board: vec![minion(); 3],
            shop: vec![minion()],
            excavation_ready: false,
            actions: Default::default(),
            hand_triples: vec![],
        }
    }

    #[test]
    fn sellemental_power_requires_a_safe_legal_sale_and_exact_gap() {
        use crate::recruit::HeroPowerAction;
        let mut s = snapshot();
        s.gold = Some(1);
        s.shop.clear();
        s.board = vec![RecruitCard {
            slot: 1,
            entity_id: 9,
            card_id: Some("BGS_115".into()),
            triple_id: Some(15),
            attack: Some(5),
            health: Some(4),
            ..Default::default()
        }];
        s.actions.short_power = Some(HeroPowerAction {
            card_id: power::EMBRACE_YOUR_RAGE.into(),
            cost: Some(2),
            name: "Embrace Your Rage".into(),
        });
        let mut f = Focus::default();
        f.consider_sale(
            &s.board[0],
            false,
            Some("When you sell this, get a 3/3 Elemental."),
        );
        assert!(f.protected_effect(&s.board[0]));
        assert!(sell_for_power(&s, &f).is_none());
        s.actions.sell.push(9);
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::SellForPower { cost: 2, .. }
        ));
        for variant in 0..9 {
            let mut x = s.clone();
            match variant {
                0 => x.actions.hand_size = 10,
                1 => x.board[0].health = Some(30),
                2 => x.board[0].combat.divine_shield = true,
                3 => x.gold = Some(0),
                4 => x.actions.short_power = None,
                5 => x.actions.short_power.as_mut().unwrap().cost = None,
                6 => x.hand_triples.push(15),
                7 => x.board[0].card_id = Some("TB_BaconUps_156".into()),
                _ => x.board[0].card_id = Some("BG34_Giant_067".into()),
            }
            assert!(sell_for_power(&x, &f).is_none());
        }
        f.consider_sale(&s.board[0], true, None);
        assert!(sell_for_power(&s, &f).is_none());
    }

    fn scout_opening() -> RecruitSnapshot {
        let mut s = snapshot();
        s.turn = 1;
        s.tier = Some(1);
        s.gold = Some(0);
        s.shop.clear();
        s.board.clear();
        s.actions.freeze = true;
        s.actions.hand_size = 1;
        s.actions.playable.push(RecruitCard {
            entity_id: 336,
            slot: 1,
            card_id: Some("BG32_330".into()),
            ..Default::default()
        });
        s
    }

    #[test]
    fn flighty_scout_stays_in_hand_only_promising_a_copy_with_room() {
        let mut s = scout_opening();
        for (id, golden) in [("BG32_330", false), ("BG32_330_G", true)] {
            s.actions.playable[0].card_id = Some(id.into());
            assert!(
                matches!(recommend(&s, None), PurchaseHint::KeepInHand { card, reason }
                if card.slot == 1 && reason.contains("удвоенными") == golden)
            );
        }
        s.board = vec![minion(); BOARD_CAPACITY];
        assert!(matches!(recommend(&s, None), PurchaseHint::Stop));
        s.board.clear();
        s.actions.hand_size = 10;
        assert!(matches!(recommend(&s, None), PurchaseHint::HandFull));
    }

    #[test]
    fn flighty_scout_does_not_block_another_play_or_purchase() {
        let mut s = scout_opening();
        s.actions.playable.push(RecruitCard {
            entity_id: 337,
            slot: 2,
            ..minion()
        });
        s.actions.hand_size = 2;
        assert!(matches!(recommend(&s, None), PurchaseHint::Play(c) if c.slot == 2));
        s.actions.playable.pop();
        s.actions.hand_size = 1;
        s.gold = Some(3);
        s.shop.push(RecruitCard {
            entity_id: 338,
            slot: 1,
            ..minion()
        });
        let hint = recommend(&s, None);
        assert!(matches!(hint, PurchaseHint::Buy { .. }));
        assert!(
            matches!(follow_up(&s, &hint, &Focus::default(), None, None),
            Some(PurchaseHint::KeepInHand { card, .. }) if card.entity_id == 336)
        );
    }

    #[test]
    fn feathermane_needs_a_friendly_beast_to_summon_itself() {
        let mut s = scout_opening();
        s.actions.playable[0].card_id = Some("BG27_014".into());
        assert!(matches!(recommend(&s, None), PurchaseHint::Play(_)));
        s.board.push(RecruitCard {
            race: Some("BEAST".into()),
            ..minion()
        });
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::KeepInHand { .. }
        ));
    }

    #[test]
    fn turn_spends_each_offer_once_and_stops_at_unknown_results() {
        use PurchaseHint::*;
        let mut s = snapshot();
        s.gold = Some(9);
        s.upgrade = None;
        s.shop = (1..=4)
            .map(|id| RecruitCard {
                entity_id: id,
                slot: id,
                ..minion()
            })
            .collect();
        let initial = s.clone();
        let steps = continuations(&s, &recommend(&s, None), &Focus::default(), None, None);
        assert!(
            matches!(&steps[..], [Buy{card:a,gold_left:3,..},Buy{card:b,gold_left:0,..}] if a.entity_id==2 && b.entity_id==3)
        );
        assert_eq!(s, initial);
        s.actions.hand_size = 9;
        assert!(continuations(&s, &recommend(&s, None), &Focus::default(), None, None).is_empty());
        s.actions.hand_size = 0;
        s.shop[0].triple_id = Some(70);
        s.hand_triples = vec![70, 70];
        assert!(continuations(&s, &recommend(&s, None), &Focus::default(), None, None).is_empty());
        assert!(
            continuations(
                &s,
                &Roll {
                    cost: 1,
                    gold_left: 8,
                    reason: ""
                },
                &Focus::default(),
                None,
                None
            )
            .is_empty()
        );
    }

    #[test]
    fn turn_retains_only_unspent_coins_and_deterministic_spells() {
        let mut s = snapshot();
        s.upgrade = None;
        s.gold = Some(1);
        s.actions.playable = (1..=2)
            .map(|id| RecruitCard {
                card_id: Some("BG28_810".into()),
                entity_id: 100 + id,
                slot: id,
                spell: true,
                ..Default::default()
            })
            .collect();
        s.actions.hand_size = 2;
        s.shop = (1..=2)
            .map(|id| RecruitCard {
                entity_id: id,
                slot: id,
                short_cost: Some(3),
                buy_cost: None,
                triple_id: Some(id),
                ..minion()
            })
            .collect();
        s.hand_triples = vec![1, 2];
        let first = recommend(&s, None);
        assert!(matches!(first, PurchaseHint::Coins { coins: 2, .. }));
        assert!(continuations(&s, &first, &Focus::default(), None, None).is_empty());
        s.actions = Default::default();
        s.hand_triples.clear();
        s.gold = Some(5);
        s.shop[0] = RecruitCard {
            entity_id: 1,
            card_id: Some("BG28_814".into()),
            buy_cost: Some(2),
            spell: true,
            ..Default::default()
        };
        s.shop[1] = RecruitCard {
            entity_id: 2,
            ..minion()
        };
        let spell = PurchaseHint::BuySpell {
            card: &s.shop[0],
            cost: 2,
            gold_left: 3,
            reason: String::new(),
        };
        assert!(matches!(
            continuations(&s, &spell, &Focus::default(), None, None).first(),
            Some(PurchaseHint::Buy { gold_left: 0, .. })
        ));
        s.shop[0].card_id = Some("BG28_512".into());
        let random = PurchaseHint::BuySpell {
            card: &s.shop[0],
            cost: 2,
            gold_left: 3,
            reason: String::new(),
        };
        assert!(continuations(&s, &random, &Focus::default(), None, None).is_empty());
    }

    #[test]
    fn sales_protect_pins_pairs_and_recurring_effects() {
        let mut s = snapshot();
        s.board = vec![RecruitCard {
            card_id: Some("SPENT".into()),
            entity_id: 1,
            slot: 1,
            triple_id: Some(10),
            tavern_tier: Some(4),
            ..minion()
        }];
        s.actions.sell = vec![1];
        let candidate = |pin, text| {
            let mut f = Focus::default();
            f.consider_sale(&s.board[0], pin, text);
            sale_candidate(&s, &s.shop[0], &f).is_some()
        };
        assert!(!candidate(false, None));
        assert!(!candidate(true, Some("Battlecry: Draw.")));
        assert!(!candidate(
            false,
            Some("At the end of your turn, gain gold.")
        ));
        assert!(candidate(false, Some("Battlecry: Draw.")));
        s.hand_triples.push(10);
        let mut f = Focus::default();
        f.consider_sale(&s.board[0], false, Some("Battlecry: Draw."));
        assert!(sale_candidate(&s, &s.shop[0], &f).is_none());
    }

    #[test]
    fn wallet_only_uses_playable_distinct_coins_for_a_real_gap() {
        let mut s = snapshot();
        s.gold = Some(2);
        s.upgrade = None;
        s.shop[0].short_cost = s.shop[0].buy_cost.take();
        let coin = RecruitCard {
            entity_id: 22,
            slot: 1,
            spell: true,
            card_id: Some("BG28_810".into()),
            ..Default::default()
        };
        s.actions.playable = vec![coin.clone(), coin];
        assert!(!matches!(
            recommend(&s, None),
            PurchaseHint::Coins { .. } | PurchaseHint::Play(_)
        ));
        s.shop[0].triple_id = Some(5);
        s.board[0].triple_id = Some(5);
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Coins {
                coins: 1,
                bounties: 0,
                cost: 3,
                left: 0,
                ..
            }
        ));
        s.gold = Some(1);
        assert!(!matches!(recommend(&s, None), PurchaseHint::Coins { .. }));
        s.actions.playable[1].entity_id = 23;
        s.actions.playable[1].card_id = Some("BG33_815".into());
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Coins {
                coins: 0,
                bounties: 1,
                left: 0,
                ..
            }
        ));
        s.shop[0].short_cost = None;
        assert!(!matches!(recommend(&s, None), PurchaseHint::Coins { .. }));
    }

    #[test]
    fn projected_steps_use_remaining_gold_and_protect_pairs() {
        let mut s = snapshot();
        s.upgrade = None;
        s.gold = Some(6);
        s.shop[0].entity_id = 100;
        s.shop[0].triple_id = Some(42);
        s.shop.push(RecruitCard {
            entity_id: 101,
            triple_id: Some(42),
            ..minion()
        });
        let first = recommend(&s, None);
        let then = |s: &RecruitSnapshot| matches!(follow_up(s,&recommend(s,None),&Default::default(),None,None),Some(PurchaseHint::Buy{card,gold_left:0,..}) if card.entity_id==101);
        assert!(matches!(first,PurchaseHint::Buy{card,..} if card.entity_id==100));
        assert!(then(&s));
        s.gold = Some(5);
        assert!(!then(&s));
        s.actions.freeze = true;
        s.hand_triples.push(42);
        let second = follow_up(&s, &recommend(&s, None), &Default::default(), None, None);
        assert!(matches!(second, Some(PurchaseHint::Freeze(_))));
        s.board[0] = RecruitCard {
            slot: 1,
            entity_id: 1,
            card_id: Some("Token".into()),
            triple_id: Some(11),
            tavern_tier: Some(1),
            ..minion()
        };
        s.actions.sell.push(1);
        assert!(matches!(
            follow_up(&s, &recommend(&s, None), &Default::default(), None, None),
            Some(PurchaseHint::SellFor { left: 0, .. })
        ));
        s.hand_triples.push(11);
        assert!(matches!(
            follow_up(&s, &recommend(&s, None), &Default::default(), None, None),
            Some(PurchaseHint::Freeze(_))
        ));
        s.actions.threatened = true;
        s.upgrade = Some(TavernUpgrade { tier: 3, cost: 5 });
        assert_eq!(level_reason(&s, 0, None), None);
    }

    #[test]
    fn excavation_requires_a_safe_exact_gap_and_a_legal_target() {
        let mut s = snapshot();
        s.gold = Some(2);
        s.shop[0].buy_cost = None;
        s.shop[0].short_cost = Some(3);
        s.shop.push(RecruitCard {
            entity_id: 9,
            slot: 4,
            spell: true,
            card_id: Some(crate::recruit::EXCAVATION.into()),
            health_cost: Some(3),
            ..Default::default()
        });
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Excavate {
                spell: Some((_, 3)),
                cost: 3,
                ..
            }
        ));
        for hp in [None, Some(2), Some(3)] {
            s.effective_health = hp;
            assert!(matches!(
                recommend(&s, None),
                PurchaseHint::Roll {
                    cost: 1,
                    gold_left: 1,
                    ..
                }
            ));
        }
        s.effective_health = Some(25);
        s.gold = Some(1);
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::NoAffordableMinion
        ));
        s.gold = Some(2);
        s.shop[0].short_cost = None;
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Roll {
                cost: 1,
                gold_left: 1,
                ..
            }
        ));
        s.shop[0].short_cost = Some(3);
        s.shop[1].health_cost = None;
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Roll {
                cost: 1,
                gold_left: 1,
                ..
            }
        ));
        s.excavation_ready = true;
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Excavate { spell: None, .. }
        ));
        s.gold = Some(3);
        s.shop[0].buy_cost = Some(3);
        assert!(matches!(recommend(&s, None), PurchaseHint::Buy { .. }));
    }
    #[test]
    fn alternative_uses_the_same_budget_and_a_different_entity() {
        let mut s = snapshot();
        s.gold = Some(3);
        s.roll_cost = None;
        s.board.clear();
        s.shop[0].entity_id = 11;
        s.shop.push(RecruitCard {
            entity_id: 22,
            ..minion()
        });
        let primary = recommend(&s, None);
        let Some(PurchaseHint::Buy {
            card: other,
            gold_left: 0,
            ..
        }) = alternative(&s, None, None, &Focus::default(), &primary)
        else {
            panic!("expected another minion")
        };
        assert!(
            matches!(primary, PurchaseHint::Buy {card, ..} if card.entity_id != other.entity_id)
        );
        s.shop[1].buy_cost = Some(4);
        assert!(alternative(&s, None, None, &Focus::default(), &recommend(&s, None)).is_none());
        s.gold = None;
        assert!(alternative(&s, None, None, &Focus::default(), &recommend(&s, None)).is_none());
    }

    #[test]
    fn levels_only_when_affordable_and_board_and_health_support_it() {
        let mut state = snapshot();
        assert!(matches!(
            recommend(&state, None),
            PurchaseHint::Upgrade {
                tier: 3,
                cost: 5,
                gold_left: 2,
                ..
            }
        ));
        state.effective_health = Some(8);
        assert!(matches!(recommend(&state, None), PurchaseHint::Buy { .. }));
        state.effective_health = Some(35);
        state.board.truncate(1);
        assert!(matches!(recommend(&state, None), PurchaseHint::Buy { .. }));
        state = snapshot();
        state.gold = Some(4);
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::Upgrade { .. }
        ));
        state = snapshot();
        state.shop[0].triple_id = Some(42);
        state.hand_triples = vec![42, 42];
        assert!(
            matches!(recommend(&state, None), PurchaseHint::Buy { reason, .. } if reason.contains("triple"))
        );
    }

    #[test]
    fn rolls_only_with_confirmed_cost_and_budget_for_the_next_shop() {
        let mut state = snapshot();
        state.shop.clear();
        state.upgrade = None;
        assert!(matches!(
            recommend(&state, None),
            PurchaseHint::Roll {
                cost: 1,
                gold_left: 6,
                ..
            }
        ));
        state.gold = Some(1);
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::Roll { .. }
        ));
        state.roll_cost = Some(0);
        assert!(matches!(
            recommend(&state, None),
            PurchaseHint::Roll {
                cost: 0,
                gold_left: 1,
                ..
            }
        ));
        state.roll_cost = None;
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::Roll { .. }
        ));
    }

    #[test]
    fn two_gold_prefers_echoing_roar_then_offers_a_one_gold_refresh() {
        let mut s = snapshot();
        s.gold = Some(2);
        s.board[1].slot = 2;
        s.board[1].combat.divine_shield = true;
        s.shop[0].triple_id = Some(12);
        s.board[0].triple_id = Some(12);
        s.shop.push(RecruitCard {
            slot: 5,
            entity_id: 5,
            spell: true,
            buy_cost: Some(2),
            card_id: Some("BG28_814".into()),
            ..Default::default()
        });
        let primary = recommend(&s, None);
        assert!(
            matches!(&primary,PurchaseHint::BuySpell{card,cost:2,gold_left:0,reason} if card.slot==5 && reason.contains("№2"))
        );
        assert!(
            matches!(alternative(&s,None,None,&Focus::default(),&primary),Some(PurchaseHint::Roll{cost:1,gold_left:1,reason}) if reason.contains("пара"))
        );
        s.shop[1].buy_cost = None;
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::Roll {
                cost: 1,
                gold_left: 1,
                ..
            }
        ));
        s.board[1].triple_id = Some(12);
        assert!(!matches!(recommend(&s, None), PurchaseHint::Roll { .. }));
        s.board.clear();
        s.shop[1].buy_cost = Some(2);
        assert!(matches!(recommend(&s, None), PurchaseHint::Roll { .. }));
        s.roll_cost = None;
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::NoAffordableMinion
        ));
        s.roll_cost = Some(2);
        assert!(matches!(
            recommend(&s, None),
            PurchaseHint::NoAffordableMinion
        ));
    }

    #[test]
    fn recommends_known_spells_with_targets_and_never_assumes_unknown_effects() {
        let mut state = snapshot();
        state.upgrade = None;
        state.gold = Some(1);
        state.shop = vec![RecruitCard {
            card_id: Some("BG28_897".into()),
            spell: true,
            buy_cost: Some(1),
            ..Default::default()
        }];
        assert!(matches!(
            recommend(&state, None),
            PurchaseHint::BuySpell {
                cost: 1,
                gold_left: 0,
                ..
            }
        ));
        state.board.clear();
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::BuySpell { .. }
        ));
        state.shop[0].card_id = Some("UNKNOWN".into());
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::BuySpell { .. }
        ));
        state.shop[0].card_id = Some("BG28_810".into());
        state.shop[0].buy_cost = Some(0);
        assert!(matches!(
            recommend(&state, None),
            PurchaseHint::BuySpell {
                cost: 0,
                gold_left: 1,
                ..
            }
        ));
        state.shop[0].buy_cost = None;
        assert!(!matches!(
            recommend(&state, None),
            PurchaseHint::BuySpell { .. }
        ));
    }
}
