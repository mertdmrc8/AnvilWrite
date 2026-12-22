//! Piksel-net vektörel MS Word 365 Ribbon, Üst Bar ve Menü simgeleri (eksik Unicode `?` yok!).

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
}

/// Küçük keskin aşağı ok (`chevron`) çizer — Unicode `▾` yerine asla `?` görünmez!
pub fn paint_chevron_down(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [
            Pos2::new(center.x - 3.2, center.y - 1.5),
            Pos2::new(center.x, center.y + 1.8),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y + 1.8),
            Pos2::new(center.x + 3.2, center.y - 1.5),
        ],
        s,
    );
}

/// Vektörel simgeyi belirtilen dikdörtgen içine piksel-net olarak çizer.
pub fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32, accent: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let u = s / 16.0;
    let stroke = Stroke::new((1.4 * u).clamp(1.2, 2.0), color);
    let accent_stroke = Stroke::new((1.5 * u).clamp(1.3, 2.2), accent);

    match kind {
        IconKind::Save => {
            let box_r = Rect::from_center_size(c, Vec2::splat(12.0 * u));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let top = Rect::from_min_size(
                Pos2::new(box_r.min.x + 2.5 * u, box_r.min.y),
                Vec2::new(7.0 * u, 4.2 * u),
            );
            painter.rect_stroke(top, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
            let bot = Rect::from_min_size(
                Pos2::new(box_r.min.x + 2.5 * u, box_r.max.y - 4.5 * u),
                Vec2::new(7.0 * u, 4.5 * u),
            );
            painter.rect_stroke(bot, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
        }
        IconKind::Undo => {
            let y = c.y - 1.5 * u;
            painter.line_segment(
                [Pos2::new(c.x - 5.0 * u, y), Pos2::new(c.x + 3.5 * u, y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.0 * u, y), Pos2::new(c.x - 2.0 * u, y - 3.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 5.0 * u, y), Pos2::new(c.x - 2.0 * u, y + 3.0 * u)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 3.5 * u, y),
                    Pos2::new(c.x + 5.0 * u, y + 2.5 * u),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 5.0 * u, y + 2.5 * u),
                    Pos2::new(c.x + 2.5 * u, y + 5.0 * u),
                ],
                stroke,
            );
        }
        IconKind::Redo => {
            let y = c.y - 1.5 * u;
            painter.line_segment(
                [Pos2::new(c.x - 3.5 * u, y), Pos2::new(c.x + 5.0 * u, y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 5.0 * u, y), Pos2::new(c.x + 2.0 * u, y - 3.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 5.0 * u, y), Pos2::new(c.x + 2.0 * u, y + 3.0 * u)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 3.5 * u, y),
                    Pos2::new(c.x - 5.0 * u, y + 2.5 * u),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0 * u, y + 2.5 * u),
                    Pos2::new(c.x - 2.5 * u, y + 5.0 * u),
                ],
                stroke,
            );
        }
        IconKind::NewDoc => {
            let r = Rect::from_center_size(c, Vec2::new(10.5 * u, 13.0 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 3.0 * u), Pos2::new(c.x, c.y + 3.0 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.0 * u, c.y), Pos2::new(c.x + 3.0 * u, c.y)],
                accent_stroke,
            );
        }
        IconKind::OpenFolder => {
            let r = Rect::from_center_size(
                Pos2::new(c.x, c.y + 1.0 * u),
                Vec2::new(12.5 * u, 9.0 * u),
            );
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let tab = Rect::from_min_size(
                Pos2::new(r.min.x, r.min.y - 2.4 * u),
                Vec2::new(5.5 * u, 2.8 * u),
            );
            painter.rect_stroke(tab, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::SaveAs => {
            let box_r = Rect::from_center_size(c, Vec2::splat(11.5 * u));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.0 * u, c.y + 3.0 * u),
                    Pos2::new(c.x + 4.5 * u, c.y - 2.5 * u),
                ],
                accent_stroke,
            );
        }
        IconKind::Print => {
            let body = Rect::from_center_size(c, Vec2::new(12.5 * u, 6.5 * u));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let top = Rect::from_center_size(
                Pos2::new(c.x, c.y - 4.5 * u),
                Vec2::new(8.0 * u, 3.2 * u),
            );
            painter.rect_stroke(top, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            let paper = Rect::from_center_size(
                Pos2::new(c.x, c.y + 4.5 * u),
                Vec2::new(8.0 * u, 3.8 * u),
            );
            painter.rect_stroke(paper, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::Update => {
            painter.circle_stroke(c, 5.2 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 2.8 * u), Pos2::new(c.x, c.y + 2.8 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.5 * u, c.y + 0.5 * u), Pos2::new(c.x, c.y + 3.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.5 * u, c.y + 0.5 * u), Pos2::new(c.x, c.y + 3.0 * u)],
                stroke,
            );
        }
        IconKind::Settings => {
            painter.circle_stroke(c, 4.4 * u, stroke);
            painter.circle_stroke(c, 1.8 * u, accent_stroke);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = Pos2::new(c.x + a.cos() * 4.4 * u, c.y + a.sin() * 4.4 * u);
                let p2 = Pos2::new(c.x + a.cos() * 6.2 * u, c.y + a.sin() * 6.2 * u);
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Theme => {
            painter.circle_stroke(c, 5.2 * u, stroke);
            let half = Rect::from_min_max(
                Pos2::new(c.x, c.y - 4.8 * u),
                Pos2::new(c.x + 4.8 * u, c.y + 4.8 * u),
            );
            painter.rect_filled(half, CornerRadius::same(3), accent);
        }
        IconKind::Paste => {
            let board = Rect::from_center_size(
                Pos2::new(c.x, c.y + 0.8 * u),
                Vec2::new(10.5 * u, 11.5 * u),
            );
            painter.rect_stroke(board, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let clip = Rect::from_center_size(
                Pos2::new(c.x, board.min.y),
                Vec2::new(5.0 * u, 2.6 * u),
            );
            painter.rect_filled(clip, CornerRadius::same(1), accent);
            for i in 0..3 {
                let y = c.y - 1.5 * u + i as f32 * 2.6 * u;
                painter.line_segment(
                    [Pos2::new(c.x - 3.0 * u, y), Pos2::new(c.x + 3.0 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::Cut => {
            painter.circle_stroke(Pos2::new(c.x - 3.5 * u, c.y + 3.5 * u), 2.1 * u, stroke);
            painter.circle_stroke(Pos2::new(c.x + 3.5 * u, c.y + 3.5 * u), 2.1 * u, stroke);
            painter.line_segment(
                [Pos2::new(c.x - 2.2 * u, c.y + 1.8 * u), Pos2::new(c.x + 3.2 * u, c.y - 5.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.2 * u, c.y + 1.8 * u), Pos2::new(c.x - 3.2 * u, c.y - 5.0 * u)],
                stroke,
            );
        }
        IconKind::Copy => {
            let r1 = Rect::from_center_size(
                Pos2::new(c.x - 1.5 * u, c.y - 1.5 * u),
                Vec2::new(8.0 * u, 9.5 * u),
            );
            let r2 = Rect::from_center_size(
                Pos2::new(c.x + 1.8 * u, c.y + 1.8 * u),
                Vec2::new(8.0 * u, 9.5 * u),
            );
            painter.rect_stroke(r1, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::FormatPainter => {
            let head = Rect::from_center_size(
                Pos2::new(c.x, c.y - 3.0 * u),
                Vec2::new(9.5 * u, 4.2 * u),
            );
            painter.rect_stroke(head, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x, c.y - 0.8 * u), Pos2::new(c.x, c.y + 5.5 * u)],
                stroke,
            );
        }
        IconKind::AlignLeft | IconKind::AlignCenter | IconKind::AlignRight | IconKind::AlignJustify => {
            let lens = match kind {
                IconKind::AlignJustify => [11.0, 11.0, 11.0, 11.0],
                _ => [11.0, 7.5, 11.0, 8.5],
            };
            for (i, len) in lens.iter().enumerate() {
                let y = c.y - 4.2 * u + i as f32 * 2.8 * u;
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
                let y = c.y - 3.6 * u + i as f32 * 3.6 * u;
                painter.circle_filled(Pos2::new(c.x - 4.5 * u, y), 1.3 * u, accent);
                painter.line_segment(
                    [Pos2::new(c.x - 1.5 * u, y), Pos2::new(c.x + 5.5 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::NumberList => {
            for i in 0..3 {
                let y = c.y - 3.6 * u + i as f32 * 3.6 * u;
                painter.line_segment(
                    [Pos2::new(c.x - 5.0 * u, y - 0.8 * u), Pos2::new(c.x - 3.5 * u, y + 0.8 * u)],
                    accent_stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 1.2 * u, y), Pos2::new(c.x + 5.5 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::IndentInc => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5 * u, c.y), Pos2::new(c.x - 1.5 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.0 * u, c.y - 2.0 * u), Pos2::new(c.x - 1.2 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.0 * u, c.y + 2.0 * u), Pos2::new(c.x - 1.2 * u, c.y)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = c.y - 3.5 * u + i as f32 * 3.5 * u;
                painter.line_segment(
                    [Pos2::new(c.x + 0.5 * u, y), Pos2::new(c.x + 5.5 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::IndentDec => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5 * u, c.y), Pos2::new(c.x - 1.5 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5 * u, c.y - 2.0 * u), Pos2::new(c.x - 5.5 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5 * u, c.y + 2.0 * u), Pos2::new(c.x - 5.5 * u, c.y)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = c.y - 3.5 * u + i as f32 * 3.5 * u;
                painter.line_segment(
                    [Pos2::new(c.x + 0.5 * u, y), Pos2::new(c.x + 5.5 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::LineSpacing => {
            painter.line_segment(
                [Pos2::new(c.x - 4.0 * u, c.y - 4.5 * u), Pos2::new(c.x - 4.0 * u, c.y + 4.5 * u)],
                accent_stroke,
            );
            for i in 0..3 {
                let y = c.y - 3.5 * u + i as f32 * 3.5 * u;
                painter.line_segment(
                    [Pos2::new(c.x - 1.0 * u, y), Pos2::new(c.x + 5.5 * u, y)],
                    stroke,
                );
            }
        }
        IconKind::Search => {
            let cc = Pos2::new(c.x - 1.2 * u, c.y - 1.2 * u);
            painter.circle_stroke(cc, 4.0 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x + 1.8 * u, c.y + 1.8 * u), Pos2::new(c.x + 5.5 * u, c.y + 5.5 * u)],
                stroke,
            );
        }
        IconKind::Replace => {
            painter.line_segment(
                [Pos2::new(c.x - 5.0 * u, c.y - 2.5 * u), Pos2::new(c.x + 4.5 * u, c.y - 2.5 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.0 * u, c.y - 4.5 * u), Pos2::new(c.x + 4.8 * u, c.y - 2.5 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.5 * u, c.y + 2.5 * u), Pos2::new(c.x + 5.0 * u, c.y + 2.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.0 * u, c.y + 4.5 * u), Pos2::new(c.x - 4.8 * u, c.y + 2.5 * u)],
                stroke,
            );
        }
        IconKind::PageBreak => {
            let top = Rect::from_min_max(
                Pos2::new(c.x - 5.0 * u, c.y - 6.0 * u),
                Pos2::new(c.x + 5.0 * u, c.y - 1.5 * u),
            );
            let bot = Rect::from_min_max(
                Pos2::new(c.x - 5.0 * u, c.y + 1.5 * u),
                Pos2::new(c.x + 5.0 * u, c.y + 6.0 * u),
            );
            painter.rect_stroke(top, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(bot, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(c.x - 6.0 * u, c.y), Pos2::new(c.x + 6.0 * u, c.y)],
                accent_stroke,
            );
        }
        IconKind::HorizontalRule => {
            painter.line_segment(
                [Pos2::new(c.x - 6.0 * u, c.y), Pos2::new(c.x + 6.0 * u, c.y)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.0 * u, c.y - 3.5 * u), Pos2::new(c.x + 4.0 * u, c.y - 3.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.0 * u, c.y + 3.5 * u), Pos2::new(c.x + 4.0 * u, c.y + 3.5 * u)],
                stroke,
            );
        }
        IconKind::HeaderFooter => {
            let r = Rect::from_center_size(c, Vec2::new(10.5 * u, 13.0 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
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
            painter.circle_stroke(Pos2::new(c.x - 2.5 * u, c.y), 2.8 * u, accent_stroke);
            painter.circle_stroke(Pos2::new(c.x + 2.5 * u, c.y), 2.8 * u, stroke);
        }
        IconKind::Calendar => {
            let r = Rect::from_center_size(c, Vec2::splat(11.5 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 3.5 * u), Pos2::new(r.max.x, r.min.y + 3.5 * u)],
                accent_stroke,
            );
        }
        IconKind::WordCount => {
            let r = Rect::from_center_size(c, Vec2::new(11.5 * u, 12.0 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            for i in 0..3 {
                let y = c.y - 2.5 * u + i as f32 * 2.6 * u;
                painter.line_segment(
                    [Pos2::new(c.x - 3.2 * u, y), Pos2::new(c.x + 3.2 * u, y)],
                    if i == 0 { accent_stroke } else { stroke },
                );
            }
        }
        IconKind::Ruler => {
            let r = Rect::from_center_size(c, Vec2::new(13.0 * u, 5.5 * u));
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            for i in 0..4 {
                let x = r.min.x + 2.5 * u + i as f32 * 2.6 * u;
                painter.line_segment([Pos2::new(x, r.min.y), Pos2::new(x, r.min.y + 2.5 * u)], accent_stroke);
            }
        }
        IconKind::NavPane => {
            let r = Rect::from_center_size(c, Vec2::new(12.5 * u, 11.0 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 4.2 * u, r.min.y), Pos2::new(r.min.x + 4.2 * u, r.max.y)],
                accent_stroke,
            );
        }
        IconKind::Margins => {
            let outer = Rect::from_center_size(c, Vec2::new(11.0 * u, 13.0 * u));
            let inner = outer.shrink(2.8 * u);
            painter.rect_stroke(outer, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(inner, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::Orientation => {
            let r1 = Rect::from_center_size(
                Pos2::new(c.x - 1.5 * u, c.y),
                Vec2::new(7.5 * u, 11.0 * u),
            );
            let r2 = Rect::from_center_size(
                Pos2::new(c.x + 2.0 * u, c.y + 2.0 * u),
                Vec2::new(8.5 * u, 6.0 * u),
            );
            painter.rect_stroke(r1, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(1), accent_stroke, egui::StrokeKind::Inside);
        }
        IconKind::PageSize => {
            let r = Rect::from_center_size(c, Vec2::new(10.5 * u, 13.0 * u));
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 2.0 * u), Pos2::new(r.max.x - 2.0 * u, r.max.y - 2.0 * u)],
                accent_stroke,
            );
        }
        IconKind::ClearFormat => {
            painter.line_segment(
                [Pos2::new(c.x - 4.5 * u, c.y + 4.0 * u), Pos2::new(c.x + 4.5 * u, c.y - 4.0 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 4.0 * u, c.y - 3.5 * u), Pos2::new(c.x + 4.0 * u, c.y + 3.5 * u)],
                stroke,
            );
        }
        IconKind::Pilcrow => {
            painter.circle_stroke(Pos2::new(c.x - 1.8 * u, c.y - 2.5 * u), 2.6 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x + 0.8 * u, c.y - 5.0 * u), Pos2::new(c.x + 0.8 * u, c.y + 5.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 3.2 * u, c.y - 5.0 * u), Pos2::new(c.x + 3.2 * u, c.y + 5.5 * u)],
                stroke,
            );
        }
        IconKind::Table => {
            let r = Rect::from_center_size(c, Vec2::new(12.5 * u, 10.5 * u));
            painter.rect_stroke(r, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 3.5 * u), Pos2::new(r.max.x, r.min.y + 3.5 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 7.0 * u), Pos2::new(r.max.x, r.min.y + 7.0 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 4.2 * u, r.min.y), Pos2::new(r.min.x + 4.2 * u, r.max.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 8.4 * u, r.min.y), Pos2::new(r.min.x + 8.4 * u, r.max.y)],
                stroke,
            );
        }
        IconKind::Image => {
            let r = Rect::from_center_size(c, Vec2::new(12.5 * u, 10.5 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(r.min.x + 3.6 * u, r.min.y + 3.2 * u), 1.3 * u, accent);
            painter.line_segment(
                [Pos2::new(r.min.x + 1.5 * u, r.max.y - 1.5 * u), Pos2::new(r.min.x + 5.2 * u, r.min.y + 5.2 * u)],
                accent_stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 5.2 * u, r.min.y + 5.2 * u), Pos2::new(r.max.x - 1.5 * u, r.max.y - 1.5 * u)],
                accent_stroke,
            );
        }
        IconKind::Symbol => {
            painter.circle_stroke(Pos2::new(c.x, c.y - 0.8 * u), 4.2 * u, accent_stroke);
            painter.line_segment(
                [Pos2::new(c.x - 5.5 * u, c.y + 4.8 * u), Pos2::new(c.x - 1.8 * u, c.y + 4.8 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.8 * u, c.y + 4.8 * u), Pos2::new(c.x + 5.5 * u, c.y + 4.8 * u)],
                stroke,
            );
        }
        IconKind::Template => {
            let r = Rect::from_center_size(c, Vec2::new(11.0 * u, 13.0 * u));
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let hdr = Rect::from_min_size(
                Pos2::new(r.min.x + 2.0 * u, r.min.y + 2.0 * u),
                Vec2::new(7.0 * u, 3.0 * u),
            );
            painter.rect_filled(hdr, CornerRadius::same(1), accent);
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 7.5 * u), Pos2::new(r.max.x - 2.0 * u, r.min.y + 7.5 * u)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(r.min.x + 2.0 * u, r.min.y + 10.2 * u), Pos2::new(r.max.x - 3.5 * u, r.min.y + 10.2 * u)],
                stroke,
            );
        }
    }
}
