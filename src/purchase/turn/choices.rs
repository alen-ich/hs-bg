use super::{Advice, BoardFit, PurchaseHint, RecruitSnapshot, Role, choose, finalize, target};
use crate::purchase::{
    level_hint, minion_price, power, power_cost, rate_spell, roll_hint, with_sale,
};
use PurchaseHint::*;

// Persist decisions between frames without borrowing a snapshot or storing slot numbers.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    #[default]
    Policy,
    Card(u32),
    Income(super::IncomeSource, u32, i32),
    Level,
    Roll,
    Power,
}

impl Pick {
    pub(super) fn of(h: &PurchaseHint<'_>) -> Self {
        match h {
            Upgrade { .. } => Self::Level,
            Roll { .. } => Self::Roll,
            HeroPower { .. } | SellForPower { .. } => Self::Power,
            _ => target(h)
                .filter(|id| *id != 0)
                .map(Self::Card)
                .unwrap_or_default(),
        }
    }
}

pub(super) type Candidate<'s> = (Pick, PurchaseHint<'s>, f64);

impl Advice<'_> {
    pub(super) fn pick<'s>(self, s: &'s RecruitSnapshot, pick: Pick) -> PurchaseHint<'s> {
        let hint = match pick {
            Pick::Policy => None,
            Pick::Income(..) => self
                .income(s)
                .into_iter()
                .find(|(p, _, _)| *p == pick)
                .map(|(_, h, _)| h),
            Pick::Card(id) => {
                let mut selected = None;
                choose(s, self.meta, self.hero, self.focus, None, |h, _| {
                    if target(h) == Some(id) {
                        selected = Some(h.clone());
                    }
                });
                selected.map(|h| with_sale(h, s, self.focus))
            }
            Pick::Level => level_hint(s, self.hero),
            Pick::Roll => self.roll(s),
            Pick::Power => self
                .activation(s)
                .map(|(h, _)| h)
                .or_else(|| power::sell_for_power(s, self.focus)),
        };
        hint.unwrap_or_else(|| self.usual(s))
    }

    fn roll<'s>(self, s: &'s RecruitSnapshot) -> Option<PurchaseHint<'s>> {
        let gold = s.gold?;
        let no_buy = !s
            .shop
            .iter()
            .any(|c| !c.spell && c.buy_cost.is_some_and(|p| (0..=gold).contains(&p)));
        // A cheap search must not discard an affordable second copy.
        if s.shop.iter().any(|card| {
            let fit = BoardFit::new(card, s);
            !card.spell
                && card.buy_cost.is_some_and(|cost| (0..=gold).contains(&cost))
                && fit.copies_on_board + fit.copies_in_hand > 0
        }) {
            return None;
        }
        roll_hint(
            s,
            self.focus,
            no_buy,
            s.board.len() >= super::super::BOARD_CAPACITY,
        )
    }

    pub fn rates_power(self, s: &RecruitSnapshot) -> bool {
        self.activation(s).is_some()
    }

    // Price alone says nothing about whether a power helps this hero.
    pub(super) fn activation<'s>(self, s: &'s RecruitSnapshot) -> Option<(PurchaseHint<'s>, f64)> {
        if let Some(hint) = power::bloodbound(s) {
            return Some((hint, 2.0));
        }
        let p = s.hero_power.as_ref()?;
        let cost = power_cost(s, self.hero)?;
        let gold_left = s.gold? - cost;
        let (reason, value) = if p.card_id == power::EMBRACE_YOUR_RAGE {
            (
                tr!(
                    "Оставь место на столе для призыва в начале боя",
                    "Leave room for a start-of-combat summon"
                )
                .to_string(),
                3.5 + 0.6 * f64::from(s.tier.unwrap_or(1)),
            )
        } else if s.actions.power_funded_by_sale {
            (
                tr!(
                    "После продажи хватает золота на силу героя",
                    "Enough gold for Hero Power after sale"
                )
                .into(),
                5.0,
            )
        } else if p.card_id == "BG32_HERO_001p"
            && s.turn <= 3
            && s.effective_health.is_some_and(|hp| hp >= 20)
            && !s.actions.threatened
        {
            (
                tr!(
                    "Рано увеличит запас золота Кенария",
                    "Increases Cenarius’s gold early"
                )
                .into(),
                7.0,
            )
        } else {
            let hero = self.hero.filter(|h| h.original_power(&p.card_id))?;
            let point = hero.detail?.power(s.turn, s.tier?)?;
            if point.invoked_rate < 60.0 {
                return None;
            }
            // Usage is a weak prior, not a win rate. Discount costly actions
            // which crowd out a minion and lack strong evidence.
            let value = 2.0 + (point.invoked_rate - 60.) / 10.;
            (point.usage_label(), value)
        };
        let net = value - 0.65 * f64::from(cost);
        Some((
            HeroPower {
                name: &p.name,
                cost,
                gold_left,
                reason,
            },
            net.max(0.1),
        ))
    }

    pub(super) fn candidates<'s>(self, s: &'s RecruitSnapshot, root: bool) -> Vec<Candidate<'s>> {
        let mut offers = Vec::new();
        let base = choose(s, self.meta, self.hero, self.focus, None, |h, v| {
            offers.push((h.clone(), v))
        });
        let usual = finalize(s, self.focus, base);
        let policy = Pick::of(&usual);
        let raw = offers
            .iter()
            .find(|(h, _)| target(h) == target(&usual))
            .map_or(0., |(_, v)| *v);
        let locked = match &usual {
            Buy {
                card, needs_slot, ..
            } => {
                let fit = BoardFit::new(card, s);
                *needs_slot
                    || fit.copies_in_hand + fit.copies_on_board >= 2
                    || self.focus.role(card) >= Role::Core
                    || fit.magnetic_target
            }
            BuySpell { card, cost, .. } => {
                rate_spell(card, *cost, s, self.focus).is_some_and(|r| r.priority)
            }
            SellFor { triple, target, .. } => *triple || self.focus.role(target) >= Role::Core,
            Upgrade { cost, .. } => *cost == 0,
            HeroPower { .. } => s.actions.power_funded_by_sale,
            NoAffordableMinion | BoardFull | Stop | Roll { .. } | SellForPower { .. } => false,
            _ => true,
        };
        if locked || s.gold.is_none() || s.actions.hand_size >= 10 {
            let value = match &usual {
                Buy {
                    needs_slot: true, ..
                } => 0.,
                Upgrade { .. } => 6.,
                HeroPower { .. } => 5.,
                _ => raw,
            };
            let mut choices =
                if matches!(&usual, Play(_) | HandFull | Freeze(_) | KeepInHand { .. }) {
                    self.income(s)
                } else {
                    Vec::new()
                };
            choices.push((Pick::Policy, usual, value));
            return choices;
        }

        let filling = s.board.len() < (s.turn as usize).min(4);
        let has_minion = offers.iter().any(|(h, _)| {
            matches!(
                h,
                Buy {
                    needs_slot: false,
                    ..
                }
            )
        });
        let mut choices = Vec::new();
        for (offer, mut value) in offers {
            let pick = Pick::of(&offer);
            if pick == Pick::Policy {
                continue;
            }
            match &offer {
                Buy {
                    needs_slot: false, ..
                } if filling => value = value.max(2.6),
                Buy { .. } => {}
                BuySpell { card, cost, .. } => {
                    if filling
                        && has_minion
                        && !rate_spell(card, *cost, s, self.focus).is_some_and(|r| r.adds_minion)
                    {
                        continue;
                    }
                }
                _ => continue,
            }
            let hint = with_sale(offer, s, self.focus);
            if matches!(
                hint,
                Buy {
                    needs_slot: true,
                    ..
                }
            ) {
                continue;
            }
            choices.push((pick, hint, value));
        }

        if let Some(h @ Upgrade { cost, .. }) = level_hint(s, self.hero) {
            let curve = self
                .hero
                .and_then(|h| h.curve(s.turn))
                .is_some_and(|p| p.pct_at_tier >= 60. && Some(p.recommended_tavern_tier) > s.tier);
            let value = 6.0 + (5. - f64::from(cost)) * 0.35 + if curve { 1.0 } else { 0. }
                - if s.actions.threatened { 2.0 } else { 0. };
            choices.push((Pick::Level, h, value));
        }
        if let Some(
            h @ Roll {
                cost, gold_left, ..
            },
        ) = self.roll(s)
        {
            // A refresh only buys a chance. Do not assign a fictitious
            // purchase to the unknown shop or value a stranded roll highly.
            let value = if gold_left < minion_price(s) {
                if cost == 0 { 1.0 } else { 0.6 }
            } else if filling && has_minion {
                0.5
            } else {
                let search = if self.focus.established { 0.7 } else { 0. };
                let risk = if s.actions.threatened { 1.0 } else { 0. };
                (3.1 + search - risk - 0.6 * f64::from(cost)).max(0.1)
            };
            choices.push((Pick::Roll, h, value));
        }
        if let Some((h, v)) = self.activation(s) {
            choices.push((Pick::Power, h, v));
        } else if (root
            || s.actions.power_targets != crate::recruit::PowerTargets::Unknown
            || s.actions
                .short_power
                .as_ref()
                .is_some_and(|p| p.card_id == power::EMBRACE_YOUR_RAGE))
            && let Some(
                h @ SellForPower {
                    sell,
                    second,
                    cost,
                    left,
                    ..
                },
            ) = power::sell_for_power(s, self.focus)
        {
            let mut value = if second.is_some() { 1.6 } else { 2.3 };
            // Keep the same power valuation when the planned play has
            // reached the board and the game confirms the sale option.
            if second.is_none() && crate::purchase::sale::token(sell).is_some() {
                let mut funded = s.clone();
                funded.board.retain(|c| c.entity_id != sell.entity_id);
                super::economy::refresh(&mut funded, cost + left);
                if let Some((_, score)) = self.activation(&funded) {
                    value = score;
                }
            }
            let total = crate::strength::total(&s.board).unwrap_or_default().max(1.);
            for c in std::iter::once(sell).chain(second) {
                if let Ok(sale) = crate::purchase::sale::assess(s, c, self.focus) {
                    if let Some(token) = sale.token {
                        value += (token.strength() * 0.55).min(1.4);
                    }
                    value -= (sale.cost(self.focus) / total * 3.).clamp(-0.3, 1.0);
                }
            }
            let value = value.max(0.1);
            choices.push((Pick::Power, h, value));
        }
        // Stable tie-break for equal totals preserves the immediate recommendation.
        if let Some(i) = choices.iter().position(|(p, _, _)| *p == policy) {
            choices[..=i].rotate_right(1);
        } else if choices.is_empty() {
            choices.push((Pick::Policy, usual, raw));
        }
        choices.extend(self.income(s));
        choices
    }
}
