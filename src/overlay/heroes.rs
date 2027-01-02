//! Compare only the hero offers currently visible in the client.
use super::*;
use crate::tavern_compass::{Results, guides};
use crate::{compositions::Build, hero_stats::HeroStats, meta_ui};

mod draft;

#[derive(Default)]
pub(super) struct Placement {
    pub(super) badge: String,
    pub(super) avg: Option<f64>,
    pub(super) top4: Option<f64>,
    pub(super) first: Option<f64>,
}

// One mix for the entire draft. Otherwise an offer missing one provider
// could win simply because that provider's players finish higher on average.
#[derive(Clone, Copy)]
struct Sources {
    tc: f64,
    mc: f64,
}

impl Sources {
    fn for_offers(offers: impl Iterator<Item = (Option<Results>, Option<Results>)>) -> Self {
        let mut min = [u32::MAX; 2];
        for (tc, mc) in offers {
            for (n, row) in min.iter_mut().zip([tc, mc]) {
                *n = (*n).min(row.map_or(0, |r| r.games));
            }
        }
        let [tc, mc] = min.map(|n| f64::from(n) / (f64::from(n) + 100.));
        Self { tc, mc }
    }
    fn placement(self, tc: Option<Results>, mc: Option<Results>, baseline: f64) -> Placement {
        let tc = tc.filter(|_| self.tc > 0. || self.mc == 0.);
        let mc = mc.filter(|_| self.mc > 0. || self.tc == 0.);
        let (badge, avg, top4, first) = match (tc, mc) {
            (Some(a), Some(b)) if self.tc > 0. && self.mc > 0. => {
                let mix = |x: f64, y: f64| (self.tc * x + self.mc * y) / (self.tc + self.mc);
                let tier = if a.games.max(b.games) >= 50 {
                    guides::tier(mix(a.relative(4.5), b.relative(baseline)))
                } else {
                    "—"
                };
                (
                    format!("{tier} TC+MC"),
                    mix(a.avg(), b.avg()),
                    mix(a.top4(), b.top4()),
                    mix(a.first(), b.first()),
                )
            }
            (_, Some(b)) => {
                let tier = if b.games >= 50 {
                    guides::tier(b.relative(baseline))
                } else {
                    "—"
                };
                (format!("{tier} MC"), b.avg(), b.top4(), b.first())
            }
            (Some(a), None) => (
                format!("{} TC", a.tier().unwrap_or("—")),
                a.avg(),
                a.top4(),
                a.first(),
            ),
            _ => {
                return Placement {
                    badge: "—".into(),
                    avg: None,
                    top4: None,
                    first: None,
                };
            }
        };
        Placement {
            badge,
            avg: Some(avg),
            top4: Some(top4),
            first: Some(first),
        }
    }
}

fn portrait_rect(game: Rect, plate: Rect) -> Rect {
    let h = crate::spatial::field_height(game);
    Rect::from_center_size(
        Pos2::new(plate.center().x, game.center().y - h * 0.02),
        Vec2::new(h * 0.24, h * 0.34),
    )
}

// Measure the outer offer in client pixels before converting to egui points.
pub(super) fn panel_rail(
    game: Rect,
    plates: &[(Rect, Marker)],
    right: bool,
    scale: f32,
) -> Option<Rect> {
    let &(plate, _) = if right { plates.last() } else { plates.first() }?;
    let offer = plate.union(portrait_rect(game, plate)).expand(5.);
    let mut rail = game.shrink(5.);
    if right {
        rail.min.x = offer.right().ceil();
    } else {
        rail.max.x = offer.left().floor();
    }
    Some(Rect::from_min_max(rail.min / scale, rail.max / scale))
}

pub(super) fn hovered_slot(game: Rect, slots: &[u32], cursor: Pos2) -> Option<u32> {
    let plates = hud::hero_rects(game, slots)?;
    slots.iter().zip(plates).find_map(|(&slot, plate)| {
        (plate.contains(cursor) || portrait_rect(game, plate).contains(cursor)).then_some(slot)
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
        let color = if self.reason.is_some() { GREEN } else { MUTED };
        ui.add(egui::Label::new(egui::RichText::new(self.label()).color(color).size(13.)).wrap());
        if !details {
            return;
        }
        if let Some(reason) = &self.reason {
            hud::small(ui, reason);
        }
        self.portraits(ui, art, 52.);
    }
    fn portraits(&self, ui: &mut egui::Ui, art: &crate::art::Art, max: f32) {
        let b = self.build;
        if b.core.is_empty() {
            return;
        }
        let n = b.core.len() as f32;
        let side = ((ui.available_width() + 3.) / n - 3.).clamp(1., max);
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
        Some(race) => {
            hero.lobby.get(race) == Some(&true)
                && b.guide
                    .as_ref()
                    .is_none_or(|g| g.races.iter().all(|&r| hero.lobby.get(r) == Some(&true)))
        }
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
    fn observations(&self, id: &str) -> (Option<Results>, Option<Results>) {
        (
            self.compass
                .current
                .as_ref()
                .and_then(|c| c.heroes.get(id))
                .copied(),
            self.manacost
                .heroes()
                .and_then(|(_, h)| h.rows.get(id))
                .copied(),
        )
    }
    fn sources(&self) -> Sources {
        let pick = &self.log.game.pick;
        Sources::for_offers(pick.offers.values().map(|id| {
            self.stats
                .hero(pick.build, id)
                .map_or((None, None), |h| self.observations(&h.hero_id))
        }))
    }
    pub(super) fn placement(&self, hero: &HeroStats) -> Placement {
        let (tc, mc) = self.observations(&hero.hero_id);
        self.sources().placement(
            tc,
            mc,
            self.manacost.heroes().map_or(4.5, |(_, h)| h.baseline),
        )
    }
    pub(super) fn samples(&self, ui: &mut egui::Ui, hero: &HeroStats) {
        let (tc, mc) = self.observations(&hero.hero_id);
        for (name, row) in [("TavernCompass", tc), ("Manacost", mc)] {
            if let Some(r) = row {
                let avg = draft::place(r.avg());
                hud::small(
                    ui,
                    tf!(
                        "{name} · место {avg} · игр {}",
                        "{name} · avg. {avg} · {} games",
                        r.games
                    ),
                );
            }
        }
    }
    pub(super) fn hero_source(&self, ui: &mut egui::Ui) {
        let tc = self
            .compass
            .current
            .as_ref()
            .map(|r| format!("TavernCompass · {}", r.through));
        let mc = self
            .manacost
            .heroes()
            .map(|(day, _)| format!("Manacost · {day}"));
        let labels = tc.into_iter().chain(mc).collect::<Vec<_>>();
        if !labels.is_empty() {
            hud::small(ui, labels.join(" / "));
        } else if self.compass.error.is_some() {
            hud::small(ui, tr!("Нет свежих данных о героях", "No recent hero data"));
        }
    }

    pub(super) fn offer_context<'a>(&'a self, stats: &'a HeroStats) -> HeroContext<'a> {
        HeroContext {
            stats,
            detail: self
                .compass
                .current
                .as_ref()
                .and_then(|r| r.details.get(&stats.hero_id)),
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn draft_uses_one_mix_and_falls_back_across_all_offers() {
        let a = Results::from_places([10; 8]);
        let b = Results::from_places([20, 20, 20, 20, 0, 0, 0, 0]);
        let mix = Sources::for_offers([(a, b), (b, a)].into_iter());
        let p = mix.placement(a, b, 4.);
        assert!((p.avg.unwrap() - 3.5).abs() < 1e-10);
        assert!((p.top4.unwrap() - 75.).abs() < 1e-10);
        assert!((p.first.unwrap() - 18.75).abs() < 1e-10);
        let only_fs = Sources::for_offers([(a, b), (None, a)].into_iter());
        assert_eq!(only_fs.placement(a, b, 4.).avg, Some(2.5));
        let only_tc = Sources::for_offers([(a, b), (b, None)].into_iter());
        assert_eq!(only_tc.placement(a, b, 4.).avg, Some(4.5));
        let partial = Sources::for_offers([(a, None), (None, b)].into_iter());
        assert_eq!((partial.tc, partial.mc), (0., 0.));
    }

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
            guide: None,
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
            guide: None,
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
