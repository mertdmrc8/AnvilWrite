//! AnvilWrite — Obsidian & Alabaster Bento Studio temaları ve hassas yüzey bileşenleri.

use anvilwrite_core::ColorRgb;
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Pos2, Response, Sense, Stroke, Style, Ui, Vec2,
    Visuals,
};
use serde::{Deserialize, Serialize};

/// AnvilForge ortak 5 tema seçeneği (tüm uygulamalarda birleşik tema adları ve geriye uyumlu serde aliasları).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    #[serde(alias = "Obsidian")]
    Dark,
    DarkGray,
    #[serde(alias = "Alabaster")]
    Light,
    White,
    #[serde(alias = "Colorful")]
    Midnight,
}

impl ThemeMode {
    pub const ALL: &'static [ThemeMode] = &[
        ThemeMode::Dark,
        ThemeMode::DarkGray,
        ThemeMode::Light,
        ThemeMode::White,
        ThemeMode::Midnight,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Dark => "Koyu",
            Self::DarkGray => "Koyu Gri",
            Self::Light => "Açık",
            Self::White => "Beyaz",
            Self::Midnight => "Renkli",
        }
    }

    pub fn desc_tr(self) -> &'static str {
        match self {
            Self::Dark => "Derin obsidyen yüzeyler, safir vurgular ve net A4 kağıt kontrastı",
            Self::DarkGray => "Göz yormayan dengeli grafit bento yüzeyler",
            Self::Light => "Ferah alabaster yüzeyler, ince çizgiler ve safir vurgular",
            Self::White => "Ultra sade ve minimalist açık çalışma alanı",
            Self::Midnight => "Derin lacivert-gece mavisi arka plan ve canlı safir vurgular",
        }
    }

    pub fn short_label_tr(self) -> &'static str {
        match self {
            Self::Dark => "Koyu",
            Self::DarkGray => "Koyu Gri",
            Self::Light => "Açık",
            Self::White => "Beyaz",
            Self::Midnight => "Renkli",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Dark => Self::DarkGray,
            Self::DarkGray => Self::Light,
            Self::Light => Self::White,
            Self::White => Self::Midnight,
            Self::Midnight => Self::Dark,
        }
    }

    pub fn has_light_title_bar(self) -> bool {
        matches!(self, Self::Light | Self::White)
    }

    /// Windows 10/11 DWM üst başlık çubuğu renkleri: `(caption_rgb, text_rgb, border_rgb, dark_caption)`.
    pub fn window_titlebar_colors(self) -> ([u8; 3], [u8; 3], [u8; 3], bool) {
        let pal = WordPalette::for_mode(self);
        let dark_caption = !self.has_light_title_bar();
        let text = if dark_caption {
            if pal.dark {
                pal.text_primary
            } else {
                Color32::WHITE
            }
        } else {
            pal.text_primary
        };
        (
            [pal.title_bg.r(), pal.title_bg.g(), pal.title_bg.b()],
            [text.r(), text.g(), text.b()],
            [pal.ribbon_border.r(), pal.ribbon_border.g(), pal.ribbon_border.b()],
            dark_caption,
        )
    }
}

/// 40'lı metin/dolgu renk kartelası.
pub const OFFICE_COLOR_PALETTE: &[&[ColorRgb]] = &[
    &[
        ColorRgb::new(255, 255, 255),
        ColorRgb::new(242, 242, 242),
        ColorRgb::new(217, 217, 217),
        ColorRgb::new(166, 166, 166),
        ColorRgb::new(127, 127, 127),
        ColorRgb::new(89, 89, 89),
        ColorRgb::new(38, 38, 38),
        ColorRgb::new(0, 0, 0),
    ],
    &[
        ColorRgb::new(252, 228, 214),
        ColorRgb::new(255, 242, 204),
        ColorRgb::new(226, 239, 218),
        ColorRgb::new(217, 225, 242),
        ColorRgb::new(221, 235, 247),
        ColorRgb::new(237, 225, 245),
        ColorRgb::new(255, 220, 224),
        ColorRgb::new(217, 242, 242),
    ],
    &[
        ColorRgb::new(244, 176, 132),
        ColorRgb::new(255, 217, 102),
        ColorRgb::new(169, 208, 142),
        ColorRgb::new(142, 169, 219),
        ColorRgb::new(155, 194, 230),
        ColorRgb::new(180, 150, 215),
        ColorRgb::new(242, 139, 130),
        ColorRgb::new(112, 196, 196),
    ],
    &[
        ColorRgb::new(192, 0, 0),
        ColorRgb::new(255, 0, 0),
        ColorRgb::new(255, 192, 0),
        ColorRgb::new(255, 255, 0),
        ColorRgb::new(146, 208, 80),
        ColorRgb::new(0, 176, 80),
        ColorRgb::new(0, 176, 240),
        ColorRgb::new(24, 90, 189),
    ],
    &[
        ColorRgb::new(131, 60, 12),
        ColorRgb::new(128, 96, 0),
        ColorRgb::new(33, 115, 70),
        ColorRgb::new(47, 85, 151),
        ColorRgb::new(31, 78, 120),
        ColorRgb::new(112, 48, 160),
        ColorRgb::new(156, 0, 6),
        ColorRgb::new(0, 32, 96),
    ],
];

/// Standart metin vurgulama (highlighter) renkleri.
pub const HIGHLIGHT_PALETTE: &[(&str, ColorRgb)] = &[
    ("Sarı", ColorRgb::new(255, 255, 0)),
    ("Parlak Yeşil", ColorRgb::new(0, 255, 0)),
    ("Turkuaz", ColorRgb::new(0, 255, 255)),
    ("Pembe", ColorRgb::new(255, 0, 255)),
    ("Kırmızı", ColorRgb::new(255, 102, 102)),
    ("Açık Mavi", ColorRgb::new(173, 216, 255)),
    ("Açık Gri", ColorRgb::new(211, 211, 211)),
];

#[derive(Clone, Copy, Debug)]
pub struct WordPalette {
    pub dark: bool,
    pub word_blue: Color32,
    pub word_blue_bright: Color32,

    pub title_bg: Color32,
    pub ribbon_outer_bg: Color32,
    pub ribbon_card_bg: Color32,
    pub ribbon_border: Color32,
    pub ribbon_divider: Color32,
    pub ribbon_group_label: Color32,
    pub btn_hover_bg: Color32,
    pub btn_active_bg: Color32,

    pub canvas_bg: Color32,
    pub ruler_bg: Color32,
    pub ruler_margin_bg: Color32,
    pub nav_bg: Color32,
    pub page_shadow: Color32,

    pub input_bg: Color32,
    pub input_border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub icon_stroke: Color32,
    pub status_bg: Color32,
}

impl WordPalette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::DarkGray => Self::dark_gray(),
            ThemeMode::Light => Self::light(),
            ThemeMode::White => Self::white(),
            ThemeMode::Midnight => Self::midnight(),
        }
    }

    /// Obsidian Bento (Koyu)
    pub fn dark() -> Self {
        Self {
            dark: true,
            word_blue: Color32::from_rgb(59, 130, 246),        // #3B82F6 Sapphire Accent
            word_blue_bright: Color32::from_rgb(59, 130, 246), // #3B82F6

            title_bg: Color32::from_rgb(18, 22, 32),           // #121620
            ribbon_outer_bg: Color32::from_rgb(18, 22, 32),    // #121620
            ribbon_card_bg: Color32::from_rgb(21, 26, 37),     // #151A25
            ribbon_border: Color32::from_rgb(38, 48, 68),      // #263044 1px hairline
            ribbon_divider: Color32::from_rgb(38, 48, 68),     // #263044
            ribbon_group_label: Color32::from_rgb(139, 149, 167), // #8B95A7
            btn_hover_bg: Color32::from_rgb(34, 41, 58),       // #22293A
            btn_active_bg: Color32::from_rgb(27, 42, 69),      // ~15% sapphire over #151A25

            canvas_bg: Color32::from_rgb(14, 17, 23),          // #0E1117 document surround
            ruler_bg: Color32::from_rgb(21, 26, 37),           // #151A25
            ruler_margin_bg: Color32::from_rgb(18, 22, 32),    // #121620
            nav_bg: Color32::from_rgb(21, 26, 37),             // #151A25
            page_shadow: Color32::from_black_alpha(135),

            input_bg: Color32::from_rgb(26, 32, 46),           // #1A202E
            input_border: Color32::from_rgb(38, 48, 68),       // #263044
            text_primary: Color32::from_rgb(241, 245, 249),    // #F1F5F9
            text_muted: Color32::from_rgb(139, 149, 167),      // #8B95A7
            icon_stroke: Color32::from_rgb(154, 164, 184),     // #9AA4B8 calm neutral idle
            status_bg: Color32::from_rgb(18, 22, 32),          // #121620
        }
    }

    pub fn dark_gray() -> Self {
        Self {
            dark: true,
            word_blue: Color32::from_rgb(59, 130, 246),
            word_blue_bright: Color32::from_rgb(96, 165, 250),

            title_bg: Color32::from_rgb(36, 40, 48),
            ribbon_outer_bg: Color32::from_rgb(36, 40, 48),
            ribbon_card_bg: Color32::from_rgb(44, 49, 58),
            ribbon_border: Color32::from_rgb(64, 72, 86),
            ribbon_divider: Color32::from_rgb(64, 72, 86),
            ribbon_group_label: Color32::from_rgb(156, 166, 182),
            btn_hover_bg: Color32::from_rgb(56, 63, 76),
            btn_active_bg: Color32::from_rgb(44, 62, 92),

            canvas_bg: Color32::from_rgb(30, 34, 41),
            ruler_bg: Color32::from_rgb(44, 49, 58),
            ruler_margin_bg: Color32::from_rgb(36, 40, 48),
            nav_bg: Color32::from_rgb(44, 49, 58),
            page_shadow: Color32::from_black_alpha(105),

            input_bg: Color32::from_rgb(51, 57, 68),
            input_border: Color32::from_rgb(68, 76, 90),
            text_primary: Color32::from_rgb(241, 245, 249),
            text_muted: Color32::from_rgb(158, 168, 184),
            icon_stroke: Color32::from_rgb(172, 182, 198),
            status_bg: Color32::from_rgb(36, 40, 48),
        }
    }

    /// Alabaster Bento (Açık)
    pub fn light() -> Self {
        Self {
            dark: false,
            word_blue: Color32::from_rgb(37, 99, 235),         // #2563EB Sapphire Accent
            word_blue_bright: Color32::from_rgb(37, 99, 235),  // #2563EB

            title_bg: Color32::from_rgb(248, 250, 252),        // #F8FAFC
            ribbon_outer_bg: Color32::from_rgb(248, 250, 252), // #F8FAFC
            ribbon_card_bg: Color32::WHITE,                    // #FFFFFF
            ribbon_border: Color32::from_rgb(216, 224, 236),   // #D8E0EC 1px hairline
            ribbon_divider: Color32::from_rgb(216, 224, 236),  // #D8E0EC
            ribbon_group_label: Color32::from_rgb(71, 85, 105), // #475569
            btn_hover_bg: Color32::from_rgb(233, 239, 247),    // #E9EFF7
            btn_active_bg: Color32::from_rgb(222, 234, 253),   // ~15% sapphire over white

            canvas_bg: Color32::from_rgb(237, 241, 247),       // #EDF1F7 crisp contrast behind A4
            ruler_bg: Color32::WHITE,                          // #FFFFFF
            ruler_margin_bg: Color32::from_rgb(244, 247, 251), // #F4F7FB
            nav_bg: Color32::WHITE,                            // #FFFFFF
            page_shadow: Color32::from_black_alpha(26),

            input_bg: Color32::from_rgb(244, 247, 251),        // #F4F7FB
            input_border: Color32::from_rgb(216, 224, 236),    // #D8E0EC
            text_primary: Color32::from_rgb(15, 23, 42),       // #0F172A
            text_muted: Color32::from_rgb(71, 85, 105),        // #475569
            icon_stroke: Color32::from_rgb(71, 85, 105),       // #475569 calm neutral idle
            status_bg: Color32::from_rgb(248, 250, 252),       // #F8FAFC
        }
    }

    pub fn white() -> Self {
        Self {
            dark: false,
            word_blue: Color32::from_rgb(37, 99, 235),
            word_blue_bright: Color32::from_rgb(37, 99, 235),

            title_bg: Color32::from_rgb(252, 253, 255),
            ribbon_outer_bg: Color32::from_rgb(252, 253, 255),
            ribbon_card_bg: Color32::WHITE,
            ribbon_border: Color32::from_rgb(226, 232, 240),
            ribbon_divider: Color32::from_rgb(226, 232, 240),
            ribbon_group_label: Color32::from_rgb(71, 85, 105),
            btn_hover_bg: Color32::from_rgb(238, 242, 248),
            btn_active_bg: Color32::from_rgb(224, 236, 253),

            canvas_bg: Color32::from_rgb(241, 245, 249),
            ruler_bg: Color32::WHITE,
            ruler_margin_bg: Color32::from_rgb(248, 250, 252),
            nav_bg: Color32::WHITE,
            page_shadow: Color32::from_black_alpha(22),

            input_bg: Color32::from_rgb(248, 250, 252),
            input_border: Color32::from_rgb(220, 227, 236),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_muted: Color32::from_rgb(71, 85, 105),
            icon_stroke: Color32::from_rgb(71, 85, 105),
            status_bg: Color32::from_rgb(252, 253, 255),
        }
    }

    pub fn midnight() -> Self {
        Self {
            dark: true,
            word_blue: Color32::from_rgb(59, 130, 246),
            word_blue_bright: Color32::from_rgb(96, 165, 250),

            title_bg: Color32::from_rgb(13, 20, 36),
            ribbon_outer_bg: Color32::from_rgb(13, 20, 36),
            ribbon_card_bg: Color32::from_rgb(19, 29, 50),
            ribbon_border: Color32::from_rgb(38, 55, 86),
            ribbon_divider: Color32::from_rgb(38, 55, 86),
            ribbon_group_label: Color32::from_rgb(142, 159, 186),
            btn_hover_bg: Color32::from_rgb(30, 44, 74),
            btn_active_bg: Color32::from_rgb(26, 52, 96),

            canvas_bg: Color32::from_rgb(10, 15, 28),
            ruler_bg: Color32::from_rgb(19, 29, 50),
            ruler_margin_bg: Color32::from_rgb(13, 20, 36),
            nav_bg: Color32::from_rgb(19, 29, 50),
            page_shadow: Color32::from_black_alpha(145),

            input_bg: Color32::from_rgb(24, 36, 62),
            input_border: Color32::from_rgb(42, 60, 94),
            text_primary: Color32::from_rgb(241, 245, 249),
            text_muted: Color32::from_rgb(142, 159, 186),
            icon_stroke: Color32::from_rgb(154, 170, 198),
            status_bg: Color32::from_rgb(13, 20, 36),
        }
    }

    /// Beyaz metinli dolgun safir düğmeler/seçimler için WCAG AA (>= 4.5:1) kontrast garantili vurgu dolgusu (`#2563EB` — 5.17:1).
    pub fn solid_accent_bg(self) -> Color32 {
        Color32::from_rgb(37, 99, 235)
    }

    pub fn solid_accent_hover_bg(self) -> Color32 {
        Color32::from_rgb(29, 78, 216)
    }

    pub fn solid_accent_active_bg(self) -> Color32 {
        Color32::from_rgb(30, 64, 175)
    }

    /// Sapphire-tinted active pill fill (~15% accent).
    pub fn accent_pill_fill(self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.word_blue_bright.r(),
            self.word_blue_bright.g(),
            self.word_blue_bright.b(),
            38,
        )
    }

    /// Sapphire-tinted active pill 1px border (~52% accent).
    pub fn accent_pill_border(self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.word_blue_bright.r(),
            self.word_blue_bright.g(),
            self.word_blue_bright.b(),
            133,
        )
    }
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size.round(), FontFamily::Name("semibold".into()))
}

pub fn regular_font(size: f32) -> FontId {
    FontId::new(size.round(), FontFamily::Proportional)
}

pub fn rgb_to_c32(c: ColorRgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

pub fn apply_word_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pal = WordPalette::for_mode(mode);
    let mut style = Style::default();
    let mut visuals = if pal.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = pal.canvas_bg;
    visuals.window_fill = pal.ribbon_card_bg;
    visuals.extreme_bg_color = pal.input_bg;
    visuals.faint_bg_color = pal.ribbon_outer_bg;
    // override_text_color kullanılmaz: açık temalarda seçili öğelerin (selectable_label/ComboBox) beyaz metnini ezmesin!
    visuals.selection.bg_fill = pal.solid_accent_bg();
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = pal.ribbon_card_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.ribbon_border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    let (btn_idle, btn_border, btn_hover, btn_hover_border, btn_active) = if pal.dark {
        (
            pal.input_bg,
            pal.ribbon_border,
            pal.btn_hover_bg,
            pal.accent_pill_border(),
            pal.btn_active_bg,
        )
    } else {
        (
            pal.input_bg,
            pal.ribbon_border,
            pal.btn_hover_bg,
            pal.accent_pill_border(),
            pal.btn_active_bg,
        )
    };

    visuals.widgets.inactive.bg_fill = pal.input_bg;
    visuals.widgets.inactive.weak_bg_fill = btn_idle;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, btn_border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = btn_hover;
    visuals.widgets.hovered.weak_bg_fill = btn_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, btn_hover_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = btn_active;
    visuals.widgets.active.weak_bg_fill = btn_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.word_blue);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.widgets.open.bg_fill = btn_hover;
    visuals.widgets.open.weak_bg_fill = btn_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, pal.word_blue_bright);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    visuals.window_stroke = Stroke::new(1.0_f32, pal.ribbon_border);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if pal.dark { 165 } else { 46 }),
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if pal.dark { 150 } else { 38 }),
    };
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    style
        .text_styles
        .insert(egui::TextStyle::Small, regular_font(11.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, regular_font(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, regular_font(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, bold_font(15.0));
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(14);
    ctx.set_style(style);
}

#[derive(Clone, Copy)]
enum FluentBtnKind {
    Primary,
    Danger,
    Secondary,
}

fn draw_fluent_button(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    kind: FluentBtnKind,
) -> Response {
    let enabled = ui.is_enabled();
    let font = match kind {
        FluentBtnKind::Secondary => regular_font(12.5),
        FluentBtnKind::Primary | FluentBtnKind::Danger => bold_font(12.5),
    };
    let text_color = if !enabled {
        pal.text_muted.gamma_multiply(0.65)
    } else {
        match kind {
            FluentBtnKind::Primary | FluentBtnKind::Danger => Color32::WHITE,
            FluentBtnKind::Secondary => pal.text_primary,
        }
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, text_color);
    let min_w = match kind {
        FluentBtnKind::Secondary => 82.0,
        FluentBtnKind::Primary | FluentBtnKind::Danger => 92.0,
    };
    let size = Vec2::new((galley.size().x + 30.0).max(min_w), 31.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let (fill, border, top_hi, bot_sh) = if !enabled {
        (
            pal.ribbon_outer_bg.gamma_multiply(0.85),
            pal.ribbon_border.gamma_multiply(0.7),
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
        )
    } else {
        match kind {
            FluentBtnKind::Primary => {
                // Hem koyu hem açık temada beyaz metin üzerinde WCAG AA (>= 5.17:1) kontrast sağlayan dolgun safir tonları!
                let (idle, hover, active) = (
                    pal.solid_accent_bg(),
                    pal.solid_accent_hover_bg(),
                    pal.solid_accent_active_bg(),
                );
                let f = if resp.is_pointer_button_down_on() {
                    active
                } else if resp.hovered() {
                    hover
                } else {
                    idle
                };
                (
                    f,
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if resp.hovered() { 44 } else { 22 },
                    ),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 48),
                )
            }
            FluentBtnKind::Danger => {
                let idle = Color32::from_rgb(198, 48, 36);
                let hover = Color32::from_rgb(220, 62, 48);
                let active = Color32::from_rgb(164, 34, 22);
                let f = if resp.is_pointer_button_down_on() {
                    active
                } else if resp.hovered() {
                    hover
                } else {
                    idle
                };
                (
                    f,
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        if resp.hovered() { 40 } else { 20 },
                    ),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 58),
                )
            }
            FluentBtnKind::Secondary => {
                let (idle, hover, active, stroke_idle, stroke_hover) = (
                    pal.input_bg,
                    pal.btn_hover_bg,
                    pal.btn_active_bg,
                    pal.ribbon_border,
                    pal.accent_pill_border(),
                );
                let (f, b) = if resp.is_pointer_button_down_on() {
                    (active, stroke_hover)
                } else if resp.hovered() {
                    (hover, stroke_hover)
                } else {
                    (idle, stroke_idle)
                };
                (
                    f,
                    b,
                    Color32::from_rgba_unmultiplied(255, 255, 255, if pal.dark { 14 } else { 180 }),
                    Color32::from_rgba_unmultiplied(0, 0, 0, if pal.dark { 34 } else { 18 }),
                )
            }
        }
    };

    let p = ui.painter();
    let rnd = CornerRadius::same(7);
    p.rect_filled(rect, rnd, fill);
    p.rect_stroke(
        rect,
        rnd,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let inset_x = 7.0;
    if rect.width() > inset_x * 2.0 {
        p.line_segment(
            [
                Pos2::new(rect.min.x + inset_x, rect.min.y + 1.0),
                Pos2::new(rect.max.x - inset_x, rect.min.y + 1.0),
            ],
            Stroke::new(1.0_f32, top_hi),
        );
        p.line_segment(
            [
                Pos2::new(rect.min.x + inset_x, rect.max.y - 1.0),
                Pos2::new(rect.max.x - inset_x, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, bot_sh),
        );
    }
    let text_pos = Pos2::new(
        (rect.center().x - galley.size().x * 0.5).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    p.galley(text_pos, galley, text_color);
    resp
}

pub fn fluent_primary_btn(ui: &mut Ui, pal: &WordPalette, label: &str) -> Response {
    draw_fluent_button(ui, pal, label, FluentBtnKind::Primary)
}

pub fn fluent_danger_btn(ui: &mut Ui, pal: &WordPalette, label: &str) -> Response {
    draw_fluent_button(ui, pal, label, FluentBtnKind::Danger)
}

pub fn fluent_secondary_btn(ui: &mut Ui, pal: &WordPalette, label: &str) -> Response {
    draw_fluent_button(ui, pal, label, FluentBtnKind::Secondary)
}
