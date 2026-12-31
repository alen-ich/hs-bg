//! Compare only the hero offers currently visible in the client.
use super::*;
use crate::{compositions::Build, hero_stats::HeroStats, meta_ui};

pub(super) struct Placement {
    pub(super) badge: String,
    pub(super) avg: Option<f64>,
    pub(super) top4: Option<f64>,
    pub(super) first: Option<f64>,
    pub(super) community: bool,
}

pub(super) fn hovered_slot(game: Rect, slots: &[u32], cursor: Pos2) -> Option<u32> {
    let plates = hud::hero_rects(game, slots)?;
    let h = crate::spatial::field_height(game);
    slots.iter().zip(plates).find_map(|(&slot, plate)| {
        let portrait = Rect::from_center_size(
            Pos2::new(plate.center().x, game.center().y - h * 0.02),
            Vec2::new(h * 0.24, h * 0.34),
        );
        (plate.contains(cursor) || portrait.contains(cursor)).then_some(slot)
    })
}

pub(super) struct OptionRow<'a> {
    build: &'a Build,
    reason: Option<String>,
}

impl HeroContext<'_> {
    pub(super) fn tribe_note(&self) -> Option<String> {
        let race = self.power_tribe()?;
        let name = hud::tribe(race);
        Some(match self.lobby.get(race) {
            Some(true) => tf!("{name} · нет сборки в каталоге", "{name} · no listed build"),
            Some(false) => tf!("{name} · нет в лобби", "{name} · absent from lobby"),
            None => tf!("{name} · наличие не подтверждено", "{name} · not confirmed"),
        })
    }
}

impl OptionRow<'_> {
    pub(super) fn label(&self) -> String {
        let title = crate::i18n::build(&self.build.title);
        let tier = self.build.tier.as_deref().unwrap_or("—");
        if self.reason.is_some() {
            format!("{tier} · {title}")
        } else {
            tf!(
                "Мета лобби · {tier} · {title}",
                "Lobby meta · {tier} · {title}"
            )
        }
    }

    pub(super) fn show(&self, ui: &mut egui::Ui, details: bool, art: &crate::art::Art) {
        let b = self.build;
        let color = if self.reason.is_some() { GREEN } else { MUTED };
        ui.add(egui::Label::new(egui::RichText::new(self.label()).color(color).size(13.)).wrap());
        if !details {
            return;
        }
        if let Some(reason) = &self.reason {
            hud::small(ui, reason);
        }
        let n = b.core.len().max(1) as f32;
        let side = ((ui.available_width() + 3.) / n - 3.).clamp(1., 52.);
        let (r, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), side), egui::Sense::hover());
        for (i, key) in b.core.iter().enumerate() {
            let pos = r.min + Vec2::new(i as f32 * (side + 3.), 0.);
            let rect = Rect::from_min_size(pos, Vec2::splat(side));
            meta_ui::build_portrait(ui, art, b.id(key), &crate::i18n::name(key), rect);
        }
    }
}

fn recommendations<'a>(rows: &'a [Build], hero: &HeroContext<'_>) -> Vec<OptionRow<'a>> {
    let mut builds = ranked_builds(rows, Some(hero.lobby), Some(hero));
    // Unknown types are fine for browsing the catalogue, but not for a lobby recommendation.
    builds.retain(|b| match b.race {
        Some(race) => hero.lobby.get(race) == Some(&true),
        None => hero.power_fit(b).is_some() && hero.lobby.values().filter(|&&v| v).count() == 5,
    });
    // Never fill the second slot with a generic build for a dedicated hero.
    if hero.power_tribe().is_some() || builds.iter().any(|b| hero.power_fit(b).is_some()) {
        builds.retain(|b| hero.power_fit(b).is_some());
    } else {
        builds.sort_by_key(|b| hero.build_bonus(b) <= 0.);
    }
    builds
        .into_iter()
        .take(2)
        .map(|build| {
            let reason =
                (hero.power_fit(build).is_some() || hero.build_bonus(build) > 0.).then(|| {
                    hero.build_reason(build)
                        .unwrap_or_else(|| tr!("Ключевые карты героя", "Hero's key minions").into())
                });
            OptionRow { build, reason }
        })
        .collect()
}

impl Overlay {
    pub(super) fn placement(&self, hero: &HeroStats) -> Placement {
        let stale = self.stats.snapshot().is_some_and(|s| s.stale());
        if stale
            && let Some(r) = self
                .compass
                .current
                .as_ref()
                .and_then(|c| c.heroes.get(&hero.hero_id))
        {
            return Placement {
                badge: format!("TC n={}", r.games),
                avg: Some(r.avg()),
                top4: Some(r.top4()),
                first: Some(r.first()),
                community: true,
            };
        }
        let tier = hero.tier.as_deref().unwrap_or("—");
        Placement {
            badge: if stale {
                format!("{tier} · {}", tr!("устар.", "stale"))
            } else {
                tier.to_owned()
            },
            avg: hero.avg_placement,
            top4: hero.top4_rate,
            first: hero.top1_rate,
            community: false,
        }
    }

    pub(super) fn hero_source(&self, ui: &mut egui::Ui) {
        if self.stats.snapshot().is_some_and(|s| s.stale()) {
            if let Some(report) = &self.compass.current {
                hud::small(ui, format!("TC · TavernCompass · {}", report.through));
            } else {
                hud::small(
                    ui,
                    tr!("Manacost · данные устарели", "Manacost · stale data"),
                );
            }
        }
    }

    pub(super) fn offer_context<'a>(&'a self, stats: &'a HeroStats) -> HeroContext<'a> {
        HeroContext {
            stats,
            detail: self
                .offer_advice
                .get(&stats.hero_id)
                .and_then(|feed| feed.current(&stats.hero_id, self.stats.live_patch())),
            power_id: stats.hero_power.as_ref().map(|p| p.id.as_str()),
            lobby: self.log.game.recruit.lobby_races(),
        }
    }

    pub(super) fn offer_builds(&self, hero: &HeroContext<'_>) -> Vec<OptionRow<'_>> {
        if self.stats.patch_unverified() {
            return vec![];
        }
        self.builds
            .snapshot()
            .filter(|b| Some(&b.patch) == self.stats.live_patch())
            .map_or_else(Vec::new, |b| recommendations(&b.rows, hero))
    }

    pub(super) fn hero_comparison(&self, ui: &mut egui::Ui) {
        self.hero_source(ui);
        let game = &self.log.game;
        let best = self.best_slot();
        let focus = self.hovered_hero;
        let confirmed = game.recruit.lobby_races().values().any(|&present| present);
        let hint = if !confirmed {
            tr!(
                "Для сборок нужны расы лобби. Их можно указать в окне матча.",
                "Set the lobby types in Match to see builds."
            )
        } else if self.stats.patch_unverified() {
            tr!("Патч пока не подтверждён", "Patch not yet verified")
        } else if focus.is_some() {
            tr!("Сборки в этом лобби", "Builds in this lobby")
        } else {
            tr!(
                "Сборки лобби · наведите на героя для деталей",
                "Lobby builds · hover a hero for details"
            )
        };
        hud::small(ui, hint);
        for (&slot, id) in &game.pick.offers {
            if focus.is_some_and(|active| active != slot) {
                continue;
            }
            ui.separator();
            let Some(s) = self.stats.hero(game.pick.build, id) else {
                hud::line(
                    ui,
                    format!(
                        "№{slot} · {}",
                        crate::i18n::card(id, game.recruit.hero_name(id))
                    ),
                    TEXT,
                );
                continue;
            };
            let name = crate::i18n::card(&s.hero_id, hud::hero_name(s, crate::i18n::english()));
            let highlight = best == Some(slot);
            let color = if highlight { GOLD } else { TEXT };
            let title = format!("№{slot} · {name}");
            if focus.is_some() {
                ui.label(egui::RichText::new(title).strong().color(color));
            } else {
                hud::line(ui, title, color);
            }
            if !self.hero_plates || focus.is_some() {
                let p = self.placement(s);
                hud::small(
                    ui,
                    tf!(
                        "{} · место {} · топ-4 {}",
                        "{} · avg. {} · top 4 {}",
                        p.badge,
                        stat(p.avg),
                        hud::rate(p.top4)
                    ),
                );
            }
            let context = self.offer_context(s);
            let options = self.offer_builds(&context);
            for option in options.iter().take(if focus.is_some() { 2 } else { 1 }) {
                option.show(ui, focus.is_some(), &self.art);
            }
            if options.is_empty() && !self.stats.patch_unverified() {
                if let Some(note) = context.tribe_note() {
                    hud::small(ui, note);
                } else if focus.is_some() && confirmed {
                    hud::small(
                        ui,
                        tr!(
                            "Нет подтверждённых сборок для этих рас",
                            "No verified builds for these types"
                        ),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn hovering_a_portrait_or_its_rating_selects_the_same_offer() {
        for size in [Vec2::new(1280., 720.), Vec2::new(1920., 1080.)] {
            let game = Rect::from_min_size(Pos2::ZERO, size);
            for slots in [&[1, 2][..], &[1, 2, 3, 4][..]] {
                let plates = hud::hero_rects(game, slots).unwrap();
                for (slot, plate) in slots.iter().zip(plates) {
                    assert_eq!(hovered_slot(game, slots, plate.center()), Some(*slot));
                    assert_eq!(
                        hovered_slot(game, slots, Pos2::new(plate.center().x, game.center().y)),
                        Some(*slot)
                    );
                }
                assert_eq!(hovered_slot(game, slots, game.center()), None);
                assert_eq!(hovered_slot(game, slots, game.center_bottom()), None);
            }
            assert_eq!(hovered_slot(game, &[1, 3], game.center()), None);
        }
    }

    #[test]
    fn hoggarr_does_not_get_an_unrelated_s_tier_build_or_filler() {
        let stats: HeroStats = serde_json::from_value(serde_json::json!({
            "hero_id":"BG26_HERO_101", "hero_power":{"id":"BG26_HERO_101p"},
            "best_composition":{"tribes":["MURLOC"]},
            "key_minions":[{"id":"OTHER","name_en":"Other"}]
        }))
        .unwrap();
        let row = |race, tier: &str, key: &str| Build {
            description: None,
            card_ids: Default::default(),
            title: format!("{race} {key}"),
            tier: Some(tier.into()),
            difficulty: None,
            race: Some(race),
            core: vec![key.into()],
            synergy: vec![],
            commit: vec![],
        };
        let rows = [row("MURLOC", "S", "Other"), row("PIRATE", "F", "Crew")];
        let lobby = BTreeMap::from([("PIRATE".into(), true), ("MURLOC".into(), true)]);
        let mut hero = HeroContext {
            stats: &stats,
            detail: None,
            power_id: Some("BG26_HERO_101p"),
            lobby: &lobby,
        };
        let picks = recommendations(&rows, &hero);
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].build.race, Some("PIRATE"));
        assert!(picks[0].reason.as_deref().unwrap().contains("1"));
        assert!(!hero.prefers("MURLOC"));
        assert!(recommendations(&rows[..1], &hero).is_empty());
        let ranked = ranked_builds(&rows, Some(&lobby), Some(&hero));
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].race, Some("PIRATE"));
        for present in [None, Some(false)] {
            let mut partial = BTreeMap::from([("MURLOC".into(), true)]);
            if let Some(value) = present {
                partial.insert("PIRATE".into(), value);
            }
            let missing = HeroContext {
                lobby: &partial,
                ..hero
            };
            assert!(recommendations(&rows, &missing).is_empty());
            assert!(missing.tribe_note().is_some());
        }
        hero.power_id = Some("TB_BaconShop_HP_057");
        assert_eq!(recommendations(&rows, &hero)[0].build.race, Some("MURLOC"));
    }

    #[test]
    fn builds_follow_the_offer_and_confirmed_lobby_even_after_a_reroll() {
        let row = |race, tier: &str| Build {
            description: None,
            card_ids: Default::default(),
            title: format!("{race} build"),
            tier: Some(tier.into()),
            difficulty: None,
            race: Some(race),
            core: vec!["Core".into()],
            synergy: vec![],
            commit: vec![],
        };
        let rows = [
            row("DRAGON", "S"),
            row("ELEMENTAL", "S"),
            row("PIRATE", "B"),
            row("MECHANICAL", "A"),
        ];
        let stats: HeroStats = serde_json::from_value(serde_json::json!({
            "hero_id":"HERO", "hero_power":{"id":"TB_BaconShop_HP_072"}
        }))
        .unwrap();
        let lobby = BTreeMap::from([
            ("PIRATE".into(), true),
            ("MECHANICAL".into(), true),
            ("DRAGON".into(), false),
        ]);
        let mut hero = HeroContext {
            stats: &stats,
            detail: None,
            power_id: Some("TB_BaconShop_HP_072"),
            lobby: &lobby,
        };
        let picks = recommendations(&rows, &hero);
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].build.race, Some("PIRATE"));
        assert!(picks[0].reason.is_some());
        let reroll: HeroStats = serde_json::from_value(serde_json::json!({
            "hero_id":"OTHER", "hero_power":{"id":"TB_BaconShop_HP_015"}
        }))
        .unwrap();
        hero.stats = &reroll;
        hero.power_id = Some("TB_BaconShop_HP_015");
        assert_eq!(
            recommendations(&rows, &hero)[0].build.race,
            Some("MECHANICAL")
        );
        let unknown = BTreeMap::new();
        hero.lobby = &unknown;
        assert!(recommendations(&rows, &hero).is_empty());
    }
}
