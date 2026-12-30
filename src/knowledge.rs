//! Mechanics checked against the Solo catalogue. Unknown or changed text disables the hint.
use crate::hero_stats::CardFace;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Goal {
    Shields,
    Large,
    Gold,
    Tavern,
    Deathrattle,
}
use Goal::*;
impl Goal {
    #[cfg(test)]
    pub const ALL: [Self; 5] = [Shields, Large, Gold, Tavern, Deathrattle];
    pub fn label(self) -> &'static str {
        match self {
            Shields => tr!("Снять щиты", "Break shields"),
            Large => tr!("Убрать крупную цель", "Remove a large target"),
            Gold => tr!("Получить золото", "Gain gold"),
            Tavern => tr!("Усилить магазин", "Buff the shop"),
            Deathrattle => tr!("Запустить хрип", "Trigger a Deathrattle"),
        }
    }
    pub fn parse(q: &str) -> Option<Self> {
        match q.trim() {
            "снять щит"
            | "break shield"
            | "снять щиты"
            | "break shields"
            | "сбить щиты"
            | "pop shields" => Some(Shields),
            "убить большое существо"
            | "kill a big minion"
            | "убрать крупную цель"
            | "remove a large target" => Some(Large),
            "золото"
            | "gold"
            | "получить золото"
            | "gain gold"
            | "получить дополнительное золото"
            | "get extra gold" => Some(Gold),
            "усилить магазин" | "buff the shop" | "усилить таверну" | "buff the tavern" => {
                Some(Tavern)
            }
            "запустить хрип"
            | "trigger a deathrattle"
            | "запустить предсмертные хрипы"
            | "trigger deathrattles" => Some(Deathrattle),
            _ => None,
        }
    }
}
pub(crate) struct Rule {
    pub id: &'static str,
    pub goal: Goal,
    guard: &'static str,
    pub reason: fn() -> &'static str,
}
// Verified against build 258741. Reuse only for an identical canonical effect.
const RULES: &[Rule] = &[
    Rule {
        id: "BG36_620",
        goal: Shields,
        guard: "Taunt. Start of Combat: Deal 3 damage to all other minions.",
        reason: || {
            tr!(
                "В начале боя заденет обе стороны, включая свои щиты.",
                "Hits both sides at combat start, including your shields."
            )
        },
    },
    Rule {
        id: "BG25_016",
        goal: Shields,
        guard: "Divine Shield, Windfury Rally: Remove all Bonus Keywords from the target.",
        reason: || {
            tr!(
                "При атаке снимет эффекты одной цели.",
                "Removes effects from a target on attack."
            )
        },
    },
    Rule {
        id: "BG23_318",
        goal: Large,
        guard: "Deathrattle: Destroy the minion that killed this.",
        reason: || {
            tr!(
                "Уничтожает своего убийцу. Важен порядок атак.",
                "Destroys its killer. Attack order matters."
            )
        },
    },
    Rule {
        id: "BGS_131",
        goal: Large,
        guard: "Venomous",
        reason: || {
            tr!(
                "Яд требует нанести урон. Сначала сними щит.",
                "Venomous needs to deal damage. Break the shield first."
            )
        },
    },
    Rule {
        id: "BG26_147",
        goal: Gold,
        guard: "Magnetic. At the start of your turn, gain 1 Gold.",
        reason: || {
            tr!(
                "Даёт золото со следующего хода.",
                "Provides gold starting next turn."
            )
        },
    },
    Rule {
        id: "BG37_870",
        goal: Gold,
        guard: "Activate (0): Destroy another friendly Undead to gain 2 Gold.",
        reason: || {
            tr!(
                "Нужна другая нежить, которой можно пожертвовать.",
                "Requires another Undead to sacrifice."
            )
        },
    },
    Rule {
        id: "BG37_052",
        goal: Gold,
        guard: "Activate (0): Discard a card and its neighbors. Gain 1 Gold for each discarded.",
        reason: || {
            tr!(
                "Потребуется сбросить карты из руки.",
                "Requires discarding cards from hand."
            )
        },
    },
    Rule {
        id: "BG31_815",
        goal: Tavern,
        guard: "Battlecry: Give Elementals in the Tavern +1/+1 this game.",
        reason: || {
            tr!(
                "Боевой клич усиливает только элементалей.",
                "Battlecry buffs Elementals only."
            )
        },
    },
    Rule {
        id: "BG28_707",
        goal: Tavern,
        guard: "Whenever you cast a Tavern spell, give Elementals in the Tavern +3/+3 this game.",
        reason: || {
            tr!(
                "Разыгрывай заклинания таверны для усиления элементалей.",
                "Play Tavern spells to buff Elementals."
            )
        },
    },
    Rule {
        id: "BG36_762",
        goal: Tavern,
        guard: "Whenever you cast a spell on this, give minions in the Tavern +1/+1 this game.",
        reason: || {
            tr!(
                "Усиливает магазин за заклинания на этом существе.",
                "Spells on this minion buff the shop."
            )
        },
    },
    Rule {
        id: "BG35_152",
        goal: Tavern,
        guard: "Battlecry: Give minions in the Tavern from Tier 3 and below +3/+3 this game.",
        reason: || {
            tr!(
                "Усиливает существ таверны до третьего уровня включительно.",
                "Buffs Tavern minions up to Tier 3."
            )
        },
    },
    Rule {
        id: "BGS_078",
        goal: Deathrattle,
        guard: "Rally: Trigger your left-most Deathrattle (except this minion's).",
        reason: || {
            tr!(
                "Выбери крайний левый хрип, переставив существ.",
                "Reorder your minions to select the leftmost Deathrattle."
            )
        },
    },
];
pub(crate) fn rule(id: &str, face: &CardFace) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id && face.text == r.guard)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local catalogue build 258741"]
    fn catalogue_goal_coverage() {
        let data: crate::hero_stats::Aliases = serde_json::from_slice(
            &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
        )
        .unwrap();
        for r in RULES {
            assert!(data.pool.iter().any(|c| c.id == r.id));
            assert_eq!(rule(r.id, &data.faces[r.id]).unwrap().goal, r.goal);
        }
    }
    #[test]
    fn targets_are_distinct_from_keywords() {
        assert_eq!(Goal::parse("щит"), None);
        assert_eq!(Goal::parse("снять щиты"), Some(Shields));
        let mut f = CardFace {
            name: "x".into(),
            tier: 3,
            text: "Divine Shield".into(),
            tribe: String::new(),
            stats: None,
            price: None,
            health_price: false,
        };
        assert!(rule("BG36_620", &f).is_none());
        f.text = RULES[0].guard.into();
        assert_eq!(rule("BG36_620", &f).unwrap().goal, Shields);
        assert!(rule("unknown", &f).is_none());
        for g in Goal::ALL {
            assert_eq!(Goal::parse(&g.label().to_lowercase()), Some(g));
            assert!(RULES.iter().any(|r| r.goal == g));
        }
    }
}
