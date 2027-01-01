//! Small vector ornaments in points. All motifs fit inside existing HUD allocations.
use super::{BACKGROUND, MUTED, TEXT, tint};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

pub(crate) const INK: Color32 = Color32::from_rgb(14, 18, 33);
pub(crate) const INDIGO: Color32 = Color32::from_rgb(34, 41, 65);
pub(crate) const BRASS: Color32 = Color32::from_rgb(196, 148, 81);
pub(crate) const LIGHT: Color32 = Color32::from_rgb(255, 220, 143);
const PEARL: Color32 = Color32::from_rgb(183, 196, 223);

pub(super) fn gem(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let pts = [
        c - vec2(0., r),
        c + vec2(r * 0.78, 0.),
        c + vec2(0., r),
        c - vec2(r * 0.78, 0.),
    ];
    p.add(Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
    if r >= 3. {
        p.add(Shape::convex_polygon(
            vec![pts[3], pts[0], c],
            tint(color, Color32::WHITE, 60),
            Stroke::NONE,
        ));
        p.add(Shape::convex_polygon(
            vec![pts[1], pts[2], pts[3]],
            tint(color, INK, 35),
            Stroke::NONE,
        ));
    }
}

// Inset outlines keep the corners within the click-through window.
pub(super) fn filigree(p: &Painter, r: Rect, opacity: u8) {
    let edge = BRASS.gamma_multiply((opacity as f32 / 100.).clamp(0.42, 1.));
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let pt = |u: f32, v: f32| {
                pos2(
                    r.center().x + x * (r.width() / 2. - u),
                    r.center().y + y * (r.height() / 2. - v),
                )
            };
            p.add(Shape::line(
                vec![pt(3., 30.), pt(3., 14.), pt(14., 3.), pt(33., 3.)],
                Stroke::new(1_f32, edge),
            ));
            gem(p, pt(7., 7.), 2.8, LIGHT);
        }
    }
    for y in [r.top() + 4.5, r.bottom() - 4.5] {
        let c = pos2(r.center().x, y);
        for dir in [-1., 1.] {
            p.line_segment(
                [c + vec2(dir * 6., 0.), c + vec2(dir * 30., 0.)],
                Stroke::new(0.8_f32, edge),
            );
            gem(p, c + vec2(dir * 35., 0.), 1.6, edge);
        }
        gem(p, c, 4., LIGHT);
    }
}

pub(super) fn wash(p: &Painter, r: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    for (v, c) in [
        (r.left_top(), left),
        (r.right_top(), right),
        (r.right_bottom(), right),
        (r.left_bottom(), left),
    ] {
        mesh.colored_vertex(v, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Swords,
    Cards,
    Route,
    Coins,
    Glass,
    Tavern,
    Coin,
    Heart,
}

pub(super) fn glyph(p: &Painter, glyph: Glyph, c: Pos2, radius: f32, color: Color32) {
    let k = radius / 10.;
    let pt = |x: f32, y: f32| c + vec2(x * k, y * k);
    let path = |xy: &[(f32, f32)]| xy.iter().map(|&(x, y)| pt(x, y)).collect::<Vec<_>>();
    let line = |xy: &[(f32, f32)], w: f32, col| {
        p.add(Shape::line(path(xy), Stroke::new((k * w).max(0.85), col)));
    };
    let poly = |xy: &[(f32, f32)], col| {
        p.add(Shape::convex_polygon(path(xy), col, Stroke::NONE));
    };
    let shadow = tint(INK, color, 44);
    let hi = tint(color, Color32::WHITE, 45);
    let coin = |x: f32, y: f32, r: f32| {
        p.circle_filled(pt(x, y), r * k, shadow);
        p.circle_stroke(pt(x, y), r * k, Stroke::new((1.65 * k).max(0.9), color));
        gem(p, pt(x, y), r * 0.68 * k, hi);
    };
    match glyph {
        Glyph::Swords => {
            for s in [-1., 1.] {
                poly(
                    &[
                        (-5. * s, 3.),
                        (5. * s, -8.),
                        (9. * s, -9.),
                        (8. * s, -5.),
                        (-3. * s, 5.),
                    ],
                    color,
                );
                line(&[(-3. * s, 3.), (8. * s, -8.)], 0.85, hi);
                line(&[(-4. * s, 4.), (-8. * s, 8.)], 2.3, shadow);
                line(&[(-8. * s, 1.), (-s, 8.)], 2., hi);
                p.circle_filled(pt(-8. * s, 8.), 1.6 * k, color);
            }
        }
        Glyph::Cards => {
            line(
                &[(-7., 5.), (-10., -6.), (-5., -8.), (-4., -4.)],
                1.7,
                color,
            );
            line(&[(7., 5.), (10., -6.), (5., -8.), (4., -4.)], 1.7, color);
            let card = Rect::from_center_size(pt(0., 1.), vec2(10., 15.) * k);
            p.rect_filled(card, 2, shadow);
            p.rect_stroke(card, 2, Stroke::new(1.4 * k, hi), egui::StrokeKind::Inside);
            gem(p, pt(0., 1.), 3.6 * k, color);
        }
        Glyph::Route => {
            line(
                &[
                    (-6., 7.),
                    (3., 7.),
                    (6., 5.),
                    (6., 2.),
                    (4., 0.),
                    (-4., 0.),
                    (-6., -2.),
                    (-6., -5.),
                    (-3., -7.),
                    (3., -7.),
                ],
                1.8,
                color,
            );
            p.circle(pt(-6., 7.), 2.4 * k, INK, Stroke::new(1.8 * k, hi));
            gem(p, pt(6., -7.), 4. * k, hi);
        }
        Glyph::Coins => {
            for y in [6., 2., -2.] {
                p.add(Shape::ellipse_filled(
                    pt(-3., y),
                    vec2(6.5, 2.8) * k,
                    shadow,
                ));
                p.add(Shape::ellipse_stroke(
                    pt(-3., y),
                    vec2(6.5, 2.8) * k,
                    Stroke::new(1.4 * k, color),
                ));
            }
            coin(4., -3., 5.5);
        }
        Glyph::Glass => {
            line(&[(-7., -9.), (7., -9.)], 2.4, hi);
            line(&[(-7., 9.), (7., 9.)], 2.4, hi);
            for s in [-1., 1.] {
                line(
                    &[
                        (s * 5.5, -8.),
                        (s * 5.5, -5.),
                        (s, 0.),
                        (s * 5.5, 5.),
                        (s * 5.5, 8.),
                    ],
                    1.6,
                    color,
                );
            }
            poly(&[(-3., -5.), (3., -5.), (0., -1.)], color);
            poly(&[(-4., 7.), (0., 3.), (4., 7.)], color);
        }
        Glyph::Tavern => {
            poly(&[(-9., -2.), (-5., -8.), (5., -8.), (9., -2.)], color);
            for i in [-1., 0., 1.] {
                p.circle_filled(pt(i * 6., -2.), 2.9 * k, if i == 0. { hi } else { color });
            }
            line(&[(-6., 2.), (-6., 8.), (6., 8.), (6., 2.)], 2., color);
            poly(&[(-2., 8.), (-2., 3.), (2., 3.), (2., 8.)], hi);
        }
        Glyph::Coin => coin(0., 0., 8.3),
        Glyph::Heart => {
            for d in [-1., 1.] {
                p.circle_filled(pt(4.2 * d, -3.), 5. * k, color);
            }
            poly(&[(-8.2, 0.), (8.2, 0.), (0., 9.)], color);
            poly(&[(8.2, 0.), (0., 9.), (0., 4.)], tint(color, INK, 22));
            line(&[(-6., -3.), (-5., -5.), (-3., -5.)], 1.6, hi);
        }
    }
}

pub(super) fn tab_label(
    p: &Painter,
    name: &str,
    scale: f32,
    width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut font = super::semibold((14. * scale).max(11.));
    let room = width - 4. * scale;
    loop {
        let label = p.layout_no_wrap(name.into(), font.clone(), color);
        if label.size().x <= room || font.size <= 9. {
            return label;
        }
        font.size -= 0.5;
    }
}

pub(super) fn tab(
    p: &Painter,
    r: Rect,
    index: usize,
    key: usize,
    name: &str,
    states: (bool, bool),
    scale: f32,
) {
    let (selected, hover) = states;
    let accent = if selected {
        LIGHT
    } else if hover {
        TEXT
    } else {
        PEARL
    };
    let at = |x: f32, y: f32| pos2(r.center().x + x * scale, r.top() + y * scale);
    if selected || hover {
        let b = r.shrink(2. * scale);
        let cut = vec2(7. * scale, 0.);
        let rise = vec2(0., 7. * scale);
        let corners = vec![
            b.left_top() + cut,
            b.right_top() - cut,
            b.right_top() + rise,
            b.right_bottom() - rise,
            b.right_bottom() - cut,
            b.left_bottom() + cut,
            b.left_bottom() - rise,
            b.left_top() + rise,
        ];
        p.add(Shape::convex_polygon(
            corners,
            if selected {
                Color32::from_rgb(59, 45, 36)
            } else {
                INDIGO
            },
            Stroke::new(
                1_f32,
                if selected {
                    BRASS
                } else {
                    tint(INDIGO, PEARL, 25)
                },
            ),
        ));
        if selected {
            p.line_segment([at(-14., 3.), at(14., 3.)], Stroke::new(1.6_f32, LIGHT));
            gem(p, at(0., r.height() / scale - 2.), 3.6 * scale, LIGHT);
        }
    }
    let glyph_center = at(-8., 20.);
    glyph(
        p,
        [Glyph::Swords, Glyph::Cards, Glyph::Route, Glyph::Coins][index],
        glyph_center,
        11. * scale,
        accent,
    );
    let n = at(13., 20.);
    p.circle(
        n,
        8.3 * scale,
        if selected { LIGHT } else { INDIGO },
        Stroke::new(
            0.9_f32,
            if selected {
                BRASS
            } else {
                tint(INDIGO, MUTED, 25)
            },
        ),
    );
    p.text(
        n,
        egui::Align2::CENTER_CENTER,
        key,
        super::semibold((11.5 * scale).max(8.)),
        if selected { BACKGROUND } else { TEXT },
    );
    let label = tab_label(p, name, scale, r.width(), accent);
    p.galley(at(0., 43.) - label.size() / 2., label, accent);
}
