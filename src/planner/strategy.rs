use super::{Build, Plan, Role, direction, menagerie};
use crate::{
    purchase::PurchaseHint,
    recruit::{RecruitCard, RecruitLog, RecruitSnapshot},
    strength,
};

#[derive(Debug, Default)]
pub(crate) struct Outlook {
    pub headline: String,
    pub evidence: String,
    pub tempo: bool,
    pub rivals: usize,
    pub growth: [i32; 2],
    pub engines: usize,
    pub pivot_slot: Option<u32>,
}

fn owned<'a>(
    s: &'a RecruitSnapshot,
    b: &Build,
    name: &impl Fn(&'a RecruitCard) -> &'a str,
) -> usize {
    b.core
        .iter()
        .filter(|key| {
            s.board
                .iter()
                .any(|c| b.matches_card(key, c.card_id.as_deref(), name(c)))
        })
        .count()
}

impl Plan {
    pub fn strategize<'a>(
        &mut self,
        s: &'a RecruitSnapshot,
        rows: &[&Build],
        log: &RecruitLog,
        name: impl Fn(&'a RecruitCard) -> &'a str,
    ) {
        if s.board.len() < 2 {
            return;
        }
        // Infer the played composition independently of the user-selected target.
        let mut builds: Vec<_> = rows
            .iter()
            .filter(|b| self.focus.board.fits(b, &s.board, &name))
            .map(|&b| (owned(s, b, &name), b))
            .filter(|(n, _)| *n >= 2)
            .collect();
        builds.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        let actual = builds
            .first()
            .filter(|(n, _)| builds.get(1).is_none_or(|v| v.0 < *n));
        let target = self
            .focus
            .title
            .as_deref()
            .and_then(|title| rows.iter().find(|b| b.title == title).copied());
        let race = self.focus.race.as_deref();
        let recent: Vec<_> = log
            .opponents()
            .filter(|o| (1..=3).contains(&s.turn.saturating_sub(o.turn)))
            .collect();
        let contested = |b: &Build| {
            recent
                .iter()
                .filter(|o| {
                    o.cards
                        .iter()
                        .any(|c| b.has_core(c.card_id.as_deref(), log.card_name(c)))
                })
                .count()
        };
        let rivals = target.map_or_else(
            || {
                recent
                    .iter()
                    .filter(|o| {
                        race.is_some()
                            && o.cards.iter().filter(|c| c.race.as_deref() == race).count() >= 3
                    })
                    .count()
            },
            contested,
        );
        let engines = s.board.iter().filter(|c| direction::is_engine(c)).count();
        let growth = strength::next_two(&s.board);
        let mut evidence = Vec::new();
        if menagerie::detected(&s.board) {
            evidence.push(tr!("На столе · солянка", "On board · Menagerie").to_string());
        } else if let Some((n, b)) = actual {
            evidence.push(tf!(
                "На столе · {} · {n}/{} основы",
                "On board · {} · {n}/{} core",
                crate::i18n::build(&b.title),
                b.core.len()
            ));
        } else if let Some(r) = race.filter(|r| {
            s.board
                .iter()
                .filter(|c| c.race.as_deref() == Some(*r))
                .count()
                >= 3
        }) {
            evidence.push(tf!("На столе · {}", "On board · {}", crate::hud::tribe(r)));
        } else if builds.len() > 1 {
            evidence.push(tr!("Подходят несколько сборок", "Several builds fit").into());
        }
        let improved = self.focus.board.growing;
        if improved >= 2 {
            evidence.push(tf!(
                "Усилено существ за последнее время · {improved}",
                "Minions with recent stat gains · {improved}"
            ));
        }
        if growth != [0, 0] {
            evidence.push(tf!(
                "За 2 хода без замен · суммарно +{}/+{}",
                "Over 2 turns with no swaps · total +{}/+{}",
                growth[0],
                growth[1]
            ));
        } else if engines > 0 {
            evidence.push(tf!(
                "Ключевых карт Т5–7 на столе · {engines}",
                "Key T5–7 cards on board · {engines}"
            ));
        }
        if rivals > 0 {
            evidence.push(tf!(
                "Конкуренты за {} · {rivals} из {} виденных",
                "Competing for {} · {rivals} of {} seen",
                if target.is_some() {
                    tr!("основу", "core")
                } else {
                    tr!("расу", "type")
                },
                recent.len()
            ));
        }
        let mut pivot_slot = None;
        if let Some(p) = &self.pivot
            && target.is_none_or(|b| b.title != p.title)
            && let Some(next) = rows.iter().find(|b| b.title == p.title)
        {
            let other = contested(next);
            if other >= 2 && other > rivals && target.is_some() {
                self.pivot = None;
                let prior = self
                    .comparison
                    .as_ref()
                    .map_or(String::new(), |p| format!("{}\n", p.reason));
                self.comparison = Some(super::Pivot {
                    title: tr!("Сохрани курс", "Stay the course").into(),
                    reason: tf!(
                        "{prior}На карты основы {} уже претендуют {other} соперника",
                        "{prior}Opponents already contesting the {} core: {other}",
                        crate::i18n::build(&next.title)
                    ),
                });
            } else if target.is_some() && !s.actions.threatened {
                pivot_slot = s
                    .shop
                    .iter()
                    .filter(|c| {
                        !c.spell
                            && c.buy_cost
                                .zip(s.gold)
                                .is_some_and(|(p, g)| (0..=g).contains(&p))
                    })
                    .find(|c| {
                        next.has_core(c.card_id.as_deref(), name(c))
                            && !s
                                .board
                                .iter()
                                .any(|b| direction::base(b) == direction::base(c))
                    })
                    .map(|c| c.slot);
            }
        }
        let growing = log.next_board().is_some_and(|o| {
            let Some(pct) = strength::rival_growth(log.encounters(o.player), s.turn) else {
                return false;
            };
            evidence.push(tf!(
                "Соперник · возможный рост статов на {pct}%",
                "Opponent · possible stat growth {pct}%"
            ));
            strength::total(&o.cards)
                .zip(strength::total(&s.board))
                .is_some_and(|(foe, own)| foe * (1. + f64::from(pct) / 100.) > own * 1.25)
        });
        let tempo = growing
            || s.actions.threatened
            || s.effective_health.is_some_and(|hp| hp <= 15 && s.turn >= 6);
        let headline = if tempo {
            tr!("Усиль стол до боя", "Improve before combat")
        } else if pivot_slot.is_some() {
            tr!("Есть основа для перехода", "Ready to pivot")
        } else if rivals >= 2 {
            tr!(
                "Ищи усиление без долгих роллов",
                "Look for upgrades without many refreshes"
            )
        } else if engines > 0 || growth != [0, 0] || improved >= 2 {
            tr!("Развивай текущий стол", "Develop your current board")
        } else if self.focus.established {
            tr!("Добирай основу сборки", "Complete your build’s core")
        } else if s.turn >= 5 {
            tr!("Ищи ключевую карту", "Find a key card")
        } else {
            tr!("Заполняй стол", "Fill your board")
        };
        if tempo {
            evidence.push(
                if growing {
                    tr!(
                        "При таком росте враг обгонит нас по силе",
                        "At this rate the opponent will overtake you"
                    )
                } else if s.actions.threatened {
                    tr!(
                        "Последний стол соперника сильнее",
                        "Last opposing board was stronger"
                    )
                } else {
                    tr!("Осталось мало здоровья", "Low Health")
                }
                .into(),
            );
        }
        self.focus.outlook = Some(Outlook {
            headline: headline.into(),
            evidence: evidence.join("\n"),
            tempo,
            rivals,
            growth,
            engines,
            pivot_slot,
        });
    }
}

impl super::Focus {
    // Only adjust candidates already allowed by the economic planner.
    pub(crate) fn long_term_value(&self, s: &RecruitSnapshot, h: &PurchaseHint<'_>) -> f64 {
        let Some(o) = &self.outlook else { return 0. };
        match h {
            PurchaseHint::Upgrade { .. } if o.tempo => -1.5,
            PurchaseHint::Upgrade { .. }
                if s.board.len() >= 5
                    && o.growth == [0, 0]
                    && self.board.growing < 2
                    && o.engines == 0
                    && s.tier.is_some_and(|t| t < 5) =>
            {
                0.8
            }
            PurchaseHint::Roll { cost, .. } if *cost > 0 => {
                -(o.rivals.min(3) as f64 * 0.35 + if o.tempo { 0.6 } else { 0. })
            }
            PurchaseHint::Buy {
                card,
                needs_slot: false,
                ..
            }
            | PurchaseHint::SellFor {
                target: card,
                triple: false,
                ..
            } => {
                if crate::purchase::hand_summon(card, s).is_some() || card.combat.magnetic {
                    return 0.;
                }
                let sold = if let PurchaseHint::SellFor { sell, .. } = h {
                    Some(*sell)
                } else {
                    None
                };
                let branch = if self.counters_enemy(card) {
                    1.
                } else if !o.tempo && o.pivot_slot == Some(card.slot) {
                    0.9
                } else {
                    0.
                };
                if o.tempo {
                    let delta = strength::power(card).unwrap_or_default()
                        - sold.and_then(strength::power).unwrap_or_default();
                    return branch
                        + (delta / strength::total(&s.board).unwrap_or(100.).max(20.) * 5.)
                            .clamp(-1.2, 1.6);
                }
                if s.board.len() >= 7 && sold.is_none() {
                    return 0.;
                }
                let gain = strength::two_turn_gain(&s.board, sold, card);
                let scaler = direction::is_engine(card)
                    && (self.role(card) >= Role::Support
                        || (self.board.invested && self.role(card) == Role::Tribe));
                branch + (gain as f64 / 14.).clamp(-1.2, 1.2) + if scaler { 0.7 } else { 0. }
            }
            _ => 0.,
        }
    }
}
