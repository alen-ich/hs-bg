//! One valuation for board inspection, shop replacements and paid hero powers.
use super::{Focus, PurchaseHint, RecruitCard, RecruitSnapshot, Role};
use crate::strength;

pub(crate) const SELLEMENTAL: &str = "BGS_115";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Tentacle,
    Droplet,
    Smolderwing,
    Cat,
    Scout,
    Skeleton,
    Skeletons,
}

impl Token {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Tentacle => tr!("Щупальце 1/1", "1/1 Tentacle"),
            Self::Droplet => tr!("Капля 3/3", "3/3 Droplet"),
            Self::Smolderwing => tr!("Дымное Крыло 2/1", "2/1 Smolderwing"),
            Self::Cat => tr!("Кот 1/1", "1/1 Cat"),
            Self::Scout => tr!("Разведчик 1/1", "1/1 Scout"),
            Self::Skeleton => tr!("Скелет 1/1", "1/1 Skeleton"),
            Self::Skeletons => tr!("2 скелета 1/1", "Two 1/1 Skeletons"),
        }
    }

    pub(crate) fn to_hand(self) -> bool {
        matches!(self, Self::Tentacle | Self::Droplet | Self::Smolderwing)
    }

    pub(super) fn summons(self) -> usize {
        match self {
            Self::Skeletons => 2,
            Self::Cat | Self::Scout | Self::Skeleton => 1,
            _ => 0,
        }
    }

    pub(super) fn on_board(self, board: &[RecruitCard]) -> bool {
        let id = match self {
            Self::Cat => "BG_CFM_315t",
            Self::Scout => "EX1_506a",
            Self::Skeleton | Self::Skeletons => "BG_ICC_026t",
            _ => return false,
        };
        board
            .iter()
            .filter(|c| c.card_id.as_deref() == Some(id))
            .count()
            >= self.summons()
    }

    pub(super) fn strength(self) -> f64 {
        match self {
            Self::Droplet => 6.,
            Self::Smolderwing => 1.5 + 2_f64.sqrt(),
            Self::Skeletons => 4.,
            _ => 2.,
        }
    }
}

// Only deterministic recruit-phase bodies. A combat summon cannot fund a turn.
pub(crate) fn token(c: &RecruitCard) -> Option<Token> {
    Some(match c.card_id.as_deref()? {
        "BG36_098" => Token::Tentacle,
        SELLEMENTAL => Token::Droplet,
        "BG30_009" => Token::Smolderwing,
        "BG_CFM_315" => Token::Cat,
        "EX1_506" => Token::Scout,
        "BG30_850" => Token::Skeleton,
        "BG26_ICC_026" => Token::Skeletons,
        _ => return None,
    })
}

pub(crate) fn returned(c: &RecruitCard) -> Option<Token> {
    token(c).filter(|t| t.to_hand())
}

pub(crate) fn proceeds(c: &RecruitCard) -> i32 {
    c.sell_value.unwrap_or(match c.card_id.as_deref() {
        Some("BGS_049") => 3,
        Some("TB_BaconUps_127") => 6,
        _ => 1,
    })
}

fn protection(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    focus: &Focus,
    replacement: Option<&RecruitCard>,
) -> Option<&'static str> {
    let Some(card) = c.card_id.as_deref() else {
        return Some(tr!("Нет данных о карте", "Card data missing"));
    };
    if c.spell
        || c.entity_id == 0
        || c.slot == 0
        || card.is_empty()
        || !s.actions.sell.contains(&c.entity_id)
        || proceeds(c) <= 0
    {
        return Some(tr!("Продажа недоступна", "Cannot sell"));
    }
    if focus.pinned(c) {
        return Some(tr!("Закреплено", "Pinned"));
    }
    if card.ends_with("_G") || card.starts_with("TB_BaconUps_") || card == "BG32_236" {
        return Some(tr!("Золотая карта", "Golden card"));
    }
    if focus.counters_enemy(c) {
        return Some(tr!("Против соперника", "Counters opponent"));
    }
    let Some(id) = c.triple_id else {
        return Some(tr!("Пара не проверена", "Pair unverified"));
    };
    // A tribe match alone need not block a stronger body of the same
    // tribe. No such exception for funding a power or a prospective triple.
    let keep_tribe = s.board.len() == super::BOARD_CAPACITY
        && focus.role(c) == Role::Tribe
        && c.race.is_some()
        && replacement.is_some_and(|new| new.race == c.race);
    if focus.reserved(c) && !keep_tribe {
        return Some(match focus.role(c) {
            Role::Core | Role::MissingCore => tr!("Основа сборки", "Build core"),
            Role::Support => tr!("Поддержка сборки", "Build support"),
            _ => tr!("Раса сборки", "Build type"),
        });
    }
    if s.hand_triples.contains(&id)
        || s.board.iter().filter(|b| b.triple_id == Some(id)).count() != 1
    {
        return Some(tr!("Пара для триплета", "Pair for triple"));
    }
    if crate::planner::is_engine(c) {
        return Some(tr!("Ключевой эффект", "Key effect"));
    }
    if c.combat != Default::default() {
        return Some(tr!("Боевой эффект", "Combat effect"));
    }
    // Only known sale mechanics may bypass the persistent effect guard.
    let economic = token(c).is_some()
        || matches!(card, "BGS_049" | "BG34_230")
        || (card == "BG24_018" && c.sell_value.is_some_and(|v| v > 1));
    if !economic && focus.protected_effect(c) {
        return Some(tr!(
            "Эффект важен или неизвестен",
            "Important or unknown effect"
        ));
    }
    if returned(c).is_some() && s.actions.hand_size >= 10 {
        return Some(tr!("Нет места в руке", "No room in hand"));
    }
    let Some((a, h)) = strength::stats(c) else {
        return Some(tr!("Нет характеристик", "Missing stats"));
    };
    let max_stats = if economic {
        10
    } else if focus.spent(c) {
        14
    } else {
        8
    };
    if i64::from(a) + i64::from(h) > max_stats {
        // A former tempo minion can outgrow the early stat cap yet contribute
        // very little to a full late board. Never infer this from partial stats.
        let small_share = s.board.len() == super::BOARD_CAPACITY
            && returned(c).is_none()
            && strength::power(c)
                .zip(strength::total(&s.board))
                .is_some_and(|(body, total)| {
                    body <= total * if s.actions.threatened { 0.03 } else { 0.05 }
                });
        if !small_share {
            return Some(tr!("Сильное существо", "Strong minion"));
        }
    }
    if !economic
        && !c
            .tavern_tier
            .is_some_and(|t| t <= 2 || focus.spent(c) && t <= 4)
    {
        return Some(tr!("Высокий или неизвестный тир", "High or unknown Tier"));
    }
    None
}

pub(super) struct Sale<'a> {
    pub card: &'a RecruitCard,
    pub gold: i32,
    pub token: Option<Token>,
    // Combat loss after replaying an eligible token, without future buffs.
    pub loss: f64,
    pub growth: i32,
}

impl Sale<'_> {
    // Prefer useful proceeds, with a cap so extra gold never justifies
    // liquidating an engine. Combat safety limits use the full loss.
    pub fn cost(&self, focus: &Focus) -> f64 {
        self.loss + f64::from(self.growth)
            - 0.75 * f64::from((self.gold - 1).min(3))
            - if focus.spent(self.card) { 0.25 } else { 0. }
    }
}

pub(super) fn assess<'a>(
    s: &RecruitSnapshot,
    c: &'a RecruitCard,
    focus: &Focus,
) -> Result<Sale<'a>, &'static str> {
    assess_for(s, c, focus, None)
}

fn assess_for<'a>(
    s: &RecruitSnapshot,
    c: &'a RecruitCard,
    focus: &Focus,
    replacement: Option<&RecruitCard>,
) -> Result<Sale<'a>, &'static str> {
    if let Some(why) = protection(s, c, focus, replacement) {
        return Err(why);
    }
    let body = strength::power(c).ok_or(tr!("Нет характеристик", "Missing stats"))?;
    let token = returned(c);
    let replay = token.filter(|_| replacement.is_none());
    Ok(Sale {
        card: c,
        gold: proceeds(c),
        token,
        loss: (body - replay.map_or(0., Token::strength)).max(0.),
        growth: if replay.is_some() {
            0
        } else {
            strength::lost_growth(&s.board, c, replacement)
        },
    })
}

// When buying into a full board the replacement consumes the only slot.
// Returned cards can go to hand but cannot be credited as another body.
pub(super) fn for_target<'a>(
    s: &'a RecruitSnapshot,
    target: &RecruitCard,
    focus: &Focus,
    gap: i32,
    require_gain: bool,
) -> Option<&'a RecruitCard> {
    s.board
        .iter()
        .filter(|c| c.card_id != target.card_id && c.triple_id != target.triple_id)
        .filter_map(|c| {
            let sale = assess_for(s, c, focus, require_gain.then_some(target)).ok()?;
            if sale.gold < gap
                || (sale.token.is_some()
                    && s.actions.hand_size >= 9
                    && !s
                        .actions
                        .playable
                        .iter()
                        .any(|h| h.entity_id == target.entity_id))
            {
                return None;
            }
            if require_gain && super::impact::gain(c, target)? - f64::from(sale.growth) < 1.5 {
                return None;
            }
            Some((sale.cost(focus), c))
        })
        .min_by(|(a, x), (b, y)| a.total_cmp(b).then_with(|| x.slot.cmp(&y.slot)))
        .map(|(_, c)| c)
}

// A possible future swap, never a command to sell. Reserving the slot
// for a new minion means we cannot credit a replayed Droplet.
pub(crate) fn replaceable<'a>(s: &'a RecruitSnapshot, focus: &Focus) -> Option<&'a RecruitCard> {
    let total = strength::total(&s.board)?;
    let limit = if s.actions.threatened { 0.12 } else { 0.20 };
    s.board
        .iter()
        .filter_map(|c| assess(s, c, focus).ok())
        .filter(|v| v.token.is_none() && v.growth == 0 && v.loss <= total * limit)
        .min_by(|a, b| a.cost(focus).total_cmp(&b.cost(focus)))
        .map(|v| v.card)
}

pub(crate) struct Review {
    pub gold: Option<i32>,
    pub share: Option<f64>,
    pub reason: &'static str,
    pub selected: bool,
    pub protected: bool,
}

pub(crate) fn review(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    focus: &Focus,
    hint: &PurchaseHint<'_>,
) -> Review {
    let replacement = match hint {
        PurchaseHint::SellFor {
            sell,
            target,
            triple: false,
            ..
        }
        | PurchaseHint::MakeRoom { sell, play: target }
            if sell.entity_id == c.entity_id =>
        {
            Some(*target)
        }
        _ => None,
    };
    let value = assess_for(s, c, focus, replacement);
    let total = strength::total(&s.board).filter(|v| *v > 0.);
    let share = strength::power(c)
        .zip(total)
        .map(|(body, total)| 100. * body / total);
    let gold =
        (s.actions.sell.contains(&c.entity_id) && c.entity_id != 0 && !c.spell && proceeds(c) > 0)
            .then(|| proceeds(c));
    let same = |x: &RecruitCard| x.entity_id == c.entity_id;
    let selected = match hint {
        PurchaseHint::Income {
            source: super::IncomeSource::Sale,
            card,
            ..
        } if same(card) => Some(tr!("На план хода", "For turn plan")),
        PurchaseHint::SellFor { sell, triple, .. } if same(sell) => Some(if *triple {
            tr!("На триплет", "For triple")
        } else {
            tr!("На покупку", "For purchase")
        }),
        PurchaseHint::MakeRoom { sell, .. } if same(sell) => {
            Some(tr!("Под карту из руки", "For a card in hand"))
        }
        PurchaseHint::SellForPower { sell, second, .. }
            if same(sell) || second.is_some_and(same) =>
        {
            Some(tr!("На силу героя", "For Hero Power"))
        }
        _ => None,
    };
    let reason = match (&value, selected) {
        (Err(why), _) => *why,
        (Ok(v), Some(_)) if v.growth > 0 => {
            tr!("Снизит усиление в конце хода", "Reduces end-of-turn buff")
        }
        (_, Some(why)) => why,
        (
            Ok(Sale {
                token: Some(token), ..
            }),
            _,
        ) => token.label(),
        (Ok(v), _) if v.growth > 0 => {
            tr!("Снизит усиление в конце хода", "Reduces end-of-turn buff")
        }
        _ if super::power::funds_alone(s, focus, c) => {
            tr!("Хватит на силу героя", "Enough for Hero Power")
        }
        _ if focus.spent(c) => tr!("Разовый боевой клич", "One-time Battlecry"),
        _ if s.board.len() == super::BOARD_CAPACITY && share.is_some_and(|n| n <= 5.) => {
            tr!("Малый вклад в силу стола", "Small share of board power")
        }
        (Ok(v), _) if v.gold > 1 => tr!("Повышенная цена", "Higher sale price"),
        _ => tr!("Возможна замена", "Possible swap"),
    };
    Review {
        gold,
        share,
        reason,
        selected: selected.is_some(),
        protected: value.is_err(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purchase::{impact, recommend_action};
    fn card(id: u32, n: i32) -> RecruitCard {
        RecruitCard {
            slot: id,
            entity_id: id,
            card_id: Some(format!("C{id}")),
            triple_id: Some(id),
            tavern_tier: Some(2),
            attack: Some(n),
            health: Some(n),
            ..Default::default()
        }
    }
    fn state() -> RecruitSnapshot {
        let mut s = super::super::tests::snapshot();
        s.board = vec![card(1, 3), card(2, 3), card(3, 10)];
        s.actions.sell = vec![1, 2, 3];
        s.upgrade = None;
        s.shop = vec![RecruitCard {
            slot: 1,
            buy_cost: Some(3),
            ..card(10, 8)
        }];
        s
    }
    #[test]
    fn priority_purchase_checks_the_real_gap_and_returns_the_surplus() {
        let mut s = state();
        let f = Focus::default();
        s.gold = Some(0);
        s.shop[0].short_cost = s.shop[0].buy_cost.take();
        s.hand_triples = vec![10, 10];
        s.actions.freeze = true;
        s.board[1].card_id = Some("BGS_049".into());
        assert!(
            matches!(recommend_action(&s,None,None,&f),PurchaseHint::SellFor{triple:true,sell,left:0,..} if sell.slot==2)
        );
        s.board[1].sell_value = Some(5);
        let hint = recommend_action(&s, None, None, &f);
        assert!(matches!(hint, PurchaseHint::SellFor { left: 2, .. }));
        let row = review(&s, &s.board[1], &f, &hint);
        assert_eq!(row.gold, Some(5));
        assert!(row.selected && !row.protected);
        s.board[1].sell_value = Some(2);
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::Freeze(_)
        ));
        s.board[1].sell_value = Some(0);
        assert!(assess(&s, &s.board[1], &f).is_err());
    }

    #[test]
    fn full_board_prefers_higher_proceeds_but_rejects_a_bad_trade() {
        let mut s = state();
        s.gold = Some(3);
        s.board.extend((4..=7).map(|i| card(i, 10)));
        s.board[1].card_id = Some("BGS_049".into());
        let f = Focus::default();
        assert!(
            matches!(recommend_action(&s,None,None,&f),PurchaseHint::SellFor{sell,left:3,..} if sell.slot==2)
        );
        s.board[1].attack = Some(6);
        s.board[1].health = Some(4);
        assert!(
            matches!(recommend_action(&s,None,None,&f),PurchaseHint::SellFor{sell,left:1,..} if sell.slot==1)
        );
        s.shop[0].attack = Some(3);
        s.shop[0].health = Some(3);
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
    }

    #[test]
    fn preserves_end_of_turn_scaling_unless_the_replacement_restores_it() {
        let mut s = state();
        s.board[0] = card(1, 1);
        s.board[0].race = Some("DRAGON".into());
        s.board[1] = card(2, 2);
        s.board[2].card_id = Some("BGS_036".into());
        let f = Focus::default();
        assert_eq!(assess(&s, &s.board[0], &f).unwrap().growth, 4);
        assert_eq!(impact::replacement(&s, &s.shop[0], &f).unwrap().0.slot, 2);
        s.shop[0].race = Some("DRAGON".into());
        assert_eq!(impact::replacement(&s, &s.shop[0], &f).unwrap().0.slot, 1);
    }

    #[test]
    fn droplet_reserves_hand_space_and_never_counts_as_a_second_body_in_a_replacement() {
        let mut s = state();
        s.board[0].card_id = Some(SELLEMENTAL.into());
        s.actions.sell = vec![1];
        s.board.extend((4..=7).map(|i| card(i, 10)));
        let f = Focus::default();
        assert_eq!(assess(&s, &s.board[0], &f).unwrap().loss, 0.);
        assert_eq!(impact::replacement(&s, &s.shop[0], &f).unwrap().1, 10.);
        s.actions.hand_size = 9;
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
        s.actions.hand_size = 10;
        assert!(assess(&s, &s.board[0], &f).is_err());
    }

    #[test]
    fn full_board_recognizes_a_small_relative_body_but_keeps_effects_and_uncertainty() {
        let mut s = state();
        s.board = (1..=7).map(|id| card(id, 40)).collect();
        s.board[0] = card(1, 10);
        s.shop[0] = card(10, 20);
        let mut f = Focus::default();
        assert_eq!(impact::replacement(&s, &s.shop[0], &f).unwrap().0.slot, 1);
        s.actions.threatened = true;
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
        s.actions.threatened = false;
        s.board[6].health = None;
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
        s.board[6].health = Some(40);
        f.consider_sale(&s.board[0], false, Some("Whenever you sell, gain gold."));
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
    }

    #[test]
    fn a_tribe_match_allows_only_a_direct_same_tribe_upgrade() {
        let mut s = state();
        s.board.extend((4..=7).map(|id| card(id, 20)));
        s.actions.sell = vec![1];
        for c in &mut s.board {
            c.race = Some("BEAST".into());
        }
        let mut f = crate::planner::evaluate(&s, &[], None, |_| "").focus;
        assert_eq!(f.role(&s.board[0]), Role::Tribe);
        assert!(assess(&s, &s.board[0], &f).is_err());
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
        s.shop[0].race = Some("BEAST".into());
        let hint = recommend_action(&s, None, None, &f);
        let row = review(&s, &s.board[0], &f, &hint);
        assert!(row.selected && !row.protected);
        s.hand_triples.push(1);
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
        s.hand_triples.clear();
        f.consider_sale(&s.board[0], false, Some("At the end of your turn, grow."));
        assert!(impact::replacement(&s, &s.shop[0], &f).is_none());
    }

    #[test]
    fn golden_cards_have_no_merge_target_but_do_have_a_sale_price() {
        let mut s = state();
        s.board[0].triple_id = None;
        s.board[0].card_id = Some("TB_BaconUps_127".into());
        let row = review(&s, &s.board[0], &Focus::default(), &PurchaseHint::Stop);
        assert!(row.protected);
        assert_eq!(row.gold, Some(6));
        assert_eq!(row.reason, "Золотая карта");
    }

    #[test]
    fn inspection_explains_protection_and_unknown_values() {
        let mut s = state();
        let mut f = Focus::default();
        f.consider_sale(&s.board[0], true, Some(""));
        s.hand_triples.push(2);
        let hint = PurchaseHint::Stop;
        let row = |i: usize| review(&s, &s.board[i], &f, &hint);
        assert_eq!(row(0).reason, "Закреплено");
        assert_eq!(row(1).reason, "Пара для триплета");
        assert_eq!(row(2).reason, "Сильное существо");
        assert_eq!(row(2).share, Some(62.5));
        s.board[2].health = None;
        s.actions.sell.clear();
        let r = review(&s, &s.board[1], &f, &hint);
        assert!(r.protected && r.share.is_none() && r.gold.is_none() && !r.selected);
    }
}
