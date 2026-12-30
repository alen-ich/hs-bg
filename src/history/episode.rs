//! A bounded, independent capture of a confirmed tavern choice. No later log facts.
use super::{Kind, RecruitCard, RecruitSnapshot};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Choice {
    pub kind: Kind,
    #[serde(skip)]
    pub entity: Option<u32>,
    pub id: Option<String>,
    pub slot: Option<u32>,
    pub name: String,
    pub cost: i32,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Episode {
    pub moment: u32,
    #[serde(default)]
    pub rules: u8,
    #[serde(default)]
    pub topics: [bool; 4],
    pub gold: i32,
    pub tier: Option<i32>,
    pub board: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub board_ids: Vec<Option<String>>,
    pub choices: Vec<Choice>,
    pub picked: usize,
}
impl Choice {
    pub(super) fn display_name(&self) -> String {
        if let Some(id) = &self.id {
            return crate::i18n::card(id, &self.name);
        }
        if self.kind == Kind::Roll {
            return tr!("Обновить магазин", "Refresh shop").into();
        }
        if let Some(t) = self.name.strip_prefix("Поднять таверну до Т") {
            return tf!("Поднять таверну до Т{t}", "Level Tavern to T{t}");
        }
        crate::i18n::name(&self.name)
    }

    pub(super) fn display_reason(&self) -> String {
        if !crate::i18n::english() {
            return self.reason.clone();
        }
        // Historical episodes store the exact observation, including the balance.
        let Some((why, left)) = self.reason.split_once(" Останется ") else {
            return self.reason.clone();
        };
        let why = match why {
            "Заклинание попадёт в руку." => "The spell goes to hand.",
            "Собирает триплет." => "Completes a triple.",
            "Собирает пару." => "Makes a pair.",
            "Для розыгрыша понадобится место." => "Needs room to play.",
            "Можно усилить стол без продажи." => {
                "You can improve the board without selling."
            }
            "Новый выбор неизвестен." => "New choices unknown.",
            "Следующее обновление даст доступ к новому уровню." => {
                "The next refresh unlocks the new Tier."
            }
            "Сила героя без выбора цели." => "Untargeted Hero Power.",
            _ => return self.reason.clone(),
        };
        format!("{why} {} gold left.", left.trim_end_matches(" зол."))
    }
}

impl Episode {
    pub fn capture<'a>(
        s: &'a RecruitSnapshot,
        moment: u32,
        name: impl Fn(&'a RecruitCard) -> &'a str,
    ) -> Option<Self> {
        if moment == 0 {
            return None;
        }
        let gold = s.gold.filter(|g| *g >= 0)?;
        let mut choices = vec![];

        for c in s.shop.iter().take(10) {
            let Some(price) = c.buy_cost.filter(|p| (0..=gold).contains(p)) else {
                continue;
            };
            if c.health_cost.is_some()
                || s.actions.hand_size >= 10
                || c.card_id.is_none()
                || c.entity_id == 0
            {
                continue;
            }
            let copies = c.triple_id.map_or(0, |id| {
                s.board.iter().filter(|b| b.triple_id == Some(id)).count()
                    + s.hand_triples.iter().filter(|&&i| i == id).count()
            });
            let why = if c.spell {
                "Заклинание попадёт в руку."
            } else if copies == 2 {
                "Собирает триплет."
            } else if copies == 1 {
                "Собирает пару."
            } else if s.board.len() >= 7 {
                "Для розыгрыша понадобится место."
            } else {
                "Можно усилить стол без продажи."
            };
            choices.push(Choice {
                kind: Kind::Buy,
                entity: Some(c.entity_id),
                id: c.card_id.clone(),
                slot: Some(c.slot),
                name: name(c).chars().take(80).collect(),
                cost: price,
                reason: format!("{why} Останется {} зол.", gold - price),
            });
        }
        if let Some(cost) = s.roll_cost.filter(|p| (0..=gold).contains(p)) {
            choices.push(Choice {
                kind: Kind::Roll,
                entity: None,
                id: None,
                slot: None,
                name: "Обновить магазин".into(),
                cost,
                reason: format!("Новый выбор неизвестен. Останется {} зол.", gold - cost),
            });
        }
        if let Some(up) = s.upgrade.filter(|u| (0..=gold).contains(&u.cost)) {
            choices.push(Choice {
                kind: Kind::Upgrade,
                entity: None,
                id: None,
                slot: None,
                name: format!("Поднять таверну до Т{}", up.tier),
                cost: up.cost,
                reason: format!(
                    "Следующее обновление даст доступ к новому уровню. Останется {} зол.",
                    gold - up.cost
                ),
            });
        }
        if let Some(p) = &s.hero_power
            && let Some(cost) = p.cost.filter(|v| (0..=gold).contains(v))
            && matches!(
                s.actions.power_targets,
                crate::recruit::PowerTargets::Untargeted
            )
        {
            choices.push(Choice {
                kind: Kind::Power,
                entity: None,
                id: Some(p.card_id.clone()),
                slot: None,
                name: p.name.chars().take(80).collect(),
                cost,
                reason: format!("Сила героя без выбора цели. Останется {} зол.", gold - cost),
            });
        }
        if choices.len() < 2 {
            return None;
        }
        let topics = [
            s.shop.iter().any(|c| {
                c.triple_id.is_some_and(|id| {
                    s.board.iter().filter(|b| b.triple_id == Some(id)).count()
                        + s.hand_triples.iter().filter(|&&v| v == id).count()
                        == 2
                }) && choices.iter().any(|a| a.entity == Some(c.entity_id))
            }),
            choices.iter().any(|a| a.kind == Kind::Power),
            gold >= 2,
            choices.iter().any(|a| a.kind == Kind::Roll),
        ];
        Some(Self {
            topics,
            moment,
            rules: super::coach::VERSION,
            gold,
            tier: s.tier,
            board_ids: s.board.iter().take(7).map(|c| c.card_id.clone()).collect(),
            board: s
                .board
                .iter()
                .take(7)
                .map(|c| {
                    format!(
                        "{} {}",
                        name(c).chars().take(80).collect::<String>(),
                        c.attack
                            .zip(c.health)
                            .map_or(String::new(), |(a, h)| format!("{a}/{h}"))
                    )
                })
                .collect(),
            choices,
            picked: usize::MAX,
        })
    }
    pub fn confirm(mut self, kind: Kind, target: Option<u32>, source: &str) -> Option<Self> {
        let mut matches = self.choices.iter().enumerate().filter(|(_, c)| {
            c.kind == kind
                && match kind {
                    Kind::Buy => target.is_some() && target == c.entity,
                    Kind::Power => c.id.as_deref() == Some(source),
                    Kind::Sell => false,
                    _ => true,
                }
        });
        self.picked = matches.next()?.0;
        if matches.next().is_some() {
            return None;
        }
        for choice in &mut self.choices {
            choice.entity = None;
        }
        Some(self)
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spending {
    pub paid: u32,
    pub free: u32,
    pub unknown: u32,
}
impl Spending {
    pub fn add(&mut self, cost: Option<i32>) {
        match cost {
            Some(0) => self.free += 1,
            Some(p) if p > 0 => self.paid = self.paid.saturating_add(p as u32),
            _ => self.unknown += 1,
        }
    }
    pub fn since(self, prior: Self) -> String {
        let paid = self.paid.saturating_sub(prior.paid);
        let free = self.free.saturating_sub(prior.free);
        let prefix = if self.unknown > prior.unknown {
            tr!("от ", "at least ")
        } else {
            ""
        };
        let unknown = self.unknown.saturating_sub(prior.unknown);
        let extra = if unknown > 0 {
            tf!(
                " · цена неизвестна у {unknown}",
                " · unknown cost for {unknown}"
            )
        } else {
            String::new()
        };
        tf!(
            "С закрепления · {prefix}{paid} зол. на роллы · {free} бесплатных{extra}",
            "Since pinning · {prefix}{paid} gold on refreshes · {free} free{extra}"
        )
    }
}
pub(crate) fn reserve(gold: Option<i32>, price: Option<i32>, roll: Option<i32>) -> Option<String> {
    let left = gold?.checked_sub(price.filter(|p| *p >= 0)?)?;
    if left < 0 {
        return None;
    }
    match roll? {
        0 => Some(tr!("Следующее обновление бесплатно", "Next refresh is free").into()),
        cost if cost > 0 => Some(tf!(
            "Платных обновлений по {cost} зол. — до {}",
            "Paid refreshes at {cost} gold — up to {}",
            left / cost
        )),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserve_uses_only_known_prices() {
        assert!(reserve(Some(6), None, Some(1)).is_none());
        assert!(reserve(Some(6), Some(3), None).is_none());
        assert!(
            reserve(Some(6), Some(3), Some(0))
                .unwrap()
                .contains("бесплатно")
        );
        assert!(reserve(Some(6), Some(3), Some(2)).unwrap().contains("до 1"));
        let mut t = Spending::default();
        t.add(Some(0));
        t.add(Some(2));
        t.add(None);
        assert_eq!((t.paid, t.free, t.unknown), (2, 1, 1));
    }
}
