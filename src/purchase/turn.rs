use super::{
    BoardFit, Focus, HeroContext, MinionMeta, PurchaseHint, RecruitCard, RecruitSnapshot, Role,
    choose, currency, finalize, recommend_action,
};
use PurchaseHint::*;

mod economy;
use super::IncomeSource;

// Project known income and purchases only. Random rewards end the line.
fn advance(
    root: &RecruitSnapshot,
    s: &mut RecruitSnapshot,
    action: &PurchaseHint<'_>,
) -> Option<()> {
    let gold = s.gold?;
    let (item, left) = match *action {
        // Bloodbound's first use gives two Gems and refreshes the button.
        // Only project a repeat that fits without playing any generated cards.
        HeroPower {
            cost: 1, gold_left, ..
        } if s.hero_power.as_ref()?.card_id == super::power::BLOODBOUND
            && s.actions.power_uses == 0
            && gold_left >= 1
            && super::power::hand_fits(super::power::BLOODBOUND, s.actions.hand_size + 2) =>
        {
            s.actions.hand_size += 2;
            s.actions.power_uses += 1;
            s.actions.power_funded_by_sale = false;
            (None, gold_left)
        }
        Income {
            card,
            source,
            gain,
            left,
        } => {
            if gold.checked_add(gain)? != left {
                return None;
            }
            economy::collect(s, card, source, gain)?;
            (None, left)
        }
        SellFor {
            triple: false,
            sell,
            target,
            left,
            ..
        } => {
            economy::remove_sale(s, sell, false)?;
            (Some(target), left)
        }
        Upgrade {
            tier,
            cost,
            gold_left,
            ..
        } if s.upgrade.is_some_and(|v| v.cost == cost && v.tier == tier) => {
            s.tier = Some(tier);
            s.upgrade = None;
            (None, gold_left)
        }
        Buy {
            card,
            needs_slot: false,
            gold_left,
            ..
        } => (Some(card), gold_left),
        BuySpell {
            card,
            cost,
            gold_left,
            ..
        } if currency(card) > cost => (Some(card), gold_left),
        BuySpell {
            card, gold_left, ..
        } if matches!(
            card.card_id.as_deref()?,
            "BG28_814"
                | "BG28_888"
                | "BG28_520"
                | "BG32_815"
                | "BG33_817"
                | "BG35_922"
                | "BG36_883"
                | "BG28_800"
                | "BG28_503"
                | "BG28_897"
                | "BG31_880"
                | "EBG_Spell_014"
                | "BG28_885"
                | "BG28_168"
                | "BG28_169"
                | "BG34_990"
                | "BG31_886"
                | "BG35_951"
                | "BG28_825"
                | "BG36_624"
                | "BG33_813"
                | "BG35_952"
        ) =>
        {
            (Some(card), gold_left)
        }
        Coins {
            minion,
            coins,
            bounties,
            cost,
            left,
        } => {
            if left != gold + coins + 2 * bounties - cost {
                return None;
            }
            for (value, n) in [(1, coins), (2, bounties)] {
                for _ in 0..n {
                    let id = s
                        .actions
                        .playable
                        .iter()
                        .find(|c| currency(c) == value && c.entity_id != 0)?
                        .entity_id;
                    s.actions.playable.retain(|c| c.entity_id != id);
                    s.actions.hand_size = s.actions.hand_size.checked_sub(1)?;
                }
            }
            (Some(minion), left)
        }
        Excavate {
            spell,
            minion,
            cost,
        } => {
            if let Some((card, hp)) = spell {
                economy::collect(s, card, IncomeSource::Health(hp), 1)?;
            } else if let Some(card) = s
                .actions
                .playable
                .iter()
                .find(|c| c.card_id.as_deref() == Some(crate::recruit::EXCAVATION))
                .cloned()
            {
                economy::collect(s, &card, IncomeSource::Hand, 1)?;
            } else {
                s.actions.hand_size = s.actions.hand_size.checked_sub(1)?;
                s.excavation_ready = false;
            }
            (Some(minion), gold + 1 - cost)
        }
        _ => return None,
    };
    if left < 0 {
        return None;
    }
    if let Some(card) = item {
        if card.entity_id == 0 || s.actions.hand_size >= 10 {
            return None;
        }
        let fit = BoardFit::new(card, s);
        if fit.copies_on_board + fit.copies_in_hand >= 2 || fit.magnetic_target {
            return None;
        }
        let index = s.shop.iter().position(|c| c.entity_id == card.entity_id)?;
        s.shop.remove(index);
        s.actions.hand_size += 1;
        if !card.spell {
            s.hand_triples.extend(card.triple_id);
        }
        if economy::hand_gain(card) > 0 {
            s.actions.playable.push(card.clone());
        }
    }
    // Reserve a slot for each purchase, accounting for bodies kept after a sale.
    let bought = |c: &RecruitCard| root.shop.iter().any(|x| x.entity_id == c.entity_id);
    let mut reserved = root
        .shop
        .iter()
        .filter(|c| {
            !c.spell
                && !s
                    .shop
                    .iter()
                    .chain(&s.board)
                    .any(|x| x.entity_id == c.entity_id)
        })
        .count();
    if let Income {
        source: IncomeSource::PlaySell,
        card,
        ..
    } = action
    {
        let other = reserved.checked_sub(usize::from(bought(card)))?;
        let token = super::sale::token(card);
        let summons = token.map_or(0, super::sale::Token::summons);
        if other + s.board.len() + summons >= super::BOARD_CAPACITY {
            return None;
        }
        reserved = other + summons + usize::from(token.is_some_and(|t| t.to_hand()));
    }
    if reserved > 0 && reserved + s.board.len() >= super::BOARD_CAPACITY {
        for i in 0..s.shop.len() {
            if !s.shop[i].spell && !BoardFit::new(&s.shop[i], s).can_play_on_full_board() {
                s.shop[i].buy_cost = None;
                s.shop[i].short_cost = None;
            }
        }
        s.actions.playable.retain(|c| c.spell || bought(c));
        if s.hero_power
            .as_ref()
            .is_some_and(|p| p.card_id == super::power::EMBRACE_YOUR_RAGE)
        {
            s.hero_power = None;
        }
        if s.actions
            .short_power
            .as_ref()
            .is_some_and(|p| p.card_id == super::power::EMBRACE_YOUR_RAGE)
        {
            s.actions.short_power = None;
        }
    }
    economy::refresh(s, left);
    Some(())
}

// References and display names always come from the real snapshot. A projected
// slot is unstable once a card has left the row.
fn original<'a>(root: &'a RecruitSnapshot, action: PurchaseHint<'_>) -> Option<PurchaseHint<'a>> {
    let shop = |c: &RecruitCard| {
        root.shop
            .iter()
            .find(|x| x.entity_id == c.entity_id && c.entity_id != 0)
    };
    Some(match action {
        Income {
            card,
            source,
            gain,
            left,
        } => Income {
            card: root
                .actions
                .playable
                .iter()
                .chain(&root.shop)
                .chain(&root.board)
                .find(|x| x.entity_id == card.entity_id)?,
            source,
            gain,
            left,
        },
        Buy {
            card,
            cost,
            gold_left,
            needs_slot,
            reason,
            meta_signal,
        } => Buy {
            card: shop(card)?,
            cost,
            gold_left,
            needs_slot,
            reason,
            meta_signal,
        },
        BuySpell {
            card,
            cost,
            gold_left,
            reason,
        } => BuySpell {
            card: shop(card)?,
            cost,
            gold_left,
            reason,
        },
        Freeze(c) => Freeze(shop(c)?),
        SellForPower {
            sell,
            second,
            cost,
            left,
            ..
        } => {
            let board = |c: &RecruitCard| {
                root.board
                    .iter()
                    .find(|v| v.entity_id == c.entity_id && c.entity_id != 0)
            };
            SellForPower {
                sell: board(sell)?,
                second: match second {
                    Some(c) => Some(board(c)?),
                    None => None,
                },
                name: &root
                    .hero_power
                    .as_ref()
                    .or(root.actions.short_power.as_ref())?
                    .name,
                cost,
                left,
            }
        }
        SellFor {
            triple,
            sell,
            target,
            cost,
            left,
        } => SellFor {
            triple,
            sell: root.board.iter().find(|c| c.entity_id == sell.entity_id)?,
            target: shop(target)?,
            cost,
            left,
        },
        Upgrade {
            tier,
            cost,
            gold_left,
            reason,
        } => Upgrade {
            tier,
            cost,
            gold_left,
            reason,
        },
        Roll {
            cost,
            gold_left,
            reason,
        } => Roll {
            cost,
            gold_left,
            reason,
        },
        Coins {
            minion,
            coins,
            bounties,
            cost,
            left,
        } => Coins {
            minion: shop(minion)?,
            coins,
            bounties,
            cost,
            left,
        },
        Excavate {
            spell,
            minion,
            cost,
        } => Excavate {
            spell: match spell {
                Some((c, hp)) => Some((shop(c)?, hp)),
                None => None,
            },
            minion: shop(minion)?,
            cost,
        },
        KeepInHand { card, reason } => KeepInHand {
            card: root
                .actions
                .playable
                .iter()
                .find(|a| a.entity_id == card.entity_id)?,
            reason,
        },
        Play(c) => Play(
            root.actions
                .playable
                .iter()
                .chain(&root.shop)
                .find(|a| a.entity_id == c.entity_id)?,
        ),
        HeroPower {
            cost,
            gold_left,
            reason,
            ..
        } => HeroPower {
            name: &root
                .hero_power
                .as_ref()
                .or(root.actions.short_power.as_ref())?
                .name,
            cost,
            gold_left,
            reason,
        },
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) fn continuations<'a>(
    root: &'a RecruitSnapshot,
    first: &PurchaseHint<'a>,
    focus: &Focus,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
) -> Vec<PurchaseHint<'a>> {
    Advice { focus, meta, hero }.follow(root, first, &[])
}

mod choices;
use choices::Pick;

#[derive(Default, Clone)]
struct Line {
    picks: Vec<Pick>,
    value: f64,
    // Minimum starting gold for known spending, excluding a speculative refresh.
    required: i32,
    // A sale must enable a real board upgrade, a triple, a level or a power.
    strategic: bool,
    strongest: f64,
}

impl Line {
    fn first(&self) -> Pick {
        self.picks.first().copied().unwrap_or_default()
    }

    fn same_actions(&self, other: &Line, s: &RecruitSnapshot) -> bool {
        if self.picks.len() != other.picks.len() {
            return false;
        }
        // Two identical shop copies are one strategy, even though the
        // purchased and sold entities are different in the live log.
        let opening = |line: &Line| match line.picks.as_slice() {
            [
                Pick::Card(id),
                Pick::Income(IncomeSource::PlaySell, sold, gain),
                ..,
            ] if id == sold => s
                .shop
                .iter()
                .find(|c| c.entity_id == *id)
                .map(|c| (&c.card_id, c.buy_cost, *gain)),
            _ => None,
        };
        if let (Some(a), Some(b)) = (opening(self), opening(other)) {
            return a == b && self.picks[2..] == other.picks[2..];
        }
        self.picks.iter().all(|p| other.picks.contains(p))
    }
}

#[derive(Default)]
pub(crate) struct TurnPlan {
    main: Line,
    other: Line,
    ranked: Vec<Pick>,
    changed: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Advice<'a> {
    pub focus: &'a Focus,
    pub meta: Option<&'a MinionMeta>,
    pub hero: Option<&'a HeroContext<'a>>,
}

fn target(hint: &PurchaseHint<'_>) -> Option<u32> {
    match hint {
        Buy { card, .. }
        | BuySpell { card, .. }
        | SellFor { target: card, .. }
        | Excavate { minion: card, .. }
        | Coins { minion: card, .. } => Some(card.entity_id),
        _ => None,
    }
}

impl Advice<'_> {
    fn usual<'s>(self, s: &'s RecruitSnapshot) -> PurchaseHint<'s> {
        recommend_action(s, self.meta, self.hero, self.focus)
    }

    fn follow<'s>(
        self,
        root: &'s RecruitSnapshot,
        first: &PurchaseHint<'s>,
        picks: &[Pick],
    ) -> Vec<PurchaseHint<'s>> {
        let mut simulated = root.clone();
        let mut steps = Vec::new();
        for i in 0..=2 * root.shop.len() + root.actions.playable.len() + 2 {
            let previous = steps.last().unwrap_or(first);
            if advance(root, &mut simulated, previous).is_none() {
                break;
            }
            let pick = picks.get(i).copied().unwrap_or_default();
            if let (Buy { card, .. }, Pick::Income(IncomeSource::PlaySell, id, _)) =
                (previous, pick)
                && card.entity_id == id
                && economy::hand_gain(card) == 0
            {
                simulated.actions.playable.push((*card).clone());
            }
            let next = self.pick(&simulated, pick);
            let Some(step) = original(root, next) else {
                break;
            };
            steps.push(step);
        }
        steps
    }
}

// The same gold and offers can result from playing different cards or selling different bodies.
#[derive(Hash, Eq, PartialEq)]
struct State {
    offers: Vec<(u32, Option<i32>, Option<i32>)>,
    board: Vec<u32>,
    playable: Vec<u32>,
    power: (bool, bool, u32),
    gold: Option<i32>,
    tier: Option<i32>,
    hand: usize,
    health: Option<i32>,
    excavation: bool,
}

struct Search<'a> {
    root: &'a RecruitSnapshot,
    advice: Advice<'a>,
    memo: std::collections::HashMap<State, Line>,
    remaining: usize,
    openings: Vec<Line>,
}

impl Search<'_> {
    fn solve(&mut self, s: &RecruitSnapshot) -> Option<Line> {
        let key = State {
            offers: s
                .shop
                .iter()
                .map(|c| (c.entity_id, c.buy_cost, c.short_cost))
                .collect(),
            board: s.board.iter().map(|c| c.entity_id).collect(),
            playable: s.actions.playable.iter().map(|c| c.entity_id).collect(),
            power: (
                s.hero_power.is_some(),
                s.actions.short_power.is_some(),
                s.actions.power_uses,
            ),
            gold: s.gold,
            tier: s.tier,
            hand: s.actions.hand_size,
            health: s.effective_health,
            excavation: s.excavation_ready,
        };
        if let Some(line) = self.memo.get(&key) {
            return Some(line.clone());
        }
        // Bound work even on unusual shops with many free cards. An incomplete
        // search is discarded rather than favouring the first explored branch.
        if self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let root = std::ptr::eq(self.root, s);
        let mut lines = Vec::new();
        for (pick, hint, value) in self.advice.candidates(s, root) {
            let adjustment = if pick == Pick::Policy {
                0.
            } else {
                self.advice.focus.long_term_value(s, &hint)
            };
            let line = self.branch(s, &hint, pick, value + adjustment)?;
            if line.value.is_finite() {
                lines.push(line);
            }
        }
        // Scores from different purchase orders can differ by rounding alone.
        lines.sort_by_key(|l| std::cmp::Reverse((l.value * 1000.).round() as i64));
        let best = lines.first()?.clone();
        if root {
            self.openings = lines;
        }
        self.memo.insert(key, best.clone());
        Some(best)
    }

    fn branch(
        &mut self,
        s: &RecruitSnapshot,
        hint: &PurchaseHint<'_>,
        pick: Pick,
        value: f64,
    ) -> Option<Line> {
        let mut next = s.clone();
        let advanced = advance(self.root, &mut next, hint).is_some();
        let mut line = if advanced {
            self.solve(&next)?
        } else {
            Line::default()
        };
        if let Income { source, card, .. } = hint {
            let poor_sale = *source == IncomeSource::Sale
                && !line.strategic
                && crate::strength::power(card)
                    .is_none_or(|loss| line.strongest - loss < 1.5_f64.max(loss * 0.15));
            if line.required <= s.gold? || poor_sale {
                // Don't spend health, sell or burn coins for an idle balance or a roll.
                line.value = f64::NEG_INFINITY;
                return Some(line);
            }
            line.value += value;
        } else {
            line.value += value.max(0.);
            // Compare keeping the purchase with immediately playing and selling
            // it. Only the latter branch may assume a play from the new hand.
            if advanced
                && let Buy { card, .. } = hint
                && let Some((sale_pick, sale_hint, penalty)) = self.advice.cycle(&next, card)
            {
                if economy::hand_gain(card) == 0 {
                    next.actions.playable.push((*card).clone());
                }
                let mut cycle = self.branch(&next, &sale_hint, sale_pick, penalty)?;
                let body = super::sale::token(card).map_or(0., |t| t.strength());
                cycle.value += body * 0.55;
                cycle.strongest = cycle.strongest.max(body);
                if line.first() == sale_pick || cycle.value > line.value {
                    line = cycle;
                }
            }
            if let Excavate {
                spell: Some((_, hp)),
                ..
            } = hint
            {
                line.value -= economy::health_price(*hp);
            }
        }
        if !matches!(hint, Roll { .. })
            && let Some(left) = balance(hint, &[])
        {
            line.required = line.required.saturating_add(s.gold? - left).max(0);
        }
        match hint {
            Upgrade { .. } | HeroPower { .. } | SellForPower { .. } => line.strategic = true,
            Buy {
                card,
                needs_slot: false,
                ..
            }
            | Coins { minion: card, .. }
            | Excavate { minion: card, .. }
                if !matches!(
                    line.first(), Pick::Income(IncomeSource::PlaySell, id, _) if id == card.entity_id
                ) =>
            {
                let fit = BoardFit::new(card, s);
                line.strategic |= fit.copies_on_board + fit.copies_in_hand >= 2;
                if super::hand_summon(card, s).is_none()
                    && let Some(body) = crate::strength::power(card)
                {
                    line.strongest = line.strongest.max(body);
                }
            }
            _ => {}
        }
        line.picks.insert(0, pick);
        Some(line)
    }
}

impl TurnPlan {
    pub fn build(s: &RecruitSnapshot, advice: Advice<'_>) -> Self {
        let mut search = Search {
            root: s,
            advice,
            memo: Default::default(),
            remaining: 128,
            openings: Vec::new(),
        };
        let main = search.solve(s).unwrap_or_default();
        let mut plan = Self {
            main,
            ..Default::default()
        };
        let opening = plan.main.first();
        if opening != Pick::Policy {
            plan.changed = opening != Pick::of(&advice.usual(s));
            let mut seen_card = false;
            let mut seen_income = false;
            for line in &search.openings {
                let pick = line.first();
                if pick == Pick::Policy
                    || matches!(pick, Pick::Income(..)) && std::mem::replace(&mut seen_income, true)
                {
                    continue;
                }
                if matches!(pick, Pick::Card(_)) && std::mem::replace(&mut seen_card, true) {
                    continue;
                }
                plan.ranked.push(pick);
            }
            if let Some(other) = search
                .openings
                .iter()
                .skip(1)
                .find(|l| l.first() != Pick::Policy && !l.same_actions(&plan.main, s))
            {
                plan.other = other.clone();
            }
        } else if let Some(alt) =
            super::alternative(s, advice.meta, advice.hero, advice.focus, &advice.usual(s))
        {
            let mut next = s.clone();
            if advance(s, &mut next, &alt).is_some() {
                plan.other = search.solve(&next).unwrap_or_default();
            }
        }
        plan
    }

    pub fn options<'s>(&self, s: &'s RecruitSnapshot, advice: Advice<'_>) -> Vec<PurchaseHint<'s>> {
        self.ranked.iter().map(|&p| advice.pick(s, p)).collect()
    }

    pub fn budget(
        &self,
        s: &RecruitSnapshot,
        first: &PurchaseHint<'_>,
        rest: &[PurchaseHint<'_>],
    ) -> Option<String> {
        let start = s.gold?;
        let left = balance(first, rest)?;
        let mut income = 0;
        let mut health = 0;
        for h in std::iter::once(first).chain(rest) {
            match h {
                Income { source, gain, .. } => {
                    income += gain;
                    if let IncomeSource::Health(cost) = source {
                        health += cost;
                    }
                }
                Excavate { spell, .. } => {
                    income += 1;
                    health += spell.map_or(0, |(_, hp)| hp);
                }
                Coins {
                    coins, bounties, ..
                } => income += coins + 2 * bounties,
                SellFor { sell, .. } => income += super::sale::proceeds(sell),
                SellForPower { sell, second, .. } => {
                    income += super::sale::proceeds(sell) + second.map_or(0, super::sale::proceeds)
                }
                _ => {}
            }
        }
        let mut line = if income > 0 {
            tf!(
                "Бюджет · {start} + {income} − {} = {left} зол.",
                "Budget · {start} + {income} − {} = {left} gold",
                start + income - left
            )
        } else {
            tf!(
                "План хода · {start} → {left} зол.",
                "Turn plan · {start} → {left} gold"
            )
        };
        if health > 0 {
            line.push_str(&tf!(" · −{health} ОЗ", " · −{health} HP"));
        }
        Some(line)
    }

    pub fn boundary(&self, last: &PurchaseHint<'_>) -> Option<&'static str> {
        if self.main.picks.is_empty() {
            return Some(tr!(
                "Показаны ближайшие действия · полный перебор ограничен",
                "Next actions shown · limited search"
            ));
        }
        match last {
            Roll { .. } => Some(tr!(
                "После ролла пересчитаю план по новому магазину",
                "I’ll recalculate after the refresh"
            )),
            HeroPower { .. } | SellForPower { .. } => Some(tr!(
                "Продолжение зависит от результата силы героя",
                "Next steps depend on your Hero Power"
            )),
            SellFor { triple: true, .. } => Some(tr!(
                "После триплета проверю новые варианты",
                "I’ll check new options after the triple"
            )),
            BuySpell { .. } | Play(_) => Some(tr!(
                "После розыгрыша проверю доступные действия",
                "I’ll check available actions after the play"
            )),
            _ => None,
        }
    }

    pub fn explain(
        &self,
        s: &RecruitSnapshot,
        first: &PurchaseHint<'_>,
        rest: &[PurchaseHint<'_>],
        alt: &PurchaseHint<'_>,
    ) -> Option<String> {
        match first {
            Income { .. } => {
                let goal = rest.iter().find(|step| !matches!(step, Income { .. }))?;
                let purpose = match goal {
                    Upgrade { tier, .. } => {
                        tf!("повышения таверны до {tier}", "upgrading to Tier {tier}")
                    }
                    HeroPower { .. } | SellForPower { .. } => {
                        tr!("силы героя", "Hero Power").into()
                    }
                    BuySpell { .. } => tr!("покупки заклинания", "buying a spell").into(),
                    _ => tr!("покупки существа", "buying a minion").into(),
                };
                return Some(tf!(
                    "Золото понадобится для {purpose}",
                    "Save gold for {purpose}"
                ));
            }
            Roll { .. } => {
                return Some(
                    tr!(
                        "Сейчас выгоднее искать усиление. Новый магазин ещё неизвестен",
                        "Look for upgrades now. The next shop is unknown"
                    )
                    .into(),
                );
            }
            HeroPower { .. } => return None,
            SellForPower { .. } => {
                return Some(
                    tr!(
                        "Продажа покрывает нехватку золота на силу героя",
                        "Selling covers the missing gold for Hero Power"
                    )
                    .into(),
                );
            }
            Upgrade { .. } if rest.iter().any(|h| target(h).is_some()) => {
                return Some(
                    tr!(
                        "После повышения хватает и на покупку",
                        "Can still buy after leveling"
                    )
                    .into(),
                );
            }
            Upgrade { .. } => {
                return Some(
                    tr!(
                        "Стол позволяет поднять уровень и открыть карты сильнее",
                        "Your board can afford to level for better cards"
                    )
                    .into(),
                );
            }
            _ => {}
        }
        if !self.changed()
            && !matches!(alt, Roll { .. } | HeroPower { .. })
            && let Some(why) = compare(s, first, alt)
        {
            return Some(why);
        }
        let reason = match alt {
            Upgrade { .. } if rest.iter().any(|h| matches!(h, Upgrade { .. })) => {
                tr!(
                    "Золота хватит на покупку и повышение таверны",
                    "Enough gold to buy and level"
                )
            }
            Upgrade { .. } => tr!(
                "В этом ходу выгоднее потратить золото на покупки",
                "Purchases are better value this turn"
            ),
            Roll { .. } => tr!(
                "В магазине уже есть усиление. Результат ролла неизвестен",
                "An upgrade is available now. Refresh outcome unknown"
            ),
            HeroPower { .. } if rest.iter().any(|h| matches!(h, HeroPower { .. })) => {
                tr!(
                    "После покупки хватит и на силу героя",
                    "Enough left for Hero Power"
                )
            }
            HeroPower { .. } => tr!(
                "Сначала возьми усиление из текущего магазина",
                "Take the current shop upgrade first"
            ),
            SellForPower { .. } => tr!(
                "Можно усилиться без продажи существа",
                "You can improve without selling"
            ),
            BuySpell { card, .. }
                if matches!(first, Buy { .. })
                    && rest.iter().any(|h| target(h) == Some(card.entity_id)) =>
            {
                tr!(
                    "Сначала купи существо, затем заклинание",
                    "Buy the minion before the spell"
                )
            }
            _ if self.changed() => tr!(
                "По суммарной оценке покупок первый план выгоднее",
                "The first plan offers better combined value"
            ),
            _ => return None,
        };
        Some(reason.into())
    }

    pub fn repeats_power(&self) -> bool {
        self.main.picks.starts_with(&[Pick::Power, Pick::Power])
    }

    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn first<'s>(&self, s: &'s RecruitSnapshot, advice: Advice<'_>) -> PurchaseHint<'s> {
        let mut hint = advice.pick(s, self.main.first());
        if let Buy { card, reason, .. } = &mut hint
            && let Some(gain) = self.resale_gain(card)
        {
            *reason = if let Some(token) = super::sale::token(card) {
                tf!(
                    "Сыграй и продай · +{gain} зол. | {}",
                    "Play and sell · +{gain} gold | {}",
                    token.label()
                )
            } else if gain > super::sale::proceeds(card) {
                tf!(
                    "Сыграй, продай и потрать монету · +{gain} зол.",
                    "Play, sell and use the Coin · +{gain} gold"
                )
            } else {
                tf!(
                    "Сыграй и продай · +{gain} зол.",
                    "Play and sell · +{gain} gold"
                )
            };
        }
        hint
    }

    pub fn resale_gain(&self, card: &RecruitCard) -> Option<i32> {
        match self.main.picks.get(1)? {
            Pick::Income(IncomeSource::PlaySell, id, gain) if *id == card.entity_id => Some(*gain),
            _ => None,
        }
    }

    pub fn alternative<'s>(
        &self,
        s: &'s RecruitSnapshot,
        advice: Advice<'_>,
        first: &PurchaseHint<'_>,
    ) -> Option<PurchaseHint<'s>> {
        if self.ranked.is_empty() {
            super::alternative(s, advice.meta, advice.hero, advice.focus, first)
        } else {
            self.other.picks.first().map(|&p| advice.pick(s, p))
        }
    }

    pub fn rest<'s>(
        &self,
        s: &'s RecruitSnapshot,
        advice: Advice<'_>,
        first: &PurchaseHint<'s>,
        alternative: bool,
    ) -> Vec<PurchaseHint<'s>> {
        let line = if alternative { &self.other } else { &self.main };
        let skip = usize::from(!alternative || !self.ranked.is_empty());
        let picks = line.picks.get(skip..).unwrap_or_default();
        advice.follow(s, first, picks)
    }
}

// Budget over a known prefix only. Never extrapolate the shop after a roll,
// a purchase reward, a sell trigger or a random effect.
pub(crate) fn balance(first: &PurchaseHint<'_>, more: &[PurchaseHint<'_>]) -> Option<i32> {
    std::iter::once(first)
        .chain(more)
        .filter_map(|step| match step {
            Buy { gold_left, .. }
            | BuySpell { gold_left, .. }
            | Upgrade { gold_left, .. }
            | Roll { gold_left, .. }
            | HeroPower { gold_left, .. } => Some(*gold_left),
            Income { left, .. } | SellFor { left, .. } | Coins { left, .. } => Some(*left),
            SellForPower { left, .. } => Some(*left),
            Excavate { .. } => Some(0),
            _ => None,
        })
        .next_back()
}

fn compare(
    snapshot: &RecruitSnapshot,
    primary: &PurchaseHint<'_>,
    alternative: &PurchaseHint<'_>,
) -> Option<String> {
    let triple = |c: &RecruitCard| {
        let fit = BoardFit::new(c, snapshot);
        fit.copies_on_board + fit.copies_in_hand >= 2
    };
    let replacement = |step: &PurchaseHint<'_>| match step {
        SellFor {
            sell,
            target,
            triple: false,
            ..
        } => super::impact::gain(sell, target),
        Buy {
            card,
            needs_slot: false,
            ..
        } if !card.combat.magnetic
            && !triple(card)
            && super::hand_summon(card, snapshot).is_none() =>
        {
            crate::strength::power(card)
        }
        _ => None,
    };
    match (primary, alternative) {
        (SellFor { triple: true, .. }, _) => Some(
            tr!(
                "Продажа закрывает недостающее золото на триплет",
                "Selling covers the missing gold for a triple"
            )
            .into(),
        ),
        (SellFor { .. }, SellFor { .. }) if replacement(primary)? > replacement(alternative)? => {
            Some(
                tr!(
                    "Первая замена даёт больше силы сразу",
                    "The first swap adds more immediate power"
                )
                .into(),
            )
        }
        (
            Buy {
                needs_slot: true, ..
            },
            _,
        ) => Some(
            tr!(
                "Покупка в запас · сейчас стол не усилится",
                "Buy to hold · no immediate board gain"
            )
            .into(),
        ),
        (Buy { card, .. }, _) if triple(card) => {
            Some(tr!("Приоритет у триплета", "Prioritize the triple").into())
        }
        (Buy { .. }, Buy { .. }) if replacement(primary)? > replacement(alternative)? => Some(
            tr!(
                "Первое существо сильнее по текущим характеристикам и эффектам",
                "First minion is stronger by current stats and effects"
            )
            .into(),
        ),
        (BuySpell { .. }, Roll { .. }) => Some(
            tr!(
                "Заклинание доступно сейчас, результат ролла неизвестен",
                "Spell available now, refresh outcome unknown"
            )
            .into(),
        ),
        (Roll { .. }, Buy { .. }) => Some(
            tr!(
                "Малый прирост · можно поискать усиление",
                "Small gain · consider looking for an upgrade"
            )
            .into(),
        ),
        (Upgrade { .. }, Buy { .. } | SellFor { .. }) => Some(
            tr!(
                "Уровень расширит выбор в следующих магазинах",
                "Leveling opens up future shops"
            )
            .into(),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purchase::alternative;

    fn offer(id: u32, cost: i32, stats: i32) -> RecruitCard {
        RecruitCard {
            entity_id: id,
            slot: id,
            attack: Some(stats),
            health: Some(stats),
            buy_cost: Some(cost),
            card_id: Some(format!("C{id}")),
            triple_id: Some(id),
            ..Default::default()
        }
    }

    fn advice(focus: &Focus) -> Advice<'_> {
        Advice {
            focus,
            meta: None,
            hero: None,
        }
    }

    fn four_options() -> RecruitSnapshot {
        let mut s = super::super::tests::snapshot();
        s.board.push(offer(20, 3, 4));
        s.gold = Some(5);
        s.shop = vec![offer(1, 3, 2)];
        s.hero_power = Some(crate::recruit::HeroPowerAction {
            card_id: super::super::power::EMBRACE_YOUR_RAGE.into(),
            cost: Some(2),
            name: "Embrace Your Rage".into(),
        });
        s.actions.power_targets = crate::recruit::PowerTargets::Untargeted;
        s
    }

    fn short_card(id: u32, price: i32, stats: i32) -> RecruitCard {
        RecruitCard {
            buy_cost: None,
            short_cost: Some(price),
            ..offer(id, price, stats)
        }
    }

    fn economy_setup(gold: i32) -> RecruitSnapshot {
        let mut s = four_options();
        s.gold = Some(gold);
        s.board = vec![offer(11, 3, 12), offer(12, 3, 12), offer(13, 3, 12)];
        s.shop.clear();
        s.upgrade = None;
        s.hero_power = None;
        s.roll_cost = None;
        s
    }

    fn hand_card(s: &mut RecruitSnapshot, id: u32, key: &str, spell: bool) {
        s.actions.hand_size += 1;
        s.actions.playable.push(RecruitCard {
            spell,
            card_id: Some(key.into()),
            ..offer(id, 0, 2)
        });
    }

    fn sequence(s: &RecruitSnapshot) -> Vec<PurchaseHint<'_>> {
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(s, a);
        let first = plan.first(s, a);
        let steps = plan.rest(s, a, &first, false);
        std::iter::once(first).chain(steps).collect()
    }

    fn zoatroid_shop() -> RecruitSnapshot {
        let mut s = wisdom_shop("BG36_098");
        s.shop.insert(
            0,
            RecruitCard {
                card_id: Some("BG31_149".into()),
                ..offer(1, 3, 2)
            },
        );
        s.shop.push(RecruitCard {
            slot: 3,
            entity_id: 3,
            ..s.shop[1].clone()
        });
        s.shop.push(RecruitCard {
            card_id: Some("EBG_Spell_014".into()),
            spell: true,
            ..offer(4, 1, 0)
        });
        s
    }

    #[test]
    fn buy_zoatroid_sell_and_use_wisdom_instead_of_rolling() {
        let mut s = zoatroid_shop();
        let before = s.clone();
        let line = sequence(&s);
        assert!(matches!(line.as_slice(), [
            Buy{card, gold_left:2,..},
            Income{card:sold,source:IncomeSource::PlaySell,gain:1,left:3},
            HeroPower{cost:3,gold_left:0,..}
        ] if card.slot==2 && sold.entity_id==card.entity_id));
        assert_eq!(balance(&line[0], &line[1..]), Some(0));
        assert!(matches!(&line[0], Buy{reason,..} if reason.contains("Щупальце 1/1")));
        assert_eq!(s, before);
        let focus = Focus::default();
        let input = advice(&focus);
        let plan = TurnPlan::build(&s, input);
        let alt = plan.alternative(&s, input, &line[0]).unwrap();
        assert!(!matches!(alt, Buy {card,..} if card.slot == 3));
        let mut bought = s.shop.remove(1);
        bought.slot = 1;
        s.gold = Some(2);
        s.actions.short_power = s.hero_power.take();
        s.actions.hand_size = 1;
        s.hand_triples.push(2);
        s.actions.playable.push(bought.clone());
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                Income {
                    source: IncomeSource::PlaySell,
                    gain: 1,
                    ..
                },
                HeroPower { gold_left: 0, .. }
            ]
        ));
        s.actions.playable.clear();
        s.actions.hand_size = 0;
        s.hand_triples.clear();
        s.board.push(bought);
        assert!(!matches!(sequence(&s)[0], SellForPower { .. }));
        s.actions.sell.push(2);
        assert!(matches!(sequence(&s)[0], SellForPower{sell,left:0,..} if sell.entity_id==2));
        s.board.clear();
        s.gold = Some(3);
        s.actions.sell.clear();
        s.actions.power_funded_by_sale = true;
        s.hero_power = s.actions.short_power.take();
        hand_card(&mut s, 5, "tentacle", false);
        assert!(matches!(
            sequence(&s)[0],
            HeroPower {
                cost: 3,
                gold_left: 0,
                ..
            }
        ));
        s.hero_power = None;
        s.gold = Some(0);
        assert!(matches!(sequence(&s)[0], Play(c) if c.entity_id == 5));
    }

    #[test]
    #[ignore = "writes local economy plan previews"]
    fn export_economy_plan() {
        use crate::{
            hud,
            i18n::{self, Language},
            native_markers::preview,
        };
        for lang in [Language::Russian, Language::English] {
            i18n::set(lang);
            let mut s = zoatroid_shop();
            s.hero_power.as_mut().unwrap().name =
                tr!("Мудрость Древних", "Wisdom of Ancients").into();
            let f = Focus::default();
            let a = advice(&f);
            let plan = TurnPlan::build(&s, a);
            let first = plan.first(&s, a);
            let alt = plan.alternative(&s, a, &first).unwrap();
            let route = |h: &PurchaseHint<'_>, other| {
                hud::plan::Route::new(s.tier, s.gold, h, &plan.rest(&s, a, h, other), |c| match c
                    .card_id
                    .as_deref()
                {
                    Some("BG36_098") => tr!("Зоатроид", "Zoatroid"),
                    Some("BG31_149") => tr!("Пузырьковый стрелок", "Bubble Gunner"),
                    _ => tr!("Заостренная стрела", "Pointy Arrow"),
                })
            };
            let main = route(&first, false);
            let other = route(&alt, true);
            let ctx = eframe::egui::Context::default();
            hud::install(&ctx);
            preview::position_image(
                &ctx,
                &|ui| {
                    hud::turn_header(ui, s.turn, s.gold);
                    main.show(ui, Some(&other), main.difference(&other).as_deref());
                },
                tr!("target/economy-ru.jpg", "target/economy-en.jpg"),
            );
        }
    }

    fn wisdom_shop(id: &str) -> RecruitSnapshot {
        let mut s = super::super::tests::snapshot();
        s.turn = 2;
        s.gold = Some(5);
        s.tier = Some(1);
        s.board.clear();
        s.upgrade = Some(crate::recruit::TavernUpgrade { tier: 2, cost: 4 });
        s.hero_power = Some(crate::recruit::HeroPowerAction {
            card_id: "BG32_HERO_001p".into(),
            cost: Some(3),
            name: "Мудрость Древних".into(),
        });
        s.actions.power_targets = crate::recruit::PowerTargets::Untargeted;
        s.shop = vec![RecruitCard {
            card_id: Some(id.into()),
            attack: Some(3),
            tavern_tier: Some(1),
            ..offer(2, 3, 2)
        }];
        s
    }

    #[test]
    fn known_tokens_can_fund_a_power_only_with_room_to_play() {
        for id in [
            "BG36_098",
            "BGS_115",
            "BG30_009",
            "BG_CFM_315",
            "EX1_506",
            "BG30_850",
            "BG26_ICC_026",
        ] {
            let mut s = wisdom_shop(id);
            s.upgrade = None;
            let cycle = |s: &RecruitSnapshot| {
                sequence(s).iter().any(|h| {
                    matches!(
                        h,
                        Income {
                            source: IncomeSource::PlaySell,
                            ..
                        }
                    )
                })
            };
            assert!(cycle(&s), "{id}");
            s.actions.power_targets = crate::recruit::PowerTargets::Required(vec![2]);
            assert!(!cycle(&s), "{id} removed the sole target");
            s.actions.power_targets = crate::recruit::PowerTargets::Untargeted;
            s.hand_triples.push(2);
            assert!(!cycle(&s), "{id} is a pair");
            s.hand_triples.clear();
            s.board = (10..16).map(|id| offer(id, 3, 4)).collect();
            assert_eq!(
                cycle(&s),
                super::super::sale::returned(&s.shop[0]).is_some(),
                "{id}"
            );
            s.board.push(offer(16, 3, 4));
            assert!(!cycle(&s), "{id} has no board space");
        }
    }

    #[test]
    fn a_battlecry_sale_needs_the_summon_and_the_sale_option_on_the_live_board() {
        let mut s = wisdom_shop("BG_CFM_315");
        s.gold = Some(2);
        s.actions.short_power = s.hero_power.take();
        s.board.push(s.shop.remove(0));
        s.actions.sell.push(2);
        assert!(!matches!(sequence(&s)[0], SellForPower { .. }));
        s.board.push(RecruitCard {
            card_id: Some("BG_CFM_315t".into()),
            ..offer(9, 3, 1)
        });
        assert!(matches!(sequence(&s)[0], SellForPower {sell,..} if sell.entity_id == 2));
        s.actions.sell.clear();
        assert!(!matches!(sequence(&s)[0], SellForPower { .. }));
    }

    #[test]
    fn economy_only_spends_confirmed_current_turn_returns() {
        for (id, gold) in [
            ("BGS_Treasures_014", 1),
            ("BG36_303", 2),
            ("BG34_Treasure_932", 4),
            ("BGS_Treasures_025", 12),
        ] {
            let mut s = wisdom_shop("BG31_149");
            s.gold = Some(0);
            s.shop.clear();
            s.upgrade = None;
            s.actions.short_power = s.hero_power.take();
            let cost = gold.min(3);
            s.actions.short_power.as_mut().unwrap().cost = Some(cost);
            hand_card(&mut s, 8, id, true);
            assert!(
                matches!(sequence(&s).as_slice(),[
                Income{source: IncomeSource::Hand, gain, ..}, HeroPower{gold_left,..}
            ] if *gain == gold && *gold_left == gold - cost),
                "{id}"
            );
        }
        for (id, sell, income) in [
            ("BG34_230", None, Some(2)),
            ("BG23_002", None, Some(2)),
            ("BGS_049", None, Some(3)),
            ("BG24_018", Some(5), Some(5)),
            ("BG31_357", Some(4), Some(4)),
            ("BG25_033", Some(3), Some(3)),
            ("BG24_018", None, None),
            ("BG26_135", None, None),
            ("BG36_200", None, None),
            ("BG29_611", None, None),
            ("BG31_149", None, None),
            ("BG37_232", None, None),
            ("BG36_098_G", None, None),
        ] {
            let mut s = wisdom_shop(id);
            s.gold = Some(0);
            s.upgrade = None;
            s.actions.short_power = s.hero_power.take();
            s.actions.short_power.as_mut().unwrap().cost = income.or(Some(1));
            let mut c = s.shop.remove(0);
            c.sell_value = sell;
            s.actions.hand_size = 1;
            s.actions.playable.push(c);
            let got = sequence(&s).iter().find_map(|h| match h {
                Income {
                    source: IncomeSource::PlaySell,
                    gain,
                    ..
                } => Some(*gain),
                _ => None,
            });
            assert_eq!(got, income, "{id}");
        }
    }

    #[test]
    fn sale_into_collector_into_another_buy_tracks_gold_and_entities() {
        let mut s = economy_setup(2);
        s.board.push(RecruitCard {
            card_id: Some("BGS_049".into()),
            ..offer(14, 3, 2)
        });
        s.actions.sell = vec![14];
        s.shop = vec![
            RecruitCard {
                card_id: Some("BG23_002".into()),
                ..short_card(1, 3, 2)
            },
            short_card(2, 3, 7),
        ];
        let before = s.clone();
        let line = sequence(&s);
        assert!(matches!(line.as_slice(),[
            Income{source:IncomeSource::Sale,gain:3,left:5,..},
            Buy{card:one,gold_left:2,..},
            Income{source:IncomeSource::Hand,card:played,gain:1,left:3},
            Buy{card:two,gold_left:0,..}
        ] if one.entity_id==1 && played.entity_id==1 && two.entity_id==2));
        assert_eq!(s, before);
        s.actions.sell.clear();
        assert!(!matches!(sequence(&s)[0], Income { .. }));
        s.actions.sell.push(14);
        s.hand_triples.push(14);
        assert!(!matches!(sequence(&s)[0], Income { .. }));
    }

    #[test]
    fn prefer_coins_to_a_sale_and_reject_a_weaker_replacement() {
        let mut s = economy_setup(1);
        s.board.push(RecruitCard {
            card_id: Some("BG34_230".into()),
            ..offer(14, 3, 3)
        });
        s.actions.sell = vec![14];
        s.shop = vec![short_card(1, 3, 6)];
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                Income {
                    source: IncomeSource::Sale,
                    gain: 2,
                    ..
                },
                Buy { gold_left: 0, .. }
            ]
        ));
        hand_card(&mut s, 4, "BG33_815", true);
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                Income {
                    source: IncomeSource::Hand,
                    gain: 2,
                    ..
                },
                Buy { gold_left: 0, .. }
            ]
        ));
        s.actions.hand_size = 0;
        s.actions.playable.clear();
        s.shop = vec![short_card(1, 3, 2)];
        assert!(!matches!(sequence(&s)[0], Income { .. }));
    }

    #[test]
    fn paid_health_and_hand_gold_combine_but_never_spend_lethal_health() {
        let mut s = economy_setup(0);
        hand_card(&mut s, 3, "BG33_815", true);
        s.shop = vec![
            short_card(1, 3, 7),
            RecruitCard {
                card_id: Some(crate::recruit::EXCAVATION.into()),
                spell: true,
                health_cost: Some(3),
                buy_cost: None,
                ..offer(2, 0, 0)
            },
        ];
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                Income {
                    source: IncomeSource::Hand,
                    left: 2,
                    ..
                },
                Excavate {
                    spell: Some((_, 3)),
                    cost: 3,
                    ..
                }
            ] | [
                Income {
                    source: IncomeSource::Health(3),
                    left: 1,
                    ..
                },
                Income {
                    source: IncomeSource::Hand,
                    left: 3,
                    ..
                },
                Buy { gold_left: 0, .. }
            ]
        ));
        s.effective_health = Some(3);
        assert!(!matches!(sequence(&s)[0], Income { .. }));
        s.effective_health = None;
        assert!(!matches!(sequence(&s)[0], Income { .. }));
    }

    #[test]
    fn income_unlocks_only_known_powers_and_never_spends_twice() {
        let mut s = economy_setup(0);
        hand_card(&mut s, 3, "BG28_810", true);
        let coin = s.actions.playable[0].clone();
        s.actions.playable.push(coin);
        s.actions.hand_size = 2;
        s.actions.short_power = four_options().hero_power;
        assert!(!matches!(sequence(&s)[0], Income { .. }));
        hand_card(&mut s, 4, "BG28_810", true);
        assert!(matches!(sequence(&s).as_slice(),[
            Income{card:a,left:1,..},Income{card:b,left:2,..},HeroPower{cost:2,gold_left:0,..}
        ] if a.entity_id!=b.entity_id));
        s.actions.power_targets = crate::recruit::PowerTargets::Required(vec![999]);
        assert!(!matches!(sequence(&s)[0], Income { .. }));
        s.actions.short_power = None;
        s.roll_cost = Some(1);
        assert!(!matches!(sequence(&s)[0], Income { .. }));
    }

    #[test]
    fn a_discounted_bounty_funds_a_level_only_once() {
        let mut s = economy_setup(4);
        s.actions.short_upgrade = four_options().upgrade;
        s.shop = vec![RecruitCard {
            spell: true,
            card_id: Some("BG33_815".into()),
            ..offer(1, 1, 0)
        }];
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                BuySpell {
                    cost: 1,
                    gold_left: 3,
                    ..
                },
                Income {
                    source: IncomeSource::Hand,
                    gain: 2,
                    left: 5,
                    ..
                },
                Upgrade {
                    tier: 3,
                    gold_left: 0,
                    ..
                }
            ]
        ));
        s.actions.short_upgrade = None;
        assert!(matches!(sequence(&s).as_slice(), [BuySpell { .. }]));
    }

    #[test]
    fn collector_reserves_a_single_slot_and_cannot_overflow_the_hand() {
        let mut s = economy_setup(0);
        s.board.extend((14..17).map(|id| offer(id, 3, 5)));
        s.actions.short_power = four_options().hero_power;
        hand_card(&mut s, 3, "BG23_002_G", false);
        assert!(!matches!(sequence(&s)[0], Income { .. }));
        s.board.pop();
        assert!(matches!(
            sequence(&s).as_slice(),
            [Income { gain: 2, .. }, HeroPower { .. }]
        ));
        s.actions.hand_size = 10;
        assert!(!matches!(sequence(&s)[0], Income { .. }));
    }

    #[test]
    fn one_gold_gap_keeps_the_extra_coin_and_accounts_for_its_slot() {
        let mut s = economy_setup(1);
        hand_card(&mut s, 3, "BG23_002_G", false);
        s.actions.short_power = four_options().hero_power;
        let line = sequence(&s);
        assert!(matches!(
            line.as_slice(),
            [Income { gain: 1, .. }, HeroPower { gold_left: 0, .. }]
        ));
        let mut next = s.clone();
        advance(&s, &mut next, &line[0]).unwrap();
        assert_eq!(next.actions.hand_size, 1);
        assert!(next.actions.playable.is_empty());
        assert_eq!(
            TurnPlan::default()
                .budget(&s, &line[0], &line[1..])
                .as_deref(),
            Some("Бюджет · 1 + 1 − 2 = 0 зол.")
        );
        s.actions.playable.clear();
        s.actions.hand_size = 0;
        s.board.push(RecruitCard {
            card_id: Some("BG34_230".into()),
            ..offer(14, 3, 2)
        });
        s.actions.sell = vec![14];
        s.actions.short_power = None;
        s.shop = vec![short_card(1, 2, 8)];
        assert!(matches!(
            sequence(&s).as_slice(),
            [
                Income {
                    source: IncomeSource::Sale,
                    gain: 1,
                    ..
                },
                Buy { gold_left: 0, .. }
            ]
        ));
    }

    #[test]
    fn buy_then_fund_power_only_with_a_remaining_target() {
        use crate::recruit::PowerTargets;
        let mut s = economy_setup(4);
        s.hero_power = four_options().hero_power;
        s.actions.power_targets = PowerTargets::Untargeted;
        s.shop.push(offer(1, 3, 10));
        s.board.push(RecruitCard {
            card_id: Some("BGS_115".into()),
            ..offer(14, 3, 2)
        });
        s.actions.sell = vec![14];
        let line = sequence(&s);
        assert!(
            matches!(line.as_slice(), [Buy {gold_left:1,..},SellForPower{sell,cost:2,left:0,..}] if sell.entity_id==14)
        );
        assert_eq!(balance(&line[0], &line[1..]), Some(0));
        for target in [1, 14] {
            s.actions.power_targets = PowerTargets::Required(vec![target]);
            assert!(
                !sequence(&s)
                    .iter()
                    .any(|h| matches!(h, SellForPower { .. }))
            );
        }
        s.actions.power_targets = PowerTargets::Untargeted;
        s.actions.sell.clear();
        assert!(
            !sequence(&s)
                .iter()
                .any(|h| matches!(h, SellForPower { .. }))
        );
    }

    #[test]
    fn ranks_all_four_with_the_same_initial_budget() {
        let mut s = four_options();
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        assert_eq!(
            plan.ranked,
            [Pick::Level, Pick::Card(1), Pick::Power, Pick::Roll]
        );
        let options = plan.options(&s, a);
        assert_eq!(
            options.iter().map(|h| balance(h, &[])).collect::<Vec<_>>(),
            vec![Some(0), Some(2), Some(3), Some(4)]
        );
        let first = plan.first(&s, a);
        assert!(matches!(first, Upgrade { .. }));
        let alt = plan.alternative(&s, a, &first).unwrap();
        assert_eq!(target(&alt), Some(1));
        assert!(matches!(
            plan.rest(&s, a, &alt, true).as_slice(),
            [HeroPower { gold_left: 0, .. }]
        ));
        // Stronger tempo plus the same power overtakes a previously recommended level.
        s.shop[0] = offer(1, 3, 6);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        assert!(matches!(
            plan.rest(&s, a, &first, false).as_slice(),
            [HeroPower { gold_left: 0, .. }]
        ));
        assert!(matches!(
            plan.alternative(&s, a, &first),
            Some(Upgrade { .. })
        ));
    }

    #[test]
    fn bloodbound_spends_spare_gold_before_a_speculative_refresh() {
        let mut s = four_options();
        s.turn = 3;
        s.board.truncate(2);
        s.shop = vec![
            short_card(1, 3, 3),
            short_card(2, 3, 1),
            short_card(3, 3, 1),
        ];
        s.hero_power = Some(crate::recruit::HeroPowerAction {
            card_id: "BG20_HERO_103p".into(),
            name: "Bloodbound".into(),
            cost: Some(1),
        });
        let f = Focus::default();
        let a = advice(&f);
        for (gold, used, hand, presses) in [
            (2, 0, 0, 2),
            (2, 0, 6, 2),
            (2, 0, 7, 1),
            (2, 0, 9, 0),
            (2, 1, 2, 1),
            (1, 1, 2, 1),
            (1, 0, 0, 1),
            (0, 0, 0, 0),
        ] {
            s.gold = Some(gold);
            s.actions.power_uses = used;
            s.actions.hand_size = hand;
            let plan = TurnPlan::build(&s, a);
            let first = plan.first(&s, a);
            let rest = plan.rest(&s, a, &first, false);
            assert_eq!(plan.repeats_power(), presses == 2);
            assert_eq!(matches!(a.usual(&s), HeroPower { .. }), presses > 0);
            assert_eq!(matches!(first, HeroPower { .. }), presses > 0);
            if presses > 0 {
                assert_eq!(rest.len(), presses - 1);
                assert!(rest.iter().all(|h| matches!(h, HeroPower { cost: 1, .. })));
                assert_eq!(balance(&first, &rest), Some(gold - presses as i32));
            }
        }
        s.gold = Some(2);
        s.hero_power = None;
        assert!(matches!(TurnPlan::build(&s, a).first(&s, a), Roll { .. }));
    }

    #[test]
    fn power_beats_weak_shop_but_needs_budget_target_and_summon_space() {
        use crate::recruit::PowerTargets;
        let mut s = four_options();
        let f = Focus::default();
        let a = advice(&f);
        s.upgrade = None;
        s.gold = Some(4);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert!(matches!(
            first,
            HeroPower {
                cost: 2,
                gold_left: 2,
                ..
            }
        ));
        assert!(plan.rest(&s, a, &first, false).is_empty());
        s.actions.power_targets = PowerTargets::Required(vec![99]);
        assert!(!TurnPlan::build(&s, a).ranked.contains(&Pick::Power));
        s.actions.power_targets = PowerTargets::Required(vec![1]);
        s.gold = Some(5);
        s.shop[0] = offer(1, 3, 12);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        assert!(
            !plan
                .rest(&s, a, &first, false)
                .iter()
                .any(|h| matches!(h, HeroPower { .. }))
        );
        for cost in [Some(6), None, Some(-1)] {
            s.hero_power.as_mut().unwrap().cost = cost;
            assert!(!TurnPlan::build(&s, a).ranked.contains(&Pick::Power));
        }
        s.hero_power.as_mut().unwrap().cost = Some(2);
        s.board.resize(7, offer(50, 3, 4));
        assert!(!TurnPlan::build(&s, a).ranked.contains(&Pick::Power));
    }

    #[test]
    fn refresh_competes_with_a_weak_spell_but_cannot_spend_the_last_gold_or_lose_a_pair() {
        let mut s = four_options();
        let f = Focus::default();
        let a = advice(&f);
        s.hero_power = None;
        s.upgrade = None;
        s.shop = vec![RecruitCard {
            spell: true,
            card_id: Some("BG28_897".into()),
            ..offer(1, 2, 0)
        }];
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert!(matches!(first, Roll { gold_left: 4, .. }));
        assert!(plan.rest(&s, a, &first, false).is_empty());
        s.gold = Some(2);
        let plan = TurnPlan::build(&s, a);
        assert!(matches!(plan.first(&s, a), BuySpell { .. }));
        s.gold = Some(1);
        assert!(!TurnPlan::build(&s, a).ranked.contains(&Pick::Roll));
        s.roll_cost = Some(0);
        assert!(matches!(
            TurnPlan::build(&s, a).first(&s, a),
            Roll { cost: 0, .. }
        ));
        s.gold = Some(4);
        s.shop = vec![offer(2, 3, 1)];
        s.hand_triples = vec![2];
        assert!(!TurnPlan::build(&s, a).ranked.contains(&Pick::Roll));
        s.hand_triples.push(2);
        s.hero_power = four_options().hero_power;
        assert_eq!(target(&TurnPlan::build(&s, a).first(&s, a)), Some(2));
    }

    #[test]
    fn risk_blocks_level_and_unknown_power_is_not_auto_cast() {
        let mut s = four_options();
        let f = Focus::default();
        let a = advice(&f);
        s.actions.threatened = true;
        s.hero_power.as_mut().unwrap().card_id = "UNMODELLED".into();
        let plan = TurnPlan::build(&s, a);
        assert!(!plan.ranked.contains(&Pick::Level));
        assert!(!plan.ranked.contains(&Pick::Power));
        assert_eq!(super::super::power_cost(&s, None), Some(2));
        // Under threat the immediate body still leaves two gold to search.
        let first = plan.first(&s, a);
        assert!(matches!(first, Buy { gold_left: 2, .. }));
        assert!(matches!(
            plan.rest(&s, a, &first, false).as_slice(),
            [Roll { gold_left: 1, .. }]
        ));
        s.actions.threatened = false;
        s.effective_health = Some(5);
        let safer = TurnPlan::build(&s, a);
        assert!(!safer.ranked.contains(&Pick::Level));
        assert!(matches!(safer.first(&s, a), Roll { .. }));
    }

    #[test]
    fn ranked_sale_is_never_an_unfunded_activation() {
        let mut s = four_options();
        s.gold = Some(1);
        s.actions.short_power = s.hero_power.take();
        s.board = vec![RecruitCard {
            card_id: Some("BGS_115".into()),
            ..offer(9, 3, 4)
        }];
        s.actions.sell = vec![9];
        s.shop = vec![RecruitCard {
            spell: true,
            card_id: Some("BG28_897".into()),
            ..offer(1, 1, 0)
        }];
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        assert!(matches!(
            plan.options(&s, a).as_slice(),
            [
                SellForPower {
                    cost: 2,
                    left: 0,
                    ..
                },
                BuySpell { cost: 1, .. }
            ]
        ));
        s.actions.sell.clear();
        assert_eq!(TurnPlan::build(&s, a).ranked, [Pick::Card(1)]);
    }

    #[test]
    fn two_discounted_buys_beat_one_stronger_opening() {
        let mut s = super::super::tests::snapshot();
        s.gold = Some(4);
        s.upgrade = None;
        s.shop = vec![offer(1, 3, 7), offer(2, 2, 4), offer(3, 2, 4)];
        let initial = s.clone();
        let f = Focus::default();
        let a = advice(&f);
        assert_eq!(target(&a.usual(&s)), Some(1));
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert!(matches!(first,Buy{card,gold_left:2,..} if card.entity_id==2));
        let rest = plan.rest(&s, a, &first, false);
        assert!(matches!(&rest[..],[Buy{card,gold_left:0,..}] if card.entity_id==3));
        let alt = plan.alternative(&s, a, &first).unwrap();
        assert_eq!(target(&alt), Some(1));
        assert_eq!(balance(&alt, &plan.rest(&s, a, &alt, true)), Some(1));
        assert_eq!(s, initial);
        s.actions.hand_size = 9;
        let plan = TurnPlan::build(&s, a);
        assert_eq!(target(&plan.first(&s, a)), Some(1));
        assert!(plan.rest(&s, a, &plan.first(&s, a), false).is_empty());
    }

    #[test]
    fn looks_past_second_purchase_without_reusing_duplicates() {
        let mut s = super::super::tests::snapshot();
        s.gold = Some(6);
        s.upgrade = None;
        s.shop = vec![
            offer(1, 4, 16),
            offer(2, 2, 4),
            offer(3, 2, 4),
            offer(4, 2, 4),
        ];
        s.shop[3].triple_id = Some(3);
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        let rest = plan.rest(&s, a, &first, false);
        let ids: std::collections::BTreeSet<_> = std::iter::once(&first)
            .chain(&rest)
            .filter_map(target)
            .collect();
        assert_eq!(ids, [2, 3, 4].into());
        assert_eq!(balance(&first, &rest), Some(0));
        s.hand_triples = vec![1, 1];
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        assert!(plan.rest(&s, a, &first, false).is_empty());
    }

    #[test]
    fn reserves_the_last_board_slot_but_keeps_spells_and_triples() {
        let mut s = super::super::tests::snapshot();
        s.board.resize(6, offer(10, 3, 2));
        s.gold = Some(7);
        s.upgrade = None;
        s.shop = vec![
            offer(1, 3, 10),
            offer(2, 3, 4),
            RecruitCard {
                spell: true,
                card_id: Some("BG28_897".into()),
                ..offer(3, 1, 0)
            },
        ];
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        let rest = plan.rest(&s, a, &first, false);
        assert_eq!(rest.iter().filter_map(target).collect::<Vec<_>>(), vec![3]);
        s.shop[1].triple_id = Some(1);
        s.hand_triples = vec![1];
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        let rest = plan.rest(&s, a, &first, false);
        assert_eq!(rest.last().and_then(target), Some(2));
    }

    #[test]
    fn buy_before_random_spell_and_replan_on_the_new_shop() {
        let mut s = super::super::tests::snapshot();
        s.turn = 3;
        s.upgrade = None;
        s.gold = Some(5);
        s.shop = vec![
            offer(1, 3, 3),
            RecruitCard {
                spell: true,
                card_id: Some("BG28_512".into()),
                ..offer(2, 2, 0)
            },
            offer(3, 3, 1),
        ];
        let f = Focus::default();
        let a = advice(&f);
        assert!(matches!(a.usual(&s), BuySpell { .. }));
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        assert!(matches!(
            &plan.rest(&s, a, &first, false)[..],
            [BuySpell { gold_left: 0, .. }]
        ));
        s.shop.clear();
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert!(matches!(first, Roll { gold_left: 4, .. }));
        assert!(plan.rest(&s, a, &first, false).is_empty());
    }

    #[test]
    fn a_search_over_budget_keeps_the_normal_recommendation() {
        let mut s = super::super::tests::snapshot();
        s.upgrade = None;
        s.board.clear();
        s.shop = (1..=8).map(|i| offer(i, 0, 4)).collect();
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        assert!(plan.main.picks.is_empty());
        let first = plan.first(&s, a);
        assert_eq!(target(&first), Some(1));
        assert_eq!(
            plan.rest(&s, a, &first, false)
                .iter()
                .filter_map(target)
                .count(),
            6
        );
    }

    #[test]
    fn level_then_buff_uses_new_tier_and_shared_budget() {
        let mut s = super::super::tests::snapshot();
        s.shop = vec![RecruitCard {
            spell: true,
            card_id: Some("BG28_885".into()),
            ..offer(1, 2, 0)
        }];
        let f = Focus::default();
        let a = advice(&f);
        let plan = TurnPlan::build(&s, a);
        let first = plan.first(&s, a);
        assert!(matches!(
            first,
            Upgrade {
                tier: 3,
                gold_left: 2,
                ..
            }
        ));
        assert!(matches!(
            &plan.rest(&s, a, &first, false)[..],
            [BuySpell { gold_left: 0, .. }]
        ));
    }

    #[test]
    fn alternate_path_uses_the_same_initial_gold_and_stops_at_refresh() {
        let mut s = super::super::tests::snapshot();
        s.upgrade = None;
        s.gold = Some(6);
        s.board.clear();
        s.shop = (1..=2)
            .map(|id| RecruitCard {
                slot: id,
                entity_id: id,
                attack: Some(id as i32 * 5),
                health: Some(5),
                buy_cost: Some(3),
                card_id: Some(format!("C{id}")),
                ..Default::default()
            })
            .collect();
        let f = Focus::default();
        let first = recommend_action(&s, None, None, &f);
        let second = alternative(&s, None, None, &f, &first).unwrap();
        assert!(matches!(first,Buy{card,..} if card.slot==2));
        assert!(matches!(second,Buy{card,..} if card.slot==1));
        assert!(compare(&s, &first, &second).is_some());
        for action in [first, second] {
            let rest = continuations(&s, &action, &f, None, None);
            assert_eq!(balance(&action, &rest), Some(0));
        }
        let roll = Roll {
            cost: 1,
            gold_left: 5,
            reason: "",
        };
        assert!(continuations(&s, &roll, &f, None, None).is_empty());
        assert_eq!(balance(&roll, &[]), Some(5));
    }
}
