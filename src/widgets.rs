//! Independent click-through windows. Editing happens only on the schematic.
use crate::{
    art::Art,
    hud::{BLUE, GOLD, GREEN, MUTED, TEXT},
    native_markers::{Icon, Kind, MarkerSpec},
    planner::{Plan, State},
    recruit::{OpponentBoard, OpponentPreview, RecruitCard},
    spatial::{Accent, Marker},
    windows::ClientBounds,
};
use eframe::egui::{self, Pos2, Rect, vec2};
use serde::{Deserialize, Serialize};
pub(crate) mod scout;

fn names() -> [&'static str; 4] {
    [
        tr!("Сборка", "Build"),
        tr!("Переход", "Pivot"),
        tr!("Позиция", "Position"),
        tr!("Соперник", "Opponent"),
    ]
}
const ANCHORS: [[f32; 2]; 4] = [
    [0.012, 0.015],
    [0.012, 0.985],
    [0.988, 0.985],
    [0.012, 0.82],
];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Layout {
    enabled: [bool; 4],
    widths: [u8; 4],
    anchors: [[f32; 2]; 4],
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            enabled: [true; 4],
            widths: [100; 4],
            anchors: ANCHORS,
        }
    }
}
impl Layout {
    pub(crate) fn minimal() -> Self {
        Self {
            enabled: [true, false, false, true],
            ..Default::default()
        }
    }
    pub fn for_play(&self, minimal: bool, inspecting: bool, hide_plan: bool) -> Self {
        let mut l = self.clone();
        if hide_plan {
            l.enabled[..3].fill(false);
        } else if minimal || inspecting {
            // The build is a reference while reading a shop card.
            l.enabled[1..3].fill(false);
        }
        l
    }
    pub fn position_enabled(&self) -> bool {
        self.enabled[2]
    }
    pub(crate) fn position_toggle(&mut self) -> &mut bool {
        &mut self.enabled[2]
    }
    pub fn build_enabled(&self) -> bool {
        self.enabled[0]
    }
    pub fn direction_enabled(&self) -> bool {
        self.enabled[1]
    }
    pub fn opponent_enabled(&self) -> bool {
        self.enabled[3]
    }
    pub fn reset(&mut self) {
        self.anchors = ANCHORS;
        self.widths = [100; 4];
    }
    pub fn normalize(&mut self) {
        for v in &mut self.widths {
            *v = (*v).clamp(90, 125);
        }
        for (a, default) in self.anchors.iter_mut().zip(ANCHORS) {
            for (v, fallback) in a.iter_mut().zip(default) {
                *v = if v.is_finite() {
                    v.clamp(0., 1.)
                } else {
                    fallback
                };
            }
        }
    }
    pub fn editor(&mut self, ui: &mut egui::Ui, compact: bool) {
        let key = ui.id().with("selected-widget");
        let mut active = ui.data(|d| d.get_temp::<usize>(key)).unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            for (i, label) in names().iter().enumerate() {
                if ui.selectable_label(active == i, *label).clicked() {
                    active = i;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(key, active));
        ui.add(
            egui::Slider::new(&mut self.widths[active], 90..=125)
                .text(tr!("Ширина, %", "Width, %")),
        );
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.enabled[active], tr!("Показывать", "Show"));
            if ui
                .small_button(tr!("Сбросить позицию", "Reset position"))
                .clicked()
            {
                self.anchors[active] = ANCHORS[active];
                self.widths[active] = 100;
            }
        });
        ui.small(tr!(
            "Выбери виджет и перетащи его на схеме поля.",
            "Select a widget and drag it on the board diagram."
        ));
        let w = ui.available_width().clamp(120., 620.);
        let h = (w * 0.5625).clamp(115., if compact { 170. } else { 340. });
        let (map, r) = ui.allocate_exact_size(vec2(w, h), egui::Sense::click_and_drag());
        let footprint = |i: usize| {
            if i == 0 {
                vec2((w * 0.35).max(76.), (h * 0.18).max(24.))
            } else {
                vec2((w * 0.21).clamp(62., 114.), (h * 0.1).clamp(19., 32.))
            }
        };
        let size = footprint(active);
        let travel = map.size() - size;
        if (r.dragged() || r.clicked())
            && let Some(pos) = r.interact_pointer_pos()
        {
            let offset = pos - map.min - size * 0.5;
            self.anchors[active] = [
                (offset.x / travel.x).clamp(0., 1.),
                (offset.y / travel.y).clamp(0., 1.),
            ];
        }
        let p = ui.painter();
        p.rect_filled(map, 6, egui::Color32::from_rgb(11, 17, 29));
        for (fraction, label) in [(0.33, tr!("Магазин", "Shop")), (0.62, tr!("Стол", "Board"))]
        {
            let center = Pos2::new(map.center().x, map.min.y + h * fraction);
            p.rect_filled(
                Rect::from_center_size(center, vec2(w * 0.44, h * 0.16)),
                5,
                egui::Color32::from_rgb(30, 40, 56),
            );
            p.text(
                center,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.),
                MUTED,
            );
        }
        for i in (0..4).filter(|i| *i != active).chain([active]) {
            let size = footprint(i);
            let travel = map.size() - size;
            let [x, y] = self.anchors[i];
            let tile = Rect::from_min_size(map.min + vec2(x * travel.x, y * travel.y), size);
            let color = if self.enabled[i] {
                [GOLD, GREEN, BLUE, TEXT][i]
            } else {
                MUTED
            };
            p.rect_filled(
                tile,
                4,
                if i == active {
                    color
                } else {
                    egui::Color32::from_rgb(42, 55, 77)
                },
            );
            p.text(
                tile.center(),
                egui::Align2::CENTER_CENTER,
                names()[i],
                egui::FontId::proportional(12.),
                if i == active {
                    egui::Color32::BLACK
                } else {
                    color
                },
            );
        }
        if !compact {
            ui.small(tr!("При пересечении с панелью или метками виджет временно сдвигается. Наведи курсор на портрет слева, чтобы увидеть последний известный стол соперника.", "Widgets move temporarily to avoid the panel or markers. Hover a portrait on the left to see the opponent’s last known board."));
        }
    }
}

fn rect([x, y]: [i32; 2], [w, h]: [i32; 2]) -> Rect {
    Rect::from_min_size(Pos2::new(x as f32, y as f32), vec2(w as f32, h as f32))
}
fn bounds(m: &MarkerSpec) -> Rect {
    rect([m.x, m.y], [m.width, m.height])
}

// A live combat result belongs to the game window, independent of the selected HUD tab.
pub fn combat_bar(
    game: ClientBounds,
    panel: ClientBounds,
    odds: crate::battle::CombatOdds,
    previous: bool,
    labels: &[MarkerSpec],
) -> Option<MarkerSpec> {
    let mut spec = odds_rect(
        rect(game.origin(), game.size()),
        rect(panel.origin(), panel.size()),
        odds.values,
        odds.partial,
        (!previous).then_some(odds.impact),
        if previous { labels } else { &[] },
    )?;
    spec.marker.title = tf!("Бой {}", "Fight {}", odds.turn);
    Some(spec)
}
fn odds_rect(
    game: Rect,
    panel: Rect,
    values: [u32; 3],
    partial: bool,
    impact: Option<[crate::battle::Impact; 2]>,
    labels: &[MarkerSpec],
) -> Option<MarkerSpec> {
    let y = game.top() + (game.height() * 0.006).round();
    let (height, target, minimum) = if impact.is_some() {
        (
            (game.height() * 0.076).round().clamp(76., 92.),
            (game.width() * 0.25).clamp(384., 540.),
            360.,
        )
    } else {
        (
            (game.height() * 0.043).round().clamp(44., 52.),
            (game.width() / 6.).clamp(280., 360.),
            260.,
        )
    };
    // Leave action tags over their buttons. Fit the forecast in the nearest
    // free span, using a second row only when a narrow client needs it.
    let gap = 6.;
    let fits_row = |r: &Rect, top: f32| r.bottom() + gap > top && r.top() - gap < top + height;
    let row = |top| {
        if top + height > game.bottom() {
            return None;
        }
        let mut blocked: Vec<_> = std::iter::once(panel)
            .chain(labels.iter().map(bounds))
            .filter(|r| fits_row(r, top))
            .collect();
        blocked.sort_unstable_by_key(|r| r.left() as i32);
        let mut left = game.left() + gap;
        blocked
            .iter()
            .map(|r| (r.left() - gap, r.right() + gap))
            .chain(std::iter::once((game.right() - gap, game.right())))
            .filter_map(|(right, next)| {
                let start = left;
                left = left.max(next);
                let width = target.min(right - start).floor();
                if width < minimum {
                    return None;
                }
                let x = (game.center().x - width / 2.)
                    .clamp(start, right - width)
                    .round();
                Some((x, top, width))
            })
            .min_by_key(|(x, _, w)| (-(*w as i32), (x + w / 2. - game.center().x).abs() as i32))
    };
    let (x, top, width) = row(y).or_else(|| {
        let below = labels
            .iter()
            .map(bounds)
            .filter(|r| fits_row(r, y))
            .map(|r| r.bottom() + gap)
            .max_by(f32::total_cmp)?;
        row(below)
    })?;
    let spec = MarkerSpec {
        kind: Kind::Odds {
            values,
            partial,
            impact,
        },
        x: x as i32,
        y: top as i32,
        width: width as i32,
        height: height as i32,
        icons: vec![],
        marker: Marker {
            title: tr!("Бой", "Combat").into(),
            detail: String::new(),
            accent: Accent::Neutral,
        },
    };
    spec.valid().then_some(spec)
}
fn free_position(game: Rect, blocked: &[Rect], anchor: [f32; 2], size: [i32; 2]) -> Option<Rect> {
    let size = vec2(size[0] as f32, size[1] as f32);
    let travel = game.size() - size;
    if travel.x < 0. || travel.y < 0. {
        return None;
    }
    let x = game.min.x + (travel.x * anchor[0]).round();
    let y = game.min.y + (travel.y * anchor[1]).round();
    // Keep the center of the board clear when relocating a covered widget.
    let edges = blocked
        .iter()
        .flat_map(|b| [b.right() + 4., b.left() - size.x - 4.]);
    for left in [x, game.left(), game.right() - size.x]
        .into_iter()
        .chain(edges)
    {
        if left < game.left() || left + size.x > game.right() {
            continue;
        }
        for shift in [0., -1., 1., -2., 2.] {
            let top = (y + shift * (size.y + 6.)).clamp(game.top(), game.bottom() - size.y);
            let candidate = Rect::from_min_size(Pos2::new(left, top), size);
            if blocked.iter().all(|b| !candidate.expand(3.).intersects(*b)) {
                return Some(candidate);
            }
        }
    }
    None
}
fn icon(art: &Art, name: &str, id: Option<&str>, accent: Accent) -> Icon {
    Icon {
        id: id.map(str::to_owned),
        face: None,
        tier: 0,
        pin_state: None,
        highlighted: false,
        name: name.to_owned(),
        status: String::new(),
        finish: None,
        effects: vec![],
        initials: name
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .take(2)
            .collect(),
        bitmap: id.and_then(|id| art.bitmap(id)),
        accent,
    }
}
fn piece_color(state: State) -> Accent {
    match state {
        State::Board | State::Substitute => Accent::Buy,
        State::Hand => Accent::Pair,
        State::Shop(_) => Accent::Bundle,
        State::Missing => Accent::Fit,
    }
}
fn pin_size([w, h]: [i32; 2], count: usize) -> [i32; 2] {
    let width = (count as i32 * 114 + 18).clamp(334, 800).min(w * 56 / 100);
    [width, (h / 10).clamp(72, 112) + 152]
}

// The broad field exclusion includes the space above the first opponent and
// the upper corner beyond the tavern controls. Only the ribbon uses those
// corners. Stay above leaderboard hit testing (0.185 - 0.47 * 0.089).
fn pin_slot(
    area: Rect,
    blocked: &[Rect],
    anchor: [f32; 2],
    [width, height]: [i32; 2],
    count: usize,
) -> Option<Rect> {
    if let Some(slot) = free_position(area, blocked, anchor, [width, height]) {
        return Some(slot);
    }
    let h = crate::spatial::field_height(area);
    let center = area.center();
    let mut corners = [
        Rect::from_min_max(
            area.min,
            Pos2::new((center.x - h * 0.29).floor(), (center.y - h * 0.36).floor()),
        ),
        Rect::from_min_max(
            Pos2::new((center.x + h * 0.48).ceil(), area.top()),
            Pos2::new(area.right(), (center.y - h * 0.265).floor()),
        ),
    ];
    if anchor[0] > 0.5 {
        corners.reverse();
    }
    let min_width = (count as i32 * 58 + 14).clamp(280, width);
    for corner in corners {
        let h = height.min(corner.height() as i32);
        // A shallower tile needs more width to keep names on two lines.
        let desired = if h < 180 { width * 115 / 100 } else { width };
        let w = desired.min(800).min(corner.width() as i32);
        if w >= 220
            && h >= 84
            && let Some(slot) = free_position(corner, &blocked[1..], anchor, [w, h])
        {
            return Some(slot);
        }
    }
    // An occupied corner or a large core may only fit across the top margin.
    // Keep card hit targets even here, never convert a pin to a portrait strip.
    let top = (center.y - h * 0.415 - area.top()).floor() as i32 - 4;
    if top >= 84 {
        for w in (min_width..=width).rev().step_by(12) {
            if let Some(r) = free_position(area, blocked, anchor, [w, top.min(height)]) {
                return Some(r);
            }
        }
    }
    None
}

fn zoom_at(
    art: &Art,
    area: Rect,
    blocked: &[Rect],
    pin: &MarkerSpec,
    index: usize,
) -> Option<(MarkerSpec, Option<Rect>)> {
    let mut card = pin.icons.get(index)?.clone();
    let base = rect([pin.x, pin.y], [pin.width, pin.height]);
    card.face = art.preview(card.id.as_deref());
    let layout = crate::card_hover::place(area, base, blocked, card.face.as_deref(), 30.)?;
    let slot = layout.card;
    Some((
        MarkerSpec {
            kind: Kind::Zoom,
            x: slot.left() as i32,
            y: slot.top() as i32,
            width: slot.width() as i32,
            height: slot.height() as i32,
            marker: Marker {
                title: card.name.clone(),
                detail: card.status.clone(),
                accent: card.accent,
            },
            icons: vec![card],
        },
        layout.effect,
    ))
}

pub(crate) fn order_widget(
    game: ClientBounds,
    panel: ClientBounds,
    labels: &[MarkerSpec],
    specs: &mut Vec<MarkerSpec>,
    tip: &crate::planner::Tip,
) {
    let area = rect(game.origin(), game.size());
    let panel = rect(panel.origin(), panel.size());
    let hints = movement(area, tip, |slot| {
        panel.intersects(slot)
            || labels
                .iter()
                .chain(specs.iter())
                .any(|m| slot.intersects(rect([m.x, m.y], [m.width, m.height])))
    });
    specs.extend(hints);
}

pub(crate) fn movement(
    area: Rect,
    tip: &crate::planner::Tip,
    blocked: impl Fn(Rect) -> bool,
) -> Vec<MarkerSpec> {
    let mut hints = move_labels(area, tip, &blocked);
    if let [drag, drop] = hints.as_slice() {
        let field = crate::spatial::field_height(area);
        let source = drag.x + drag.width / 2;
        let target = drop.x + drop.width / 2;
        let height = (field * 0.023).round().clamp(16., 36.) as i32;
        let risks = [0, 1].map(|i| {
            tip.exposed.get(i).map(|&slot| {
                source + ((slot as f32 - tip.from as f32) * field * 0.1296).round() as i32
            })
        });
        let x = risks
            .iter()
            .flatten()
            .copied()
            .fold(source.min(target), i32::min)
            - height;
        let right = risks
            .iter()
            .flatten()
            .copied()
            .fold(source.max(target), i32::max)
            + height;
        let guide = MarkerSpec {
            kind: Kind::Guide {
                source: source - x,
                target: target - x,
                risks: risks.map(|v| v.map(|p| p - x)),
            },
            x,
            y: drag.y + drag.height + 1,
            width: right - x,
            height,
            marker: Marker {
                title: String::new(),
                detail: String::new(),
                accent: Accent::Bundle,
            },
            icons: vec![],
        };
        let bounds = rect([guide.x, guide.y], [guide.width, height]);
        if guide.valid() && area.contains_rect(bounds) && !blocked(bounds) {
            hints.push(guide);
        }
    }
    hints
}

// The target is an insertion gap in the original row. A rightward move
// drops AFTER the destination card, a leftward one BEFORE it.
fn move_labels(
    area: Rect,
    tip: &crate::planner::Tip,
    blocked: impl Fn(Rect) -> bool,
) -> Vec<MarkerSpec> {
    let field = area.height().min(area.width() * 0.75);
    if field < 600.
        || !(2..=7).contains(&tip.count)
        || tip.from == tip.to
        || !(1..=tip.count).contains(&tip.from)
        || !(1..=tip.count).contains(&tip.to)
    {
        return Vec::new();
    }
    let left = tip.to < tip.from;
    let pitch = field * 0.1296;
    let center = area.center();
    let x = |slot: u32| center.x + (slot as f32 - (tip.count + 1) as f32 * 0.5) * pitch;
    let gap = x(tip.to) + if left { -pitch / 2. } else { pitch / 2. };
    let height = (field * 0.028).clamp(22., 32.).round() as i32;
    let y = (center.y - field * 0.041).round() as i32 - height / 2;
    let label = |cx: f32, width: i32, title: String, accent: Accent| MarkerSpec {
        kind: Kind::Standard,
        x: cx.round() as i32 - width / 2,
        y,
        width,
        height,
        marker: Marker {
            title,
            detail: String::new(),
            accent,
        },
        icons: vec![],
    };
    let unit = match tip.stats {
        Some((a, h)) if (0..=999).contains(&a) && (1..=999).contains(&h) && field >= 850. => {
            format!("№{} · {a}/{h}", tip.from)
        }
        Some((a, h)) if (0..=9).contains(&a) && (1..=9).contains(&h) => format!("{a}/{h}"),
        _ => format!("№{}", tip.from),
    };
    let drag = if left {
        tf!("← Тяни {unit}", "← Drag {unit}")
    } else {
        tf!("Тяни {unit} →", "Drag {unit} →")
    };
    let source = label(x(tip.from), (height * 5).clamp(96, 160), drag, Accent::Fit);
    let target = label(
        gap,
        height * 3,
        tr!("Сюда ↓", "Here ↓").into(),
        Accent::Bundle,
    );
    let bounds = |m: &MarkerSpec| rect([m.x, m.y], [m.width, m.height]).expand(2.);
    let clear = |m: &MarkerSpec| area.contains_rect(bounds(m)) && !blocked(bounds(m));
    if clear(&source) && clear(&target) && !bounds(&source).intersects(bounds(&target)) {
        return vec![source, target];
    }
    // Never leave a detached arrow when the HUD covers the matching label.
    let fallback = label(
        center.x,
        (height * 12).min(360),
        tip.instruction(),
        Accent::Bundle,
    );
    if clear(&fallback) {
        vec![fallback]
    } else {
        Vec::new()
    }
}

pub(crate) fn portrait_label(p: &OpponentPreview<'_>) -> Marker {
    let mut parts = Vec::new();
    if p.next {
        parts.push(tr!("Далее", "Next").to_owned());
    }
    if let Some(t) = p.tier {
        parts.push(tf!("Таверна {t}", "Tier {t}"));
    }
    if p.stronger {
        parts.push("!".into());
    }
    let detail = if let Some(b) = p.board {
        let group = scout::composition(b);
        tf!("{group} · ход {}", "{group} · turn {}", b.turn)
    } else {
        tr!("Стол ещё не видели", "Board not seen yet").into()
    };
    Marker {
        title: if parts.is_empty() {
            p.title()
        } else {
            parts.join(" · ")
        },
        detail,
        accent: if p.next {
            Accent::Fit
        } else if p.stronger {
            Accent::Synergy
        } else {
            Accent::Neutral
        },
    }
}

pub(crate) fn portrait_labels(
    game: ClientBounds,
    panel: ClientBounds,
    log: &crate::recruit::RecruitLog,
    labels: &[MarkerSpec],
    specs: &mut Vec<MarkerSpec>,
) {
    let area = rect(game.origin(), game.size());
    let h = area.height().min(area.width() * 0.75);
    if h < 560. {
        return;
    }
    // Keep the entire plate outside the protected leaderboard, even after rounding.
    let right = (area.center().x - h * 0.695).floor() - 2.;
    let width = (h * 0.21)
        .clamp(140., 208.)
        .round()
        .min(right - area.left());
    if width < 130. {
        return;
    }
    let height = (h * 0.055).clamp(34., 46.).round();
    for row in 1..=8 {
        let Some(p) = log.opponent_at(row) else {
            continue;
        };
        let marker = portrait_label(&p);
        if marker.title.is_empty() {
            continue;
        }
        let y =
            (area.center().y + h * (-0.315 + 0.089 * f32::from(row - 1)) - height * 0.5).round();
        let Some(slot) = [right - width, area.left()]
            .into_iter()
            .map(|x| Rect::from_min_size(Pos2::new(x.round(), y), vec2(width, height)))
            .find(|r| {
                area.contains_rect(*r)
                    && !crate::spatial::protected(area)
                        .iter()
                        .any(|zone| zone.intersects(*r))
                    && !r.intersects(rect(panel.origin(), panel.size()))
                    && !labels.iter().chain(specs.iter()).any(|m| {
                        r.expand(2.)
                            .intersects(rect([m.x, m.y], [m.width, m.height]))
                    })
            })
        else {
            continue;
        };
        specs.push(MarkerSpec {
            kind: Kind::Standard,
            x: slot.left() as i32,
            y: slot.top() as i32,
            width: width as i32,
            height: height as i32,
            marker,
            icons: vec![],
        });
    }
}

pub(crate) fn opponent_strip<'a>(
    art: &Art,
    preview: OpponentPreview<'a>,
    name: impl Fn(&'a RecruitCard) -> &'a str,
) -> (Marker, Vec<Icon>) {
    let mut title = preview.title();
    if preview.next {
        title = tf!("Далее · {title}", "Next · {title}");
    }
    let mut marker = Marker {
        title,
        detail: preview.last_seen(),
        accent: if preview.board.is_none() {
            Accent::Neutral
        } else {
            Accent::Fit
        },
    };
    let Some(board) = preview.board else {
        let info = preview.info();
        if !info.is_empty() {
            marker.title.push_str(&format!(" · {info}"));
        }
        return (marker, vec![]);
    };
    if board.cards.is_empty() {
        marker.title = format!("{} · {}", marker.detail, marker.title);
        marker.detail = scout::composition(board);
        return (marker, vec![]);
    }
    marker.title = format!("{}\n{}", marker.title, marker.detail);
    let (changes, added) = scout::changes(&preview);
    let mut details = vec![preview.info(), scout::composition(board), changes];
    if preview.stronger {
        details.push(tr!("Выше по статам", "Higher stats").into());
    }
    details.retain(|s| !s.is_empty());
    marker.detail = details.join("\n");
    let stat = |v: Option<i32>| v.map_or_else(|| "?".to_owned(), |n| n.to_string());
    let icons = board
        .cards
        .iter()
        .take(7)
        .map(|card| {
            let finish = card.finish();
            let accent = if finish.is_some() {
                Accent::Fit
            } else {
                Accent::Neutral
            };
            let mut tile = icon(art, name(card), card.card_id.as_deref(), accent);
            tile.finish = finish;
            tile.effects = scout::special(art, card)
                .into_iter()
                .chain(card.effects())
                .collect();
            tile.highlighted = added.iter().any(|new| std::ptr::eq(*new, card));
            tile.status = format!("{} / {}", stat(card.attack), stat(card.health));
            tile
        })
        .collect();
    (marker, icons)
}

// A portrait hover may cover the shop temporarily. Keep the leaderboard,
// forecast and docked HUD visible, and keep the cards in a single row.
fn top_scout(
    area: Rect,
    blocked: &[Rect],
    forecast: Option<Rect>,
    (marker, icons): &(Marker, Vec<Icon>),
) -> Option<MarkerSpec> {
    let top = forecast.map_or_else(
        || area.top() + (area.height() * 0.01).round(),
        |bar| bar.bottom() + 6.,
    );
    let count = icons.len() as i32;
    let min = (count * crate::native_markers::MIN_SCOUT_COLUMN + 14).max(320);
    let max = (count * 158 + 14)
        .clamp(350, 1120)
        .min((crate::spatial::field_height(area) * 1.06) as i32);
    (min..=max).rev().step_by(8).find_map(|width| {
        let (kind, height) = if icons.is_empty() {
            (Kind::Standard, 54)
        } else {
            (
                Kind::Scout,
                crate::native_markers::scout_height(width, icons),
            )
        };
        let x = (area.center().x - width as f32 / 2.).round() as i32;
        let slot = rect([x, top as i32], [width, height]);
        if !area.contains_rect(slot) || blocked.iter().any(|b| slot.expand(3.).intersects(*b)) {
            return None;
        }
        Some(MarkerSpec {
            kind,
            x,
            y: top as i32,
            width,
            height,
            marker: marker.clone(),
            icons: icons.clone(),
        })
    })
}

pub(crate) fn opponent_popup(
    area: Rect,
    blocked: &[Rect],
    (marker, icons): (Marker, Vec<Icon>),
) -> Option<MarkerSpec> {
    let w = area.width() as i32;
    let anchor = [0.5, 0.01];
    let (kind, slot) = if icons.is_empty() {
        (
            Kind::Standard,
            [334, 232, 198, 164, 140, 132]
                .into_iter()
                .find_map(|width| free_position(area, blocked, anchor, [width, 54]))?,
        )
    } else {
        let ideal = (icons.len() as i32 * 158 + 14).clamp(334, 1120).min(w);
        let slot = (320..=ideal)
            .rev()
            .step_by(16)
            .chain([320, 296, 272, 248, 224, 200, 184, 164, 152, 140, 132])
            .find_map(|width| {
                let height = crate::native_markers::scout_height(width, &icons);
                free_position(area, blocked, anchor, [width, height])
            })?;
        (Kind::Scout, slot)
    };
    Some(MarkerSpec {
        kind,
        marker,
        icons,
        x: slot.left() as i32,
        y: slot.top() as i32,
        width: slot.width() as i32,
        height: slot.height() as i32,
    })
}

pub(crate) struct Scene<'a> {
    pub layout: &'a Layout,
    pub plan: &'a Plan,
    pub art: &'a Art,
    pub enemy: Option<(&'a OpponentBoard, usize)>,
    pub preview: bool,
}
impl Scene<'_> {
    pub fn place(
        &self,
        ctx: &egui::Context,
        game: ClientBounds,
        panel: ClientBounds,
        labels: &[MarkerSpec],
        cursor: Option<[i32; 2]>,
        opponent: Option<(Marker, Vec<Icon>)>,
    ) -> Vec<MarkerSpec> {
        let [w, h] = game.size();
        if w < 680 || h < 420 {
            return vec![];
        }
        let area = rect(game.origin(), game.size());
        let tray = game.resource_tray();
        let panel_rect = rect(panel.origin(), panel.size());
        let tray_rect = rect(tray.origin(), tray.size());
        // Keep the active field separate from hard exclusions. A temporary
        // card preview may float above it when neither side margin is wide enough.
        let [field, hand, chat, controls] = crate::spatial::protected(area);
        let mut blocked = vec![
            if self.preview { Rect::NOTHING } else { field },
            panel_rect,
            tray_rect,
        ];
        if !self.preview {
            blocked.extend([hand, chat, controls]);
        }
        let required_count = blocked.len();
        let odds = |m: &&MarkerSpec| matches!(m.kind, Kind::Odds { .. });
        blocked.extend(labels.iter().filter(odds).map(bounds));
        let reserved = blocked.len();
        blocked.extend(labels.iter().filter(|m| !odds(m)).map(bounds));
        let mut specs = vec![];
        // Give the temporary board priority over ordinary widgets, without
        // moving the pinned build around while the cursor crosses portraits.
        let popup = opponent.and_then(|strip| {
            let [x, y] = cursor?;
            let cursor = rect([x - 4, y - 4], [8, 8]);
            let forecast = labels.iter().find(odds).map(bounds);
            // Only a full scout can temporarily hide overlapping shop labels.
            let end = if strip.1.is_empty() {
                blocked.len()
            } else {
                required_count
            };
            if let Some(popup) = top_scout(area, &blocked[1..end], forecast, &strip)
                && !bounds(&popup).intersects(cursor)
            {
                return Some(popup);
            }
            blocked.push(cursor);
            let popup = opponent_popup(area, &blocked, strip.clone())
                .or_else(|| {
                    // On a small client the scout can temporarily replace shop tags.
                    let mut required = blocked[..reserved].to_vec();
                    required.push(cursor);
                    opponent_popup(area, &required, strip.clone())
                })
                .or_else(|| {
                    // The full board temporarily hides the top strip on small clients.
                    if strip.1.is_empty() {
                        return None;
                    }
                    let mut safe = blocked[..required_count].to_vec();
                    safe.push(cursor);
                    opponent_popup(area, &safe, strip.clone()).or_else(|| {
                        let slot =
                            free_position(area, &blocked, [0.5, 0.], [w.clamp(210, 344), 76])?;
                        let mut marker = strip.0;
                        marker.title = marker.title.replace('\n', " · ");
                        marker.detail = marker.detail.replace('\n', " · ");
                        Some(MarkerSpec {
                            kind: Kind::Standard,
                            marker,
                            icons: strip.1,
                            x: slot.left() as i32,
                            y: slot.top() as i32,
                            width: slot.width() as i32,
                            height: 76,
                        })
                    })
                });
            blocked.pop();
            popup
        });
        let standard_width = (w / 5).clamp(248, 344);
        for (i, &anchor) in self.layout.anchors.iter().enumerate() {
            if !self.layout.enabled[i] || (i == 3 && popup.is_some()) {
                continue;
            }
            let Some((marker, icons)) = self.content(i) else {
                continue;
            };
            let (kind, [width, height]) = if i == 0 {
                (
                    Kind::Pinned {
                        filled: self.plan.pinned.as_ref().map_or(0, |p| p.owned()),
                        total: self.plan.pinned.as_ref().map_or(0, |p| p.pieces.len()),
                    },
                    pin_size([w, h], if icons.is_empty() { 5 } else { icons.len() }),
                )
            } else {
                let strip = !icons.is_empty() || (self.preview && i == 3);
                (
                    Kind::Standard,
                    [standard_width, if strip { 92 } else { 48 }],
                )
            };
            let width = (width * i32::from(self.layout.widths[i]) / 100).min(w * 65 / 100);
            let slot = if matches!(kind, Kind::Pinned { .. }) {
                let Some(r) = pin_slot(
                    area,
                    &blocked,
                    anchor,
                    [width.min(800), height],
                    icons.len(),
                ) else {
                    continue;
                };
                r
            } else if let Some(slot) =
                free_position(area, &blocked, anchor, [width.min(360), height])
            {
                slot
            } else {
                // Preserve the summary in a free margin if a full strip is too large.
                let min = if icons.is_empty() { 160 } else { 210 };
                let Some(slot) = (min..=344).rev().step_by(8).find_map(|width| {
                    free_position(
                        area,
                        &blocked,
                        anchor,
                        [width, if icons.is_empty() { 48 } else { 76 }],
                    )
                }) else {
                    continue;
                };
                slot
            };
            blocked.push(slot);
            specs.push(MarkerSpec {
                kind,
                x: slot.min.x as i32,
                y: slot.min.y as i32,
                width: slot.width() as i32,
                height: slot.height() as i32,
                marker,
                icons,
            });
        }
        if let Some(popup) = popup {
            let cover = rect([popup.x, popup.y], [popup.width, popup.height]).expand(3.);
            specs.retain(|spec| {
                let bounds = rect([spec.x, spec.y], [spec.width, spec.height]);
                !bounds.intersects(cover)
                    && !cursor.is_some_and(|[x, y]| bounds.contains(Pos2::new(x as f32, y as f32)))
            });
            specs.push(popup);
        } else if !self.preview
            && let Some(cursor) = cursor
            && let Some(pin) = specs
                .iter_mut()
                .find(|s| matches!(s.kind, Kind::Pinned { .. }))
            && let Some(index) = pin.hovered_index(cursor)
        {
            pin.icons[index].highlighted = true;
            let Some((zoom, effect)) = zoom_at(self.art, area, &blocked, pin, index)
                .or_else(|| zoom_at(self.art, area, &blocked[1..], pin, index))
            else {
                return specs;
            };
            if let Some(r) = effect {
                let opacity = crate::card_hover::opacity(
                    ctx,
                    egui::Id::new(("pinned-card", &zoom.icons[0].id)),
                );
                if opacity > 0 {
                    specs.push(MarkerSpec {
                        kind: Kind::Effect { opacity },
                        x: r.left() as i32,
                        y: r.top() as i32,
                        width: r.width() as i32,
                        height: r.height() as i32,
                        ..zoom.clone()
                    });
                }
            }
            specs.push(zoom);
        }
        specs
    }
    fn content(&self, i: usize) -> Option<(Marker, Vec<Icon>)> {
        let mut icons = Vec::new();
        let (title, detail, accent) = match i {
            0 if self.plan.pinned.is_some() => {
                let p = self.plan.pinned.as_ref()?;
                let mut pieces: Vec<_> = p.pieces.iter().collect();
                if pieces.len() > 7 {
                    pieces.sort_by_key(|p| match p.state {
                        State::Shop(_) => 0,
                        State::Missing => 1,
                        State::Hand => 2,
                        State::Board | State::Substitute => 3,
                    });
                }
                icons = pieces
                    .into_iter()
                    .take(7)
                    .map(|c| {
                        let face = self.art.display(c.id.as_deref());
                        let mut card = icon(
                            self.art,
                            face.map_or(c.name.as_str(), |f| f.name.as_str()),
                            c.id.as_deref(),
                            piece_color(c.state),
                        );
                        card.tier = face.map_or(0, |f| f.tier);
                        card.pin_state = Some(c.state);
                        card.status = c.state.label();
                        card
                    })
                    .collect();
                let mut title = p.summary();
                if p.pieces.len() > 7 {
                    title = format!("+{}  ·  {title}", p.pieces.len() - 7);
                }
                (
                    title,
                    p.ribbon_detail(),
                    if p.complete() {
                        Accent::Buy
                    } else {
                        Accent::Fit
                    },
                )
            }
            1 if self.plan.pinned.is_some() && self.plan.pivot.is_some() => {
                let p = self.plan.pivot.as_ref()?;
                let label = tr!("Переход", "Pivot");
                (
                    format!("{label} · {}", crate::i18n::build(&p.title)),
                    p.reason.clone(),
                    Accent::Synergy,
                )
            }
            2 if self.plan.position.is_some() => {
                let t = self.plan.position.as_ref()?;
                (t.instruction(), t.reason.clone(), Accent::Bundle)
            }
            3 if self.enemy.is_some() => {
                let (o, n) = self.enemy?;
                icons = o
                    .cards
                    .iter()
                    .take(7)
                    .map(|c| {
                        icon(
                            self.art,
                            &c.slot.to_string(),
                            c.card_id.as_deref(),
                            Accent::Neutral,
                        )
                    })
                    .collect();
                (
                    tf!(
                        "Соперник №{} · ход {}",
                        "Opponent #{} · turn {}",
                        o.player,
                        o.turn
                    ),
                    tf!(
                        "Встреча №{n} · {} на столе",
                        "Encounter #{n} · {} on board",
                        o.cards.len()
                    ),
                    Accent::Neutral,
                )
            }
            _ if self.preview => (
                names()[i].into(),
                tr!("Настройка расположения", "Edit layout").into(),
                Accent::Neutral,
            ),
            _ => return None,
        };
        Some((
            Marker {
                title,
                detail,
                accent,
            },
            icons,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_widgets_never_use_the_active_board() {
        for [w, h] in [[1024, 768], [1280, 720], [1920, 1080], [3440, 1440]] {
            let area = rect([-w, 42], [w, h]);
            let zones = crate::spatial::protected(area);
            for size in [[344, 48], [344, 76], [786, 190], [210, 92], [320, 330]] {
                for anchor in ANCHORS {
                    if let Some(r) = free_position(area, &zones, anchor, size) {
                        assert!(area.contains_rect(r));
                        assert!(zones.iter().all(|z| !z.intersects(r)));
                    }
                }
            }
        }
    }

    #[test]
    fn compact_forecast_shows_only_the_fight_number_and_odds_during_recruitment() {
        let game = ClientBounds::for_test([0, 0], [1920, 1080]);
        let panel = game.fit_panel([1580, 8], [320, 520]);
        for running in [false, true] {
            let odds = crate::battle::CombatOdds {
                turn: 10,
                values: [68, 9, 23],
                partial: running,
                impact: Default::default(),
                running,
            };
            let combat = combat_bar(game, panel, odds, false, &[]).unwrap();
            let shop = combat_bar(game, panel, odds, true, &[]).unwrap();
            assert_eq!((combat.width, combat.height), (480, 82));
            assert_eq!((shop.width, shop.height), (320, 46));
            assert!(matches!(
                combat.kind,
                Kind::Odds {
                    impact: Some(_),
                    ..
                }
            ));
            assert!(matches!(
                shop.kind,
                Kind::Odds {
                    impact: None,
                    values: [68, 9, 23],
                    ..
                }
            ));
            for bar in [combat, shop] {
                assert_eq!(bar.marker.title, "Бой 10");
                assert!(bar.marker.detail.is_empty());
            }
        }
    }

    #[test]
    fn previous_odds_leave_upgrade_and_refresh_above_their_buttons() {
        for [w, h] in [
            [800, 600],
            [1280, 720],
            [1536, 864],
            [1920, 1080],
            [2560, 1440],
            [3840, 2160],
        ] {
            let game = ClientBounds::for_test([-w, 27], [w, h]);
            let area = rect(game.origin(), game.size());
            for right in [false, true] {
                let panel = game.place_hud([16, 16], [332, 460], right);
                let hud = rect(panel.origin(), panel.size());
                for (offset, title) in [(-0.158, "УРОВЕНЬ 2"), (0.155, "РОЛЛ")] {
                    let tag = crate::spatial::tavern_action(area, offset);
                    if tag.intersects(hud) {
                        continue; // The overlay already filters these out.
                    }
                    let [left, top, right, bottom] =
                        crate::spatial::pixel_region(tag, area, 1., [w, h]).unwrap();
                    let label = MarkerSpec {
                        kind: Kind::Standard,
                        x: -w + left,
                        y: 27 + top,
                        width: right - left,
                        height: bottom - top,
                        icons: vec![],
                        marker: Marker {
                            title: title.into(),
                            detail: "1 зол.".into(),
                            accent: Accent::Buy,
                        },
                    };
                    let odds = crate::battle::CombatOdds {
                        turn: 1,
                        values: [0, 0, 100],
                        partial: true,
                        impact: Default::default(),
                        running: false,
                    };
                    let bar =
                        combat_bar(game, panel, odds, true, std::slice::from_ref(&label)).unwrap();
                    let slot = bounds(&bar);
                    assert!(area.contains_rect(slot));
                    assert!(!slot.expand(5.).intersects(hud));
                    assert!(
                        !slot.expand(5.).intersects(bounds(&label)),
                        "{w} {title} {slot:?}"
                    );
                    if w >= 1280 {
                        assert_eq!(bar.y, 27 + (h as f32 * 0.006).round() as i32);
                    }
                    if w == 3840 {
                        assert_eq!(slot.center().x, area.center().x);
                    }
                }
            }
        }
    }

    #[test]
    fn odds_avoid_hud_and_stay_within_game() {
        for w in [800, 1280, 1920, 3440] {
            let area = rect([-800, 22], [w, 810]);
            for x in [-800, -800 + w - 332] {
                let panel = rect([x, 22], [332, 520]);
                let previous = odds_rect(area, panel, [51, 3, 46], true, None, &[]).unwrap();
                let spec = odds_rect(
                    area,
                    panel,
                    [51, 3, 46],
                    true,
                    Some(Default::default()),
                    &[],
                )
                .unwrap();
                assert!(previous.width < spec.width && previous.height <= spec.height);
                assert!(matches!(previous.kind, Kind::Odds { impact: None, .. }));
                let bar = rect([spec.x, spec.y], [spec.width, spec.height]);
                assert!(!panel.intersects(bar) && area.contains_rect(bar));
                if w >= 1280 {
                    assert!((bar.center().x - area.center().x).abs() <= 1.);
                }
            }
        }
        assert!(
            odds_rect(
                rect([0, 0], [640, 480]),
                rect([10, 0], [620, 240]),
                [100, 0, 0],
                false,
                Some(Default::default()),
                &[],
            )
            .is_none()
        );
    }
    #[test]
    fn movement_labels_track_source_and_gap_across_displays() {
        for [w, h] in [
            [800, 600],
            [1366, 768],
            [1920, 1080],
            [3440, 1440],
            [3840, 2160],
        ] {
            let area = rect([-w, 20], [w, h]);
            for count in 2..=7 {
                for from in 1..=count {
                    for to in 1..=count {
                        let tip = crate::planner::Tip {
                            from,
                            to,
                            count,
                            stats: Some((1, 1)),
                            reason: String::new(),
                            ally: None,
                            opponent: None,
                            exposed: vec![],
                        };
                        let markers = move_labels(area, &tip, |_| false);
                        if from == to {
                            assert!(markers.is_empty());
                            continue;
                        }
                        assert_eq!(markers.len(), 2);
                        assert!(markers.iter().all(|m| m.valid()
                            && area.contains_rect(rect([m.x, m.y], [m.width, m.height]))));
                        let src = &markers[0];
                        let dst = &markers[1];
                        assert!(src.marker.title.contains("1/1"));
                        assert_eq!(dst.marker.title, "Сюда ↓");
                        let a = src.x + src.width / 2;
                        let b = dst.x + dst.width / 2;
                        assert_eq!(a > b, from > to);
                        let expected = (from.abs_diff(to) as f32 + 0.5) * 0.1296 * h as f32;
                        assert!(((a - b).abs() as f32 - expected).abs() < 1.1);
                    }
                }
            }
        }
    }

    #[test]
    fn movement_never_shows_only_half_a_hint() {
        let tip = crate::planner::Tip {
            from: 7,
            to: 1,
            count: 7,
            stats: None,
            reason: String::new(),
            ally: None,
            opponent: None,
            exposed: vec![],
        };
        let area = rect([0, 0], [1920, 1080]);
        let fallback = move_labels(area, &tip, |r| r.center().x < 600.);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].marker.title, "Поставь №7 в начало");
        assert!(move_labels(area, &tip, |_| true).is_empty());
        assert!(move_labels(rect([0, 0], [640, 480]), &tip, |_| false).is_empty());
    }

    #[test]
    fn leaderboard_hover_centers_the_board_below_the_forecast() {
        let ctx = egui::Context::default();
        let art = Art::new(None);
        let scene = Scene {
            layout: &Layout::default(),
            plan: &Plan::default(),
            enemy: None,
            art: &art,
            preview: false,
        };
        for [w, h] in [
            [1280, 720],
            [1366, 768],
            [1536, 864],
            [1920, 1080],
            [3440, 1440],
        ] {
            let game = ClientBounds::for_test([-w, 27], [w, h]);
            let cursor = [-w / 2 - h * 61 / 100, 27 + h * 185 / 1000];
            assert_eq!(game.leaderboard_place(cursor), Some(1));
            for right in [false, true] {
                let panel = game.place_hud([16, 16], [332, 460], right);
                for previous in [None, Some(false), Some(true)] {
                    let labels = previous.map(|previous| {
                        combat_bar(
                            game,
                            panel,
                            crate::battle::CombatOdds {
                                turn: 3,
                                values: [68, 9, 23],
                                partial: false,
                                impact: Default::default(),
                                running: false,
                            },
                            previous,
                            &[],
                        )
                        .unwrap()
                    });
                    for n in [0, 1, 7] {
                        let strip = (
                            Marker {
                                title: "Hero".into(),
                                detail: String::new(),
                                accent: Accent::Neutral,
                            },
                            vec![icon(&art, "Minion", None, Accent::Neutral); n],
                        );
                        let specs = scene.place(
                            &ctx,
                            game,
                            panel,
                            labels.as_slice(),
                            Some(cursor),
                            Some(strip),
                        );
                        let popup = specs.last().unwrap();
                        assert!(popup.valid());
                        assert_eq!(popup.icons.len(), n);
                        let r = rect([popup.x, popup.y], [popup.width, popup.height]);
                        assert!(
                            (r.center().x + w as f32 / 2.).abs() <= 0.5,
                            "{w} × {h}, {n}: {r:?}"
                        );
                        assert!(!r.intersects(rect(panel.origin(), panel.size())));
                        assert!(r.height() < 300.);
                        if let Some(bar) = &labels {
                            assert_eq!(popup.y, bar.y + bar.height + 6);
                        } else {
                            assert!(popup.y < 27 + h / 50);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn opponent_popup_has_last_stats_in_slot_order_and_distinct_empty_states() {
        let art = Art::new(None);
        let board = OpponentBoard {
            undead_bonus: 0,
            player: 6,
            turn: 9,
            cards: (1..=7)
                .map(|slot| RecruitCard {
                    slot,
                    attack: Some(slot as i32),
                    health: (slot != 7).then_some(12),
                    ..Default::default()
                })
                .collect(),
        };
        let strip = |board| {
            opponent_strip(
                &art,
                OpponentPreview {
                    player: 6,
                    hero: Some("Hero"),
                    board,
                    ..Default::default()
                },
                |_| "Minion",
            )
        };
        for [w, h] in [[800, 600], [1366, 768], [1920, 1080], [3440, 1440]] {
            let area = rect([-w, 20], [w, h]);
            let blocked = [rect([-315, 30], [305, 320]), rect([-w / 2, 190], [130, 35])];
            let spec = opponent_popup(area, &blocked, strip(Some(&board))).unwrap();
            assert!(spec.valid());
            let slot = rect([spec.x, spec.y], [spec.width, spec.height]);
            assert!(area.contains_rect(slot) && blocked.iter().all(|b| !b.intersects(slot)));
            assert_eq!(spec.marker.title, "Hero\nХод 9");
            assert_eq!(spec.icons.len(), 7);
            assert_eq!(spec.icons[0].status, "1 / 12");
            assert_eq!(spec.icons[6].status, "7 / ?");
            assert_eq!(spec.icons[6].name, "Minion");
        }
        let unseen = opponent_popup(rect([0, 0], [1280, 720]), &[], strip(None)).unwrap();
        assert!(unseen.valid() && unseen.icons.is_empty());
        assert_eq!(unseen.marker.detail, "Стол ещё не видели");
        let empty = OpponentBoard {
            undead_bonus: 0,
            cards: vec![],
            player: 6,
            turn: 9,
        };
        assert_eq!(strip(Some(&empty)).0.detail, "Пустой стол");
    }

    #[test]
    fn scout_separates_combat_traits_and_actual_golden_cards() {
        use crate::recruit::CombatTraits;
        let art = Art::new(None);
        let board = OpponentBoard {
            player: 1,
            turn: 10,
            undead_bonus: 0,
            cards: [
                "BG26_817",
                "BG37_318",
                "BG37_318",
                "BG36_640_G",
                "TB_BaconUps_093",
                "BG32_236",
                "BG26_ICC_901",
            ]
            .into_iter()
            .enumerate()
            .map(|(i, id)| RecruitCard {
                card_id: Some(id.into()),
                slot: i as u32 + 1,
                attack: Some(237),
                health: Some(207),
                triple_id: (i == 1 || i == 2).then_some(123),
                combat: CombatTraits {
                    divine_shield: matches!(i, 0 | 3),
                    taunt: i == 3,
                    venomous: i == 4,
                    poisonous: i == 4,
                    ..Default::default()
                },
                ..Default::default()
            })
            .collect(),
        };
        let strip = opponent_strip(
            &art,
            OpponentPreview {
                board: Some(&board),
                ..Default::default()
            },
            |_| "Creature",
        );
        let icons = &strip.1;
        assert_eq!(icons[0].effects, ["Удар по соседям", "Божественный щит"]);
        assert!(
            icons[1..3]
                .iter()
                .all(|i| i.finish.is_none() && i.effects.is_empty())
        );
        assert_eq!(icons[3].status, "237 / 207");
        assert_eq!(icons[3].effects, ["Божественный щит", "Провокация"]);
        assert_eq!(icons[3].finish, Some("Триплет"));
        assert_eq!(icons[4].finish, Some("Триплет"));
        assert_eq!(icons[4].effects, ["Ядовитость"]);
        assert_eq!(icons[5].finish, Some("Золотая"));
        assert_eq!(icons[6].finish, None);
        for (w, h) in [(800, 600), (1280, 720), (1920, 1080), (3440, 1440)] {
            let area = rect([-w, 0], [w, h]);
            let blocked = [rect([-335, 12], [330, 420]), rect([-w + 38, 115], [8, 8])];
            let popup = opponent_popup(area, &blocked, strip.clone()).unwrap();
            assert!(popup.valid());
            assert_eq!(popup.kind, Kind::Scout);
            assert!(popup.hovered([popup.x + 18, popup.y + 40]).is_none());
        }
    }
    #[test]
    fn placements_fit_negative_origin_and_avoid_other_windows() {
        for [w, h] in [[800, 600], [1366, 768], [1920, 1080], [3840, 2160]] {
            let game = rect([-w, 0], [w, h]);
            let mut blocked = vec![rect([-310, 10], [300, 400]), rect([-w / 2, 190], [160, 36])];
            for (i, anchor) in ANCHORS.into_iter().enumerate() {
                let r = free_position(
                    game,
                    &blocked,
                    anchor,
                    [
                        (w / 5).clamp(248, 344),
                        if matches!(i, 0 | 3) { 92 } else { 48 },
                    ],
                )
                .unwrap();
                assert!(game.contains_rect(r));
                assert!(blocked.iter().all(|b| !r.intersects(*b)));
                blocked.push(r);
            }
            assert!(free_position(game, &[game], ANCHORS[0], [248, 92]).is_none());
        }
    }
    #[test]
    fn staged_windows_show_progress_or_enemy_and_clear_on_empty_data() {
        use crate::planner::{Piece, Progress};
        let art = Art::new(None);
        let layout = Layout::default();
        let empty = Plan::default();
        let plan = Plan {
            pinned: Some(Progress {
                held_behind_substitute: 0,
                title: "Pirates".into(),
                pieces: [State::Board, State::Shop(2), State::Missing]
                    .into_iter()
                    .map(|state| Piece {
                        name: "Test Card".into(),
                        state,
                        id: None,
                    })
                    .collect(),
            }),
            ..Default::default()
        };
        let mut scene = Scene {
            layout: &layout,
            plan: &plan,
            enemy: None,
            art: &art,
            preview: false,
        };
        let (marker, icons) = scene.content(0).unwrap();
        assert_eq!(marker.title, "Ядро 1/3  ·  Пираты");
        assert!(marker.detail.contains("№2"));
        assert_eq!(icons.len(), 3);
        assert_eq!(icons[0].status, "На столе");
        assert_eq!(icons[1].status, "Лавка №2");
        assert_eq!(icons[2].status, "Ищем");
        assert!(
            icons
                .iter()
                .all(|i| i.initials == "TC" && i.bitmap.is_none())
        );
        assert!(scene.content(3).is_none());
        scene.plan = &empty;
        assert!((0..4).all(|i| scene.content(i).is_none()));
        let enemy = OpponentBoard {
            undead_bonus: 0,
            player: 2,
            turn: 7,
            cards: vec![crate::recruit::RecruitCard {
                slot: 1,
                ..Default::default()
            }],
        };
        scene.enemy = Some((&enemy, 2));
        assert_eq!(scene.content(3).unwrap().1[0].initials, "1");
        assert!(scene.content(0).is_none());
    }
    #[test]
    fn shop_hover_keeps_the_pin_and_respects_hidden_widgets() {
        let mut layout = Layout::default();
        for minimal in [false, true] {
            let inspecting = layout.for_play(minimal, true, false);
            assert!(inspecting.build_enabled() && inspecting.opponent_enabled());
            assert!(!inspecting.direction_enabled() && !inspecting.position_enabled());
            assert!(!layout.for_play(minimal, true, true).build_enabled());
        }
        assert!(layout.direction_enabled() && layout.position_enabled());
        layout.enabled[0] = false;
        assert!(!layout.for_play(false, true, false).build_enabled());
    }

    #[test]
    fn pinned_ribbon_survives_real_field_exclusions_and_zooms_from_names() {
        use crate::planner::{Piece, Progress};
        let ctx = egui::Context::default();
        let art = Art::new(None);
        for [w, h] in [
            [1200, 675],
            [1200, 800],
            [1280, 720],
            [1366, 768],
            [1920, 1080],
            [2560, 1440],
            [3440, 1440],
        ] {
            let game = ClientBounds::for_test([-w, 32], [w, h]);
            for n in [4, 5, 7] {
                let plan = Plan {
                    pinned: Some(Progress {
                        held_behind_substitute: 0,
                        title: "Undead - APM".into(),
                        pieces: (0..n)
                            .map(|i| Piece {
                                name: format!("Piece {i}"),
                                id: None,
                                state: State::Missing,
                            })
                            .collect(),
                    }),
                    ..Default::default()
                };
                for scale in [90, 100, 125] {
                    let mut layout = Layout::default();
                    layout.widths[0] = scale;
                    let scene = Scene {
                        layout: &layout,
                        plan: &plan,
                        art: &art,
                        enemy: None,
                        preview: false,
                    };
                    let panel = game.place_hud([16, 16], [332, h / 2], true);
                    let place = |cursor| scene.place(&ctx, game, panel, &[], cursor, None);
                    let specs = place(None);
                    assert!(!specs.is_empty(), "{w} x {h}, {n} cards at {scale}%");
                    let pin = &specs[0];
                    assert!(matches!(pin.kind, Kind::Pinned { .. }) && pin.valid());
                    let last = pin.ribbon_tile(n - 1);
                    for y in [last.top + 4, last.bottom - 6] {
                        let cursor = [pin.x + (last.left + last.right) / 2, pin.y + y];
                        assert!(game.leaderboard_place(cursor).is_none());
                        let hovered = place(Some(cursor));
                        assert!(hovered.iter().all(MarkerSpec::valid));
                        assert!(hovered[0].icons[n - 1].highlighted);
                        let zoom = hovered.iter().find(|s| s.kind == Kind::Zoom).unwrap();
                        assert_eq!(zoom.marker.title, pin.icons[n - 1].name);
                        assert!(zoom.width > last.right - last.left);
                    }
                }
            }
        }
    }

    #[test]
    fn pinned_tiles_match_cursor_and_zoom_stays_clear_of_other_windows() {
        let art = Art::new(None);
        for [w, h] in [
            [680, 420],
            [800, 600],
            [1366, 768],
            [1920, 1080],
            [3840, 2160],
        ] {
            for n in 1..=7 {
                let area = rect([-w, -20], [w, h]);
                let [width, height] = pin_size([w, h], n);
                let pin = MarkerSpec {
                    kind: Kind::Pinned {
                        filled: 1,
                        total: n,
                    },
                    x: -width,
                    y: -20,
                    width,
                    height,
                    icons: (0..n)
                        .map(|i| icon(&art, &i.to_string(), None, Accent::Fit))
                        .collect(),
                    marker: Marker {
                        title: "Test".into(),
                        detail: String::new(),
                        accent: Accent::Fit,
                    },
                };
                assert!(pin.valid());
                let panel = rect([-w, h - 180], [w / 3, 160]);
                let blocked = [rect([pin.x, pin.y], [width, height]), panel];
                assert!(pin.hovered([pin.x + 10, pin.y + 15]).is_none());
                assert!(pin.hovered([pin.x + 7, pin.y + 40]).is_none());
                assert!(pin.hovered([pin.x + 10, pin.y + height]).is_none());
                for (i, card) in pin.icons.iter().enumerate() {
                    let x = pin.x + 7 + (width - 14) * (2 * i as i32 + 1) / (2 * n as i32);
                    let cursor = [x, pin.y + 60];
                    assert_eq!(pin.hovered(cursor), Some(card));
                    assert_eq!(pin.hovered([x, pin.y + height - 40]), Some(card));
                    assert!(pin.hovered([x, pin.y + height - 10]).is_none());
                    let (zoom, _) = zoom_at(&art, area, &blocked, &pin, i).unwrap();
                    assert!(zoom.valid() && zoom.kind == Kind::Zoom);
                    assert_eq!(&zoom.icons[0], card);
                    let r = rect([zoom.x, zoom.y], [zoom.width, zoom.height]);
                    assert!(area.contains_rect(r));
                    assert!(blocked.iter().all(|b| !b.intersects(r)));
                    assert!(zoom_at(&art, area, &[area], &pin, i).is_none());
                    assert!(zoom.hovered([zoom.x + 20, zoom.y + 55]).is_none());
                }
            }
        }
    }

    #[test]
    fn large_cores_keep_shop_and_missing_cards_visible() {
        use crate::planner::{Piece, Progress};
        let plan = Plan {
            pinned: Some(Progress {
                held_behind_substitute: 0,
                title: "Test".into(),
                pieces: (0..9)
                    .map(|i| Piece {
                        name: i.to_string(),
                        id: None,
                        state: match i {
                            7 => State::Missing,
                            8 => State::Shop(4),
                            _ => State::Board,
                        },
                    })
                    .collect(),
            }),
            ..Default::default()
        };
        let scene = Scene {
            plan: &plan,
            layout: &Layout::default(),
            art: &Art::new(None),
            enemy: None,
            preview: false,
        };
        let (marker, icons) = scene.content(0).unwrap();
        assert_eq!(icons.len(), 7);
        assert!(marker.title.starts_with("+2"));
        assert_eq!(icons[0].status, "Лавка №4");
        assert_eq!(icons[1].status, "Ищем");
    }

    #[test]
    fn layout_round_trip_and_bad_offsets() {
        let mut l = Layout::default();
        l.anchors[1] = [f32::NAN, 1.5];
        l.enabled[2] = false;
        l.normalize();
        assert_eq!(l.anchors[1], [ANCHORS[1][0], 1.]);
        let json = serde_json::to_string(&l).unwrap();
        assert_eq!(l, serde_json::from_str(&json).unwrap());
        l.reset();
        assert_eq!(l.anchors, ANCHORS);
        assert!(!l.enabled[2]);
        assert_ne!(piece_color(State::Board), piece_color(State::Shop(1)));
        assert_ne!(piece_color(State::Missing), piece_color(State::Shop(1)));
    }
}
