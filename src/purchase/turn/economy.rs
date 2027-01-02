use super::{
    Advice, Pick, PurchaseHint, RecruitCard, RecruitSnapshot, choices::Candidate, currency,
};
use crate::purchase::{BOARD_CAPACITY, IncomeSource, power, sale};
use crate::recruit::{EXCAVATION, PowerTargets};
use IncomeSource::*;
use PurchaseHint::*;

// An immediate play and sale is different from selling a minion already on
// the board. The latter must always be backed by a real SELL option.
fn cycle_gain(c: &RecruitCard) -> Option<i32> {
    if c.spell || c.entity_id == 0 || c.slot == 0 || c.triple_id.is_none() || sale::proceeds(c) <= 0
    {
        return None;
    }
    let coin = match c.card_id.as_deref()? {
        "BG34_230" | "BG23_002" => 1,
        "BGS_049" => 0,
        "BG24_018" | "BG25_033" | "BG31_357" if c.sell_value? > 1 => 0,
        _ if sale::token(c).is_some() => 0,
        _ => return None,
    };
    sale::proceeds(c).checked_add(coin)
}

fn can_cycle(s: &RecruitSnapshot, c: &RecruitCard, advice: Advice<'_>) -> bool {
    let Some(id) = c.triple_id else { return false };
    let extra = sale::token(c).map_or(0, sale::Token::summons);
    s.board.len() + extra < BOARD_CAPACITY
        && (1..=10).contains(&s.actions.hand_size)
        && !s.actions.threatened
        && !advice.focus.reserved(c)
        && !advice.focus.counters_enemy(c)
        && !s.board.iter().any(|b| b.triple_id == Some(id))
        && s.hand_triples.iter().filter(|&&v| v == id).count() <= 1
        && c.combat == Default::default()
        && crate::strength::stats(c).is_some_and(|(a, h)| i64::from(a) + i64::from(h) <= 10)
}

// Only immediate, deterministic effects. A collector and its generated coins
// are one play step, so a generated card never needs an invented entity ID.
pub(super) fn hand_gain(card: &RecruitCard) -> i32 {
    match (card.spell, card.card_id.as_deref()) {
        (false, Some("BG23_002")) | (true, Some(EXCAVATION)) => 1,
        (false, Some("BG23_002_G")) => 2,
        (true, Some("BG36_303")) => 2,
        (true, Some("BG34_Treasure_932")) => 4,
        (true, Some("BGS_Treasures_025")) => 12,
        _ => currency(card),
    }
}

pub(super) fn remove_sale(s: &mut RecruitSnapshot, c: &RecruitCard, use_coin: bool) -> Option<()> {
    if !s.actions.sell.contains(&c.entity_id) {
        return None;
    }
    let index = s.board.iter().position(|x| x.entity_id == c.entity_id)?;
    s.board.remove(index);
    // A second sale needs fresh options and a new board valuation.
    s.actions.sell.clear();
    let minted = c.card_id.as_deref() == Some("BG34_230");
    if minted || sale::returned(c).is_some() {
        if s.actions.hand_size >= 10 {
            return None;
        }
        if !minted || !use_coin {
            s.actions.hand_size += 1;
        }
    }
    Some(())
}

pub(super) fn collect(
    s: &mut RecruitSnapshot,
    card: &RecruitCard,
    source: IncomeSource,
    gain: i32,
) -> Option<()> {
    match source {
        Hand | PlaySell => {
            let id = card.entity_id;
            if !s.actions.playable.iter().any(|c| c.entity_id == id) {
                return None;
            }
            s.actions.playable.retain(|c| c.entity_id != id);
            s.actions.hand_size = s.actions.hand_size.checked_sub(1)?;
            if card.card_id.as_deref() == Some(EXCAVATION) {
                s.excavation_ready = false;
            }
            if !card.spell {
                if s.board.len() >= BOARD_CAPACITY
                    || s.actions.hand_size + hand_gain(card) as usize > 10
                {
                    return None;
                }
                if let Some(i) = s
                    .hand_triples
                    .iter()
                    .position(|&v| Some(v) == card.triple_id)
                {
                    s.hand_triples.remove(i);
                }
                if source == PlaySell {
                    if cycle_gain(card)? != gain {
                        return None;
                    }
                    // Reserve the returned card until the actual hand update.
                    s.actions.hand_size += usize::from(sale::returned(card).is_some());
                } else {
                    // An unused generated coin occupies a slot until the next real options frame.
                    s.actions.hand_size += usize::try_from(hand_gain(card) - gain).ok()?;
                    s.board.push(card.clone());
                }
            }
        }
        Sale => remove_sale(s, card, gain > sale::proceeds(card))?,
        Health(hp) => {
            if s.actions.hand_size >= 10 || s.effective_health? <= hp {
                return None;
            }
            s.effective_health = Some(s.effective_health? - hp);
            let index = s.shop.iter().position(|c| c.entity_id == card.entity_id)?;
            s.shop.remove(index);
        }
    }
    Some(())
}

pub(super) fn health_price(hp: i32) -> f64 {
    0.3 * f64::from(hp)
}

impl Advice<'_> {
    pub(super) fn cycle<'s>(
        self,
        s: &RecruitSnapshot,
        card: &'s RecruitCard,
    ) -> Option<Candidate<'s>> {
        let gain = cycle_gain(card)?;
        let gold = s.gold?;
        let left = gold.checked_add(gain)?;
        // Don't sell a Collector when playing its Coin alone covers the gap.
        let without_sale = gold.checked_add(hand_gain(card))?;
        let needed = [
            s.actions.short_power.as_ref().and_then(|p| p.cost),
            s.actions.short_upgrade.or(s.upgrade).map(|u| u.cost),
        ]
        .into_iter()
        .chain(s.shop.iter().map(|c| c.short_cost))
        .flatten()
        .any(|price| price > without_sale && price <= left);
        if !needed || !can_cycle(s, card, self) {
            return None;
        }
        let penalty = if sale::token(card).is_some() {
            0.15
        } else {
            1.0
        };
        Some((
            Pick::Income(PlaySell, card.entity_id, gain),
            Income {
                card,
                source: PlaySell,
                gain,
                left,
            },
            -penalty,
        ))
    }

    pub(super) fn income<'s>(self, s: &'s RecruitSnapshot) -> Vec<Candidate<'s>> {
        let mut out = Vec::new();
        let Some(gold) = s.gold.filter(|&g| g >= 0) else {
            return out;
        };
        let short = |p: Option<i32>| p.is_some_and(|v| v > gold);
        let purchase = s.shop.iter().any(|c| short(c.short_cost));
        let level = short(s.actions.short_upgrade.or(s.upgrade).map(|u| u.cost));
        let ability = short(
            s.actions
                .short_power
                .as_ref()
                .or(s.hero_power.as_ref())
                .and_then(|p| p.cost),
        );
        if !(purchase || level || ability) {
            return out;
        }

        out.extend(s.actions.playable.iter().filter_map(|c| self.cycle(s, c)));
        let mut add = |card: &'s RecruitCard, source, gain, penalty: f64| {
            if card.entity_id != 0
                && let Some(left) = gold.checked_add(gain)
            {
                out.push((
                    Pick::Income(source, card.entity_id, gain),
                    Income {
                        card,
                        source,
                        gain,
                        left,
                    },
                    -penalty,
                ));
            }
        };
        let mut seen = std::collections::BTreeSet::new();
        for c in &s.actions.playable {
            let gain = hand_gain(c);
            if gain > 0
                && c.entity_id != 0
                && c.slot > 0
                && s.actions.hand_size > 0
                && (c.spell
                    || (s.board.len() < BOARD_CAPACITY
                        && s.actions.hand_size - 1 + gain as usize <= 10))
                && seen.insert((c.spell, gain, c.card_id.as_deref()))
            {
                if !c.spell && gain == 2 {
                    add(c, Hand, 1, 0.08);
                }
                add(c, Hand, gain, 0.08 * f64::from(gain));
            }
        }
        if s.actions.hand_size >= 10 {
            return out;
        }
        if !s.excavation_ready
            && !s.actions.threatened
            && let Some((card, hp)) = s
                .shop
                .iter()
                .filter_map(|c| {
                    let hp = c.health_cost?;
                    (c.spell
                        && c.card_id.as_deref() == Some(EXCAVATION)
                        && hp >= 0
                        && s.effective_health? > hp)
                        .then_some((c, hp))
                })
                .min_by_key(|(_, hp)| *hp)
        {
            add(card, Health(hp), 1, health_price(hp));
        }
        // Ordinary direct sales for a power retain the dedicated target and risk checks.
        if s.board.len() >= 3
            && (purchase
                || level
                || ability
                    && (!seen.is_empty()
                        || s.board
                            .iter()
                            .any(|c| c.card_id.as_deref() == Some("BG34_230"))))
            && !s.actions.sell.is_empty()
            && s.roll_cost != Some(0)
            && let Some(total) = crate::strength::total(&s.board).filter(|t| *t > 0.)
        {
            let mut cheapest = std::collections::BTreeMap::new();
            for c in &s.board {
                let Ok(v) = sale::assess(s, c, self.focus) else {
                    continue;
                };
                let Some(loss) = crate::strength::power(c) else {
                    continue;
                };
                if loss > total * if s.actions.threatened { 0.12 } else { 0.20 } || v.growth > 0 {
                    continue;
                }
                let gain = v
                    .gold
                    .saturating_add(i32::from(c.card_id.as_deref() == Some("BG34_230")));
                let price = v.cost(self.focus);
                let entry = cheapest.entry(gain).or_insert((c, price));
                if price < entry.1 {
                    *entry = (c, price);
                }
            }
            for (gain, (card, price)) in cheapest {
                let penalty = 1.5 + 5.0 * price.max(0.) / total;
                if gain > sale::proceeds(card) {
                    add(card, Sale, gain - 1, penalty);
                    add(card, Sale, gain, penalty + 0.08);
                } else {
                    add(card, Sale, gain, penalty);
                }
            }
        }
        out
    }
}

pub(super) fn refresh(s: &mut RecruitSnapshot, left: i32) {
    let prior = s.gold.replace(left).unwrap_or(left);
    for c in &mut s.shop {
        if c.buy_cost.is_some_and(|p| p > left) {
            c.short_cost = c.buy_cost.take();
        } else if c.buy_cost.is_none() && c.short_cost.is_some_and(|p| prior < p && p <= left) {
            c.buy_cost = c.short_cost.take();
        }
    }
    if s.actions.short_upgrade.is_some_and(|u| u.cost <= left) {
        s.upgrade = s.actions.short_upgrade.take();
    }
    // A purchase can put a previously available power just out of reach.
    // Keep the observed price and targets for a possible sale in the next step.
    if s.hero_power
        .as_ref()
        .and_then(|p| p.cost)
        .is_some_and(|v| v > left && v <= prior)
    {
        s.actions.short_power = s.hero_power.take();
        s.actions.power_funded_by_sale = false;
    }
    if let Some(p) = &s.actions.short_power
        && p.cost.is_some_and(|v| v <= left)
        && (p.card_id == power::EMBRACE_YOUR_RAGE
            || s.actions.power_targets != PowerTargets::Unknown)
    {
        s.hero_power = s.actions.short_power.take();
    }
    if let PowerTargets::Required(ids) = &s.actions.power_targets
        && !s
            .shop
            .iter()
            .chain(&s.board)
            .any(|c| ids.contains(&c.entity_id))
    {
        s.hero_power = None;
        s.actions.short_power = None;
    }
}
