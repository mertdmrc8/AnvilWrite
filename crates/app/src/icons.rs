//! Linear / SF Hairline Precision vektörel Şerit, Üst Bar ve Menü simge motoru (1.35px–1.45px optik çizgi, sıfır emoji!).

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Save,
    Undo,
    Redo,
    NewDoc,
    OpenFolder,
    SaveAs,
    Print,
    Update,
    Settings,
    Theme,
    Paste,
    Cut,
    Copy,
    FormatPainter,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignJustify,
    BulletList,
    NumberList,
    IndentInc,
    IndentDec,
    LineSpacing,
    Search,
    Replace,
    PageBreak,
    HorizontalRule,
    HeaderFooter,
    Hyperlink,
    Calendar,
    WordCount,
    Ruler,
    NavPane,
    Margins,
    Orientation,
    PageSize,
    ClearFormat,
    Pilcrow,
    Table,
    Image,
    Symbol,
    Template,
    DropCap,
}

/// Küçük keskin aşağı ok (`chevron`) — 1.38px optik saç kılı çizgi.
pub fn paint_chevron_down(painter: &Painter, center: Pos2, color: Color32) {
    let c = Pos2::new(center.x.round(), center.y.round());
    let s = Stroke::new(1.38_f32, color);
    painter.line_segment(
        [Pos2::new(c.x - 3.2, c.y - 1.4), Pos2::new(c.x, c.y + 1.8)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x, c.y + 1.8), Pos2::new(c.x + 3.2, c.y - 1.4)],
        s,
    );
}

/// Sol yön oku (`chevron-left`).
pub fn paint_chevron_left(painter: &Painter, center: Pos2, color: Color32) {
    let c = Pos2::new(center.x.round(), center.y.round());
    let s = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [Pos2::new(c.x + 1.8, c.y - 3.5), Pos2::new(c.x - 1.8, c.y)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x - 1.8, c.y), Pos2::new(c.x + 1.8, c.y + 3.5)],
        s,
    );
}

/// Sağ yön oku (`chevron-right`).
pub fn paint_chevron_right(painter: &Painter, center: Pos2, color: Color32) {
    let c = Pos2::new(center.x.round(), center.y.round());
    let s = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [Pos2::new(c.x - 1.8, c.y - 3.5), Pos2::new(c.x + 1.8, c.y)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x + 1.8, c.y), Pos2::new(c.x - 1.8, c.y + 3.5)],
        s,
    );
}

/// Kapatma çarpısı (`close-x`).
pub fn paint_close_x(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let c = Pos2::new(center.x.round(), center.y.round());
    let s = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [Pos2::new(c.x - radius, c.y - radius), Pos2::new(c.x + radius, c.y + radius)],
        s,
    );
    painter.line_segment(
        [Pos2::new(c.x + radius, c.y - radius), Pos2::new(c.x - radius, c.y + radius)],
        s,
    );
}

/// Onay işareti (`checkmark`).
pub fn paint_checkmark(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.45_f32, color);
    let r = size * 0.5;
    let p0 = Pos2::new(center.x - r * 0.82, center.y + r * 0.05);
    let p1 = Pos2::new(center.x - r * 0.18, center.y + r * 0.72);
    let p2 = Pos2::new(center.x + r * 0.88, center.y - r * 0.66);
    painter.line_segment([p0, p1], s);
    painter.line_segment([p1, p2], s);
}

/// Stil düzenleme kalemi (`edit-pencil`).
pub fn paint_edit_pencil(painter: &Painter, center: Pos2, size: f32, color: Color32, accent: Color32) {
    let r = size * 0.44;
    let tip = Pos2::new(center.x - r, center.y + r);
    let tail = Pos2::new(center.x + r, center.y - r);
    painter.line_segment([tip, tail], Stroke::new(1.45_f32, color));
    painter.line_segment(
        [
            Pos2::new(center.x + r * 0.36, center.y - r * 0.94),
            Pos2::new(center.x + r * 0.94, center.y - r * 0.36),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.line_segment(
        [
            Pos2::new(center.x - r, center.y + r),
            Pos2::new(center.x + r * 0.9, center.y + r),
        ],
        Stroke::new(1.35_f32, accent),
    );
}

/// Yatay Ayna (`flip-horizontal`) vektör simgesi — eksen + iki karşılıklı üçgen.
pub fn paint_flip_horizontal(painter: &Painter, rect: Rect, color: Color32, accent: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    painter.line_segment(
        [Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)],
        Stroke::new(1.35_f32, accent),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 2.2, c.y - r * 0.72),
            Pos2::new(c.x - r * 1.05, c.y + r * 0.68),
            Pos2::new(c.x - 2.2, c.y + r * 0.68),
        ],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::closed_line(
        vec![
            Pos2::new(c.x + 2.2, c.y - r * 0.72),
            Pos2::new(c.x + r * 1.05, c.y + r * 0.68),
            Pos2::new(c.x + 2.2, c.y + r * 0.68),
        ],
        Stroke::new(1.35_f32, color),
    ));
}

/// Dikey Ayna (`flip-vertical`) vektör simgesi — yatay eksen + iki karşılıklı üçgen.
pub fn paint_flip_vertical(painter: &Painter, rect: Rect, color: Color32, accent: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    painter.line_segment(
        [Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)],
        Stroke::new(1.35_f32, accent),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - r * 0.72, c.y - 2.2),
            Pos2::new(c.x + r * 0.68, c.y - r * 1.05),
            Pos2::new(c.x + r * 0.68, c.y - 2.2),
        ],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::closed_line(
        vec![
            Pos2::new(c.x - r * 0.72, c.y + 2.2),
            Pos2::new(c.x + r * 0.68, c.y + r * 1.05),
            Pos2::new(c.x + r * 0.68, c.y + 2.2),
        ],
        Stroke::new(1.35_f32, color),
    ));
}

/// 90° Sağa / Sola Döndür (`rotate-cw` / `rotate-ccw`) vektör simgesi.
pub fn paint_rotate_90(painter: &Painter, rect: Rect, clockwise: bool, color: Color32, accent: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    let segs = 12usize;
    let (a0, a1) = if clockwise {
        (-2.2_f32, 1.5_f32)
    } else {
        (-0.95_f32, -4.65_f32)
    };
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = a0 + (a1 - a0) * t;
        pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.4_f32, color)));
    if let Some(&end) = pts.last() {
        let dir = if clockwise { 1.0_f32 } else { -1.0_f32 };
        let t_vec = Vec2::new(-a1.sin() * dir, a1.cos() * dir);
        let n_vec = Vec2::new(a1.cos(), a1.sin());
        painter.line_segment(
            [end, end - t_vec * 3.4 + n_vec * 2.2],
            Stroke::new(1.4_f32, accent),
        );
        painter.line_segment(
            [end, end - t_vec * 3.4 - n_vec * 2.2],
            Stroke::new(1.4_f32, accent),
        );
    }
}

/// Birleşik Linear / SF Hairline Precision vektör simge çizici (`1.35px–1.45px` optik çizgi kalınlığı).
pub fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32, accent: Color32) {
    let c = Pos2::new(rect.center().x.round(), rect.center().y.round());
    let s = rect.width().min(rect.height());
    let u = s / 16.0;
    // Optik 1.35px – 1.45px saç kılı çizgi standardı (küçük/büyük tüm boyutlarda tutarlı incelik)
    let sw = (1.35 + (u - 1.0).clamp(0.0, 0.6) * 0.16).clamp(1.35, 1.45);
    let stroke = Stroke::new(sw, color);
    let accent_stroke = Stroke::new((sw + 0.04).clamp(1.38, 1.45), accent);
    let r2 = CornerRadius::same((2.0 * u).round().clamp(1.5, 3.0) as u8);
    let r1 = CornerRadius::same((1.2 * u).round().clamp(1.0, 2.0) as u8);

    match kind {
        IconKind::Save => {
            let box_r = Rect::from_center_size(c, Vec2::splat(11.8 * u));
            painter.rect_stroke(box_r, r2, stroke, egui::StrokeKind::Inside);
            let top = Rect::from_min_size(
                Pos2::new(box_r.min.x + 2.4 * u, box_r.min.y),
                Vec2::new(6.4 * u, 3.8 * u),
            );
            painter.rect_stroke(top, r1, stroke, egui::StrokeKind::Inside);
            let bot = Rect::from_min_size(
                Pos2::new(box_r.min.x + 2.4 * u, box_r.max.y - 4.4 * u),
                Vec2::new(7.0 * u, 4.4 * u),
            );
            painter.rect_stroke(bot, r1, accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::Undo => {
            let y = c.y - 1.6 * u;
            let pts = vec![
                Pos2::new(c.x - 4.8 * u, y),
                Pos2::new(c.x + 2.2 * u, y),
                Pos2::new(c.x + 4.4 * u, y + 1.0 * u),
                Pos2::new(c.x + 5.0 * u, y + 3.0 * u),
                Pos2::new(c.x + 4.2 * u, y + 4.8 * u),
                Pos2::new(c.x + 1.6 * u, y + 5.5 * u),
                Pos2::new(c.x - 1.0 * u, y + 5.5 * u),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [Pos2::new(c.x - 4.8 * u, y), Pos2::new(c.x - 2.1 * u, y - 2.7 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.8 * u, y), Pos2::new(c.x - 2.1 * u, y + 2.7 * u)],
                stroke,
            );
        }
        IconKind::Redo => {
            let y = c.y - 1.6 * u;
            let pts = vec![
                Pos2::new(c.x + 4.8 * u, y),
                Pos2::new(c.x - 2.2 * u, y),
                Pos2::new(c.x - 4.4 * u, y + 1.0 * u),
                Pos2::new(c.x - 5.0 * u, y + 3.0 * u),
                Pos2::new(c.x - 4.2 * u, y + 4.8 * u),
                Pos2::new(c.x - 1.6 * u, y + 5.5 * u),
                Pos2::new(c.x + 1.0 * u, y + 5.5 * u),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [Pos2::new(c.x + 4.8 * u, y), Pos2::new(c.x + 2.1 * u, y - 2.7 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 4.8 * u, y), Pos2::new(c.x + 2.1 * u, y + 2.7 * u)],
                stroke,
            );
        }
        IconKind::NewDoc => {
            let r = Rect::from_center_size(c, Vec2::new(10.6 * u, 13.0 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 2.8 * u), Pos2::new(c.x, c.y + 2.8 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.8 * u, c.y), Pos2::new(c.x + 2.8 * u, c.y)],
                accent_stroke,
            );
        }
        IconKind::OpenFolder => {
            let r = Rect::from_center_size(
                Pos2::new(c.x, c.y + 1.1 * u),
                Vec2::new(12.4 * u, 8.8 * u),
            );
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            let tab = Rect::from_min_size(
                Pos2::new(r.min.x, r.min.y - 2.3 * u),
                Vec2::new(5.4 * u, 2.7 * u),
            );
            painter.rect_stroke(tab, r1, stroke, egui::StrokeKind::Inside);
        }
        IconKind::SaveAs => {
            let box_r = Rect::from_center_size(c, Vec2::splat(11.4 * u));
            painter.rect_stroke(box_r, r2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.2 * u, c.y + 2.8 * u),
                    Pos2::new(c.x + 4.2 * u, c.y - 2.6 * u),
                ],
                accent_stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 1.4 * u, c.y - 2.6 * u),
                    Pos2::new(c.x + 4.2 * u, c.y - 2.6 * u),
                ],
                accent_stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 4.2 * u, c.y - 2.6 * u),
                    Pos2::new(c.x + 4.2 * u, c.y + 0.2 * u),
                ],
                accent_stroke,
            );
        }
        IconKind::Print => {
            let body = Rect::from_center_size(c, Vec2::new(12.4 * u, 6.2 * u));
            painter.rect_stroke(body, r2, stroke, egui::StrokeKind::Inside);
            let top = Rect::from_center_size(
                Pos2::new(c.x, c.y - 4.4 * u),
                Vec2::new(7.8 * u, 3.2 * u),
            );
            painter.rect_stroke(top, r1, stroke, egui::StrokeKind::Inside);
            let paper = Rect::from_center_size(
                Pos2::new(c.x, c.y + 4.4 * u),
                Vec2::new(7.8 * u, 3.8 * u),
            );
            painter.rect_stroke(paper, r1, accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::Update => {
            painter.circle_stroke(c, 5.2 * u, stroke);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 2.8 * u), Pos2::new(c.x, c.y + 2.6 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.4 * u, c.y + 0.4 * u), Pos2::new(c.x, c.y + 2.8 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.4 * u, c.y + 0.4 * u), Pos2::new(c.x, c.y + 2.8 * u)],
                accent_stroke,
            );
        }
        IconKind::Settings => {
            painter.circle_stroke(c, 4.3 * u, stroke);
            painter.circle_stroke(c, 1.7 * u, stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = Pos2::new(c.x + a.cos() * 4.3 * u, c.y + a.sin() * 4.3 * u);
                let p2 = Pos2::new(c.x + a.cos() * 6.0 * u, c.y + a.sin() * 6.0 * u);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Theme => {
            painter.circle_stroke(c, 5.2 * u, stroke);
            let half = Rect::from_min_max(
                Pos2::new(c.x, c.y - 4.4 * u),
                Pos2::new(c.x + 4.4 * u, c.y + 4.4 * u),
            );
            painter.rect_filled(
                half,
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: (4.4 * u).round() as u8,
                    se: (4.4 * u).round() as u8,
                },
                accent,
            );
        }
        IconKind::Paste => {
            let board = Rect::from_center_size(
                Pos2::new(c.x, c.y + 0.9 * u),
                Vec2::new(10.4 * u, 11.4 * u),
            );
            painter.rect_stroke(board, r2, stroke, egui::StrokeKind::Inside);
            let clip = Rect::from_center_size(
                Pos2::new(c.x, board.min.y),
                Vec2::new(4.8 * u, 2.4 * u),
            );
            painter.rect_stroke(clip, r1, accent_stroke, egui::StrokeKind::Inside);
            for i in 0..3 {
                let y = c.y - 1.4 * u + i as f32 * 2.5 * u;
                let x_end = if i == 2 { c.x + 1.6 * u } else { c.x + 3.0 * u };
                painter.line_segment([Pos2::new(c.x - 3.0 * u, y), Pos2::new(x_end, y)], stroke);
            }
        }
        IconKind::Cut => {
            painter.circle_stroke(Pos2::new(c.x - 3.3 * u, c.y + 3.4 * u), 2.0 * u, stroke);
            painter.circle_stroke(Pos2::new(c.x + 3.3 * u, c.y + 3.4 * u), 2.0 * u, stroke);
            painter.line_segment(
                [Pos2::new(c.x - 2.0 * u, c.y + 1.7 * u), Pos2::new(c.x + 3.2 * u, c.y - 4.8 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.0 * u, c.y + 1.7 * u), Pos2::new(c.x - 3.2 * u, c.y - 4.8 * u)],
                stroke,
            );
        }
        IconKind::Copy => {
            let r1_box = Rect::from_center_size(
                Pos2::new(c.x - 1.6 * u, c.y - 1.6 * u),
                Vec2::new(7.8 * u, 9.2 * u),
            );
            let r2_box = Rect::from_center_size(
                Pos2::new(c.x + 1.8 * u, c.y + 1.8 * u),
                Vec2::new(7.8 * u, 9.2 * u),
            );
            painter.rect_stroke(r1_box, r1, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r2_box, r1, stroke, egui::StrokeKind::Inside);
        }
        IconKind::FormatPainter => {
            let head = Rect::from_center_size(
                Pos2::new(c.x, c.y - 3.0 * u),
                Vec2::new(9.2 * u, 4.0 * u),
            );
            painter.rect_stroke(head, r1, accent_stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 0.9 * u), Pos2::new(c.x, c.y + 5.2 * u)],
                stroke,
            );
        }
        IconKind::AlignLeft | IconKind::AlignCenter | IconKind::AlignRight | IconKind::AlignJustify => {
            let lens = match kind {
                IconKind::AlignJustify => [11.0, 11.0, 11.0, 11.0],
                _ => [11.0, 7.2, 11.0, 8.2],
            };
            for (i, len) in lens.iter().enumerate() {
                let y = (c.y - 4.2 * u + i as f32 * 2.8 * u).round();
                let w = *len * u;
                let (x0, x1) = match kind {
                    IconKind::AlignLeft | IconKind::AlignJustify => (c.x - 5.5 * u, c.x - 5.5 * u + w),
                    IconKind::AlignCenter => (c.x - w * 0.5, c.x + w * 0.5),
                    IconKind::AlignRight => (c.x + 5.5 * u - w, c.x + 5.5 * u),
                    _ => unreachable!(),
                };
                painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], stroke);
            }
        }
        IconKind::BulletList => {
            for i in 0..3 {
                let y = (c.y - 3.6 * u + i as f32 * 3.6 * u).round();
                painter.circle_filled(Pos2::new(c.x - 4.6 * u, y), (1.15 * u).clamp(1.1, 1.8), accent);
                painter.line_segment(
                    [Pos2::new(c.x - 1.6 * u, y), Pos2::new(c.x + 5.4 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::NumberList => {
            for i in 0..3 {
                let y = (c.y - 3.6 * u + i as f32 * 3.6 * u).round();
                painter.line_segment(
                    [Pos2::new(c.x - 5.0 * u, y - 0.8 * u), Pos2::new(c.x - 3.6 * u, y + 0.8 * u)],
                    accent_stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 1.2 * u, y), Pos2::new(c.x + 5.4 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::IndentInc => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5 * u, c.y), Pos2::new(c.x - 1.6 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.2 * u, c.y - 2.0 * u), Pos2::new(c.x - 1.4 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.2 * u, c.y + 2.0 * u), Pos2::new(c.x - 1.4 * u, c.y)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = (c.y - 3.5 * u + i as f32 * 3.5 * u).round();
                painter.line_segment(
                    [Pos2::new(c.x + 0.6 * u, y), Pos2::new(c.x + 5.4 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::IndentDec => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5 * u, c.y), Pos2::new(c.x - 1.6 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5 * u, c.y - 2.0 * u), Pos2::new(c.x - 5.4 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5 * u, c.y + 2.0 * u), Pos2::new(c.x - 5.4 * u, c.y)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = (c.y - 3.5 * u + i as f32 * 3.5 * u).round();
                painter.line_segment(
                    [Pos2::new(c.x + 0.6 * u, y), Pos2::new(c.x + 5.4 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::LineSpacing => {
            let ax = c.x - 4.0 * u;
            painter.line_segment(
                [Pos2::new(ax, c.y - 4.4 * u), Pos2::new(ax, c.y + 4.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(ax - 1.6 * u, c.y - 2.6 * u), Pos2::new(ax, c.y - 4.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(ax + 1.6 * u, c.y - 2.6 * u), Pos2::new(ax, c.y - 4.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(ax - 1.6 * u, c.y + 2.6 * u), Pos2::new(ax, c.y + 4.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(ax + 1.6 * u, c.y + 2.6 * u), Pos2::new(ax, c.y + 4.4 * u)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = (c.y - 3.5 * u + i as f32 * 3.5 * u).round();
                painter.line_segment(
                    [Pos2::new(c.x - 0.8 * u, y), Pos2::new(c.x + 5.4 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::Search => {
            let cc = Pos2::new(c.x - 1.2 * u, c.y - 1.2 * u);
            painter.circle_stroke(cc, 4.0 * u, stroke);
            painter.line_segment(
                [Pos2::new(c.x + 1.7 * u, c.y + 1.7 * u), Pos2::new(c.x + 5.2 * u, c.y + 5.2 * u)],
                stroke,
            );
        }
        IconKind::Replace => {
            painter.line_segment(
                [Pos2::new(c.x - 4.8 * u, c.y - 2.4 * u), Pos2::new(c.x + 4.4 * u, c.y - 2.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.0 * u, c.y - 4.4 * u), Pos2::new(c.x + 4.6 * u, c.y - 2.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.4 * u, c.y + 2.4 * u), Pos2::new(c.x + 4.8 * u, c.y + 2.4 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.0 * u, c.y + 4.4 * u), Pos2::new(c.x - 4.6 * u, c.y + 2.4 * u)],
                stroke,
            );
        }
        IconKind::PageBreak => {
            let top = Rect::from_min_max(
                Pos2::new(c.x - 4.8 * u, c.y - 5.8 * u),
                Pos2::new(c.x + 4.8 * u, c.y - 1.6 * u),
            );
            let bot = Rect::from_min_max(
                Pos2::new(c.x - 4.8 * u, c.y + 1.6 * u),
                Pos2::new(c.x + 4.8 * u, c.y + 5.8 * u),
            );
            painter.rect_stroke(top, r1, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(bot, r1, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x - 5.8 * u, c.y), Pos2::new(c.x + 5.8 * u, c.y)],
                accent_stroke,
            );
        }
        IconKind::HorizontalRule => {
            painter.line_segment(
                [Pos2::new(c.x - 5.8 * u, c.y), Pos2::new(c.x + 5.8 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.8 * u, c.y - 3.5 * u), Pos2::new(c.x + 3.8 * u, c.y - 3.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.8 * u, c.y + 3.5 * u), Pos2::new(c.x + 3.8 * u, c.y + 3.5 * u)],
                stroke,
            );
        }
        IconKind::HeaderFooter => {
            let r = Rect::from_center_size(c, Vec2::new(10.6 * u, 13.0 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 2.8 * u), Pos2::new(r.max.x - 2.0 * u, r.min.y + 2.8 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.max.y - 2.8 * u), Pos2::new(r.max.x - 2.0 * u, r.max.y - 2.8 * u)],
                accent_stroke,
            );
        }
        IconKind::Hyperlink => {
            let left_l = Rect::from_center_size(Pos2::new(c.x - 2.6 * u, c.y), Vec2::new(5.6 * u, 4.4 * u));
            let right_l = Rect::from_center_size(Pos2::new(c.x + 2.6 * u, c.y), Vec2::new(5.6 * u, 4.4 * u));
            let pill_r = CornerRadius::same((2.2 * u).round().clamp(2.0, 4.0) as u8);
            painter.rect_stroke(left_l, pill_r, accent_stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(right_l, pill_r, stroke, egui::StrokeKind::Inside);
        }
        IconKind::Calendar => {
            let r = Rect::from_center_size(c, Vec2::splat(11.4 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 3.5 * u), Pos2::new(r.max.x, r.min.y + 3.5 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 3.2 * u, r.min.y - 1.2 * u), Pos2::new(r.min.x + 3.2 * u, r.min.y + 1.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.max.x - 3.2 * u, r.min.y - 1.2 * u), Pos2::new(r.max.x - 3.2 * u, r.min.y + 1.0 * u)],
                stroke,
            );
        }
        IconKind::WordCount => {
            let r = Rect::from_center_size(c, Vec2::new(11.2 * u, 12.2 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            for i in 0..3 {
                let y = (c.y - 2.6 * u + i as f32 * 2.6 * u).round();
                let x_end = if i == 2 { c.x + 1.8 * u } else { c.x + 3.2 * u };
                painter.line_segment(
                    [Pos2::new(c.x - 3.2 * u, y), Pos2::new(x_end, y)],
                    if i == 0 { accent_stroke } else { stroke },
                );
            }
        }
        IconKind::Ruler => {
            let r = Rect::from_center_size(c, Vec2::new(12.8 * u, 5.4 * u));
            painter.rect_stroke(r, r1, stroke, egui::StrokeKind::Inside);
            for i in 0..4 {
                let x = r.min.x + 2.5 * u + i as f32 * 2.6 * u;
                let h = if i % 2 == 0 { 2.6 * u } else { 1.8 * u };
                painter.line_segment([Pos2::new(x, r.min.y), Pos2::new(x, r.min.y + h)], accent_stroke);
            }
        }
        IconKind::NavPane => {
            let r = Rect::from_center_size(c, Vec2::new(12.4 * u, 10.8 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 4.2 * u, r.min.y), Pos2::new(r.min.x + 4.2 * u, r.max.y)],
                accent_stroke,
            );
        }
        IconKind::Margins => {
            let outer = Rect::from_center_size(c, Vec2::new(11.0 * u, 12.8 * u));
            let inner = outer.shrink(2.8 * u);
            painter.rect_stroke(outer, r1, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(inner, r1, accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::Orientation => {
            let r1_box = Rect::from_center_size(
                Pos2::new(c.x - 1.5 * u, c.y),
                Vec2::new(7.4 * u, 10.8 * u),
            );
            let r2_box = Rect::from_center_size(
                Pos2::new(c.x + 2.0 * u, c.y + 2.0 * u),
                Vec2::new(8.4 * u, 5.8 * u),
            );
            painter.rect_stroke(r1_box, r1, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r2_box, r1, accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::PageSize => {
            let r = Rect::from_center_size(c, Vec2::new(10.6 * u, 12.8 * u));
            painter.rect_stroke(r, r1, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 2.2 * u, r.min.y + 2.2 * u), Pos2::new(r.max.x - 2.2 * u, r.max.y - 2.2 * u)],
                accent_stroke,
            );
        }
        IconKind::ClearFormat => {
            painter.line_segment(
                [Pos2::new(c.x - 4.4 * u, c.y + 3.8 * u), Pos2::new(c.x + 4.4 * u, c.y - 3.8 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.8 * u, c.y - 3.4 * u), Pos2::new(c.x + 3.8 * u, c.y + 3.4 * u)],
                stroke,
            );
        }
        IconKind::Pilcrow => {
            painter.circle_stroke(Pos2::new(c.x - 1.8 * u, c.y - 2.4 * u), 2.5 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x + 0.7 * u, c.y - 4.8 * u), Pos2::new(c.x + 0.7 * u, c.y + 5.2 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 3.1 * u, c.y - 4.8 * u), Pos2::new(c.x + 3.1 * u, c.y + 5.2 * u)],
                stroke,
            );
        }
        IconKind::Table => {
            let r = Rect::from_center_size(c, Vec2::new(12.2 * u, 10.4 * u));
            painter.rect_stroke(r, r1, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 3.4 * u), Pos2::new(r.max.x, r.min.y + 3.4 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 6.9 * u), Pos2::new(r.max.x, r.min.y + 6.9 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 4.1 * u, r.min.y), Pos2::new(r.min.x + 4.1 * u, r.max.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 8.2 * u, r.min.y), Pos2::new(r.min.x + 8.2 * u, r.max.y)],
                stroke,
            );
        }
        IconKind::Image => {
            let r = Rect::from_center_size(c, Vec2::new(12.2 * u, 10.4 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(r.min.x + 3.5 * u, r.min.y + 3.2 * u), (1.2 * u).clamp(1.1, 1.8), accent);
            painter.line_segment(
                [Pos2::new(r.min.x + 1.5 * u, r.max.y - 1.5 * u), Pos2::new(r.min.x + 5.2 * u, r.min.y + 5.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 5.2 * u, r.min.y + 5.0 * u), Pos2::new(r.max.x - 1.5 * u, r.max.y - 1.5 * u)],
                stroke,
            );
        }
        IconKind::Symbol => {
            painter.circle_stroke(Pos2::new(c.x, c.y - 0.8 * u), 4.1 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x - 5.4 * u, c.y + 4.6 * u), Pos2::new(c.x - 1.8 * u, c.y + 4.6 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.8 * u, c.y + 4.6 * u), Pos2::new(c.x + 5.4 * u, c.y + 4.6 * u)],
                stroke,
            );
        }
        IconKind::Template => {
            let r = Rect::from_center_size(c, Vec2::new(10.8 * u, 12.8 * u));
            painter.rect_stroke(r, r2, stroke, egui::StrokeKind::Inside);
            let hdr = Rect::from_min_size(
                Pos2::new(r.min.x + 2.0 * u, r.min.y + 2.0 * u),
                Vec2::new(6.8 * u, 2.8 * u),
            );
            painter.rect_stroke(hdr, r1, accent_stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 7.4 * u), Pos2::new(r.max.x - 2.0 * u, r.min.y + 7.4 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 10.0 * u), Pos2::new(r.max.x - 3.4 * u, r.min.y + 10.0 * u)],
                stroke,
            );
        }
        IconKind::DropCap => {
            let box_r = Rect::from_min_size(
                Pos2::new(c.x - 5.8 * u, c.y - 5.4 * u),
                Vec2::new(5.5 * u, 6.6 * u),
            );
            painter.rect_stroke(box_r, r1, accent_stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(box_r.min.x + 1.2 * u, box_r.max.y - 1.2 * u), Pos2::new(box_r.center().x, box_r.min.y + 1.2 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(box_r.center().x, box_r.min.y + 1.2 * u), Pos2::new(box_r.max.x - 1.2 * u, box_r.max.y - 1.2 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.4 * u, c.y - 3.8 * u), Pos2::new(c.x + 6.0 * u, c.y - 3.8 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.4 * u, c.y - 0.5 * u), Pos2::new(c.x + 6.0 * u, c.y - 0.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.8 * u, c.y + 4.0 * u), Pos2::new(c.x + 6.0 * u, c.y + 4.0 * u)],
                stroke,
            );
        }
    }
}
