use super::*;
use crate::planner::Focus;

fn card(slot: u32, id: &str) -> RecruitCard {
    RecruitCard {
        slot,
        entity_id: slot,
        card_id: Some(id.to_owned()),
        attack: Some(2),
        health: Some(4),
        tavern_tier: Some(5),
        buy_cost: Some(3),
        triple_id: Some(slot + 10),
        ..Default::default()
    }
}
fn sample() -> RecruitSnapshot {
    let mut roar = card(6, "BG28_814");
    roar.spell = true;
    roar.buy_cost = Some(2);
    roar.attack = None;
    roar.health = None;
    roar.triple_id = None;
    let mut dragon = card(4, "BG37_012");
    dragon.entity_id = 100;
    dragon.triple_id = Some(100);
    dragon.race = Some("DRAGON".into());
    dragon.buy_cost = None;
    let mut s = RecruitSnapshot {
        turn: 9,
        tier: Some(5),
        gold: Some(4),
        effective_health: Some(33),
        upgrade: None,
        roll_cost: Some(1),
        hero_power: None,
        board: vec![dragon],
        shop: vec![
            card(1, "BG_LOE_077"),
            card(2, "BG32_330"),
            card(3, "BG26_ICC_901"),
            card(4, "BG28_590"),
            card(5, "BG37_318"),
            roar,
        ],
        excavation_ready: false,
        hand_triples: vec![11],
        actions: Default::default(),
    };
    s.actions.hand_minions.push(s.shop[0].clone());
    s.actions.hand_size = 1;
    s
}
fn advice(focus: &Focus) -> Advice<'_> {
    Advice {
        focus,
        hero: None,
        meta: None,
    }
}
fn buy(s: &RecruitSnapshot) -> PurchaseHint<'_> {
    PurchaseHint::Buy {
        card: &s.shop[2],
        cost: 3,
        gold_left: s.gold.unwrap() - 3,
        needs_slot: false,
        reason: String::new(),
        meta_signal: None,
    }
}

#[test]
fn budget_compares_only_direct_purchases_and_known_costs() {
    let mut s = sample();
    let mut c = s.shop[5].clone();
    assert_eq!(
        shop::budget(&s, &c, Some(&buy(&s))),
        (
            Some("Останется 2 зол.".into()),
            Some("Не хватит 1 зол. на №3 в лавке.".into())
        )
    );
    assert_eq!(shop::budget(&s, &s.shop[2], Some(&buy(&s))).1, None);
    s.gold = Some(5);
    assert_eq!(
        shop::budget(&s, &c, Some(&buy(&s))).1.as_deref(),
        Some("Золота хватит и на №3 в лавке.")
    );
    c.buy_cost = None;
    assert_eq!(shop::budget(&s, &c, None), (None, None));
    c.health_cost = Some(2);
    assert_eq!(
        shop::budget(&s, &c, Some(&buy(&s))),
        (Some("Без затрат золота".into()), None)
    );
    c.health_cost = None;
    c.short_cost = Some(6);
    assert_eq!(
        shop::budget(&s, &c, Some(&buy(&s))),
        (Some("Не хватает 1 зол.".into()), None)
    );
    s.gold = None;
    assert_eq!(shop::budget(&s, &c, None), (None, None));
}
#[test]
fn shop_actions_fit_one_line_and_survive_help_filters() {
    let s = sample();
    let focus = Focus::default();
    let mut cfg = Settings::default();
    let label = |i: usize, cfg: &Settings| {
        plate(&s, &s.shop[i], advice(&focus), &buy(&s), cfg, false, false)
    };
    assert_eq!(label(0, &cfg).unwrap().accent, Accent::Pair);
    assert!(label(1, &cfg).is_none());
    let best = label(2, &cfg).unwrap();
    assert_eq!(best.accent, Accent::Buy);
    assert_eq!(best.title, "Купи · 3 з.");
    assert!(best.detail.is_empty());
    assert_eq!(label(5, &cfg).unwrap().title, "Стол №4");
    cfg.show_purchase = false;
    assert!(label(2, &cfg).is_none());
    assert!(label(5, &cfg).is_none());
    cfg.show_purchase = true;
    cfg.help = Help::Experienced;
    assert!(label(0, &cfg).is_none());
    assert_eq!(label(2, &cfg).unwrap(), best);
    cfg.help = Help::Minimal;
    assert!(label(2, &cfg).is_none());
}
#[test]
fn counter_tag_tracks_the_observed_offer_and_respects_the_purchase_step() {
    let mut s = sample();
    s.shop[2].card_id = Some("BG25_016".into());
    let mut taunt = card(1, "BG_BOT_911");
    taunt.combat.taunt = true;
    taunt.combat.divine_shield = true;
    let enemy = crate::recruit::OpponentBoard {
        turn: 7,
        player: 6,
        undead_bonus: 0,
        cards: vec![taunt],
    };
    let mut focus = Focus::default();
    focus.counter = crate::planner::counter::suggest(&s, Some(&enemy), |_| true);
    let mut cfg = Settings::default();
    let label = |s: &RecruitSnapshot, cfg: &Settings, hint: &PurchaseHint<'_>| {
        plate(s, &s.shop[2], advice(&focus), hint, cfg, false, false).map(|m| m.title)
    };
    let stop = PurchaseHint::Stop;
    assert_eq!(label(&s, &cfg, &stop).as_deref(), Some("Против щитов"));
    assert_eq!(
        label(&s, &cfg, &buy(&s)).as_deref(),
        Some("Против щитов · 3 з.")
    );
    assert_eq!(
        label(&s, &cfg, &PurchaseHint::Freeze(&s.shop[2])).as_deref(),
        Some("Заморозь")
    );
    cfg.show_opponents = false;
    assert_eq!(label(&s, &cfg, &buy(&s)).as_deref(), Some("Купи · 3 з."));
    assert_eq!(label(&s, &cfg, &stop), None);
    cfg.show_opponents = true;
    s.shop[2].entity_id += 8;
    assert_ne!(label(&s, &cfg, &stop).as_deref(), Some("Против щитов"));
}

#[test]
fn frozen_triple_has_no_buy_marker() {
    let mut s = sample();
    s.hand_triples.push(11);
    s.shop[0].buy_cost = None;
    s.shop[0].short_cost = Some(3);
    s.gold = Some(2);
    let offer = &s.shop[0];
    let reason = shop::freeze_reason(&s, offer);
    assert!(reason.contains("триплета") && reason.contains("1 зол."));
    let hint = PurchaseHint::Freeze(offer);
    assert_eq!(step(&s, offer, &hint, true).unwrap().title, "Заморозь");
    s.actions.frozen.push(offer.entity_id);
    assert_eq!(step(&s, offer, &hint, true).unwrap().title, "Заморожено");
}
#[test]
fn full_board_does_not_force_a_sale_for_hand_effects_or_magnetic() {
    let mut s = sample();
    s.board.extend((20..26).map(|i| card(i, "X")));
    s.board[1].race = Some("MECHANICAL".into());
    s.shop[3].combat.magnetic = true;
    let focus = Focus::default();
    let inspect = |i: usize| shop::review(&s, &s.shop[i], advice(&focus), None);
    assert!(inspect(1).room.is_none());
    assert!(inspect(2).room.is_some());
    assert!(inspect(3).room.is_none());
    assert_eq!(inspect(3).linked, [&s.board[1]]);
    assert!(inspect(5).room.is_none());
    assert_eq!(inspect(0).linked, [&s.actions.hand_minions[0]]);
}

#[test]
fn funded_purchases_use_the_planned_balance() {
    let mut s = sample();
    s.gold = Some(2);
    let c = &mut s.shop[2];
    c.buy_cost = None;
    c.short_cost = Some(3);
    let c = &s.shop[2];
    let sell = PurchaseHint::SellFor {
        sell: &s.board[0],
        target: c,
        triple: false,
        cost: 3,
        left: 1,
    };
    assert_eq!(step(&s, c, &sell, false).unwrap().title, "После продажи");
    assert_eq!(
        shop::budget(&s, c, Some(&sell)).0.unwrap(),
        "После продажи №4 и покупки останется 1 зол."
    );
    let coins = PurchaseHint::Coins {
        minion: c,
        coins: 1,
        bounties: 0,
        cost: 3,
        left: 0,
    };
    assert_eq!(
        shop::budget(&s, c, Some(&coins)).0.unwrap(),
        "С монетами останется 0 зол."
    );
    let power = PurchaseHint::HeroPower {
        name: "Hero",
        cost: 1,
        gold_left: 1,
        reason: String::new(),
    };
    assert!(
        shop::budget(&s, &s.shop[5], Some(&power))
            .1
            .unwrap()
            .contains("силу героя")
    );
}

#[test]
#[ignore = "uses the local catalogue and card portraits"]
fn export_shop_advice() {
    use crate::{
        i18n::{self, Language},
        native_markers::preview,
        tavern_compass::guides,
    };
    let dir = PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    let db = std::sync::Arc::new(db);
    i18n::catalogue(Some(&db));
    let builds = guides::bundled(&db, "37.2");
    let build = builds
        .iter()
        .find(|b| b.title == "Dragonstorm Lords")
        .unwrap();
    let mut s = sample();
    s.board.extend([1, 2, 3, 5, 6].map(|slot| RecruitCard {
        slot,
        entity_id: 100 + slot,
        card_id: Some(format!("body-{slot}")),
        attack: Some(5),
        health: Some(6),
        ..Default::default()
    }));
    s.board.sort_by_key(|b| b.slot);
    for c in &mut s.shop {
        let f = &db.faces[c.card_id.as_deref().unwrap()];
        c.tavern_tier = Some(f.tier);
        if let Some((a, h)) = f.stats {
            c.attack = Some(a);
            c.health = Some(h);
        }
    }
    s.shop[3].race = Some("DRAGON".into());
    let plan =
        crate::planner::evaluate_offers(&s, &[build], Some(&build.title), None, |_| true, |_| "");
    let input = advice(&plan.focus);
    let turn = TurnPlan::build(&s, input);
    let hint = turn.first(&s, input);
    assert!(matches!(hint,PurchaseHint::Buy{card,..} if card.slot==3));
    assert!(shop::roar_combo(&s, &s.shop[5], Some(&hint), &db).is_some());
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let suffix = tr!("ru", "en");
        let labels = s
            .shop
            .iter()
            .map(|c| {
                let core = plan.focus.role(c) >= Role::Core;
                let marker = plate(&s, c, input, &hint, &Settings::default(), core, false)
                    .unwrap_or_else(|| Marker {
                        title: String::new(),
                        detail: String::new(),
                        accent: Accent::Neutral,
                    });
                (marker, 22)
            })
            .collect();
        preview::choice_labels(labels, 126, &format!("target/shop-labels-{suffix}.jpg"));
        for (i, view) in [(5, "spell"), (2, "core"), (0, "pair")] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let mut art = Art::new(Some(dir.clone()));
            art.catalogue = Some(db.clone());
            art.russian = !i18n::english();
            let ids = ["BG26_ICC_901", "BG_LOE_077", "BG37_012", "BG28_814"];
            for id in ids {
                art.texture(id);
            }
            for _ in 0..300 {
                art.poll(&ctx);
                if ids.iter().all(|id| art.texture(id).is_some()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(ids.iter().all(|id| art.texture(id).is_some()));
            let mut action = super::super::brief::sample_purchase();
            action.reasons = vec![shop::quick_reason(&s, &s.shop[2], &db).unwrap()];
            let inspection = Inspection {
                art: &art,
                s: &s,
                c: &s.shop[i],
                advice: input,
                first: Some(&hint),
                name: &|c| {
                    db.localized_name(c.card_id.as_deref().unwrap())
                        .unwrap()
                        .to_owned()
                },
                core: plan.focus.role(&s.shop[i]) >= Role::Core,
            };
            preview::match_image(
                &ctx,
                &|ui| {
                    hud::match_header(ui, s.turn, s.tier, s.gold);
                    action.show_brief(ui, &art);
                    inspection.show(ui);
                    super::super::builds::sample_footer(ui, build, &art, s.board.len());
                },
                &format!("target/shop-{view}-{suffix}.jpg"),
            );
        }
    }
}
