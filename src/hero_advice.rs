use crate::{
    compositions::Build,
    hero_stats::HeroStats,
    recruit::{RecruitCard, RecruitSnapshot},
};
use std::collections::BTreeMap;
#[derive(Clone)]
pub(crate) struct RaceResult {
    pub(crate) num_games: u32,
    pub(crate) avg_placement: f64,
}

impl RaceResult {
    fn score(&self) -> f64 {
        let n = f64::from(self.num_games);
        (4.5 - self.avg_placement) * n / (n + 200.0)
    }
}

#[derive(Clone)]
pub(crate) struct CurvePoint {
    pub(crate) turn: u32,
    pub(crate) recommended_tavern_tier: i32,
    pub(crate) pct_at_tier: f64,
    pub(crate) num_games: u32,
}

#[derive(Clone)]
pub(crate) struct PowerPoint {
    pub(crate) turn: u32,
    pub(crate) tavern_tier: i32,
    pub(crate) invoked_rate: f64,
    pub(crate) total_data_points: u32,
}

impl PowerPoint {
    pub(crate) fn usage_label(&self) -> String {
        tf!(
            "На этом ходу и уровне силу применяли в {:.0}% случаев",
            "Hero Power used {:.0}% of the time on this turn and tier",
            self.invoked_rate
        )
    }
}

#[derive(Default)]
pub(crate) struct HeroAdvice {
    pub(crate) keys: Vec<crate::hero_stats::KeyMinion>,
    pub(crate) races: BTreeMap<&'static str, RaceResult>,
    pub(crate) curves: Vec<CurvePoint>,
    pub(crate) powers: Vec<PowerPoint>,
}
impl HeroAdvice {
    pub(crate) fn race(&self, race: &str) -> Option<&RaceResult> {
        self.races.get(race)
    }

    pub(crate) fn curve(&self, turn: u32) -> Option<&CurvePoint> {
        self.observed_curve(turn)
            .filter(|c| c.num_games >= crate::tavern_compass::SAMPLE)
    }
    pub(crate) fn observed_curve(&self, turn: u32) -> Option<&CurvePoint> {
        self.curves.iter().find(|point| point.turn == turn)
    }

    pub(crate) fn power(&self, turn: u32, tier: i32) -> Option<&PowerPoint> {
        self.observed_power(turn, tier)
            .filter(|p| p.total_data_points >= crate::tavern_compass::SAMPLE)
    }
    pub(crate) fn observed_power(&self, turn: u32, tier: i32) -> Option<&PowerPoint> {
        self.powers
            .iter()
            .find(|point| point.turn == turn && point.tavern_tier == tier)
    }
}
pub(crate) struct HeroContext<'a> {
    pub(crate) stats: &'a HeroStats,
    pub(crate) detail: Option<&'a HeroAdvice>,
    pub(crate) power_id: Option<&'a str>,
    pub(crate) lobby: &'a BTreeMap<String, bool>,
}

impl HeroContext<'_> {
    pub(crate) fn original_power(&self, id: &str) -> bool {
        self.stats
            .hero_power
            .as_ref()
            .is_some_and(|power| power.id == id)
    }

    fn allowed(&self, race: &str) -> bool {
        self.lobby.get(race) != Some(&false)
    }

    // Only these two power upgrades keep the same tribal plan. An unrelated
    // replacement (or missing power in the log) must not inherit that plan.
    pub(crate) fn power_tribe(&self) -> Option<&'static str> {
        let original = self.stats.hero_power.as_ref()?.id.as_str();
        let active = self.power_id?;
        if original != active
            && !matches!(
                (original, active),
                ("TB_BaconShop_HP_036", "TB_BaconShop_HP_036t")
                    | ("BG22_HERO_007p", "BG22_HERO_007p2")
            )
        {
            return None;
        }
        match active {
            "TB_BaconShop_HP_015" | "BG22_HERO_200p" => Some("MECHANICAL"),
            "TB_BaconShop_HP_072" | "BG26_HERO_101p" => Some("PIRATE"),
            "TB_BaconShop_HP_088" => Some("ELEMENTAL"),
            "TB_BaconShop_HP_062" | "TB_BaconShop_HP_064" => Some("DRAGON"),
            "TB_BaconShop_HP_056" => Some("MURLOC"),
            "BG20_HERO_103p" => Some("QUILBOAR"),
            "BG36_HERO_000p" => Some("ABERRATION"),
            "TB_BaconShop_HP_702t" | "BG25_HERO_100p" => Some("UNDEAD"),
            "TB_BaconShop_HP_036" | "TB_BaconShop_HP_036t" => Some("DEMON"),
            "BG22_HERO_007p" | "BG22_HERO_007p2" => Some("NAGA"),
            _ => None,
        }
    }

    // Mechanics can span tribes. Match explicit strategy descriptions or
    // actual core cards, never the hero's name or a translated build label.
    pub(crate) fn power_fit(&self, build: &Build) -> Option<&'static str> {
        if let Some(race) = self.power_tribe() {
            return (self.allowed(race) && build.has_race(race)).then(|| {
                if self.power_id == Some("BG26_HERO_101p") {
                    tr!(
                        "За покупку пирата возвращается 1 золотой",
                        "Buying a Pirate refunds 1 Gold"
                    )
                } else {
                    tr!("Подходит силе героя", "Fits your Hero Power")
                }
            });
        }
        let core = |id| build.core.iter().any(|name| build.id(name) == Some(id));
        let strategy = build
            .description
            .as_deref()
            .unwrap_or_default()
            .trim_end_matches('.');
        match self.power_id.filter(|id| self.original_power(id))? {
            "TB_BaconShop_HP_105" if core("BG25_354") || core("BGS_078") => Some(tr!(
                "Рыба копирует предсмертные хрипы",
                "The Fish copies Deathrattles"
            )),
            "TB_BaconShop_HP_022" | "TB_BaconShop_HP_048"
                if core("BGS_041") || core("BG22_403") || core("BG_LOE_077") =>
            {
                Some(tr!("Синергия с боевыми кличами", "Battlecry synergy"))
            }
            "TB_BaconShop_HP_010"
                if core("BG37_178") || strategy == "Play spells to buff Divine Shields" =>
            {
                Some(tr!(
                    "Сила героя даёт божественный щит",
                    "Hero Power grants Divine Shield"
                ))
            }
            "TB_BaconShop_HP_037a"
                if core("BG37_318")
                    || matches!(
                        strategy,
                        "Scale all tribes end of turn"
                            | "Cast targetted spells to scale all tribes"
                    ) =>
            {
                Some(tr!(
                    "Усиление существ разных рас",
                    "Buffs different minion types"
                ))
            }
            "TB_BaconShop_HP_085t"
            | "BG31_HERO_006p"
            | "BG28_HERO_800p"
            | "BG28_HERO_801p"
            | "BG34_HERO_001p"
            | "BG31_HERO_003p"
            | "TB_BaconShop_HP_039t"
                if [
                    "BG37_178", "BG36_762", "BG32_822", "BG34_692", "BG28_707", "BG36_640",
                    "BG37_323",
                ]
                .into_iter()
                .any(core)
                    || matches!(
                        strategy,
                        "Cast spells to consume buffed shop"
                            | "Cast tavern 3 spells to scale Murlocs"
                            | "Cast targetted spells to scale all tribes"
                            | "Target spells to scale beasts"
                            | "Cast spells to scale dragons"
                            | "Play spells to buff Divine Shields"
                    ) =>
            {
                Some(tr!(
                    "Синергия с заклинаниями таверны",
                    "Tavern spell synergy"
                ))
            }
            _ => None,
        }
    }

    fn keys(&self) -> impl Iterator<Item = &crate::hero_stats::KeyMinion> {
        self.stats
            .key_minions
            .iter()
            .chain(self.detail.into_iter().flat_map(|d| &d.keys))
    }

    fn key_card(&self, id: &str) -> bool {
        if !self.key_minions_reliable() {
            return false;
        }
        fn normal_id(id: &str) -> &str {
            id.strip_suffix("_G").unwrap_or(id)
        }
        self.keys().any(|card| normal_id(&card.id) == normal_id(id))
    }

    fn key_minions_reliable(&self) -> bool {
        let Some(best) = &self.stats.best_composition else {
            return true;
        };
        if best.tribes.iter().any(|race| !self.allowed(race)) {
            return false;
        }
        if let Some(detail) = self.detail
            && best.tribes.len() == 1
            && detail.race(&best.tribes[0]).is_none()
        {
            return false;
        }
        true
    }

    pub(crate) fn curve(&self, turn: u32) -> Option<&CurvePoint> {
        if self.power_id.is_some_and(|id| !self.original_power(id)) {
            return None;
        }
        self.detail?.curve(turn)
    }

    pub(crate) fn prefers(&self, race: &str) -> bool {
        self.allowed(race)
            && self
                .power_tribe()
                .map_or_else(|| self.best_race(race), |required| required == race)
    }

    fn best_race(&self, race: &str) -> bool {
        if let Some(detail) = self.detail
            && self.stats.best_composition.is_none()
        {
            return detail
                .races
                .iter()
                .filter(|(_, r)| r.avg_placement < 4.5)
                .max_by(|a, b| a.1.score().total_cmp(&b.1.score()))
                .is_some_and(|(id, _)| *id == race);
        }
        self.stats.best_composition.as_ref().is_some_and(|best| {
            best.tribes.len() == 1 && best.tribes.iter().any(|value| value == race)
        })
    }

    pub(crate) fn race_result(&self, race: &str) -> Option<&RaceResult> {
        self.allowed(race).then_some(())?;
        self.detail?.race(race)
    }

    pub(crate) fn build_bonus(&self, build: &Build) -> f64 {
        if let Some(race) = self.power_tribe()
            && (!build.has_race(race) || !self.allowed(race))
        {
            return 0.;
        }
        let race_bonus = build
            .race
            .filter(|race| self.allowed(race))
            .map_or(0., |race| {
                self.race_result(race).map_or_else(
                    || if self.best_race(race) { 0.35 } else { 0.0 },
                    |result| result.score() * 1.5,
                )
            });
        let key_hits = if !self.key_minions_reliable() {
            0
        } else {
            self.keys()
                .filter(|key| {
                    key.name_en.as_ref().is_some_and(|name| {
                        build
                            .core
                            .iter()
                            .any(|core| core.eq_ignore_ascii_case(name))
                    })
                })
                .count()
                .min(2)
        };
        race_bonus
            + key_hits as f64 * 0.4
            + if self.power_fit(build).is_some() {
                1.5
            } else {
                0.
            }
    }

    pub(crate) fn build_reason(&self, build: &Build) -> Option<String> {
        let synergy = self.power_fit(build);
        if self.power_tribe().is_some() && synergy.is_none() {
            return None;
        }
        if let Some(result) = build.race.and_then(|race| self.race_result(race)) {
            Some(tf!(
                "{} · ср. место {}",
                "{} · avg. place {}",
                synergy.unwrap_or(tr!("Герой и раса", "Hero and type")),
                crate::i18n::place(result.avg_placement)
            ))
        } else if let Some(reason) = synergy {
            Some(reason.into())
        } else if build
            .race
            .is_some_and(|race| self.allowed(race) && self.best_race(race))
        {
            Some(tr!("Предпочтительная раса героя", "Preferred minion type").into())
        } else {
            None
        }
    }

    pub(crate) fn minion_bonus(
        &self,
        card: &RecruitCard,
        snapshot: &RecruitSnapshot,
    ) -> (f64, Option<&'static str>) {
        if let Some(race) = self.power_tribe()
            && card
                .race
                .as_deref()
                .is_some_and(|r| r != race && r != "ALL")
        {
            return (0., None);
        }
        if card.card_id.as_deref().is_some_and(|id| self.key_card(id))
            && card.race.as_deref().is_none_or(|race| self.allowed(race))
        {
            return (
                2.0,
                Some(tr!("Ключевая карта героя", "Key card for your hero")),
            );
        }
        let Some(race) = card.race.as_deref().filter(|race| self.allowed(race)) else {
            return (0.0, None);
        };
        if self.power_tribe() == Some(race) {
            return (
                1.5,
                Some(tr!("Синергия с силой героя", "Hero Power synergy")),
            );
        }
        // Never force an endgame tribe before the player's board develops.
        if snapshot.turn >= 5
            && let Some(result) = self.race_result(race)
            && result.score() > 0.25
        {
            return (
                result.score().min(1.0),
                Some(tr!(
                    "Подходит герою по статистике",
                    "Good fit based on hero stats"
                )),
            );
        }
        (0.0, None)
    }

    pub(crate) fn spell_bonus(&self, snapshot: &RecruitSnapshot) -> f64 {
        match self.power_id.filter(|id| self.original_power(id)) {
            Some("BG31_HERO_003p") => 1.0, // Copies the last cast Tavern spell.
            Some("BG20_HERO_242p") if snapshot.turn <= 8 => 0.75, // Tier-price progress.
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        compositions::ranked_builds,
        purchase::{PurchaseHint, recommend_with_hero},
        recruit::{HeroPowerAction, TavernUpgrade},
    };
    use serde_json::json;

    fn detail() -> HeroAdvice {
        HeroAdvice {
            keys: vec![],
            races: BTreeMap::from([
                (
                    "PIRATE",
                    RaceResult {
                        num_games: 3423,
                        avg_placement: 4.181,
                    },
                ),
                (
                    "ABERRATION",
                    RaceResult {
                        num_games: 900,
                        avg_placement: 3.8,
                    },
                ),
            ]),
            curves: vec![
                CurvePoint {
                    turn: 2,
                    recommended_tavern_tier: 1,
                    pct_at_tier: 96.45,
                    num_games: 3466,
                },
                CurvePoint {
                    turn: 3,
                    recommended_tavern_tier: 2,
                    pct_at_tier: 81.55,
                    num_games: 3466,
                },
            ],
            powers: vec![
                PowerPoint {
                    turn: 2,
                    tavern_tier: 1,
                    invoked_rate: 99.61,
                    total_data_points: 3342,
                },
                PowerPoint {
                    turn: 2,
                    tavern_tier: 2,
                    invoked_rate: 0.,
                    total_data_points: 123,
                },
            ],
        }
    }
    fn hero(id: &str, power: &str) -> HeroStats {
        serde_json::from_value(json!({
            "hero_id":id, "dbf_id":116920, "name_en":"Test hero",
            "hero_power":{"id":power},
            "best_composition":{"tribes":["PIRATE"]},
            "key_minions":[{"id":"PIRATE_CORE_G","name_en":"Pirate core"}]
        }))
        .unwrap()
    }

    fn build(title: &str, race: &'static str, tier: &str, core: &str) -> Build {
        Build {
            guide: None,
            description: None,
            card_ids: Default::default(),
            title: title.into(),
            tier: Some(tier.into()),
            difficulty: None,
            race: Some(race),
            core: vec![core.into()],
            synergy: vec![],
            commit: vec![],
        }
    }

    #[test]
    fn dedicated_powers_and_their_known_upgrades_follow_the_right_tribe() {
        let lobby = BTreeMap::new();
        for (id, tribe, upgrade) in [
            ("BG26_HERO_101p", "PIRATE", None),
            ("TB_BaconShop_HP_072", "PIRATE", None),
            ("TB_BaconShop_HP_015", "MECHANICAL", None),
            ("BG22_HERO_200p", "MECHANICAL", None),
            ("TB_BaconShop_HP_088", "ELEMENTAL", None),
            ("TB_BaconShop_HP_062", "DRAGON", None),
            ("TB_BaconShop_HP_064", "DRAGON", None),
            ("TB_BaconShop_HP_056", "MURLOC", None),
            ("BG20_HERO_103p", "QUILBOAR", None),
            ("BG36_HERO_000p", "ABERRATION", None),
            ("TB_BaconShop_HP_702t", "UNDEAD", None),
            ("BG25_HERO_100p", "UNDEAD", None),
            ("TB_BaconShop_HP_036", "DEMON", Some("TB_BaconShop_HP_036t")),
            ("BG22_HERO_007p", "NAGA", Some("BG22_HERO_007p2")),
        ] {
            let stats = hero("HERO", id);
            let mut context = HeroContext {
                stats: &stats,
                detail: None,
                power_id: Some(id),
                lobby: &lobby,
            };
            assert_eq!(context.power_tribe(), Some(tribe));
            assert!(context.prefers(tribe));
            if let Some(next) = upgrade {
                context.power_id = Some(next);
                assert_eq!(context.power_tribe(), Some(tribe));
            }
            context.power_id = Some("TB_BaconShop_HP_041g");
            assert_eq!(context.power_tribe(), None);
            context.power_id = None;
            assert_eq!(context.power_tribe(), None);
        }
    }

    #[test]
    fn mechanic_synergy_uses_core_identity_and_survives_title_changes() {
        let lobby = BTreeMap::new();
        let stats = hero("NZOTH", "TB_BaconShop_HP_105");
        let context = HeroContext {
            stats: &stats,
            detail: None,
            power_id: Some("TB_BaconShop_HP_105"),
            lobby: &lobby,
        };
        let mut row = build("Deathrattle", "BEAST", "A", "Titus");
        assert!(context.power_fit(&row).is_none());
        row.title = "New title".into();
        row.card_ids.insert("Titus".into(), "BG25_354".into());
        assert!(context.power_fit(&row).is_some());
    }

    #[test]
    fn hero_ranking_retains_global_tier_and_filters_the_lobby() {
        let stats = hero("HERO", "TB_BaconShop_HP_072");
        let detail = detail();
        let lobby = BTreeMap::new();
        let rows = [
            build("General S", "MURLOC", "S", "Other"),
            build("Pirates", "PIRATE", "B", "Pirate core"),
        ];
        let mut context = HeroContext {
            stats: &stats,
            detail: Some(&detail),
            power_id: Some("TB_BaconShop_HP_072"),
            lobby: &lobby,
        };
        assert_eq!(
            ranked_builds(&rows, Some(&lobby), None)[0].title,
            "General S"
        );
        let ranked = ranked_builds(&rows, Some(&lobby), Some(&context));
        assert_eq!(ranked[0].title, "Pirates");
        assert_eq!(ranked[0].tier.as_deref(), Some("B"));
        let reason = context.build_reason(ranked[0]).unwrap();
        assert!(reason.ends_with("ср. место 4,18"));
        assert!(!reason.contains("3423"));
        context.power_id = Some("OTHER");
        assert_eq!(
            ranked_builds(&rows, Some(&lobby), Some(&context))[0].title,
            "General S"
        );
        let excluded = BTreeMap::from([("PIRATE".to_owned(), false)]);
        context.lobby = &excluded;
        assert_eq!(
            ranked_builds(&rows, Some(&excluded), Some(&context)).len(),
            1
        );
    }

    fn state() -> RecruitSnapshot {
        RecruitSnapshot {
            turn: 2,
            tier: Some(1),
            gold: Some(4),
            effective_health: Some(35),
            upgrade: Some(TavernUpgrade { tier: 2, cost: 2 }),
            roll_cost: Some(1),
            hero_power: None,
            board: vec![RecruitCard {
                attack: Some(2),
                health: Some(2),
                ..Default::default()
            }],
            shop: vec![RecruitCard {
                slot: 1,
                card_id: Some("OTHER".into()),
                buy_cost: Some(3),
                attack: Some(2),
                health: Some(2),
                ..Default::default()
            }],
            excavation_ready: false,
            actions: Default::default(),
            hand_triples: vec![],
        }
    }

    #[test]
    fn cenarius_curve_and_power_respect_current_options_and_budget() {
        let stats = hero("HERO", "BG32_HERO_001p");
        let detail = detail();
        let lobby = BTreeMap::new();
        let mut context = HeroContext {
            stats: &stats,
            detail: Some(&detail),
            power_id: Some("BG32_HERO_001p"),
            lobby: &lobby,
        };
        let mut state = state();
        assert!(matches!(
            recommend_with_hero(&state, None, None),
            PurchaseHint::Upgrade { .. }
        ));
        assert!(matches!(
            recommend_with_hero(&state, None, Some(&context)),
            PurchaseHint::Buy { .. }
        ));
        state.hero_power = Some(HeroPowerAction {
            card_id: "BG32_HERO_001p".into(),
            name: "Wisdom of Ancients".into(),
            cost: Some(3),
        });
        assert!(matches!(
            recommend_with_hero(&state, None, Some(&context)),
            PurchaseHint::HeroPower {
                cost: 3,
                gold_left: 1,
                ..
            }
        ));
        state.hero_power.as_mut().unwrap().cost = Some(5);
        assert!(!matches!(
            recommend_with_hero(&state, None, Some(&context)),
            PurchaseHint::HeroPower { .. }
        ));
        state.hero_power = Some(HeroPowerAction {
            card_id: "OTHER_POWER".into(),
            name: "Different power".into(),
            cost: Some(0),
        });
        context.power_id = Some("OTHER_POWER");
        assert!(matches!(
            recommend_with_hero(&state, None, Some(&context)),
            PurchaseHint::Upgrade { .. }
        ));
    }

    #[test]
    fn power_usage_is_only_used_for_the_matching_hero_and_tier() {
        use crate::purchase::{Advice, TurnPlan};
        let stats = hero("HERO", "POWER");
        let detail = detail();
        let lobby = BTreeMap::new();
        let context = HeroContext {
            stats: &stats,
            detail: Some(&detail),
            power_id: Some("POWER"),
            lobby: &lobby,
        };
        let f = Default::default();
        let a = Advice {
            hero: Some(&context),
            meta: None,
            focus: &f,
        };
        let mut s = state();
        s.shop[0].entity_id = 11;
        s.hero_power = Some(HeroPowerAction {
            card_id: "POWER".into(),
            cost: Some(2),
            name: "Power".into(),
        });
        let plan = TurnPlan::build(&s, a);
        assert!(matches!(
            plan.first(&s, a),
            PurchaseHint::HeroPower {
                cost: 2,
                gold_left: 2,
                ..
            }
        ));
        s.tier = Some(2);
        s.upgrade = None;
        assert!(!a.rates_power(&s));
        s.tier = Some(1);
        s.hero_power.as_mut().unwrap().card_id = "SWAPPED".into();
        assert!(!a.rates_power(&s));
    }

    #[test]
    fn established_build_blocks_hero_only_shop_buys_and_labels() {
        use crate::{
            planner::evaluate,
            purchase::{alternative, offer_fit, recommend_action},
        };
        let stats = hero("HERO", "TB_BaconShop_HP_072");
        let lobby = BTreeMap::new();
        let context = HeroContext {
            stats: &stats,
            detail: None,
            power_id: Some("TB_BaconShop_HP_072"),
            lobby: &lobby,
        };
        let mut s = state();
        s.turn = 7;
        s.gold = Some(4);
        s.upgrade = None;
        let card = |id: &str, race: &str, slot: u32| RecruitCard {
            card_id: Some(id.into()),
            slot,
            entity_id: slot,
            race: Some(race.into()),
            buy_cost: Some(3),
            attack: Some(4),
            health: Some(4),
            ..Default::default()
        };
        s.board = vec![card("BEAST_A", "BEAST", 1), card("BEAST_B", "BEAST", 2)];
        s.shop = vec![card("PIRATE", "PIRATE", 1), card("UTILITY", "BEAST", 2)];
        let mut beasts = build("Звери", "BEAST", "S", "BEAST_A");
        beasts.core.extend(["BEAST_B".into(), "ENGINE".into()]);
        let plan =
            |s: &RecruitSnapshot| evaluate(s, &[&beasts], None, |c| c.card_id.as_deref().unwrap());
        let f = plan(&s).focus;
        assert!(context.minion_bonus(&s.shop[0], &s).0 > 0.);
        assert_eq!(offer_fit(&s.shop[0], &s, Some(&context), &f), None);
        let primary = recommend_action(&s, None, Some(&context), &f);
        assert!(
            matches!(&primary,PurchaseHint::Buy{card,reason,..} if card.slot==2 && !reason.contains("геро"))
        );
        assert!(matches!(
            alternative(&s, None, Some(&context), &f, &primary),
            Some(PurchaseHint::Roll { .. })
        ));
        s.shop.truncate(1);
        assert!(matches!(
            recommend_action(&s, None, Some(&context), &plan(&s).focus),
            PurchaseHint::Roll { .. }
        ));
        s.gold = Some(3);
        assert!(matches!(
            recommend_action(&s, None, Some(&context), &plan(&s).focus),
            PurchaseHint::NoAffordableMinion
        ));
        s.board.extend(vec![card("BODY", "BEAST", 3); 5]);
        s.shop.push(card("ENGINE", "NONE", 2));
        s.upgrade = Some(TavernUpgrade { tier: 2, cost: 2 });
        let f = plan(&s).focus;
        assert!(
            matches!(recommend_action(&s,None,Some(&context),&f),PurchaseHint::Buy{card,needs_slot:true,reason,..} if card.slot==2 && reason.contains("Звери"))
        );
        s.shop[0].triple_id = Some(8);
        s.hand_triples = vec![8, 8];
        assert!(
            matches!(recommend_action(&s,None,Some(&context),&f),PurchaseHint::Buy{card,..} if card.slot==1)
        );
    }

    #[test]
    fn hero_key_minion_bonus_matches_golden_id_and_preserves_triples() {
        let stats = hero("HERO", "TB_BaconShop_HP_072");
        let detail = detail();
        let lobby = BTreeMap::new();
        let context = HeroContext {
            stats: &stats,
            detail: Some(&detail),
            power_id: Some("TB_BaconShop_HP_072"),
            lobby: &lobby,
        };
        let mut state = state();
        state.upgrade = None;
        state.gold = Some(3);
        state.shop[0].triple_id = Some(12);
        state.shop.push(RecruitCard {
            slot: 2,
            card_id: Some("PIRATE_CORE".into()),
            race: Some("PIRATE".into()),
            ..state.shop[0].clone()
        });
        state.shop[1].triple_id = Some(13);
        assert!(
            matches!(recommend_with_hero(&state,None,Some(&context)), PurchaseHint::Buy { card, .. } if card.slot==2)
        );
        state.hand_triples = vec![12, 12];
        assert!(
            matches!(recommend_with_hero(&state,None,Some(&context)), PurchaseHint::Buy { card, .. } if card.slot==1)
        );
    }
}
